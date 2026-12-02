//! Global hotkey on a dedicated thread (RegisterHotKey with a thread message queue).
use std::sync::atomic::Ordering;

use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey, UnregisterHotKey,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, WM_HOTKEY, WM_USER};

use crate::app::{self, Cmd, Reason, WM_APP_HOTKEY_RELOAD};

const HOTKEY_ID: i32 = 1;

pub fn spawn() {
    std::thread::Builder::new()
        .name("hotkey".into())
        .spawn(|| unsafe { run() })
        .expect("spawn hotkey");
}

fn register() {
    unsafe { UnregisterHotKey(std::ptr::null_mut(), HOTKEY_ID) };
    let hk = app::settings().hotkey;
    let mut err = None;
    if hk.enabled {
        match (hk.vk(), hk.has_modifier()) {
            (Some(vk), true) => {
                let mut mods = MOD_NOREPEAT;
                if hk.ctrl { mods |= MOD_CONTROL; }
                if hk.alt { mods |= MOD_ALT; }
                if hk.shift { mods |= MOD_SHIFT; }
                if hk.win { mods |= MOD_WIN; }
                if unsafe { RegisterHotKey(std::ptr::null_mut(), HOTKEY_ID, mods, vk) } == 0 {
                    let msg = format!("{} ({})", app::tr("HotkeyInUse"), hk.display());
                    crate::log::warn(&msg);
                    err = Some(msg);
                } else {
                    crate::log::info(&format!("hotkey registered: {}", hk.display()));
                }
            }
            (_, false) => err = Some(app::tr("HotkeyNeedsModifier").to_string()),
            (None, _) => err = Some(format!("invalid key: {}", hk.key)),
        }
    }
    app::lock(&app::shared().status).hotkey_error = err;
    app::request_repaint();
}

unsafe fn run() {
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        // make sure the thread has a message queue before publishing its id
        PeekMessageW(&mut msg, std::ptr::null_mut(), WM_USER, WM_USER, PM_NOREMOVE);
        app::shared().hotkey_tid.store(GetCurrentThreadId(), Ordering::SeqCst);
        register();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            match msg.message {
                WM_HOTKEY if msg.wParam as i32 == HOTKEY_ID => app::send(Cmd::Optimize(Reason::Hotkey)),
                WM_APP_HOTKEY_RELOAD => register(),
                _ => {}
            }
        }
    }
}
