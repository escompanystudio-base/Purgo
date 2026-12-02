//! Small Win32 helpers.
use std::ffi::c_void;

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, LUID};
use windows_sys::Win32::Security::{
    AdjustTokenPrivileges, GetTokenInformation, LookupPrivilegeValueW, TOKEN_ADJUST_PRIVILEGES,
    TOKEN_ELEVATION, TOKEN_PRIVILEGES, TOKEN_QUERY, TokenElevation, SE_PRIVILEGE_ENABLED,
    LUID_AND_ATTRIBUTES,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn from_wide(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

/// RAII wrapper for kernel handles.
pub struct Handle(pub HANDLE);
impl Handle {
    pub fn is_valid(&self) -> bool {
        !self.0.is_null() && self.0 as isize != -1
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        if self.is_valid() {
            unsafe { CloseHandle(self.0) };
        }
    }
}

pub fn last_error_string() -> String {
    let code = unsafe { GetLastError() };
    os_error_string(code)
}

pub fn os_error_string(code: u32) -> String {
    format!("{} (0x{code:08X})", std::io::Error::from_raw_os_error(code as i32))
}

/// Enables a privilege on the current process token.
/// Unlike a naive call, this also checks ERROR_NOT_ALL_ASSIGNED, because
/// AdjustTokenPrivileges reports success even when the privilege is not held.
pub fn enable_privilege(name: &str) -> Result<(), String> {
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token) == 0 {
            return Err(last_error_string());
        }
        let token = Handle(token);
        let mut luid = LUID { LowPart: 0, HighPart: 0 };
        let wname = wide(name);
        if LookupPrivilegeValueW(std::ptr::null(), wname.as_ptr(), &mut luid) == 0 {
            return Err(last_error_string());
        }
        let tp = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES { Luid: luid, Attributes: SE_PRIVILEGE_ENABLED }],
        };
        if AdjustTokenPrivileges(token.0, 0, &tp, 0, std::ptr::null_mut(), std::ptr::null_mut()) == 0 {
            return Err(last_error_string());
        }
        let err = GetLastError();
        if err != 0 {
            return Err(os_error_string(err));
        }
        Ok(())
    }
}

pub fn is_elevated() -> bool {
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let token = Handle(token);
        let mut elev = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut ret = 0u32;
        let ok = GetTokenInformation(
            token.0,
            TokenElevation,
            &mut elev as *mut _ as *mut c_void,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret,
        );
        ok != 0 && elev.TokenIsElevated != 0
    }
}

pub fn exe_path() -> std::path::PathBuf {
    std::env::current_exe().unwrap_or_else(|_| "Purgo.exe".into())
}
