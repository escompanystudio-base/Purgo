//! Notification-area icon running on its own thread with a hidden message window.
use std::cell::RefCell;
use std::sync::atomic::Ordering;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS,
    DeleteObject, GetDC, ReleaseDC,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::app::{self, Cmd, Reason, WM_APP_EXIT, WM_APP_NOTIFY, WM_APP_REFRESH, WM_APP_SHOW, WM_APP_TRAY};
use crate::{icon_art, memory, win};

pub const CLASS_NAME: &str = "PurgoTrayWindow";
const TIMER_ID: usize = 1;
const ID_OPTIMIZE: usize = 100;
const ID_SHOW: usize = 101;
const ID_EXIT: usize = 102;

struct TrayState {
    icon: HICON,
    key: Option<(u32, u8)>, // (percent, level) of the current icon
    taskbar_created: u32,
}

thread_local! {
    static STATE: RefCell<TrayState> = const { RefCell::new(TrayState {
        icon: std::ptr::null_mut(), key: None, taskbar_created: 0,
    }) };
}

pub fn spawn() {
    std::thread::Builder::new()
        .name("tray".into())
        .spawn(|| unsafe { run() })
        .expect("spawn tray");
}

unsafe fn run() {
    unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let class = win::wide(CLASS_NAME);
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc);
        // A top-level hidden window (not HWND_MESSAGE) so it receives the
        // "TaskbarCreated" broadcast when Explorer restarts.
        let hwnd = CreateWindowExW(
            0, class.as_ptr(), class.as_ptr(), WS_OVERLAPPED, 0, 0, 0, 0,
            std::ptr::null_mut(), std::ptr::null_mut(), hinst, std::ptr::null(),
        );
        if hwnd.is_null() {
            crate::log::error(&format!("cannot create tray window: {}", win::last_error_string()));
            return;
        }
        let tc = win::wide("TaskbarCreated");
        STATE.with(|s| s.borrow_mut().taskbar_created = RegisterWindowMessageW(tc.as_ptr()));
        app::shared().tray_hwnd.store(hwnd as isize, Ordering::SeqCst);
        add_icon(hwnd);
        SetTimer(hwnd, TIMER_ID, 2000, None);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn base_nid(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid
}

fn copy_wide(dst: &mut [u16], s: &str) {
    let w: Vec<u16> = s.encode_utf16().take(dst.len() - 1).collect();
    dst[..w.len()].copy_from_slice(&w);
    dst[w.len()] = 0;
}

/// Creates an HICON from straight RGBA pixels.
pub fn hicon_from_rgba(size: u32, rgba: &[u8]) -> HICON {
    unsafe {
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size as i32,
            biHeight: -(size as i32), // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let dc = GetDC(std::ptr::null_mut());
        let color = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        ReleaseDC(std::ptr::null_mut(), dc);
        if color.is_null() || bits.is_null() {
            return std::ptr::null_mut();
        }
        let dst = std::slice::from_raw_parts_mut(bits as *mut u8, (size * size * 4) as usize);
        for i in 0..(size * size) as usize {
            // BGRA, premultiplied alpha
            let a = rgba[i * 4 + 3] as u32;
            dst[i * 4] = (rgba[i * 4 + 2] as u32 * a / 255) as u8;
            dst[i * 4 + 1] = (rgba[i * 4 + 1] as u32 * a / 255) as u8;
            dst[i * 4 + 2] = (rgba[i * 4] as u32 * a / 255) as u8;
            dst[i * 4 + 3] = a as u8;
        }
        let mask = CreateBitmap(size as i32, size as i32, 1, 1, std::ptr::null());
        let info = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
        let icon = CreateIconIndirect(&info);
        // CreateIconIndirect copies the bitmaps: free ours (avoids a GDI leak on every refresh).
        DeleteObject(color);
        DeleteObject(mask);
        icon
    }
}

/// Builds the icon for the current state; returns None when it would be unchanged.
fn make_icon(force: bool) -> Option<HICON> {
    let s = app::settings();
    let stats = memory::stats();
    let pct = stats.used_phys_pct().round() as u32;
    let key = if s.tray_show_usage {
        let level = if pct >= s.tray_danger_level { 2 } else if pct >= s.tray_warning_level { 1 } else { 0 };
        (pct, level)
    } else {
        (u32::MAX, 0)
    };
    let unchanged = STATE.with(|st| st.borrow().key == Some(key));
    if unchanged && !force {
        return None;
    }
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16) as u32;
    let rgba = if s.tray_show_usage {
        let c = &s.tray_colors;
        let bg = match key.1 {
            2 => c.danger,
            1 => c.warning,
            _ => c.normal,
        };
        icon_art::usage_icon_rgba(size, pct, bg, c.text)
    } else {
        icon_art::app_icon_rgba(size)
    };
    let icon = hicon_from_rgba(size, &rgba);
    if icon.is_null() {
        return None;
    }
    STATE.with(|st| st.borrow_mut().key = Some(key));
    Some(icon)
}

