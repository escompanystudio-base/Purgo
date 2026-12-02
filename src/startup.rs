//! "Run on startup" via Task Scheduler.
//!
//! An app that requires administrator rights cannot be auto-started from the
//! HKCU\...\Run key: Windows silently blocks elevated programs there. A logon task
//! with "highest privileges" starts elevated without a UAC prompt. The task is
//! created from XML so that it is NOT killed after 72 hours and NOT blocked on battery,
//! which are the defaults of a plain `schtasks /create`.
use std::os::windows::process::CommandExt;
use std::process::Command;

const TASK_NAME: &str = "Purgo";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn schtasks(args: &[&str]) -> std::io::Result<std::process::Output> {
    Command::new("schtasks.exe").args(args).creation_flags(CREATE_NO_WINDOW).output()
}

pub fn is_enabled() -> bool {
    schtasks(&["/Query", "/TN", TASK_NAME]).map(|o| o.status.success()).unwrap_or(false)
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn set_enabled(enable: bool) -> Result<(), String> {
    if !enable {
        let o = schtasks(&["/Delete", "/F", "/TN", TASK_NAME]).map_err(|e| e.to_string())?;
        if o.status.success() || !is_enabled() {
            return Ok(());
        }
        return Err(String::from_utf8_lossy(&o.stderr).trim().to_string());
    }
    let exe = crate::win::exe_path();
    let user = match (std::env::var("USERDOMAIN"), std::env::var("USERNAME")) {
        (Ok(d), Ok(u)) => format!("{d}\\{u}"),
        (_, Ok(u)) => u,
        _ => return Err("cannot determine current user".into()),
    };
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Purgo memory optimizer</Description></RegistrationInfo>
  <Triggers>
    <LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId><Delay>PT10S</Delay></LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>false</StartWhenAvailable>
    <IdleSettings><StopOnIdleEnd>false</StopOnIdleEnd><RestartOnIdle>false</RestartOnIdle></IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>7</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec><Command>{cmd}</Command><Arguments>--minimized</Arguments></Exec>
  </Actions>
</Task>"#,
        user = xml_escape(&user),
        cmd = xml_escape(&exe.to_string_lossy()),
    );
    // schtasks expects the XML file in UTF-16 LE with BOM.
    let tmp = std::env::temp_dir().join("purgo-task.xml");
    let mut bytes = vec![0xFF, 0xFE];
    for u in xml.encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    let o = schtasks(&["/Create", "/F", "/TN", TASK_NAME, "/XML", &tmp.to_string_lossy()]);
    let _ = std::fs::remove_file(&tmp);
    let o = o.map_err(|e| e.to_string())?;
    if o.status.success() {
        Ok(())
    } else {
        let mut msg = String::from_utf8_lossy(&o.stderr).trim().to_string();
        if msg.is_empty() {
            msg = String::from_utf8_lossy(&o.stdout).trim().to_string();
        }
        Err(msg)
    }
}

// ---------------- Start menu shortcut ----------------

pub fn shortcut_path() -> Option<std::path::PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(std::path::PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs\Purgo.lnk"))
}

pub fn shortcut_exists() -> bool {
    shortcut_path().is_some_and(|p| p.exists())
}

pub fn create_shortcut_at(lnk: &std::path::Path) -> Result<(), String> {
    let exe = crate::win::exe_path();
    let mut link = mslnk::ShellLink::new(&exe).map_err(|e| e.to_string())?;
    if let Some(dir) = exe.parent() {
        link.set_working_dir(Some(dir.to_string_lossy().into_owned()));
    }
    link.set_icon_location(Some(exe.to_string_lossy().into_owned()));
    link.set_name(Some("Purgo memory optimizer".into()));
    link.create_lnk(lnk).map_err(|e| e.to_string())
}

pub fn set_shortcut(enable: bool) -> Result<(), String> {
    let p = shortcut_path().ok_or("APPDATA not set")?;
    if enable {
        create_shortcut_at(&p)
    } else if p.exists() {
        std::fs::remove_file(&p).map_err(|e| e.to_string())
    } else {
        Ok(())
    }
}
