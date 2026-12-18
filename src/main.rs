#![cfg_attr(not(test), windows_subsystem = "windows")]

mod autostart;
mod capture;
mod db;
mod export;
mod game;
mod i18n;
mod items;
mod log;
mod photon;
mod prices;
mod resources;
mod routes;
mod settings;
mod sysfmt;
mod theme;
mod tracker;
mod tray;
mod ui;
mod updater;

use capture::Capture;
use eframe::egui;
use std::sync::{Arc, Mutex};
use tracker::Tracker;

/// Use the Windows UI font (Segoe UI) when available: crisp text with Cyrillic and Latvian letters.
fn install_fonts(ctx: &egui::Context) {
    let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") else { return };
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("segoe".into(), Arc::new(egui::FontData::from_owned(bytes)));
    if let Some(list) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        list.insert(0, "segoe".into());
    }
    ctx.set_fonts(fonts);
}

fn run(renderer: eframe::Renderer, minimized: bool, s: &settings::Settings, app: impl FnOnce() -> ui::App) -> eframe::Result {
    // normal start: a small borderless splash card first, it turns into the main window when done
    let splash = !minimized;
    let mut viewport = egui::ViewportBuilder::default().with_title("Albion Gobbler").with_transparent(true);
    if splash {
        viewport = viewport.with_inner_size([ui::SPLASH_SIZE.0, ui::SPLASH_SIZE.1]).with_decorations(false).with_resizable(false).with_always_on_top();
    } else {
        viewport = viewport.with_inner_size([s.win_w, s.win_h]).with_min_inner_size([420.0, 460.0]);
        if let Some((x, y)) = s.win_pos {
            viewport = viewport.with_position([x, y]);
        }
    }
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../icon.png")) {
        viewport = viewport.with_icon(icon);
    }
    eframe::run_native(
        "Albion Gobbler",
        eframe::NativeOptions { viewport, renderer, centered: splash, ..Default::default() },
        Box::new(move |cc| {
            install_fonts(&cc.egui_ctx);
            if minimized {
                cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
            let app = app();
            Ok(Box::new(if splash { app.with_splash() } else { app }))
        }),
    )
}

/// Only one copy may run: a second start just brings the first window to the front.
fn single_instance() -> bool {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    let name: Vec<u16> = "Local\\AlbionGobbler.SingleInstance".encode_utf16().chain(std::iter::once(0)).collect();
    // the handle is intentionally never closed: it lives as long as the process
    let h = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    let taken = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    if taken && !h.is_null() {
        // not ours: do not keep it alive, so that a later try can succeed
        unsafe { windows_sys::Win32::Foundation::CloseHandle(h) };
    }
    !(h.is_null() || taken)
}

fn main() -> eframe::Result {
    let mut first = single_instance();
    if std::env::args().any(|a| a == updater::AFTER_UPDATE) {
        // started by the update: the old copy needs a moment to close
        for _ in 0..100 {
            if first {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
            first = single_instance();
        }
    }
    if !first {
        tray::show_main();
        return Ok(());
    }
    let dir = std::env::var_os("APPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("SilverGobbler");
    // keep the history of the old file name (program was called Silver Gobbler before)
    let old_log = dir.join("silver-gobbler.log");
    if old_log.exists() && !dir.join("albion-gobbler.log").exists() {
        let _ = std::fs::rename(&old_log, dir.join("albion-gobbler.log"));
    }
    log::init(&dir.join("albion-gobbler.log"));
    log::info(format!("Albion Gobbler {} started", env!("CARGO_PKG_VERSION")));
    updater::clean_up();
    let db_path = dir.join("stats.db");
    let database = db::Db::open(&db_path)
        .or_else(|e| {
            // a damaged database file must not stop the program: keep it aside for repair and start a fresh one
            log::error(format!("Cannot open the database ({e}); moving it aside and starting a new one"));
            let aside = dir.join(format!("stats.db.damaged-{}", chrono::Local::now().format("%Y%m%d-%H%M%S")));
            let _ = std::fs::rename(&db_path, aside);
            db::Db::open(&db_path)
        })
        .expect("cannot create the database");
    let tracker = Arc::new(Mutex::new(Tracker::new(database)));
    let capture = Arc::new(Capture::start(tracker.clone()));
    let mut settings = settings::Settings::load(&dir.join("settings.ini"));
    autostart::migrate();
    settings.start_with_windows = autostart::is_enabled(); // the scheduled task is the source of truth
    tray::configure(&settings);
    tray::start();
    let minimized = std::env::args().any(|a| a == "--minimized");

    let make = || ui::App::new(tracker.clone(), capture.clone(), settings.clone(), dir.clone());

    // OpenGL first; if the window cannot be created (some GPUs/drivers), fall back to wgpu.
    match run(eframe::Renderer::Glow, minimized, &settings, make) {
        Ok(()) => Ok(()),
        Err(_) => run(eframe::Renderer::Wgpu, minimized, &settings, make),
    }
}
