//! `--selftest <report.txt>`: end-to-end checks that need administrator rights
//! (real memory operations, privileges, hotkeys, Task Scheduler, the Windows service).
//! Uses a temporary data folder so the user's settings are never touched.
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::Threading::{
    GR_GDIOBJECTS, GR_USEROBJECTS, GetCurrentProcess, GetGuiResources, OpenProcess,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    KEYEVENTF_KEYUP, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, UnregisterHotKey, keybd_event,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, MSG, PM_REMOVE, PeekMessageW, WM_HOTKEY};

use crate::memory::{self, Area};
use crate::settings::Settings;
use crate::win::{self, Handle};

struct Report {
    text: String,
    pass: u32,
    fail: u32,
    skip: u32,
}

impl Report {
    fn check(&mut self, name: &str, r: Result<String, String>) {
        match r {
            Ok(d) => {
                self.pass += 1;
                let _ = writeln!(self.text, "[PASS] {name}{}", if d.is_empty() { String::new() } else { format!(" — {d}") });
            }
            Err(e) => {
                self.fail += 1;
                let _ = writeln!(self.text, "[FAIL] {name} — {e}");
            }
        }
    }
    fn skip(&mut self, name: &str, why: &str) {
        self.skip += 1;
        let _ = writeln!(self.text, "[SKIP] {name} — {why}");
    }
}

fn ensure(cond: bool, ok: String, err: String) -> Result<String, String> {
    if cond { Ok(ok) } else { Err(err) }
}

fn working_set(pid: u32) -> u64 {
    unsafe {
        let h = Handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, 0, pid));
        if !h.is_valid() {
            return 0;
        }
        let mut c: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        c.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        if GetProcessMemoryInfo(h.0, &mut c, c.cb) == 0 {
            return 0;
        }
        c.WorkingSetSize as u64
    }
}

/// `--idle`: helper child process for the exclusion test (touches 64 MB, then sleeps).
pub fn idle_child() -> ! {
    let mut v = vec![0u8; 64 * 1024 * 1024];
    for i in (0..v.len()).step_by(4096) {
        v[i] = 1;
    }
    std::hint::black_box(&v);
    std::thread::sleep(Duration::from_secs(60));
    std::process::exit(0);
}

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn exclusion_test(tmp: &Path) -> Result<String, String> {
    let exe = win::exe_path();
    let keep = tmp.join("purgo_keep.exe");
    let trim = tmp.join("purgo_trim.exe");
    std::fs::copy(&exe, &keep).map_err(|e| e.to_string())?;
    std::fs::copy(&exe, &trim).map_err(|e| e.to_string())?;
    let a = Kill(Command::new(&keep).arg("--idle").spawn().map_err(|e| e.to_string())?);
    let b = Kill(Command::new(&trim).arg("--idle").spawn().map_err(|e| e.to_string())?);
    let start = Instant::now();
    while (working_set(a.0.id()) < 60 << 20 || working_set(b.0.id()) < 60 << 20) && start.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(200));
    }
    let (ka, kb) = (working_set(a.0.id()), working_set(b.0.id()));
    if ka < 60 << 20 || kb < 60 << 20 {
        return Err(format!("helpers did not reach 60 MB (keep {} / trim {})", memory::format_bytes(ka), memory::format_bytes(kb)));
    }
    let r = memory::optimize(&[Area::WorkingSet], &["PURGO_KEEP.EXE".into()], |_| {});
    let (ka2, kb2) = (working_set(a.0.id()), working_set(b.0.id()));
    drop(a);
    drop(b);
    let detail = format!(
        "excluded: {} → {}, not excluded: {} → {} ({})",
        memory::format_bytes(ka),
        memory::format_bytes(ka2),
        memory::format_bytes(kb),
        memory::format_bytes(kb2),
        r.areas[0].detail.clone().or(r.areas[0].error.clone()).unwrap_or_default()
    );
    ensure(ka2 > 50 << 20 && kb2 < 16 << 20, detail.clone(), detail)
}

