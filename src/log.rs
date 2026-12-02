//! Minimal file logger with size-based rotation.
use std::io::Write;
use std::sync::Mutex;

static LOCK: Mutex<()> = Mutex::new(());
static PREFIX: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();

pub fn set_prefix(p: &'static str) {
    let _ = PREFIX.set(p);
}
const MAX_SIZE: u64 = 1024 * 1024;

pub fn path() -> std::path::PathBuf {
    crate::settings::data_dir().join("Purgo.log")
}

fn now() -> String {
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    let t = unsafe {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

pub fn time_hms() -> String {
    now()[11..].to_string()
}

fn write(level: &str, msg: &str) {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let p = path();
    if std::fs::metadata(&p).map(|m| m.len() > MAX_SIZE).unwrap_or(false) {
        let _ = std::fs::rename(&p, p.with_extension("old.log"));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
        let _ = writeln!(f, "{} [{level}] {}{msg}", now(), PREFIX.get().copied().unwrap_or(""));
    }
}

pub fn info(msg: &str) {
    write("INFO", msg)
}
pub fn warn(msg: &str) {
    write("WARN", msg)
}
pub fn error(msg: &str) {
    write("ERROR", msg)
}
