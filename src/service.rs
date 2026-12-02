//! Optional Windows service: runs scheduled / low-memory optimizations without a logged-in UI.
//! The service reads the same settings.json as the app (path passed via --data-dir) and
//! reloads it whenever it changes.
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, SystemTime};

use windows_service::service::{
    ServiceAccess, ServiceControl, ServiceControlAccept, ServiceErrorControl, ServiceExitCode,
    ServiceInfo, ServiceStartType, ServiceState, ServiceStatus, ServiceType,
};
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};
use windows_service::{define_windows_service, service_dispatcher};

use crate::settings::Settings;

pub const SERVICE_NAME: &str = "Purgo";
const DISPLAY_NAME: &str = "Purgo Memory Optimizer";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    NotInstalled,
    Stopped,
    Running,
    Pending,
    Unknown,
}

pub fn state() -> State {
    let Ok(mgr) = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT) else {
        return State::Unknown;
    };
    match mgr.open_service(SERVICE_NAME, ServiceAccess::QUERY_STATUS) {
        Ok(svc) => match svc.query_status().map(|s| s.current_state) {
            Ok(ServiceState::Running) => State::Running,
            Ok(ServiceState::Stopped) => State::Stopped,
            Ok(_) => State::Pending,
            Err(_) => State::Unknown,
        },
        Err(windows_service::Error::Winapi(e)) if e.raw_os_error() == Some(1060) => State::NotInstalled,
        Err(_) => State::Unknown,
    }
}

fn wait_for(target: ServiceState, svc: &windows_service::service::Service) -> bool {
    for _ in 0..50 {
        if svc.query_status().map(|s| s.current_state == target).unwrap_or(false) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    false
}

pub fn install() -> Result<(), String> {
    let mgr = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE)
        .map_err(|e| e.to_string())?;
    let info = ServiceInfo {
        name: SERVICE_NAME.into(),
        display_name: DISPLAY_NAME.into(),
        service_type: ServiceType::OWN_PROCESS,
        start_type: ServiceStartType::AutoStart,
        error_control: ServiceErrorControl::Normal,
        executable_path: crate::win::exe_path(),
        launch_arguments: vec![
            "--service".into(),
            "--data-dir".into(),
            crate::settings::data_dir().into_os_string(),
        ],
        dependencies: vec![],
        account_name: None, // LocalSystem
        account_password: None,
    };
    let svc = mgr
        .create_service(&info, ServiceAccess::CHANGE_CONFIG | ServiceAccess::START | ServiceAccess::QUERY_STATUS)
        .map_err(|e| e.to_string())?;
    let _ = svc.set_description("Frees memory on a schedule or when free memory runs low (Purgo).");
    svc.start::<&str>(&[]).map_err(|e| e.to_string())?;
    if !wait_for(ServiceState::Running, &svc) {
        return Err("service did not reach the running state".into());
    }
    crate::log::info("service installed and started");
    Ok(())
}

pub fn uninstall() -> Result<(), String> {
    let mgr = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT).map_err(|e| e.to_string())?;
    let svc = mgr
        .open_service(SERVICE_NAME, ServiceAccess::QUERY_STATUS | ServiceAccess::STOP | ServiceAccess::DELETE)
        .map_err(|e| e.to_string())?;
    if svc.query_status().map(|s| s.current_state != ServiceState::Stopped).unwrap_or(false) {
        let _ = svc.stop();
        wait_for(ServiceState::Stopped, &svc);
    }
    svc.delete().map_err(|e| e.to_string())?;
    drop(svc);
    // deletion completes once all handles are closed
    for _ in 0..25 {
        if state() == State::NotInstalled {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    crate::log::info("service removed");
    Ok(())
}

// ---------------- service runtime ----------------

define_windows_service!(ffi_service_main, service_main);

pub fn run_dispatcher(data_dir: Option<PathBuf>) -> Result<(), String> {
    if let Some(d) = data_dir {
        crate::settings::set_data_dir(d);
    }
    crate::log::set_prefix("[service] ");
    service_dispatcher::start(SERVICE_NAME, ffi_service_main).map_err(|e| e.to_string())
}

fn service_main(_args: Vec<OsString>) {
    if let Err(e) = run_service() {
        crate::log::error(&format!("service failed: {e}"));
    }
}

fn settings_mtime() -> Option<SystemTime> {
    std::fs::metadata(crate::settings::settings_path()).and_then(|m| m.modified()).ok()
}

fn run_service() -> Result<(), windows_service::Error> {
    let (stop_tx, stop_rx) = mpsc::channel();
    let handler = move |ev| match ev {
        ServiceControl::Stop | ServiceControl::Shutdown => {
            let _ = stop_tx.send(());
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
        _ => ServiceControlHandlerResult::NotImplemented,
    };
    let status = service_control_handler::register(SERVICE_NAME, handler)?;
    let set = |state: ServiceState| {
        status.set_service_status(ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: state,
            controls_accepted: if state == ServiceState::Running {
                ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN
            } else {
                ServiceControlAccept::empty()
            },
            exit_code: ServiceExitCode::Win32(0),
            checkpoint: 0,
            wait_hint: Duration::from_secs(5),
            process_id: None,
        })
    };
    set(ServiceState::Running)?;
    crate::log::info("service started");

    let (tx, rx) = mpsc::channel();
    crate::app::init(Settings::load(), tx);
    crate::app::set_service_mode();
    crate::app::spawn_worker(rx);

    let mut mtime = settings_mtime();
    loop {
        match stop_rx.recv_timeout(Duration::from_secs(5)) {
            Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        let now = settings_mtime();
        if now != mtime {
            mtime = now;
            *crate::app::lock(&crate::app::shared().settings) = Settings::load();
            crate::log::info("settings reloaded");
        }
    }
    crate::log::info("service stopping");
    set(ServiceState::Stopped)?;
    Ok(())
}
