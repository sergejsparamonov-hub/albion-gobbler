//! Optional market price lookup (Albion Online Data Project, crowd-sourced prices).
//! Uses the curl.exe that ships with Windows 10/11, so no extra network code is linked into the program.
//! This is the only place where the program talks to the internet, and only when you press "Update prices".

use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use crate::log;
use std::process::Command;

const CITIES: &str = "Caerleon,Bridgewatch,Fort%20Sterling,Lymhurst,Martlock,Thetford,Brecilien";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Data Project host for the game server region ("Europe", "Americas", "Asia").
pub fn host(region: Option<&str>) -> &'static str {
    match region {
        Some("Americas") => "west.albion-online-data.com",
        Some("Asia") => "east.albion-online-data.com",
        _ => "europe.albion-online-data.com",
    }
}

/// Median of the non-zero `sell_price_min` values per item, from the API's JSON array.
pub fn parse_prices(json: &str) -> Result<HashMap<String, i64>, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let arr = v.as_array().ok_or("unexpected answer")?;
    let mut by_item: HashMap<String, Vec<i64>> = HashMap::new();
    for o in arr {
        let (Some(id), Some(p)) = (o["item_id"].as_str(), o["sell_price_min"].as_i64()) else { continue };
        if p > 0 {
            by_item.entry(id.to_string()).or_default().push(p);
        }
    }
    Ok(by_item
        .into_iter()
        .map(|(k, mut v)| {
            v.sort_unstable();
            (k, v[v.len() / 2])
        })
        .collect())
}

/// One download. Returns the HTTP status and the body.
fn get(url: &str) -> Result<(u16, String), String> {
    let out = Command::new("curl.exe")
        .args(["-s", "-m", "30", "-w", "\n%{http_code}", url])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("curl.exe: {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let (body, code) = text.rsplit_once('\n').unwrap_or(("", "0"));
    let code: u16 = code.trim().parse().unwrap_or(0);
    if code == 0 {
        return Err(format!("no connection (curl code {})", out.status.code().unwrap_or(-1)));
    }
    Ok((code, body.to_string()))
}

/// Fetches prices for the given unique item names (blocking: call from a worker thread).
/// The server limits the request rate (HTTP 429), so a batch is retried after a pause; batches that still
/// fail are skipped, and the update fails only when nothing at all could be loaded.
pub fn fetch(host: &str, names: &[String]) -> Result<HashMap<String, i64>, String> {
    let mut all = HashMap::new();
    let mut last_err = None;
    for (i, chunk) in names.chunks(40).enumerate() {
        if i > 0 {
            std::thread::sleep(std::time::Duration::from_millis(700));
        }
        let url = format!("https://{host}/api/v2/stats/prices/{}.json?locations={CITIES}", chunk.join(","));
        let mut done = false;
        for attempt in 0..4u64 {
            if attempt > 0 {
                std::thread::sleep(std::time::Duration::from_secs(attempt * 3));
            }
            match get(&url) {
                Ok((200, body)) => {
                    all.extend(parse_prices(&body)?);
                    done = true;
                    break;
                }
                Ok((code, _)) if code == 429 || code >= 500 => last_err = Some(format!("server busy (HTTP {code}), try again in a minute")),
                Ok((code, _)) => {
                    last_err = Some(format!("server answered HTTP {code}"));
                    break;
                }
                Err(e) => {
                    last_err = Some(e);
                    break;
                }
            }
        }
        if !done {
            log::error(format!("Price batch {} failed: {}", i + 1, last_err.as_deref().unwrap_or("?")));
        }
    }
    if all.is_empty()
        && let Some(e) = last_err {
            return Err(e);
        }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn median_of_nonzero_sell_prices() {
        let j = r#"[{"item_id":"T4_HIDE","city":"A","quality":1,"sell_price_min":140},
                    {"item_id":"T4_HIDE","city":"B","quality":1,"sell_price_min":0},
                    {"item_id":"T4_HIDE","city":"C","quality":1,"sell_price_min":100},
                    {"item_id":"T4_HIDE","city":"D","quality":1,"sell_price_min":900},
                    {"item_id":"T5_ORE","city":"A","quality":1,"sell_price_min":0}]"#;
        let p = parse_prices(j).unwrap();
        assert_eq!(p.get("T4_HIDE"), Some(&140));
        assert!(!p.contains_key("T5_ORE"));
        assert!(parse_prices("not json").is_err());
    }

    #[test]
    fn host_by_region() {
        assert_eq!(host(Some("Americas")), "west.albion-online-data.com");
        assert_eq!(host(None), "europe.albion-online-data.com");
    }
}
