//! Shared state, commands and the background optimization worker.
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Threading::{
    BELOW_NORMAL_PRIORITY_CLASS, GetCurrentProcess, NORMAL_PRIORITY_CLASS, SetPriorityClass,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IsIconic, IsWindowVisible, PostMessageW, PostThreadMessageW, SW_HIDE, SW_RESTORE, SW_SHOW,
    SetForegroundWindow, ShowWindow,
};

use crate::i18n::{self, Lang};
use crate::memory::{self, Area, OptResult};
use crate::settings::Settings;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Manual,
    Hotkey,
    Tray,
    Schedule,
    LowMemory,
    CommandLine,
}

impl Reason {
    pub fn key(self) -> &'static str {
        match self {
            Reason::Manual => "Manual",
            Reason::Hotkey => "Hotkey",
            Reason::Tray => "Tray",
            Reason::Schedule => "Schedule",
            Reason::LowMemory => "LowMemory",
            Reason::CommandLine => "CommandLine",
        }
    }
    fn is_user_initiated(self) -> bool {
        matches!(self, Reason::Manual | Reason::Hotkey | Reason::Tray)
    }
}

pub enum Cmd {
    Optimize(Reason),
}

#[derive(Clone)]
pub struct HistoryEntry {
    pub time: String,
    pub reason: Reason,
    pub result: OptResult,
}

#[derive(Default)]
pub struct Status {
    pub busy: bool,
    pub current: Option<Area>,
    pub history: VecDeque<HistoryEntry>,
    pub hotkey_error: Option<String>,
    pub notification: Option<(String, String)>,
    pub message: Option<String>,
}

pub struct Shared {
    pub settings: Mutex<Settings>,
    pub status: Mutex<Status>,
    pub tx: Sender<Cmd>,
    pub egui_ctx: OnceLock<eframe::egui::Context>,
    pub main_hwnd: AtomicIsize,
    pub tray_hwnd: AtomicIsize,
    pub hotkey_tid: AtomicU32,
}

static SHARED: OnceLock<Shared> = OnceLock::new();

pub fn init(settings: Settings, tx: Sender<Cmd>) {
    let _ = SHARED.set(Shared {
        settings: Mutex::new(settings),
        status: Mutex::new(Status::default()),
        tx,
        egui_ctx: OnceLock::new(),
        main_hwnd: AtomicIsize::new(0),
        tray_hwnd: AtomicIsize::new(0),
        hotkey_tid: AtomicU32::new(0),
    });
}

pub fn shared() -> &'static Shared {
    SHARED.get().expect("app::init not called")
}

/// Locks ignoring poisoning (a panicking thread must not take the whole app down).
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn settings() -> Settings {
    lock(&shared().settings).clone()
}

pub fn lang() -> Lang {
    lock(&shared().settings).language
}

pub fn tr(key: &str) -> &'static str {
    i18n::t(lang(), key)
}

pub fn send(cmd: Cmd) {
    let _ = shared().tx.send(cmd);
}

pub fn request_repaint() {
    if let Some(ctx) = shared().egui_ctx.get() {
        ctx.request_repaint();
    }
}

// ---- custom window messages ----
pub const WM_APP_TRAY: u32 = 0x8000 + 1; // WM_APP + 1
pub const WM_APP_SHOW: u32 = 0x8000 + 2;
pub const WM_APP_NOTIFY: u32 = 0x8000 + 3;
pub const WM_APP_REFRESH: u32 = 0x8000 + 4;
pub const WM_APP_EXIT: u32 = 0x8000 + 5;
pub const WM_APP_HOTKEY_RELOAD: u32 = 0x8000 + 6;

fn post_tray(msg: u32) -> bool {
    let h = shared().tray_hwnd.load(Ordering::SeqCst);
    h != 0 && unsafe { PostMessageW(h as HWND, msg, 0, 0) } != 0
}

fn main_hwnd() -> Option<HWND> {
    let h = shared().main_hwnd.load(Ordering::SeqCst);
    (h != 0).then_some(h as HWND)
}

pub fn show_main_window() {
    if let Some(h) = main_hwnd() {
        unsafe {
            ShowWindow(h, SW_SHOW);
            if IsIconic(h) != 0 {
                ShowWindow(h, SW_RESTORE);
            }
            SetForegroundWindow(h);
        }
    }
    request_repaint();
}

pub fn hide_main_window() {
    if let Some(h) = main_hwnd() {
        unsafe { ShowWindow(h, SW_HIDE) };
    }
}

pub fn is_main_window_visible() -> bool {
    main_hwnd().map(|h| unsafe { IsWindowVisible(h) != 0 && IsIconic(h) == 0 }).unwrap_or(false)
}

/// Exits the whole app. The tray thread removes the notification icon first so no
/// "ghost" icon is left behind, then terminates the process.
pub fn exit_app() -> ! {
    if post_tray(WM_APP_EXIT) {
        std::thread::sleep(Duration::from_secs(3)); // tray thread exits the process
    }
    std::process::exit(0);
}

pub fn apply_priority(low: bool) {
    unsafe {
        SetPriorityClass(GetCurrentProcess(), if low { BELOW_NORMAL_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS });
    }
}

