//! RoutePlan tab: shows the safest way between two zones (blue / yellow / red / black) as a written
//! description with exit directions, split into stages at every royal city. Planning only.

use super::*;
use super::dashboard::{hero, stat_tile, Icon, MINT, SKY, VIOLET};
use crate::routes::{self, Danger, Mode};

fn colour(d: Danger, p: &Palette) -> Color32 {
    match d {
        Danger::Blue => Color32::from_rgb(0x4A, 0x90, 0xE2),
        Danger::Yellow => Color32::from_rgb(0xE0, 0xB0, 0x20),
        Danger::Red => Color32::from_rgb(0xE0, 0x4B, 0x4B),
        Danger::Black => {
            if p.dark {
                Color32::from_rgb(0x9A, 0x9A, 0xA8)
            } else {
                Color32::from_rgb(0x30, 0x30, 0x38)
            }
        }
    }
}

fn danger_key(d: Danger) -> K {
    match d {
        Danger::Blue => K::ZoneBlue,
        Danger::Yellow => K::ZoneYellow,
        Danger::Red => K::ZoneRed,
        Danger::Black => K::ZoneBlack,
    }
}

/// "Lymhurst -> (exit SW) -> Ferndell -> ..." for one stage of the route.
fn describe(lang: Lang, stage: &[usize]) -> String {
    let zs = routes::zones();
    let exit = t(lang, K::RouteExit);
    let mut s = zs[stage[0]].name.to_string();
    for w in stage.windows(2) {
        s.push_str(&format!(" \u{2192} ({exit} {}) \u{2192} {}", routes::exit_dir(w[0], w[1]), zs[w[1]].name));
    }
    s
}

/// Live navigation along the planned route.
pub(super) struct Nav {
    from: usize,
    to: usize,
    mode: u8,
    path: Vec<usize>,
    /// Index in `path` of the zone we are in.
    step: usize,
    /// Set when we entered a zone that is not on the route (the route was recalculated from there).
    wrong: Option<usize>,
    last_zone: Option<String>,
    /// The planner zone we were in before the current one (the portal we came out of decides the new distances).
    came_from: Option<usize>,
    synced: bool,
}

fn mode_of(i: u8) -> Mode {
    [Mode::Safest, Mode::Shortest, Mode::NoRedBlack][i.min(2) as usize]
}

/// Screen direction of a compass name as a vector (y grows downwards).
fn dir_vec(d: &str) -> egui::Vec2 {
    let r = std::f32::consts::FRAC_1_SQRT_2;
    match d {
        "N" => vec2(0.0, -1.0),
        "NE" => vec2(r, -r),
        "E" => vec2(1.0, 0.0),
        "SE" => vec2(r, r),
        "S" => vec2(0.0, 1.0),
        "SW" => vec2(-r, r),
        "W" => vec2(-1.0, 0.0),
        _ => vec2(-r, -r),
    }
}

/// What the small corner window shows.
struct Hud {
    title: String,
    dir: String,
    next: String,
    then: String,
    arrived: bool,
    wrong: Option<String>,
    /// Red or black zone that is the current zone or the next one: shown as a warning.
    risk: Option<String>,
    waiting: bool,
    step: String,
}

impl App {
    /// The planner zone the player is in; in a dungeon or on an island the last open-world zone stays.
    fn update_here(&mut self) -> Option<usize> {
        let zone = self.tr().zone.clone();
        if let Some(i) = zone.as_deref().and_then(routes::zone_by_id) {
            self.route_here = Some(i);
        }
        self.route_here
    }

    /// Follows the game: advances along the route, or recalculates it when you went the wrong way.
    fn nav_tick(&mut self) {
        let here_now = self.update_here();
        if self.route_follow && here_now.is_some() {
            self.route_from = here_now;
        }
        let (Some(a), Some(b)) = (self.route_from, self.route_to) else {
            self.nav = None;
            return;
        };
        let follow = self.route_follow && here_now.is_some();
        // when following, moving along (or off) the route is handled below and must not restart the navigation
        let stale = self.nav.as_ref().map(|n| (!follow && n.from != a) || n.to != b || n.mode != self.route_mode).unwrap_or(true);
        if stale {
            self.nav = routes::find(a, b, mode_of(self.route_mode), None).map(|path| Nav { from: a, to: b, mode: self.route_mode, path, step: 0, wrong: None, last_zone: None, came_from: None, synced: false });
        }
        let zone = self.tr().zone.clone();
        let Some(nav) = self.nav.as_mut() else { return };
        if zone == nav.last_zone {
            return;
        }
        nav.last_zone = zone.clone();
        let Some(cur) = zone.as_deref().and_then(routes::zone_by_id) else { return };
        let came_from = nav.path.get(nav.step).copied().filter(|&p| p != cur).or(nav.came_from);
        nav.came_from = came_from;
        if let Some(k) = nav.path.iter().position(|&i| i == cur) {
            nav.step = k;
            nav.wrong = None;
        } else if let Some(path) = routes::find(cur, nav.to, mode_of(nav.mode), came_from) {
            if nav.synced {
                nav.wrong = Some(cur);
                crate::tray::warn_beep();
                crate::log::info(format!("Route: wrong way, now in {}", routes::zones()[cur].name));
            }
            nav.path = path;
            nav.step = 0;
        }
        nav.synced = true;
    }