fn hotkey_test() -> Result<String, String> {
    // runs on its own thread so the WM_HOTKEY lands in a clean queue
    std::thread::spawn(|| unsafe {
        const VK_F11: u32 = 0x7A;
        let mods = MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT;
        if RegisterHotKey(std::ptr::null_mut(), 7, mods, VK_F11) == 0 {
            return Err(format!("register failed: {}", win::last_error_string()));
        }
        // a second registration of the same combination must be detected as "in use"
        let dup = std::thread::spawn(move || RegisterHotKey(std::ptr::null_mut(), 8, mods, VK_F11)).join().unwrap_or(1);
        let press = |vk: u8, up: bool| keybd_event(vk, 0, if up { KEYEVENTF_KEYUP } else { 0 }, 0);
        for vk in [0x11u8, 0x12, 0x10] {
            press(vk, false);
        }
        press(VK_F11 as u8, false);
        press(VK_F11 as u8, true);
        for vk in [0x10u8, 0x12, 0x11] {
            press(vk, true);
        }
        let start = Instant::now();
        let mut got = false;
        let mut msg: MSG = std::mem::zeroed();
        while start.elapsed() < Duration::from_secs(3) && !got {
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_HOTKEY && msg.wParam == 7 {
                    got = true;
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        UnregisterHotKey(std::ptr::null_mut(), 7);
        match (got, dup == 0) {
            (true, true) => Ok("hotkey fired; duplicate registration correctly rejected".into()),
            (false, _) => Err("WM_HOTKEY not received within 3 s".into()),
            (true, false) => Err("duplicate registration was not rejected".into()),
        }
    })
    .join()
    .unwrap_or_else(|_| Err("panic".into()))
}

fn gui_resource_test() -> Result<String, String> {
    unsafe {
        let (g0, u0) = (GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS), GetGuiResources(GetCurrentProcess(), GR_USEROBJECTS));
        for i in 0..500u32 {
            let rgba = crate::icon_art::usage_icon_rgba(32, i % 100, [13, 148, 136], [255, 255, 255]);
            let icon = crate::tray::hicon_from_rgba(32, &rgba);
            if icon.is_null() {
                return Err("CreateIconIndirect failed".into());
            }
            DestroyIcon(icon);
        }
        let (g1, u1) = (GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS), GetGuiResources(GetCurrentProcess(), GR_USEROBJECTS));
        let d = format!("500 tray icons: GDI {g0}→{g1}, USER {u0}→{u1}");
        ensure(g1 <= g0 + 4 && u1 <= u0 + 4, d.clone(), format!("leak: {d}"))
    }
}

fn startup_task_test() -> Result<String, String> {
    let before = crate::startup::is_enabled();
    crate::startup::set_enabled(true)?;
    let out = Command::new("schtasks.exe").args(["/Query", "/TN", "Purgo", "/XML"]).output().map_err(|e| e.to_string())?;
    let xml = String::from_utf8_lossy(&out.stdout).to_string();
    let ok = crate::startup::is_enabled()
        && xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>")
        && xml.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>")
        && xml.contains("HighestAvailable")
        && xml.contains("--minimized");
    if !before {
        crate::startup::set_enabled(false)?;
        if crate::startup::is_enabled() {
            return Err("task could not be removed".into());
        }
    }
    ensure(ok, "created with no time limit, battery-safe, highest privileges; restored".into(), format!("unexpected task XML:\n{xml}"))
}

