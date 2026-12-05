//! System tray icon (own thread + message loop), minimize-to-tray and large-change alerts.
//! Everything here is independent of the UI event loop, so it keeps working while the window is hidden.

use crate::i18n::{t, K};
use crate::log;
use crate::settings::{Lang, Settings};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicIsize, AtomicU32, AtomicU8, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::Instant;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const WM_TRAY: u32 = WM_APP + 1;
const WM_BALLOON: u32 = WM_APP + 2;
const ID_SHOW: usize = 1;
const ID_EXIT: usize = 2;
const MAIN_TITLE: &str = "Albion Gobbler";

static MINIMIZE_TO_TRAY: AtomicBool = AtomicBool::new(true);
static ALERT_ENABLED: AtomicBool = AtomicBool::new(false);
static ALERT_SOUND: AtomicBool = AtomicBool::new(true);
static ALERT_THRESHOLD: AtomicI64 = AtomicI64::new(100_000);
static LANG: AtomicU8 = AtomicU8::new(0);
static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static PENDING: Mutex<Option<(String, String)>> = Mutex::new(None);
static LAST_ALERT: Mutex<Option<(Instant, i64)>> = Mutex::new(None);

pub fn configure(s: &Settings) {
    MINIMIZE_TO_TRAY.store(s.minimize_to_tray, Relaxed);
    ALERT_ENABLED.store(s.alert_enabled, Relaxed);
    ALERT_SOUND.store(s.alert_sound, Relaxed);
    ALERT_THRESHOLD.store(s.alert_threshold, Relaxed);
    LANG.store(s.lang as u8, Relaxed);
}

fn lang() -> Lang {
    Lang::ALL.get(LANG.load(Relaxed) as usize).copied().unwrap_or(Lang::En)
}

/// Most recent large change (for the in-window banner).
pub fn last_alert() -> Option<(Instant, i64)> {
    *LAST_ALERT.lock().ok()?
}

fn fmt(v: i64) -> String {
    let s = v.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(c);
    }
    if v < 0 { format!("-{out}") } else { format!("+{out}") }
}

/// Short warning sound (wrong way on the route).
pub fn warn_beep() {
    unsafe { MessageBeep(0x30) };
}

/// Called by the tracker for every silver change. Cheap no-op unless it is large enough.
pub fn large_change(delta: i64, balance: i64) {
    if !ALERT_ENABLED.load(Relaxed) || delta.abs() < ALERT_THRESHOLD.load(Relaxed) {
        return;
    }
    log::info(format!("ALERT large silver change {}", fmt(delta)));
    if let Ok(mut l) = LAST_ALERT.lock() {
        *l = Some((Instant::now(), delta));
    }
    if ALERT_SOUND.load(Relaxed) {
        unsafe { MessageBeep(MB_ICONASTERISK) };
    }
    let l = lang();
    let body = format!("{}  ->  {}", fmt(delta), fmt(balance).trim_start_matches('+'));
    if let Ok(mut p) = PENDING.lock() {
        *p = Some((t(l, K::AlertTitle).to_string(), body));
    }
    let h = TRAY_HWND.load(Relaxed);
    if h != 0 {
        unsafe { PostMessageW(h as HWND, WM_BALLOON, 0, 0) };
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn fill<const N: usize>(dst: &mut [u16; N], s: &str) {
    for (i, c) in s.encode_utf16().take(N - 1).enumerate() {
        dst[i] = c;
    }
}

pub fn main_window() -> HWND {
    unsafe { FindWindowW(null(), wide(MAIN_TITLE).as_ptr()) }
}

/// Hides the main window (it keeps running in the tray).
pub fn hide_main() {
    let h = main_window();
    if !h.is_null() {
        unsafe { ShowWindow(h, SW_HIDE) };
    }
}

pub fn show_main() {
    let h = main_window();
    if !h.is_null() {
        unsafe {
            ShowWindow(h, SW_SHOW);
            ShowWindow(h, SW_RESTORE);
            SetForegroundWindow(h);
        }
    }
}

fn icon() -> *mut core::ffi::c_void {
    unsafe {
        let module = GetModuleHandleW(null());
        let size = GetSystemMetrics(SM_CXSMICON);
        // MAKEINTRESOURCE(1): resource id 1 is the icon embedded in release builds (see app.rc)
        let h = LoadImageW(module, std::ptr::without_provenance::<u16>(1), IMAGE_ICON, size, size, LR_DEFAULTCOLOR);
        if h.is_null() { LoadIconW(null_mut(), IDI_APPLICATION) } else { h }
    }
}

fn nid(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut d: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    d.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    d.hWnd = hwnd;
    d.uID = 1;
    d
}

fn add_icon(hwnd: HWND) {
    let mut d = nid(hwnd);
    d.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    d.uCallbackMessage = WM_TRAY;
    d.hIcon = icon();
    fill(&mut d.szTip, MAIN_TITLE);
    unsafe { Shell_NotifyIconW(NIM_ADD, &d) };
}

fn balloon(hwnd: HWND) {
    let Some((title, body)) = PENDING.lock().ok().and_then(|mut p| p.take()) else { return };
    // the window banner is enough while the window is in front
    let main = main_window();
    if !main.is_null() && unsafe { GetForegroundWindow() } == main {
        return;
    }
    let mut d = nid(hwnd);
    d.uFlags = NIF_INFO;
    fill(&mut d.szInfoTitle, &title);
    fill(&mut d.szInfo, &body);
    d.dwInfoFlags = 0x1 | 0x10; // NIIF_INFO | NIIF_NOSOUND (we beep ourselves)
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) };
}

