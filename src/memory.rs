//! Memory statistics and the optimization engine.
use std::collections::HashSet;
use std::ffi::c_void;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use windows_sys::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FlushFileBuffers, GetDriveTypeW, GetLogicalDrives, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Memory::SetSystemFileCacheSize;
use windows_sys::Win32::System::ProcessStatus::EmptyWorkingSet;
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
};

use crate::win::{self, Handle};

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtSetSystemInformation(class: i32, info: *mut c_void, len: u32) -> i32;
    fn RtlNtStatusToDosError(status: i32) -> u32;
}

const SYSTEM_MEMORY_LIST_INFORMATION: i32 = 80;
const SYSTEM_COMBINE_PHYSICAL_MEMORY_INFORMATION: i32 = 130;
const SYSTEM_REGISTRY_RECONCILIATION_INFORMATION: i32 = 155;

const MEMORY_EMPTY_WORKING_SETS: u32 = 2;
const MEMORY_FLUSH_MODIFIED_LIST: u32 = 3;
const MEMORY_PURGE_STANDBY_LIST: u32 = 4;
const MEMORY_PURGE_LOW_PRIORITY_STANDBY_LIST: u32 = 5;

const STATUS_INVALID_INFO_CLASS: i32 = 0xC000_0003u32 as i32;
const STATUS_NOT_IMPLEMENTED: i32 = 0xC000_0002u32 as i32;
const STATUS_PRIVILEGE_NOT_HELD: i32 = 0xC000_0061u32 as i32;

const DRIVE_FIXED: u32 = 3;

#[repr(C)]
struct MemoryCombineInformationEx {
    handle: *mut c_void,
    pages_combined: usize,
    flags: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Area {
    WorkingSet,
    SystemFileCache,
    ModifiedFileCache,
    ModifiedPageList,
    StandbyListLowPriority,
    StandbyList,
    CombinedPageList,
    RegistryCache,
}

impl Area {
    /// Execution order matters: trimming working sets first pushes pages onto the
    /// modified/standby lists, which the later steps then flush and purge.
    pub const ORDER: [Area; 8] = [
        Area::WorkingSet,
        Area::SystemFileCache,
        Area::ModifiedFileCache,
        Area::ModifiedPageList,
        Area::StandbyListLowPriority,
        Area::StandbyList,
        Area::CombinedPageList,
        Area::RegistryCache,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Area::WorkingSet => "WorkingSet",
            Area::SystemFileCache => "SystemFileCache",
            Area::ModifiedFileCache => "ModifiedFileCache",
            Area::ModifiedPageList => "ModifiedPageList",
            Area::StandbyListLowPriority => "StandbyListLowPriority",
            Area::StandbyList => "StandbyList",
            Area::CombinedPageList => "CombinedPageList",
            Area::RegistryCache => "RegistryCache",
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct MemStats {
    pub total_phys: u64,
    pub avail_phys: u64,
    pub total_virtual: u64,
    pub avail_virtual: u64,
}

impl MemStats {
    pub fn used_phys(&self) -> u64 {
        self.total_phys.saturating_sub(self.avail_phys)
    }
    pub fn used_phys_pct(&self) -> f32 {
        pct(self.used_phys(), self.total_phys)
    }
    pub fn free_phys_pct(&self) -> f32 {
        100.0 - self.used_phys_pct()
    }
    pub fn used_virtual(&self) -> u64 {
        self.total_virtual.saturating_sub(self.avail_virtual)
    }
    pub fn used_virtual_pct(&self) -> f32 {
        pct(self.used_virtual(), self.total_virtual)
    }
}

fn pct(a: u64, b: u64) -> f32 {
    if b == 0 { 0.0 } else { (a as f64 * 100.0 / b as f64) as f32 }
}

pub fn stats() -> MemStats {
    unsafe {
        let mut m: MEMORYSTATUSEX = std::mem::zeroed();
        m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut m) == 0 {
            return MemStats::default();
        }
        MemStats {
            total_phys: m.ullTotalPhys,
            avail_phys: m.ullAvailPhys,
            // "virtual memory" as shown by Task Manager = commit charge / commit limit
            total_virtual: m.ullTotalPageFile,
            avail_virtual: m.ullAvailPageFile,
        }
    }
}

pub fn format_bytes(b: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = b as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u <= 2 { format!("{:.0} {}", v, UNITS[u]) } else { format!("{:.2} {}", v, UNITS[u]) }
}

#[derive(Clone, Debug)]
pub struct AreaResult {
    pub area: Area,
    pub error: Option<String>,
    pub detail: Option<String>,
}

#[derive(Clone, Debug)]
pub struct OptResult {
    pub areas: Vec<AreaResult>,
    pub before: MemStats,
    pub after: MemStats,
    pub duration: Duration,
}

impl OptResult {
    pub fn freed(&self) -> u64 {
        self.after.avail_phys.saturating_sub(self.before.avail_phys)
    }
    pub fn failed(&self) -> usize {
        self.areas.iter().filter(|a| a.error.is_some()).count()
    }
}

fn nt_error(status: i32) -> String {
    match status {
        STATUS_INVALID_INFO_CLASS | STATUS_NOT_IMPLEMENTED => {
            "not supported on this version of Windows".into()
        }
        STATUS_PRIVILEGE_NOT_HELD => "required privilege not held (run as administrator)".into(),
        _ => {
            let dos = unsafe { RtlNtStatusToDosError(status) };
            format!("{} (NTSTATUS 0x{:08X})", std::io::Error::from_raw_os_error(dos as i32), status as u32)
        }
    }
}

fn memory_list_command(cmd: u32) -> Result<(), String> {
    let mut c = cmd;
    let st = unsafe {
        NtSetSystemInformation(SYSTEM_MEMORY_LIST_INFORMATION, &mut c as *mut u32 as *mut c_void, 4)
    };
    if st < 0 { Err(nt_error(st)) } else { Ok(()) }
}

pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
}

pub fn list_processes() -> Vec<ProcessInfo> {
    let mut out = Vec::new();
    unsafe {
        let snap = Handle(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0));
        if !snap.is_valid() {
            return out;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap.0, &mut e) != 0 {
            loop {
                out.push(ProcessInfo { pid: e.th32ProcessID, name: win::from_wide(&e.szExeFile) });
                if Process32NextW(snap.0, &mut e) == 0 {
                    break;
                }
            }
        }
    }
    out
}

