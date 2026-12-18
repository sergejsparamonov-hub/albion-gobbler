//! "Check for updates": asks GitHub for the latest release; if it is newer, downloads the zip, checks its
//! SHA-256 against the one GitHub publishes, replaces the exe and starts the new one.
//! Uses curl.exe and tar.exe that ship with Windows 10/11 (the same way prices are read).

use std::sync::{Arc, Mutex};

const API: &str = "https://api.github.com/repos/sergejsparamonov-hub/albion-gobbler/releases/latest";
const DOWNLOADS: &str = "https://github.com/sergejsparamonov-hub/albion-gobbler/releases/download/";
/// Command line argument of the freshly updated copy: wait for the old one to close.
pub const AFTER_UPDATE: &str = "--after-update";

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Idle,
    Checking,
    UpToDate,
    Installing(String),
    /// The new exe is in place and started: this copy must quit now.
    Restart,
    Failed(String),
}

#[derive(Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub url: String,
    pub sha256: String,
}

fn version_tuple(v: &str) -> (u32, u32, u32) {
    let mut p = v.trim().trim_start_matches('v').split('.').map(|x| x.parse().unwrap_or(0));
    (p.next().unwrap_or(0), p.next().unwrap_or(0), p.next().unwrap_or(0))
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    version_tuple(candidate) > version_tuple(current)
}

/// Reads GitHub's "latest release" answer. `None` = the release is not newer than `current`.
pub fn parse_release(json: &str, current: &str) -> Result<Option<Release>, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let tag = v["tag_name"].as_str().ok_or("unexpected answer")?;
    if !is_newer(tag, current) {
        return Ok(None);
    }
    let asset = v["assets"]
        .as_array()
        .and_then(|a| a.iter().find(|a| a["name"].as_str().is_some_and(|n| n.ends_with("windows-x64.zip"))))
        .ok_or_else(|| format!("{tag}: the release has no Windows zip yet"))?;
    let url = asset["browser_download_url"].as_str().filter(|u| u.starts_with(DOWNLOADS));
    let sha256 = asset["digest"].as_str().and_then(|d| d.strip_prefix("sha256:")).filter(|h| h.len() == 64);
    match (url, sha256) {
        (Some(url), Some(sha)) => Ok(Some(Release {
            version: tag.trim_start_matches('v').to_string(),
            url: url.to_string(),
            sha256: sha.to_ascii_lowercase(),
        })),
        _ => Err(format!("{tag}: the release file has no safe link or checksum")),
    }
}

/// A tool from System32 by full path: the program runs as administrator, so PATH is not trusted.
fn system_tool(name: &str) -> std::process::Command {
    use std::os::windows::process::CommandExt;
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    let mut c = std::process::Command::new(std::path::Path::new(&root).join("System32").join(name));
    c.creation_flags(0x0800_0000); // no console window
    c
}

fn curl(args: &[&str]) -> Result<Vec<u8>, String> {
    let out = system_tool("curl.exe")
        .args(["-s", "-S", "-f", "-L", "--proto", "=https", "-A", "albion-gobbler"])
        .args(args)
        .output()
        .map_err(|e| format!("curl.exe: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(out.stdout)
}

fn install(r: &Release) -> Result<(), String> {
    use sha2::{Digest, Sha256};
    let err = |e: std::io::Error| e.to_string();
    let exe = std::env::current_exe().map_err(err)?;
    let work = exe.parent().ok_or("no program folder")?.join("update-tmp");
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(err)?;
    let zip = work.join("update.zip");
    curl(&["-m", "900", "-o", &zip.to_string_lossy(), &r.url])?;
    let hash: String = Sha256::digest(std::fs::read(&zip).map_err(err)?).iter().map(|b| format!("{b:02x}")).collect();
    if hash != r.sha256 {
        return Err("the downloaded file is damaged (checksum differs)".into());
    }
    let ok = system_tool("tar.exe").arg("-xf").arg(&zip).arg("-C").arg(&work).arg("albion-gobbler.exe").status().map_err(err)?;
    if !ok.success() {
        return Err("cannot unpack the downloaded file".into());
    }
    // a running exe cannot be overwritten, but it can be renamed
    let old = exe.with_extension("old.exe");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&exe, &old).map_err(err)?;
    let started = std::fs::rename(work.join("albion-gobbler.exe"), &exe)
        .and_then(|_| std::process::Command::new(&exe).arg(AFTER_UPDATE).spawn());
    if let Err(e) = started {
        let _ = std::fs::rename(&old, &exe); // put the working version back
        return Err(e.to_string());
    }
    let _ = std::fs::remove_dir_all(&work);
    Ok(())
}

/// Removes what the previous update left behind (called at start).
pub fn clean_up() {
    let Ok(exe) = std::env::current_exe() else { return };
    let _ = std::fs::remove_file(exe.with_extension("old.exe"));
    if let Some(dir) = exe.parent() {
        let _ = std::fs::remove_dir_all(dir.join("update-tmp"));
    }
}

/// Checks and, when there is a newer release, installs it. Works in its own thread and reports in `state`.
pub fn start(state: Arc<Mutex<State>>) {
    {
        let mut s = state.lock().unwrap();
        if matches!(*s, State::Checking | State::Installing(_) | State::Restart) {
            return;
        }
        *s = State::Checking;
    }
    std::thread::spawn(move || {
        let set = |v: State| *state.lock().unwrap() = v;
        let found = curl(&["-m", "30", API])
            .and_then(|body| parse_release(&String::from_utf8_lossy(&body), env!("CARGO_PKG_VERSION")));
        let result = match found {
            Ok(None) => Ok(State::UpToDate),
            Ok(Some(r)) => {
                crate::log::info(format!("Update: downloading {}", r.version));
                set(State::Installing(r.version.clone()));
                install(&r).map(|_| State::Restart)
            }
            Err(e) => Err(e),
        };
        set(result.unwrap_or_else(|e| {
            crate::log::error(format!("Update failed: {e}"));
            State::Failed(e)
        }));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(tag: &str, url: &str, digest: &str) -> String {
        format!(r#"{{"tag_name":"{tag}","assets":[{{"name":"albion-gobbler-x-windows-x64.zip","browser_download_url":"{url}","digest":"{digest}"}}]}}"#)
    }

    #[test]
    fn versions() {
        assert!(is_newer("v1.5.0", "1.4.0"));
        assert!(is_newer("v1.10.0", "1.9.0"));
        assert!(!is_newer("v1.5.0", "1.5.0"));
        assert!(!is_newer("v1.4.0", "1.5.0"));
    }

    #[test]
    fn release_answer() {
        let url = format!("{DOWNLOADS}v1.6.0/a-windows-x64.zip");
        let sha = format!("sha256:{}", "a".repeat(64));
        assert_eq!(parse_release(&answer("v1.6.0", &url, &sha), "1.5.0").unwrap().unwrap().version, "1.6.0");
        assert_eq!(parse_release(&answer("v1.5.0", &url, &sha), "1.5.0").unwrap(), None);
        assert!(parse_release(&answer("v1.6.0", "https://example.org/a.zip", &sha), "1.5.0").is_err());
        assert!(parse_release(&answer("v1.6.0", &url, ""), "1.5.0").is_err());
        assert!(parse_release(r#"{"tag_name":"v1.6.0","assets":[]}"#, "1.5.0").is_err());
    }
}