fn context_menu(hwnd: HWND) {
    unsafe {
        let menu = CreatePopupMenu();
        let l = lang();
        AppendMenuW(menu, MF_STRING, ID_SHOW, wide(t(l, K::TrayShow)).as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, ID_EXIT, wide(t(l, K::TrayExit)).as_ptr());
        let mut pt = std::mem::zeroed();
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd); // required so the menu closes when clicking elsewhere
        TrackPopupMenu(menu, TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, null());
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_TRAY => match (lp as u32) & 0xFFFF {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => show_main(),
                WM_RBUTTONUP => context_menu(hwnd),
                _ => {}
            },
            WM_BALLOON => balloon(hwnd),
            WM_TIMER => {
                // minimized + "minimize to tray" => hide the taskbar button
                if MINIMIZE_TO_TRAY.load(Relaxed) {
                    let h = main_window();
                    if !h.is_null() && IsIconic(h) != 0 && IsWindowVisible(h) != 0 {
                        ShowWindow(h, SW_HIDE);
                    }
                }
            }
            WM_COMMAND => match wp & 0xFFFF {
                ID_SHOW => show_main(),
                ID_EXIT => {
                    Shell_NotifyIconW(NIM_DELETE, &nid(hwnd));
                    log::info("Exit from tray menu");
                    std::process::exit(0);
                }
                _ => {}
            },
            m if m != 0 && m == TASKBAR_CREATED.load(Relaxed) => add_icon(hwnd), // explorer restarted
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        0
    }
}

pub fn start() {
    std::thread::spawn(|| unsafe {
        let class = wide("AlbionGobblerTray");
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: GetModuleHandleW(null()),
            hIcon: null_mut(),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class.as_ptr(),
        };
        register_taskbar_message();
        if RegisterClassW(&wc) == 0 {
            log::error("Tray: cannot register window class");
            return;
        }
        // hidden top-level window (not message-only, so it also receives the TaskbarCreated broadcast)
        let hwnd = CreateWindowExW(0, class.as_ptr(), wide("").as_ptr(), WS_OVERLAPPED, 0, 0, 0, 0, null_mut(), null_mut(), GetModuleHandleW(null()), null());
        if hwnd.is_null() {
            log::error("Tray: cannot create window");
            return;
        }
        TRAY_HWND.store(hwnd as isize, Relaxed);
        add_icon(hwnd);
        SetTimer(hwnd, 1, 400, None);
        log::info("Tray icon started");
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
}

unsafe fn register_taskbar_message() {
    TASKBAR_CREATED.store(unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) }, Relaxed);
}