    fn hud(&self, lang: Lang) -> Option<Hud> {
        let nav = self.nav.as_ref()?;
        let zs = routes::zones();
        let last = nav.path.len() - 1;
        let arrived = nav.step >= last;
        let dir_at = |k: usize| if k < last { routes::exit_dir(nav.path[k], nav.path[k + 1]).to_string() } else { String::new() };
        Some(Hud {
            title: format!("{} \u{2192} {}", zs[nav.path[nav.step.min(last)]].name, zs[nav.to].name),
            dir: dir_at(nav.step),
            next: if arrived { String::new() } else { zs[nav.path[nav.step + 1]].name.to_string() },
            then: if nav.step + 1 < last { format!("{} {}", t(lang, K::NavThen), dir_at(nav.step + 1)) } else { String::new() },
            arrived,
            wrong: nav.wrong.map(|z| format!("{}  {} {}", t(lang, K::NavWrong), t(lang, K::NavNow), zs[z].name)),
            risk: [nav.step, nav.step + 1]
                .into_iter()
                .filter_map(|k| nav.path.get(k))
                .find(|&&i| matches!(zs[i].danger, Danger::Red | Danger::Black))
                .map(|&i| format!("(!) {} {} ({})", t(lang, K::NavRisk), zs[i].name, t(lang, danger_key(zs[i].danger)))),
            waiting: nav.last_zone.is_none(),
            step: format!("{} {}/{}", t(lang, K::NavStep), nav.step + 1, last + 1),
        })
    }

