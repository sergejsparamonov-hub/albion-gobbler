//! The application window: header, Today / History / Settings tabs.

use crate::capture::Capture;
use crate::i18n::{date_long, t, K};
use crate::log;
use crate::export;
use crate::settings::{Accent, ExportFormat, Lang, Settings, ThemeMode};
use crate::theme::{self, Palette};
use crate::tracker::Tracker;
use crate::{autostart, tray};
use chrono::Local;
use eframe::egui::{self, Align, Color32, CornerRadius, Layout, Margin, RichText, Sense, Stroke, vec2};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

/// Result of a background price update (written by the worker thread, read by the UI).
type PriceJob = Arc<Mutex<Option<Result<std::collections::HashMap<String, i64>, String>>>>;

/// Whose statistics the screens show.
#[derive(PartialEq, Clone)]
enum ViewChar {
    /// The character that is logged in now (or the last one used).
    Auto,
    All,
    Name(String),
}

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Today,
    Dashboard,
    Loot,
    Trade,
    Prices,
    Pvp,
    Gathering,
    Pve,
    Fishing,
    RoutePlan,
    History,
    Settings,
}

mod chrome;
mod dashboard;
mod loot;
mod icons;
mod market;
mod pvp;
mod trade;
impl Tab {
    /// Tabs that only make sense while the game is running.
    fn needs_game(self) -> bool {
        !matches!(self, Tab::Today | Tab::History | Tab::Settings)
    }
}

mod fishing;
mod gather;
mod launch;
mod routeplan;
mod splash;
pub use splash::SPLASH_SIZE;
mod pve;
mod backup;
mod history;
mod tabs;
mod windows;

pub struct App {
    pub tracker: Arc<Mutex<Tracker>>,
    pub capture: Arc<Capture>,
    pub settings: Settings,
    /// Text size while the slider is being dragged (applied on release).
    zoom_edit: f32,
    pub data_dir: PathBuf,
    pub tab_settings_path: PathBuf,
    tab: Tab,
    pal: Palette,
    applied: Option<(ThemeMode, Accent, u32, u32)>,
    note: Option<String>,
    dirty: bool,
    applied_top: Option<bool>,
    win_seen: (i32, i32, i32, i32),
    win_changed: std::time::Instant,
    gather_qty: i64,
    gather_note: String,
    show_about: bool,
    show_changes: bool,
    show_update: bool,
    update: Arc<Mutex<crate::updater::State>>,
    about_tex: Option<egui::TextureHandle>,
    pve_name: String,
    route_from: Option<usize>,
    route_to: Option<usize>,
    route_filter: [String; 2],
    /// Route planner: only yellow and blue zones (the checkbox on the Routes tab).
    route_safe: bool,
    route_overlay: bool,
    /// The game was running at the last check (to notice when it closes).
    game_was_up: bool,
    /// Route always starts from the zone you are in now (like a car navigator).
    route_follow: bool,
    /// Backup file typed or chosen for a restore, and the "I understand" tick.
    restore_path: String,
    restore_confirm: bool,
    view_char: ViewChar,
    /// Item picker and prices of the Trade tab's market compare.
    market: market::Market,
    icons: icons::IconCache,
    /// Last open-world zone the player was in (dungeons and islands do not change it).
    route_here: Option<usize>,
    splash: Option<std::time::Instant>,
    splash_done: Option<std::time::Instant>,
    splash_tex: Option<egui::TextureHandle>,
    fish_overlay: bool,
    fish_priced: std::collections::HashSet<String>,
    nav: Option<routeplan::Nav>,
    pve_selected: Option<i64>,
    pve_loss_open: bool,
    pve_loss_loot: i64,
    pve_loss_gear: i64,
    pve_loss_note: String,
    price_job: PriceJob,
    price_busy: Arc<std::sync::atomic::AtomicBool>,
    game_running: bool,
    /// The game client itself is running (tabs that need live game data are locked otherwise).
    game_up: bool,
    /// Set when the user chose File > Exit: then the close button really quits.
    quitting: bool,
    game_checked: Option<std::time::Instant>,
}

const RESOURCES: [(&str, K); 5] = [("hide", K::ResHide), ("fiber", K::ResFiber), ("ore", K::ResOre), ("wood", K::ResWood), ("stone", K::ResStone)];

fn res_label(lang: Lang, key: &str) -> String {
    RESOURCES.iter().find(|(k, _)| *k == key).map(|(_, l)| t(lang, *l).to_string()).unwrap_or_else(|| key.to_string())
}

