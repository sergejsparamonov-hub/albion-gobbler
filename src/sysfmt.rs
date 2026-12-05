//! Windows regional settings: display language and date/time formats.

use crate::settings::Lang;
use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::Globalization::{GetDateFormatEx, GetTimeFormatEx, GetUserDefaultUILanguage, DATE_SHORTDATE};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

/// Windows display (UI) language mapped to a supported language; English when unsupported.
pub fn system_lang() -> Lang {
    lang_from_langid(unsafe { GetUserDefaultUILanguage() })
}

fn lang_from_langid(id: u16) -> Lang {
    match id & 0x3FF {
        0x19 => Lang::Ru,
        0x26 => Lang::Lv,
        _ => Lang::En,
    }
}

/// Current local date and time formatted with the user's Windows regional settings,
/// e.g. "04.12.2026  22:41:05". Falls back to an ISO-like format if the API fails.
pub fn now_string() -> String {
    unsafe {
        let mut st: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut st);
        let mut date = [0u16; 80];
        let mut time = [0u16; 80];
        // null locale name = the user's default locale (LOCALE_NAME_USER_DEFAULT)
        let d = GetDateFormatEx(std::ptr::null(), DATE_SHORTDATE, &st, std::ptr::null(), date.as_mut_ptr(), date.len() as i32, std::ptr::null());
        let t = GetTimeFormatEx(std::ptr::null(), 0, &st, std::ptr::null(), time.as_mut_ptr(), time.len() as i32);
        if d > 1 && t > 1 {
            let d = String::from_utf16_lossy(&date[..(d - 1) as usize]);
            let t = String::from_utf16_lossy(&time[..(t - 1) as usize]);
            return format!("{d}  {t}");
        }
    }
    chrono::Local::now().format("%Y-%m-%d  %H:%M:%S").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn langid_mapping() {
        assert_eq!(lang_from_langid(0x0419), Lang::Ru); // ru-RU
        assert_eq!(lang_from_langid(0x0426), Lang::Lv); // lv-LV
        assert_eq!(lang_from_langid(0x0409), Lang::En); // en-US
        assert_eq!(lang_from_langid(0x0407), Lang::En); // de-DE unsupported
    }

    #[test]
    fn now_string_is_not_empty() {
        assert!(now_string().len() >= 8);
    }
}