    /// Small always-on-top window in the corner of the screen, shown while the RoutePlan tab is open.
    pub(super) fn route_overlay_window(&mut self, ctx: &egui::Context, lang: Lang) {
        if self.tab != Tab::RoutePlan || !self.route_overlay {
            return;
        }
        self.nav_tick();
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
        let Some(hud) = self.hud(lang) else { return };
        let p = self.pal;
        let ppp = ctx.input(|i| i.viewport().native_pixels_per_point).unwrap_or(1.0).max(0.5);
        let screen_w = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(windows_sys::Win32::UI::WindowsAndMessaging::SM_CXSCREEN) } as f32;
        let (w, h) = (270.0, if hud.risk.is_some() { 170.0 } else { 150.0 });
        let builder = egui::ViewportBuilder::default()
            .with_title("Albion Gobbler - route")
            .with_inner_size([w, h])
            .with_position([(screen_w / ppp - w - 24.0).max(0.0), 24.0])
            .with_always_on_top()
            .with_decorations(false)
            .with_resizable(false)
            .with_taskbar(false);
        let mut close = false;
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("route_overlay"), builder, |ui, _| {
            if ui.input(|i| i.viewport().close_requested()) {
                close = true;
            }
            let danger = hud.wrong.is_some();
            let bg = if danger { Color32::from_rgb(0x7A, 0x14, 0x14) } else { Color32::from_rgb(p.bg.r(), p.bg.g(), p.bg.b()) };
            let border = if danger { Color32::from_rgb(0xFF, 0x5A, 0x5A) } else { p.accent };
            egui::CentralPanel::default().frame(egui::Frame::new().fill(bg).stroke(Stroke::new(2.0, border)).inner_margin(Margin::same(10))).show(ui, |ui| {
                // drag the window by pressing anywhere on it
                if ui.input(|i| i.pointer.primary_pressed()) {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                let txt = if danger { Color32::WHITE } else { p.text };
                let weak = if danger { Color32::WHITE } else { p.weak };
                ui.label(RichText::new(format!("{}   {}", hud.title, hud.step)).small().color(weak));
                if let Some(w) = &hud.wrong {
                    ui.label(RichText::new(w).strong().size(15.0).color(Color32::WHITE));
                }
                if hud.arrived {
                    ui.add_space(14.0);
                    ui.label(RichText::new(t(lang, K::NavArrived)).strong().size(28.0).color(p.good));
                } else {
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::hover());
                        let v = dir_vec(&hud.dir) * 24.0;
                        ui.painter().arrow(rect.center() - v, v * 2.0, Stroke::new(6.0, if danger { Color32::WHITE } else { p.accent }));
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&hud.dir).strong().size(40.0).color(txt));
                            ui.label(RichText::new(format!("\u{2192} {}", hud.next)).strong().color(txt));
                        });
                    });
                    if !hud.then.is_empty() {
                        ui.label(RichText::new(&hud.then).color(weak));
                    }
                }
                if let Some(r) = &hud.risk {
                    ui.label(RichText::new(r).strong().color(if danger { Color32::WHITE } else { p.bad }));
                }
                if hud.waiting {
                    ui.label(RichText::new(t(lang, K::NavWaiting)).small().color(weak));
                }
            });
        });
        if close {
            self.route_overlay = false;
        }
    }

    /// City buttons plus a search box for any other zone.
    fn zone_picker(ui: &mut egui::Ui, p: &Palette, lang: Lang, label: K, sel: &mut Option<usize>, filter: &mut String) {
        let zs = routes::zones();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(t(lang, label)).strong());
            for c in routes::CITIES {
                if let Some(i) = routes::city_index(c)
                    && ui.selectable_label(*sel == Some(i), c).clicked() {
                        *sel = Some(i);
                        filter.clear();
                    }
            }
        });
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(filter).hint_text(t(lang, K::RouteSearch)).desired_width(180.0));
            if let Some(i) = *sel {
                ui.label(RichText::new(zs[i].name).strong().color(colour(zs[i].danger, p)));
            }
        });
        let f = filter.trim().to_lowercase();
        if f.len() >= 2 {
            let hits: Vec<usize> = zs.iter().enumerate().filter(|(_, z)| z.name.to_lowercase().contains(&f)).map(|(i, _)| i).take(8).collect();
            ui.horizontal_wrapped(|ui| {
                for i in hits {
                    if ui.selectable_label(*sel == Some(i), RichText::new(zs[i].name).color(colour(zs[i].danger, p))).clicked() {
                        *sel = Some(i);
                        filter.clear();
                    }
                }
            });
        }
    }

    pub(super) fn routeplan(&mut self, ui: &mut egui::Ui, p: Palette, lang: Lang) {
        let zs = routes::zones();
        hero(ui, &p, Icon::Compass, VIOLET, t(lang, K::RoutePlan), t(lang, K::RouteIntro));
        card(ui, &p, |ui| {
            let here = self.update_here();
            let (a, b) = self.route_filter.split_at_mut(1);
            ui.checkbox(&mut self.route_follow, t(lang, K::NavFollow));
            if self.route_follow {
                if here.is_some() {
                    self.route_from = here;
                    let name = self.route_from.map(|i| zs[i].name.to_string()).unwrap_or_else(|| "-".into());
                    ui.label(RichText::new(format!("{}: {name}", t(lang, K::RouteFrom))).strong());
                } else {
                    // position unknown: choose the start by hand until the game tells where you are
                    ui.label(RichText::new(t(lang, K::NavFollowWait)).small().color(p.weak));
                    Self::zone_picker(ui, &p, lang, K::RouteFrom, &mut self.route_from, &mut a[0]);
                }
            } else {
                Self::zone_picker(ui, &p, lang, K::RouteFrom, &mut self.route_from, &mut a[0]);
            }
            ui.add_space(4.0);
            Self::zone_picker(ui, &p, lang, K::RouteTo, &mut self.route_to, &mut b[0]);
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                for (m, k) in [(0u8, K::RouteSafest), (1, K::RouteShortest), (2, K::RouteAvoid)] {
                    ui.selectable_value(&mut self.route_mode, m, t(lang, k));
                }
                if ui.button(t(lang, K::RouteSwap)).clicked() {
                    self.route_follow = false;
                    std::mem::swap(&mut self.route_from, &mut self.route_to);
                }
            });
            ui.add_space(4.0);
            let cur = self.tr().zone.clone();
            let cur_idx = cur.as_deref().and_then(routes::zone_by_id);
            ui.horizontal_wrapped(|ui| {
                let name = match (&cur, cur_idx) {
                    (_, Some(i)) => zs[i].name.to_string(),
                    (Some(id), None) => id.clone(),
                    _ => "-".to_string(),
                };
                ui.label(RichText::new(format!("{}: {}", t(lang, K::NavZone), name)).color(p.weak));
                if let Some(i) = cur_idx
                    && self.route_from != Some(i) && ui.button(t(lang, K::NavUseHere)).clicked() {
                        self.route_from = Some(i);
                    }
                ui.checkbox(&mut self.route_overlay, t(lang, K::NavOverlay));
            });
        });
        ui.add_space(8.0);
        let mut copy: Option<String> = None;
        card(ui, &p, |ui| {
            let (Some(a), Some(b)) = (self.route_from, self.route_to) else { return };
            let mode = [Mode::Safest, Mode::Shortest, Mode::NoRedBlack][self.route_mode.min(2) as usize];
            match routes::find(a, b, mode, None) {
                None => {
                    ui.label(RichText::new(t(lang, K::RouteNone)).color(p.bad));
                }
                Some(path) => {
                    let risky = path.iter().any(|&i| matches!(zs[i].danger, Danger::Red | Danger::Black));
                    ui.label(RichText::new(format!("{} \u{2192} {}", zs[a].name, zs[b].name)).strong().size(16.0));
                    ui.add_space(4.0);
                    let meters = routes::length(&path, None);
                    let n_risky = path.iter().filter(|&&i| matches!(zs[i].danger, Danger::Red | Danger::Black)).count();
                    ui.columns(3, |c| {
                        stat_tile(&mut c[0], &p, Icon::Flag, VIOLET, t(lang, K::RouteJumps), (path.len() - 1).to_string(), String::new(), 1.0);
                        stat_tile(&mut c[1], &p, Icon::Compass, SKY, t(lang, K::RouteMeters), n(meters as i64), String::new(), 1.0);
                        stat_tile(&mut c[2], &p, Icon::Skull, if n_risky > 0 { p.bad } else { MINT }, t(lang, K::RouteDangerZones), n_risky.to_string(), String::new(), n_risky as f32 / path.len().max(1) as f32);
                    });
                    if risky {
                        ui.label(RichText::new(t(lang, K::RouteDanger)).strong().color(p.bad));
                        // which zones exactly, in the order you meet them (the start and the end count too)
                        let list: Vec<String> = path
                            .iter()
                            .enumerate()
                            .filter(|(_, i)| matches!(zs[**i].danger, Danger::Red | Danger::Black))
                            .map(|(k, i)| format!("{}. {} ({})", k + 1, zs[*i].name, t(lang, danger_key(zs[*i].danger))))
                            .collect();
                        ui.label(RichText::new(format!("{} {}", t(lang, K::RouteRiskyList), list.join(", "))).color(p.bad));
                    } else {
                        ui.label(RichText::new(t(lang, K::RouteAllSafe)).color(p.good));
                    }
                    // stages end at every royal city on the way
                    let mut stages: Vec<&[usize]> = Vec::new();
                    let mut start = 0;
                    for k in 1..path.len() {
                        if routes::is_city(path[k]) || k == path.len() - 1 {
                            stages.push(&path[start..=k]);
                            start = k;
                        }
                    }
                    let mut full = String::new();
                    for (n, st) in stages.iter().enumerate() {
                        ui.add_space(8.0);
                        let head = format!("{} {}. {} \u{2192} {}", t(lang, K::RouteStage), n + 1, zs[st[0]].name, zs[st[st.len() - 1]].name);
                        ui.label(RichText::new(&head).strong().color(p.accent));
                        let text = describe(lang, st);
                        ui.label(&text);
                        // colour legend of the zones in this stage
                        ui.horizontal_wrapped(|ui| {
                            for &i in st.iter() {
                                ui.label(RichText::new(format!("\u{25CF} {} ({})", zs[i].name, t(lang, danger_key(zs[i].danger)))).small().color(colour(zs[i].danger, &p)));
                            }
                        });
                        full.push_str(&format!("{head}\n{text}\n\n"));
                    }
                    ui.add_space(8.0);
                    if ui.button(t(lang, K::RouteCopy)).clicked() {
                        copy = Some(full.trim_end().to_string());
                    }
                }
            }
            ui.add_space(6.0);
            ui.label(RichText::new(t(lang, K::RouteDataNote)).small().color(p.weak));
        });
        if let Some(text) = copy {
            ui.ctx().copy_text(text);
        }
    }
}