impl App {
    /// Show the start-up splash screen (the window must have been created with the splash size).
    pub fn with_splash(mut self) -> Self {
        self.splash = Some(std::time::Instant::now());
        self
    }

    /// The shared tracker. If the capture thread ever panicked while holding it, keep going with the data we have.
    fn tr(&self) -> std::sync::MutexGuard<'_, Tracker> {
        self.tracker.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn new(tracker: Arc<Mutex<Tracker>>, capture: Arc<Capture>, settings: Settings, data_dir: PathBuf) -> Self {
        let tab_settings_path = data_dir.join("settings.ini");
        let pal = theme::palette(settings.theme, settings.accent, settings.opacity);
        Self { tracker, capture, zoom_edit: settings.zoom, settings, data_dir, tab_settings_path, tab: Tab::Today, pal, applied: None, note: None, dirty: false, applied_top: None, win_seen: (0, 0, 0, 0), win_changed: std::time::Instant::now(), gather_qty: 1, gather_note: String::new(), show_about: false, show_changes: false, show_update: false, update: Arc::new(Mutex::new(crate::updater::State::Idle)), about_tex: None, pve_name: String::new(), route_from: crate::routes::city_index("Martlock"), route_to: crate::routes::city_index("Thetford"), route_filter: [String::new(), String::new()], route_safe: true, route_overlay: true, game_was_up: false, route_follow: true, restore_path: String::new(), restore_confirm: false, view_char: ViewChar::Auto, market: Default::default(), icons: Default::default(), route_here: None, splash: None, splash_done: None, splash_tex: None, fish_overlay: true, fish_priced: Default::default(), nav: None, pve_selected: None, pve_loss_open: false, pve_loss_loot: 0, pve_loss_gear: 0, pve_loss_note: String::new(), price_job: Arc::new(Mutex::new(None)), price_busy: Arc::new(std::sync::atomic::AtomicBool::new(false)), game_running: false, game_up: false, quitting: false, game_checked: None }
    }

    fn sync_theme(&mut self, ctx: &egui::Context) {
        let key = (self.settings.theme, self.settings.accent, self.settings.zoom.to_bits(), self.settings.opacity.to_bits());
        if self.applied != Some(key) {
            self.pal = theme::palette(self.settings.theme, self.settings.accent, self.settings.opacity);
            theme::apply(ctx, &self.pal);
            ctx.set_zoom_factor(self.settings.zoom);
            self.applied = Some(key);
        }
    }
}

fn n(v: i64) -> String {
    let s = v.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(c);
    }
    if v < 0 { format!("-{out}") } else { out }
}

fn signed(v: i64) -> String {
    if v > 0 { format!("+{}", n(v)) } else { n(v) }
}

