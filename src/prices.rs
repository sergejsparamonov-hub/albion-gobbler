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

/// Cities compared on the Trade tab (the Black Market only buys).
const MARKET_CITIES: &str = "Caerleon,Bridgewatch,Fort%20Sterling,Lymhurst,Martlock,Thetford,Brecilien,Black%20Market";

/// Prices of one item in one city: the lowest sell offer and the highest buy order, with their age in seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct Quote {
    pub city: String,
    pub sell_min: i64,
    pub sell_age: Option<i64>,
    pub buy_max: i64,
    pub buy_age: Option<i64>,
    /// True when the price comes from the game's own market table (seen by this program), not the Data Project.
    pub game: bool,
}

/// Seconds between an API timestamp ("2026-12-07T20:11:00", UTC) and `now`; None for "never seen".
fn age_secs(date: &str, now: i64) -> Option<i64> {
    let ts = chrono::NaiveDateTime::parse_from_str(date, "%Y-%m-%dT%H:%M:%S").ok()?.and_utc().timestamp();
    (ts > 1_000_000_000).then_some((now - ts).max(0))
}

/// One quote per city from the API's JSON array (several rows per city when qualities differ).
pub fn parse_quotes(json: &str, now: i64) -> Result<Vec<Quote>, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let arr = v.as_array().ok_or("unexpected answer")?;
    let mut by_city: std::collections::BTreeMap<String, Quote> = std::collections::BTreeMap::new();
    for o in arr {
        let Some(city) = o["city"].as_str() else { continue };
        let q = by_city.entry(city.to_string()).or_insert_with(|| Quote { city: city.to_string(), sell_min: 0, sell_age: None, buy_max: 0, buy_age: None, game: false });
        let sell = o["sell_price_min"].as_i64().unwrap_or(0);
        if sell > 0 && (q.sell_min == 0 || sell < q.sell_min) {
            q.sell_min = sell;
            q.sell_age = o["sell_price_min_date"].as_str().and_then(|d| age_secs(d, now));
        }
        let buy = o["buy_price_max"].as_i64().unwrap_or(0);
        if buy > 0 && buy > q.buy_max {
            q.buy_max = buy;
            q.buy_age = o["buy_price_max_date"].as_str().and_then(|d| age_secs(d, now));
        }
    }
    Ok(by_city.into_values().filter(|q| q.sell_min > 0 || q.buy_max > 0).collect())
}

/// Prices of one item in every city (blocking: call from a worker thread). `quality` 0 = all qualities.
pub fn fetch_item(host: &str, unique: &str, quality: u8, now: i64) -> Result<Vec<Quote>, String> {
    let mut url = format!("https://{host}/api/v2/stats/prices/{unique}.json?locations={MARKET_CITIES}");
    if quality > 0 {
        url.push_str(&format!("&qualities={quality}"));
    }
    let mut last = String::from("no answer");
    for attempt in 0..3u64 {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_secs(attempt * 3));
        }
        match get(&url) {
            Ok((200, body)) => return parse_quotes(&body, now),
            Ok((code, _)) if code == 429 || code >= 500 => last = format!("server busy (HTTP {code}), try again in a minute"),
            Ok((code, _)) => return Err(format!("server answered HTTP {code}")),
            Err(e) => return Err(e),
        }
    }
    Err(last)
}

/// Downloads the icon of an item (public render service) into `path`. Blocking: call from a worker thread.
pub fn download_icon(unique: &str, path: &std::path::Path) -> Result<(), String> {
    let tmp = path.with_extension("part");
    let url = format!("https://render.albiononline.com/v1/item/{unique}.png?size=64");
    let out = Command::new("curl.exe")
        .args(["-s", "-f", "-m", "20", "-o"])
        .arg(&tmp)
        .arg(&url)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("curl.exe: {e}"))?;
    if !out.status.success() {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("icon {unique}: curl code {}", out.status.code().unwrap_or(-1)));
    }
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_per_city() {
        let j = r#"[{"item_id":"T4_MOUNT_HORSE","city":"Lymhurst","quality":1,"sell_price_min":48000,"sell_price_min_date":"2026-12-07T10:00:00","buy_price_max":40000,"buy_price_max_date":"0001-01-01T00:00:00"},
                    {"item_id":"T4_MOUNT_HORSE","city":"Martlock","quality":1,"sell_price_min":60000,"sell_price_min_date":"2026-12-07T09:00:00","buy_price_max":0,"buy_price_max_date":"0001-01-01T00:00:00"},
                    {"item_id":"T4_MOUNT_HORSE","city":"Thetford","quality":1,"sell_price_min":0,"buy_price_max":0}]"#;
        let now = chrono::NaiveDateTime::parse_from_str("2026-12-07T12:00:00", "%Y-%m-%dT%H:%M:%S").unwrap().and_utc().timestamp();
        let q = parse_quotes(j, now).unwrap();
        assert_eq!(q.len(), 2);
        assert_eq!((q[0].city.as_str(), q[0].sell_min, q[0].sell_age, q[0].buy_max, q[0].buy_age), ("Lymhurst", 48000, Some(7200), 40000, None));
        assert_eq!(q[1].sell_min, 60000);
    }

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
