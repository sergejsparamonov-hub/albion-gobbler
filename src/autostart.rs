//! "Start with Windows": a Task Scheduler logon task that runs elevated.
//! (A plain Run-key entry cannot start a program that requires Administrator, Windows skips it.)

use std::os::windows::process::CommandExt;
use std::process::Command;

const TASK: &str = "AlbionGobbler";
const OLD_TASK: &str = "SilverGobbler"; // task name before the rename
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn schtasks(args: &[&str]) -> std::io::Result<std::process::Output> {
    Command::new("schtasks").args(args).creation_flags(CREATE_NO_WINDOW).output()
}

/// After the rename: drop the old task (it points to the old exe) and recreate it under the new name.
pub fn migrate() {
    if schtasks(&["/Query", "/TN", OLD_TASK]).map(|o| o.status.success()).unwrap_or(false) {
        let _ = schtasks(&["/Delete", "/TN", OLD_TASK, "/F"]);
        let _ = set(true);
    }
}

pub fn is_enabled() -> bool {
    schtasks(&["/Query", "/TN", TASK]).map(|o| o.status.success()).unwrap_or(false)
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn task_xml(user: &str, exe: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Albion Gobbler autostart</Description></RegistrationInfo>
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
    <StartWhenAvailable>true</StartWhenAvailable>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Enabled>true</Enabled>
  </Settings>
  <Actions Context="Author">
    <Exec><Command>{exe}</Command><Arguments>--minimized</Arguments></Exec>
  </Actions>
</Task>
"#,
        user = esc(user),
        exe = esc(exe)
    )
}

pub fn set(enable: bool) -> Result<(), String> {
    if !enable {
        return match schtasks(&["/Delete", "/TN", TASK, "/F"]) {
            Ok(o) if o.status.success() || !is_enabled() => Ok(()),
            Ok(o) => Err(String::from_utf8_lossy(&o.stderr).trim().to_string()),
            Err(e) => Err(e.to_string()),
        };
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let user = format!(
        "{}\\{}",
        std::env::var("USERDOMAIN").unwrap_or_default(),
        std::env::var("USERNAME").unwrap_or_default()
    );
    let xml = task_xml(&user, &exe.display().to_string());
    // schtasks wants UTF-16 LE with a BOM
    let mut bytes = vec![0xFF, 0xFE];
    for u in xml.encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    let tmp = std::env::temp_dir().join("albion-gobbler-task.xml");
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    let res = schtasks(&["/Create", "/TN", TASK, "/XML", &tmp.display().to_string(), "/F"]);
    let _ = std::fs::remove_file(&tmp);
    match res {
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => Err(String::from_utf8_lossy(&o.stderr).trim().to_string()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xml_escapes_and_has_elevation() {
        let x = task_xml("PC\\Bob & Co", r"C:\Games\A&B\sg.exe");
        assert!(x.contains("PC\\Bob &amp; Co"));
        assert!(x.contains(r"C:\Games\A&amp;B\sg.exe"));
        assert!(x.contains("HighestAvailable"));
        assert!(x.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
    }
}