/// Normalizes process names for exclusion matching: lowercase, without ".exe".
pub fn normalize_process_name(name: &str) -> String {
    let n = name.trim().to_lowercase();
    n.strip_suffix(".exe").map(str::to_string).unwrap_or(n)
}

fn empty_working_sets(exclusions: &HashSet<String>) -> Result<String, String> {
    if exclusions.is_empty() {
        // fast path: one system call trims every process
        if memory_list_command(MEMORY_EMPTY_WORKING_SETS).is_ok() {
            return Ok("all processes".into());
        }
    }
    let me = unsafe { GetCurrentProcessId() };
    let (mut ok, mut skipped, mut failed) = (0u32, 0u32, 0u32);
    for p in list_processes() {
        if p.pid == 0 || p.pid == 4 || p.pid == me {
            continue;
        }
        if exclusions.contains(&normalize_process_name(&p.name)) {
            skipped += 1;
            continue;
        }
        unsafe {
            let h = Handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA, 0, p.pid));
            if h.is_valid() && EmptyWorkingSet(h.0) != 0 {
                ok += 1;
            } else {
                failed += 1; // protected/system processes: expected
            }
        }
    }
    if ok == 0 {
        return Err(format!("could not trim any process ({})", win::last_error_string()));
    }
    Ok(format!("{ok} processes trimmed, {skipped} excluded, {failed} inaccessible"))
}

fn flush_volumes() -> Result<String, String> {
    let mask = unsafe { GetLogicalDrives() };
    let (mut ok, mut errors) = (0, Vec::new());
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i as u8) as char;
        let root = win::wide(&format!("{letter}:\\"));
        if unsafe { GetDriveTypeW(root.as_ptr()) } != DRIVE_FIXED {
            continue;
        }
        let path = win::wide(&format!("\\\\.\\{letter}:"));
        unsafe {
            let h = CreateFileW(
                path.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            );
            if h == INVALID_HANDLE_VALUE {
                errors.push(format!("{letter}: {}", win::last_error_string()));
                continue;
            }
            let h = Handle(h);
            if FlushFileBuffers(h.0) != 0 {
                ok += 1;
            } else {
                errors.push(format!("{letter}: {}", win::last_error_string()));
            }
        }
    }
    if ok == 0 {
        return Err(if errors.is_empty() { "no fixed volumes found".into() } else { errors.join("; ") });
    }
    Ok(format!("{ok} volume(s) flushed"))
}