/// Stores new settings and applies side effects only for what changed.
pub fn update_settings(new: Settings) {
    let old = {
        let mut s = lock(&shared().settings);
        if *s == new {
            return;
        }
        std::mem::replace(&mut *s, new.clone())
    };
    new.save();
    if old.run_on_low_priority != new.run_on_low_priority {
        apply_priority(new.run_on_low_priority);
    }
    if old.hotkey != new.hotkey {
        let tid = shared().hotkey_tid.load(Ordering::SeqCst);
        if tid != 0 {
            unsafe { PostThreadMessageW(tid, WM_APP_HOTKEY_RELOAD, 0, 0) };
        }
    }
    if old.tray_show_usage != new.tray_show_usage
        || old.tray_warning_level != new.tray_warning_level
        || old.tray_danger_level != new.tray_danger_level
        || old.tray_colors != new.tray_colors
        || old.language != new.language
    {
        post_tray(WM_APP_REFRESH);
    }
}

pub fn set_message(msg: Option<String>) {
    lock(&shared().status).message = msg;
    request_repaint();
}

// ---- worker ----

pub fn spawn_worker(rx: Receiver<Cmd>) {
    std::thread::Builder::new()
        .name("optimizer".into())
        .spawn(move || worker(rx))
        .expect("spawn worker");
}

static SERVICE_MODE: AtomicBool = AtomicBool::new(false);
static AUTO_BY_SERVICE: AtomicBool = AtomicBool::new(false);

/// Marks this process as the Windows service (always performs auto optimization).
pub fn set_service_mode() {
    SERVICE_MODE.store(true, Ordering::SeqCst);
}

/// True when the app defers automatic optimization to the running service.
pub fn auto_handled_by_service() -> bool {
    AUTO_BY_SERVICE.load(Ordering::SeqCst)
}

fn worker(rx: Receiver<Cmd>) {
    let mut last_scheduled = Instant::now();
    let mut last_low_memory: Option<Instant> = None;
    let mut last_any: Option<Instant> = None;
    let mut last_service_check: Option<Instant> = None;
    loop {
        // The UI app must not auto-optimize while the service does it (no double runs).
        if !SERVICE_MODE.load(Ordering::SeqCst)
            && last_service_check.is_none_or(|t| t.elapsed() >= Duration::from_secs(15))
        {
            last_service_check = Some(Instant::now());
            let running = crate::service::state() == crate::service::State::Running;
            if AUTO_BY_SERVICE.swap(running, Ordering::SeqCst) != running {
                request_repaint();
            }
        }
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Cmd::Optimize(reason)) => {
                // collapse queued duplicate requests (e.g. hotkey mashing)
                while rx.try_recv().is_ok() {}
                run_optimization(reason);
                last_any = Some(Instant::now());
                if reason == Reason::Schedule {
                    last_scheduled = Instant::now();
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }

        let s = settings();
        if auto_handled_by_service() {
            last_scheduled = Instant::now();
            continue;
        }
        if s.auto_interval_hours > 0
            && last_scheduled.elapsed() >= Duration::from_secs(s.auto_interval_hours as u64 * 3600)
        {
            last_scheduled = Instant::now();
            run_optimization(Reason::Schedule);
            last_any = Some(Instant::now());
            continue;
        }
        if s.auto_low_memory_pct > 0 {
            let free = memory::stats().free_phys_pct();
            let cooldown = Duration::from_secs(s.low_memory_cooldown_min as u64 * 60);
            let cooled = last_low_memory.is_none_or(|t| t.elapsed() >= cooldown)
                && last_any.is_none_or(|t| t.elapsed() >= Duration::from_secs(60));
            if free < s.auto_low_memory_pct as f32 && cooled {
                last_low_memory = Some(Instant::now());
                run_optimization(Reason::LowMemory);
                last_any = Some(Instant::now());
            }
        }
    }
}

pub fn run_optimization(reason: Reason) {
    let s = settings();
    if s.areas.is_empty() {
        set_message(Some(tr("NothingSelected").into()));
        return;
    }
    {
        let mut st = lock(&shared().status);
        st.busy = true;
        st.current = None;
        st.message = None;
    }
    request_repaint();

    crate::log::info(&format!("optimization started (reason: {:?}, areas: {:?})", reason, s.areas));
    let result = memory::optimize(&s.areas, &s.exclusions, |area| {
        lock(&shared().status).current = Some(area);
        request_repaint();
    });

    for a in &result.areas {
        match (&a.error, &a.detail) {
            (Some(e), _) => crate::log::warn(&format!("  {:?}: FAILED - {e}", a.area)),
            (None, Some(d)) => crate::log::info(&format!("  {:?}: ok ({d})", a.area)),
            (None, None) => crate::log::info(&format!("  {:?}: ok", a.area)),
        }
    }
    let freed = memory::format_bytes(result.freed());
    crate::log::info(&format!(
        "optimization finished in {} ms, freed {freed}, {} error(s)",
        result.duration.as_millis(),
        result.failed()
    ));

    let lang = s.language;
    let mut text = format!("{} {}", freed, i18n::t(lang, "Freed"));
    if result.failed() > 0 {
        text.push_str(&format!(" · {} {}", result.failed(), i18n::t(lang, "Errors")));
    }
    {
        let mut st = lock(&shared().status);
        st.busy = false;
        st.current = None;
        st.history.push_front(HistoryEntry { time: crate::log::time_hms(), reason, result });
        st.history.truncate(50);
        if s.show_notifications && reason != Reason::CommandLine {
            st.notification = Some((i18n::t(lang, "MemoryOptimized").to_string(), text));
        }
    }
    if s.show_notifications {
        post_tray(WM_APP_NOTIFY);
    }
    post_tray(WM_APP_REFRESH);
    request_repaint();

    if s.close_after_optimization && reason.is_user_initiated() {
        std::thread::sleep(Duration::from_millis(1500)); // let the notification show
        exit_app();
    }
}
