//! Albion Online launcher: path validation, "is it running" check, file picker and launch.

use std::path::Path;
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
use windows_sys::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW};

pub const LAUNCHER_EXE: &str = "AlbionLauncher.exe";
/// Process names that mean "Albion is already running": the launcher itself the game client or its BattlEye starter.
const RUNNING_NAMES: [&str; 3] = ["AlbionLauncher.exe", "Albion-Online.exe", "Albion-Online_BE.exe"];
/// The game client itself (not the launcher).
const GAME_NAMES: [&str; 2] = ["Albion-Online.exe", "Albion-Online_BE.exe"];

/// Default folder of the launcher: %LOCALAPPDATA%\AlbionOnline\launcher
pub fn default_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| Path::new(&d).join("AlbionOnline").join("launcher"))
}

/// The path must point to an existing file named exactly AlbionLauncher.exe (case-insensitive).
pub fn valid_launcher(path: &str) -> bool {
    let p = Path::new(path.trim());
    p.file_name().and_then(|n| n.to_str()).map(|n| n.eq_ignore_ascii_case(LAUNCHER_EXE)).unwrap_or(false) && p.is_file()
}

/// True when AlbionLauncher.exe or the game (Albion-Online.exe) is running.
pub fn running() -> bool {
    any_running(&RUNNING_NAMES)
}

/// True when the game client itself is running (the launcher alone does not count).
pub fn game_running() -> bool {
    any_running(&GAME_NAMES)
}

fn any_running(names: &[&str]) -> bool {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = false;
        let mut ok = Process32FirstW(snap, &mut e) != 0;
        while ok {
            let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            let name = String::from_utf16_lossy(&e.szExeFile[..len]);
            if names.iter().any(|n| n.eq_ignore_ascii_case(&name)) {
                found = true;
                break;
            }
            ok = Process32NextW(snap, &mut e) != 0;
        }
        CloseHandle(snap);
        found
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Opens the Windows file dialog in the launcher folder, showing only AlbionLauncher.exe.
/// Returns the chosen path if it really is AlbionLauncher.exe.
pub fn browse(title: &str) -> Option<String> {
    let dir = default_dir().filter(|d| d.is_dir());
    let dir_w = dir.as_ref().map(|d| wide(&d.display().to_string()));
    let title_w = wide(title);
    // "description\0pattern\0\0": the pattern is the exact file name, so nothing else is listed
    let filter: Vec<u16> = format!("{LAUNCHER_EXE}\0{LAUNCHER_EXE}\0\0").encode_utf16().collect();
    let mut buf = [0u16; 1024];
    unsafe {
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = crate::tray::main_window();
        ofn.lpstrFilter = filter.as_ptr();
        ofn.nFilterIndex = 1;
        ofn.lpstrFile = buf.as_mut_ptr();
        ofn.nMaxFile = buf.len() as u32;
        ofn.lpstrTitle = title_w.as_ptr();
        ofn.lpstrInitialDir = dir_w.as_ref().map(|d| d.as_ptr()).unwrap_or(std::ptr::null());
        ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY;
        if GetOpenFileNameW(&mut ofn) == 0 {
            return None; // cancelled
        }
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let chosen = String::from_utf16_lossy(&buf[..len]);
    // a typed file name can bypass the dialog filter, so check again
    valid_launcher(&chosen).then_some(chosen)
}

/// Starts the launcher with normal (not elevated) rights even though this program runs as Administrator.
/// Explorer runs a tiny batch file that first switches to the launcher folder: AlbionLauncher.exe
/// crashes at start (Qt6WebEngineCore.dll) when its working directory is not its own folder.
pub fn launch(path: &str) -> std::io::Result<()> {
    let exe = Path::new(path.trim());
    let dir = exe.parent().ok_or_else(|| std::io::Error::other("no folder in path"))?;
    let script = std::env::temp_dir().join("albion-gobbler-launch.cmd");
    std::fs::write(&script, launch_script(dir, exe))?;
    std::process::Command::new("explorer.exe").arg(&script).spawn().map(|_| ())
}

fn launch_script(dir: &Path, exe: &Path) -> String {
    format!("@echo off\r\ncd /d \"{}\"\r\nstart \"\" \"{}\"\r\n", dir.display(), exe.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_name_and_existence() {
        let dir = std::env::temp_dir().join("albion-gobbler-game-test");
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("albionlauncher.EXE");
        let bad = dir.join("notepad.exe");
        std::fs::write(&good, b"x").unwrap();
        std::fs::write(&bad, b"x").unwrap();
        assert!(valid_launcher(&good.display().to_string()));
        assert!(!valid_launcher(&bad.display().to_string()));
        assert!(!valid_launcher(&dir.join("missing").join(LAUNCHER_EXE).display().to_string()));
        assert!(!valid_launcher(""));
    }

    #[test]
    fn launch_script_changes_directory_first() {
        let s = launch_script(Path::new(r"C:\A B\launcher"), Path::new(r"C:\A B\launcher\AlbionLauncher.exe"));
        assert!(s.contains("cd /d \"C:\\A B\\launcher\"\r\n"));
        assert!(s.contains("start \"\" \"C:\\A B\\launcher\\AlbionLauncher.exe\""));
    }

    #[test]
    fn running_check_does_not_panic() {
        let _ = running();
    }
}