fn tooltip() -> String {
    let st = memory::stats();
    format!(
        "Purgo\n{}: {:.0}% ({} / {})",
        app::tr("PhysicalMemory"),
        st.used_phys_pct(),
        memory::format_bytes(st.used_phys()),
        memory::format_bytes(st.total_phys)
    )
}

fn set_icon(nid: &mut NOTIFYICONDATAW, force: bool) {
    if let Some(icon) = make_icon(force) {
        STATE.with(|st| {
            let mut st = st.borrow_mut();
            let old = std::mem::replace(&mut st.icon, icon);
            if !old.is_null() {
                // destroyed after NIM_MODIFY below via deferred cleanup
                DEFERRED_DESTROY.with(|d| d.borrow_mut().push(old));
            }
        });
    }
    nid.hIcon = STATE.with(|st| st.borrow().icon);
    nid.uFlags |= NIF_ICON;
}

thread_local! {
    static DEFERRED_DESTROY: RefCell<Vec<HICON>> = const { RefCell::new(Vec::new()) };
}

fn destroy_deferred() {
    DEFERRED_DESTROY.with(|d| {
        for icon in d.borrow_mut().drain(..) {
            unsafe { DestroyIcon(icon) };
        }
    });
}

fn add_icon(hwnd: HWND) {
    let mut nid = base_nid(hwnd);
    nid.uFlags = NIF_MESSAGE | NIF_TIP;
    nid.uCallbackMessage = WM_APP_TRAY;
    set_icon(&mut nid, true);
    copy_wide(&mut nid.szTip, &tooltip());
    unsafe { Shell_NotifyIconW(NIM_ADD, &nid) };
    destroy_deferred();
}

fn refresh_icon(hwnd: HWND, force: bool) {
    let mut nid = base_nid(hwnd);
    nid.uFlags = NIF_TIP;
    set_icon(&mut nid, force);
    copy_wide(&mut nid.szTip, &tooltip());
    if unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) } == 0 {
        // icon may have vanished (e.g. Explorer crashed before broadcasting): re-add
        add_icon(hwnd);
    }
    destroy_deferred();
}

fn show_balloon(hwnd: HWND) {
    let Some((title, text)) = app::lock(&app::shared().status).notification.take() else { return };
    let mut nid = base_nid(hwnd);
    nid.uFlags = NIF_INFO;
    nid.dwInfoFlags = NIIF_INFO;
    copy_wide(&mut nid.szInfoTitle, &title);
    copy_wide(&mut nid.szInfo, &text);
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) };
}

fn remove_icon(hwnd: HWND) {
    let nid = base_nid(hwnd);
    unsafe { Shell_NotifyIconW(NIM_DELETE, &nid) };
}

fn show_menu(hwnd: HWND) {
    unsafe {
        let menu = CreatePopupMenu();
        let busy = app::lock(&app::shared().status).busy;
        let opt = win::wide(app::tr("Optimize"));
        let show = win::wide(app::tr(if app::is_main_window_visible() { "Hide" } else { "Show" }));
        let exit = win::wide(app::tr("Exit"));
        AppendMenuW(menu, MF_STRING | if busy { MF_GRAYED } else { 0 }, ID_OPTIMIZE, opt.as_ptr());
        AppendMenuW(menu, MF_STRING, ID_SHOW, show.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(menu, MF_STRING, ID_EXIT, exit.as_ptr());
        SetMenuDefaultItem(menu, ID_SHOW as u32, 0);
        let mut pt = std::mem::zeroed();
        GetCursorPos(&mut pt);
        // Required so the menu closes when clicking elsewhere.
        SetForegroundWindow(hwnd);
        TrackPopupMenu(menu, TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, std::ptr::null());
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
    }
}

fn toggle_window() {
    if app::is_main_window_visible() {
        app::hide_main_window();
    } else {
        app::show_main_window();
    }
}

fn exit_now(hwnd: HWND) -> ! {
    remove_icon(hwnd);
    std::process::exit(0);
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let taskbar_created = STATE.with(|s| s.borrow().taskbar_created);
    if msg == taskbar_created && msg != 0 {
        add_icon(hwnd); // Explorer restarted: icon must be re-added
        return 0;
    }
    match msg {
        WM_APP_TRAY => {
            match lparam as u32 {
                WM_LBUTTONUP => toggle_window(),
                WM_MBUTTONUP => {
                    if app::settings().optimize_on_middle_click {
                        app::send(Cmd::Optimize(Reason::Tray));
                    }
                }
                WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(hwnd),
                _ => {}
            }
            0
        }
        WM_COMMAND => {
            match wparam & 0xFFFF {
                ID_OPTIMIZE => app::send(Cmd::Optimize(Reason::Tray)),
                ID_SHOW => toggle_window(),
                ID_EXIT => exit_now(hwnd),
                _ => {}
            }
            0
        }
        WM_TIMER => {
            refresh_icon(hwnd, false);
            0
        }
        WM_APP_REFRESH => {
            refresh_icon(hwnd, true);
            0
        }
        WM_APP_NOTIFY => {
            show_balloon(hwnd);
            0
        }
        WM_APP_SHOW => {
            app::show_main_window();
            0
        }
        WM_APP_EXIT | WM_ENDSESSION => exit_now(hwnd),
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