fn run_area(area: Area, exclusions: &HashSet<String>) -> Result<Option<String>, String> {
    match area {
        Area::WorkingSet => empty_working_sets(exclusions).map(Some),
        Area::SystemFileCache => {
            // (SIZE_T)-1 for both limits trims the system file cache working set.
            let ok = unsafe { SetSystemFileCacheSize(usize::MAX, usize::MAX, 0) };
            if ok == 0 { Err(win::last_error_string()) } else { Ok(None) }
        }
        Area::ModifiedFileCache => flush_volumes().map(Some),
        Area::ModifiedPageList => memory_list_command(MEMORY_FLUSH_MODIFIED_LIST).map(|_| None),
        Area::StandbyListLowPriority => {
            memory_list_command(MEMORY_PURGE_LOW_PRIORITY_STANDBY_LIST).map(|_| None)
        }
        Area::StandbyList => memory_list_command(MEMORY_PURGE_STANDBY_LIST).map(|_| None),
        Area::CombinedPageList => {
            let mut info = MemoryCombineInformationEx { handle: std::ptr::null_mut(), pages_combined: 0, flags: 0 };
            let st = unsafe {
                NtSetSystemInformation(
                    SYSTEM_COMBINE_PHYSICAL_MEMORY_INFORMATION,
                    &mut info as *mut _ as *mut c_void,
                    std::mem::size_of::<MemoryCombineInformationEx>() as u32,
                )
            };
            if st < 0 { Err(nt_error(st)) } else { Ok(Some(format!("{} pages combined", info.pages_combined))) }
        }
        Area::RegistryCache => {
            let st = unsafe {
                NtSetSystemInformation(SYSTEM_REGISTRY_RECONCILIATION_INFORMATION, std::ptr::null_mut(), 0)
            };
            if st < 0 { Err(nt_error(st)) } else { Ok(None) }
        }
    }
}

/// Runs the selected areas in the correct order. `progress` is called before each area.
pub fn optimize(selected: &[Area], exclusions: &[String], mut progress: impl FnMut(Area)) -> OptResult {
    let start = Instant::now();
    let before = stats();

    // Required privileges. Failures are reported per-area instead of being silently ignored.
    let profile = win::enable_privilege("SeProfileSingleProcessPrivilege");
    let quota = win::enable_privilege("SeIncreaseQuotaPrivilege");
    let _ = win::enable_privilege("SeDebugPrivilege"); // optional: lets us open more processes

    let excl: HashSet<String> = exclusions.iter().map(|s| normalize_process_name(s)).collect();
    let mut areas = Vec::new();
    for area in Area::ORDER {
        if !selected.contains(&area) {
            continue;
        }
        // Purging the whole standby list already includes the low-priority part.
        if area == Area::StandbyListLowPriority && selected.contains(&Area::StandbyList) {
            continue;
        }
        progress(area);
        let needs = match area {
            Area::SystemFileCache => Some(&quota),
            Area::ModifiedPageList
            | Area::StandbyList
            | Area::StandbyListLowPriority
            | Area::CombinedPageList => Some(&profile),
            _ => None,
        };
        let res = match needs {
            Some(Err(e)) => Err(format!("privilege error: {e}")),
            _ => run_area(area, &excl),
        };
        areas.push(match res {
            Ok(detail) => AreaResult { area, error: None, detail },
            Err(e) => AreaResult { area, error: Some(e), detail: None },
        });
    }
    OptResult { areas, before, after: stats(), duration: start.elapsed() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_are_sane() {
        let s = stats();
        assert!(s.total_phys > 0 && s.avail_phys <= s.total_phys);
        assert!((0.0..=100.0).contains(&s.used_phys_pct()));
    }

    #[test]
    fn names_normalize() {
        assert_eq!(normalize_process_name(" Chrome.EXE "), "chrome");
        assert_eq!(normalize_process_name("svchost"), "svchost");
    }

    #[test]
    fn bytes_format() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(3 * 1024 * 1024), "3 MB");
        assert_eq!(format_bytes(1536 * 1024 * 1024), "1.50 GB");
    }

    #[test]
    fn processes_listed() {
        assert!(list_processes().iter().any(|p| p.name.to_lowercase().contains("svchost")));
    }
}