fn service_test(data: &Path) -> Result<String, String> {
    // low-memory trigger at 90% makes the service optimize almost immediately
    Settings { auto_low_memory_pct: 90, low_memory_cooldown_min: 5, ..Default::default() }.save();
    let free = memory::stats().free_phys_pct();
    crate::service::install()?;
    let log = data.join("Purgo.log");
    let start = Instant::now();
    let mut runs = 0;
    while start.elapsed() < Duration::from_secs(25) {
        let text = std::fs::read_to_string(&log).unwrap_or_default();
        runs = text.lines().filter(|l| l.contains("[service]") && l.contains("reason: LowMemory")).count();
        if runs >= 1 && start.elapsed() > Duration::from_secs(15) {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    let running = crate::service::state() == crate::service::State::Running;
    crate::service::uninstall()?;
    let gone = crate::service::state() == crate::service::State::NotInstalled;
    let detail = format!("running={running}, low-memory runs in ~15s={runs} (free {free:.0}%, cooldown respected={}), removed={gone}", runs == 1);
    if free >= 90.0 {
        return ensure(running && gone, format!("{detail}; low-memory trigger not testable"), detail);
    }
    ensure(running && gone && runs == 1, detail.clone(), detail)
}

fn settings_test(data: &Path) -> Result<String, String> {
    let p = data.join("settings.json");
    std::fs::write(&p, "{ this is not json").map_err(|e| e.to_string())?;
    let s = Settings::load();
    let backed_up = data.join("settings.json.bak").exists();
    let mut s2 = s.clone();
    s2.auto_interval_hours = 3;
    s2.exclusions = vec!["game.exe".into()];
    s2.save();
    let s3 = Settings::load();
    ensure(
        s == Settings::default() && backed_up && s3 == s2,
        "corrupt file → defaults + .bak; save/load round-trip ok".into(),
        format!("defaults={} bak={backed_up} roundtrip={}", s == Settings::default(), s3 == s2),
    )
}

fn shortcut_test(tmp: &Path) -> Result<String, String> {
    let p = tmp.join("Purgo-test.lnk");
    crate::startup::create_shortcut_at(&p)?;
    let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
    let _ = std::fs::remove_file(&p);
    ensure(size > 0, format!("{size} byte .lnk written"), "shortcut not written".into())
}

fn cli_test() -> Result<String, String> {
    let out = Command::new(win::exe_path()).arg("--optimize").output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout);
    ensure(
        out.status.code() == Some(0) && text.contains("freed"),
        format!("exit 0, {}", text.lines().last().unwrap_or("").trim()),
        format!("exit {:?}: {text}", out.status.code()),
    )
}

pub fn run(report_path: &Path) -> i32 {
    let tmp: PathBuf = std::env::temp_dir().join(format!("purgo-selftest-{}", std::process::id()));
    let data = tmp.join("data");
    let _ = std::fs::create_dir_all(&data);
    crate::settings::set_data_dir(data.clone());

    let mut r = Report { text: String::new(), pass: 0, fail: 0, skip: 0 };
    let st = memory::stats();
    let _ = writeln!(
        r.text,
        "Purgo {} self-test — RAM {} total, {:.0}% used\n",
        env!("CARGO_PKG_VERSION"),
        memory::format_bytes(st.total_phys),
        st.used_phys_pct()
    );

    let elevated = win::is_elevated();
    r.check("running elevated", ensure(elevated, String::new(), "not elevated — most tests need admin".into()));
    for p in ["SeProfileSingleProcessPrivilege", "SeIncreaseQuotaPrivilege", "SeDebugPrivilege"] {
        r.check(&format!("enable {p}"), win::enable_privilege(p).map(|_| String::new()));
    }

    let mut total_freed = 0u64;
    for area in Area::ORDER {
        let res = memory::optimize(&[area], &[], |_| {});
        total_freed += res.freed();
        let a = &res.areas[0];
        r.check(
            &format!("area {:?}", area),
            match &a.error {
                None => Ok(format!(
                    "{} ms, freed {}{}",
                    res.duration.as_millis(),
                    memory::format_bytes(res.freed()),
                    a.detail.as_ref().map(|d| format!(", {d}")).unwrap_or_default()
                )),
                Some(e) => Err(e.clone()),
            },
        );
    }
    let _ = writeln!(r.text, "       (sum of individual runs freed {})", memory::format_bytes(total_freed));

    let all = memory::optimize(&Area::ORDER, &[], |_| {});
    r.check(
        "full optimization (all areas, correct order)",
        ensure(
            all.failed() == 0 && all.areas.len() == 7, // StandbyListLowPriority skipped when full list selected
            format!("{} steps, {} ms, freed {}", all.areas.len(), all.duration.as_millis(), memory::format_bytes(all.freed())),
            format!("{} failed, {} steps", all.failed(), all.areas.len()),
        ),
    );

    r.check("process exclusion list", exclusion_test(&tmp));
    r.check("global hotkey + conflict detection", hotkey_test());
    r.check("tray icon GDI/USER leak check", gui_resource_test());
    r.check("settings corruption recovery", settings_test(&data));
    r.check("start menu shortcut", shortcut_test(&tmp));
    if elevated {
        r.check("startup task (Task Scheduler)", startup_task_test());
        match crate::service::state() {
            crate::service::State::NotInstalled => r.check("Windows service install/run/low-memory/remove", service_test(&data)),
            s => r.skip("Windows service", &format!("already present ({s:?}); not touched")),
        }
        r.check("command line --optimize", cli_test());
    } else {
        r.skip("startup task / service / CLI", "need administrator");
    }

    let _ = writeln!(r.text, "\nRESULT: {} passed, {} failed, {} skipped", r.pass, r.fail, r.skip);
    let _ = std::fs::write(report_path, &r.text);
    let _ = std::fs::remove_dir_all(&tmp);
    if r.fail == 0 { 0 } else { 1 }
}
