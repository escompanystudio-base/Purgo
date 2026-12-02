#![windows_subsystem = "windows"]
//! Purgo — memory optimizer for Windows.
//!
//! Command line:
//!   --minimized   start hidden in the notification area
//!   --optimize    optimize once with the saved memory areas, print the result, exit
//!   --reset       delete saved settings and start with defaults
//!   --install-service / --uninstall-service   manage the background Windows service
//!   --selftest <report.txt>   run the end-to-end self-test (needs admin)

mod app;
mod hotkey;
mod i18n;
mod icon_art;
mod log;
mod memory;
mod selftest;
mod service;
mod settings;
mod startup;
mod tray;
mod ui;
mod win;

use eframe::egui;
use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW};

use settings::Settings;

fn has_flag(args: &[String], name: &str) -> bool {
    args.iter().any(|a| {
        let a = a.to_lowercase();
        a == format!("--{name}") || a == format!("/{name}") || a == format!("-{name}")
    })
}

fn optimize_cli(settings: &Settings) -> i32 {
    console();
    if !win::is_elevated() {
        eprintln!("warning: not running as administrator");
    }
    let r = memory::optimize(&settings.areas, &settings.exclusions, |a| println!("optimizing {:?}...", a));
    for a in &r.areas {
        match &a.error {
            Some(e) => println!("  {:?}: FAILED - {e}", a.area),
            None => println!("  {:?}: ok", a.area),
        }
    }
    println!("freed {} in {} ms", memory::format_bytes(r.freed()), r.duration.as_millis());
    log::info(&format!("command-line optimization: freed {}, {} error(s)", memory::format_bytes(r.freed()), r.failed()));
    if r.failed() > 0 { 1 } else { 0 }
}

fn flag_value(args: &[String], name: &str) -> Option<String> {
    let i = args.iter().position(|a| {
        let a = a.to_lowercase();
        a == format!("--{name}") || a == format!("/{name}")
    })?;
    args.get(i + 1).cloned()
}

fn console() {
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    if has_flag(&args, "idle") {
        selftest::idle_child();
    }
    if has_flag(&args, "service") {
        let dir = flag_value(&args, "data-dir").map(std::path::PathBuf::from);
        if let Err(e) = service::run_dispatcher(dir) {
            log::error(&format!("service dispatcher: {e}"));
            std::process::exit(1);
        }
        return;
    }
    if let Some(report) = flag_value(&args, "selftest") {
        std::process::exit(selftest::run(std::path::Path::new(&report)));
    }
    if has_flag(&args, "install-service") || has_flag(&args, "uninstall-service") {
        console();
        let r = if has_flag(&args, "install-service") { service::install() } else { service::uninstall() };
        match r {
            Ok(()) => println!("ok"),
            Err(e) => {
                eprintln!("error: {e}");
                std::process::exit(1);
            }
        }
        return;
    }

    if has_flag(&args, "reset") {
        let _ = std::fs::remove_file(settings::data_dir().join("settings.json"));
    }
    let settings = Settings::load();

    if has_flag(&args, "optimize") {
        std::process::exit(optimize_cli(&settings));
    }

    // Single instance: a second launch brings the running window to front.
    unsafe {
        let name = win::wide("Local\\Purgo-instance");
        let _mutex = CreateMutexW(std::ptr::null(), 0, name.as_ptr()); // kept for process lifetime
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let class = win::wide(tray::CLASS_NAME);
            let hwnd = FindWindowW(class.as_ptr(), std::ptr::null());
            if !hwnd.is_null() {
                PostMessageW(hwnd, app::WM_APP_SHOW, 0, 0);
            }
            return;
        }
    }

    log::info(&format!("started (elevated: {})", win::is_elevated()));
    let start_hidden = has_flag(&args, "minimized") || settings.start_minimized;
    app::apply_priority(settings.run_on_low_priority);
    settings.save(); // persists sanitized values / creates the file

    let (tx, rx) = std::sync::mpsc::channel();
    app::init(settings, tx);
    app::spawn_worker(rx);
    tray::spawn();
    hotkey::spawn();

    let icon = egui::IconData { rgba: icon_art::app_icon_rgba(64), width: 64, height: 64 };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Purgo")
            .with_inner_size([440.0, 660.0])
            .with_min_inner_size([380.0, 420.0])
            .with_icon(icon),
        ..Default::default()
    };
    let result = eframe::run_native(
        "Purgo",
        options,
        Box::new(move |cc| Ok(Box::new(ui::MainApp::new(cc, start_hidden)))),
    );
    if let Err(e) = result {
        log::error(&format!("ui error: {e}"));
    }
    app::exit_app();
}