fn card(ui: &mut egui::Ui, p: &Palette, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.card_border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

/// Drag handle for resizing a block vertically. `grow_down`: dragging down makes the block taller
/// (handle below the block); otherwise dragging up makes it taller (handle above the block).
fn grip(ui: &mut egui::Ui, p: &Palette, height: &mut f32, min: f32, max: f32, grow_down: bool) {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 12.0), Sense::drag());
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    if resp.dragged() {
        let dy = resp.drag_delta().y;
        *height = (*height + if grow_down { dy } else { -dy }).clamp(min, max);
    }
    let color = if resp.hovered() || resp.dragged() { p.accent } else { p.weak };
    let c = rect.center();
    for i in -2..=2 {
        ui.painter().circle_filled(egui::pos2(c.x + i as f32 * 9.0, c.y), 1.6, color);
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.sync_theme(&ui.ctx().clone());
        if self.splash.is_some() {
            self.splash_ui(ui);
            return;
        }
        // the window's X button: with "minimize to tray" on, hide to the tray instead of quitting
        if ui.input(|i| i.viewport().close_requested()) && self.settings.minimize_to_tray && !self.quitting {
            ui.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            tray::hide_main();
            log::info("Window closed to the tray");
        }
        ui.request_repaint_after(std::time::Duration::from_secs(1));
        let before = self.settings.clone();
        tray::configure(&self.settings);
        crate::tracker::set_auto_gather(self.settings.auto_gather);
        self.track_window(ui);
        if self.game_checked.map(|t| t.elapsed().as_secs() >= 2).unwrap_or(true) {
            self.game_running = crate::game::running();
            self.game_up = crate::game::game_running();
            self.game_checked = Some(std::time::Instant::now());
        }
        if self.game_was_up && !self.game_up {
            self.fish_overlay = false;
            self.route_overlay = false; // the game closed: the route window checkbox is switched off, the user can enable it again
        }
        self.game_was_up = self.game_up;
        if !self.game_up && self.tab.needs_game() {
            self.tab = Tab::Today; // the game was closed: leave the locked tab
        }
        if self.applied_top != Some(self.settings.always_on_top) {
            let level = if self.settings.always_on_top { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal };
            ui.send_viewport_cmd(egui::ViewportCommand::WindowLevel(level));
            self.applied_top = Some(self.settings.always_on_top);
        }
        let p = self.pal;
        let lang = self.settings.lang;

        egui::Frame::new().inner_margin(Margin::same(16)).show(ui, |ui| {
            self.menu_bar(ui, lang);
            ui.add_space(4.0);
            self.header(ui, p, lang);
            self.alert_banner(ui, p, lang);
            ui.add_space(6.0);
            // the other tabs need the running game and a chosen character (picked in the header, or recognised)
            let chosen = match &self.view_char {
                ViewChar::Name(_) => true,
                ViewChar::All => false,
                ViewChar::Auto => self.tr().name_confirmed(),
            };
            let unlocked = self.game_up && chosen;
            if self.tab.needs_game() && !unlocked {
                self.tab = Tab::Today;
            }
            ui.horizontal_wrapped(|ui| {
                for (tab, key) in [(Tab::Today, K::Today), (Tab::Dashboard, K::Dashboard), (Tab::Loot, K::Loot), (Tab::Trade, K::Trade), (Tab::Prices, K::Prices), (Tab::Pvp, K::Pvp), (Tab::Gathering, K::Gathering), (Tab::Pve, K::Pve), (Tab::Fishing, K::Fishing), (Tab::RoutePlan, K::RoutePlan), (Tab::History, K::History), (Tab::Settings, K::Settings)] {
                    let sel = self.tab == tab;
                    let label = RichText::new(t(lang, key)).strong().color(if sel { p.accent_text } else { p.text });
                    let btn = egui::Button::new(label).fill(if sel { p.accent } else { p.card });
                    let locked = tab.needs_game() && !unlocked;
                    let why = t(lang, if self.game_up { K::TabNeedChar } else { K::TabLocked });
                    if ui.add_enabled(!locked, btn).on_disabled_hover_text(why).clicked() {
                        self.tab = tab;
                    }
                }
            });
            ui.add_space(6.0);
            let h = (ui.available_height() - self.settings.log_h - 130.0).max(120.0);
            egui::ScrollArea::vertical().max_height(h).auto_shrink([false, false]).show(ui, |ui| match self.tab {
                Tab::Today => self.today(ui, p, lang),
                Tab::Dashboard => self.dashboard(ui, p, lang),
                Tab::Loot => self.loot_tab(ui, p, lang),
                Tab::Trade => self.trade_tab(ui, p, lang),
                Tab::Prices => self.prices_tab(ui, p, lang),
                Tab::Pvp => self.pvp_tab(ui, p, lang),
                Tab::Gathering => self.gathering(ui, p, lang),
                Tab::Pve => self.pve(ui, p, lang),
                Tab::Fishing => self.fishing(ui, p, lang),
                Tab::RoutePlan => self.routeplan(ui, p, lang),
                Tab::History => self.history(ui, p, lang),
                Tab::Settings => self.settings_tab(ui, p, lang),
            });
            grip(ui, &p, &mut self.settings.log_h, 40.0, 500.0, false);
            self.log_panel(ui, p, lang);
            self.status_bar(ui, p);
        });

        if self.settings.start_with_windows != before.start_with_windows {
            self.apply_autostart(lang);
        }

        let ctx = ui.ctx().clone();
        self.about_window(&ctx, lang);
        self.changes_window(&ctx, lang);
        self.update_window(&ctx, lang);
        self.route_overlay_window(&ctx, lang);
        self.fish_overlay_window(&ctx, lang);

        // Save once the user lets go of a slider / splitter (not on every drag frame).
        if self.settings != before {
            self.dirty = true;
        }
        if self.dirty && !ui.input(|i| i.pointer.any_down()) {
            self.settings.save(&self.tab_settings_path);
            let summary: Vec<String> = self.settings.to_ini().lines().filter(|l| l.contains('=')).map(str::to_owned).collect();
            log::info(format!("Settings saved: {}", summary.join(", ")));
            self.dirty = false;
        }
    }
}
