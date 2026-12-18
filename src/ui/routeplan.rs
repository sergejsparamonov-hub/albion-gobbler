//! RoutePlan tab: shows the safest way between two zones (blue / yellow / red / black) as a written
//! description with exit directions, split into stages at every royal city. Planning only.

use super::*;
use super::dashboard::{hero, stat_tile, Icon, MINT, SKY, VIOLET};
use crate::routes::{self, Danger};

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
    safe: bool,
    path: Vec<usize>,
    /// Index in `path` of the zone we are in.
    step: usize,
    last_zone: Option<String>,
    /// The planner zone we were in before the current one (the portal we came out of decides the new distances).
    came_from: Option<usize>,
    synced: bool,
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
    next_danger: Option<Danger>,
    then: String,
    arrived: bool,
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

    /// Follows the game: advances along the route, or silently recalculates it when you went another way.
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
        let stale = self.nav.as_ref().map(|n| (!follow && n.from != a) || n.to != b || n.safe != self.route_safe).unwrap_or(true);
        if stale {
            self.nav = routes::find(a, b, self.route_safe, None).map(|path| Nav { from: a, to: b, safe: self.route_safe, path, step: 0, last_zone: None, came_from: None, synced: false });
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
        } else if let Some(path) = routes::find(cur, nav.to, nav.safe, came_from) {
            // a wrong turn is not an error: like a navigator, the route is simply recalculated from where we are now
            crate::log::info(format!("Route: recalculated from {}", routes::zones()[cur].name));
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
            next_danger: if arrived { None } else { Some(zs[nav.path[nav.step + 1]].danger) },
            then: if nav.step + 1 < last { format!("{} {}", t(lang, K::NavThen), dir_at(nav.step + 1)) } else { String::new() },
            arrived,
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
        #[allow(deprecated)]
        let placed_key = egui::Id::new("route_overlay_placed");
        if self.tab != Tab::RoutePlan || !self.route_overlay {
            ctx.data_mut(|d| d.insert_temp(placed_key, false));
            return;
        }
        self.nav_tick();
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
        let Some(hud) = self.hud(lang) else { return };
        let p = self.pal;
        let ppp = ctx.input(|i| i.viewport().native_pixels_per_point).unwrap_or(1.0).max(0.5);
        let screen_w = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(windows_sys::Win32::UI::WindowsAndMessaging::SM_CXSCREEN) } as f32;
        // size follows the content so nothing is cut off and there is no empty space
        let (w, h) = (300.0, 150.0 + if hud.risk.is_some() { 24.0 } else { 0.0 } + if hud.waiting { 18.0 } else { 0.0 });
        let builder = egui::ViewportBuilder::default()
            .with_title("Albion Gobbler - route")
            .with_inner_size([w, h])
            .with_position([(screen_w / ppp - w - 24.0).max(0.0), 24.0])
            .with_always_on_top()
            .with_decorations(false)
            .with_resizable(false)
            .with_transparent(true)
            .with_taskbar(false);
        let mut close = false;
        let needed = std::cell::Cell::new(0.0f32);
        let placed = ctx.data(|d| d.get_temp::<bool>(placed_key)).unwrap_or(false);
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("route_overlay"), builder, |ui, _| {
            if ui.input(|i| i.viewport().close_requested()) {
                close = true;
            }
            // once after it appears: put the whole window inside the monitor (top right), whatever the scaling is
            if !placed
                && let Some(mon) = ui.input(|i| i.viewport().monitor_size) {
                    let size = ui.input(|i| i.viewport().inner_rect).map(|r| r.size()).unwrap_or(vec2(w, h));
                    ui.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2((mon.x - size.x - 40.0).max(0.0), 40.0)));
                    ui.ctx().data_mut(|d| d.insert_temp(placed_key, true));
                }
            // a little see-through, with rounded corners
            let bg = Color32::from_rgba_unmultiplied(p.bg.r(), p.bg.g(), p.bg.b(), 215);
            let border = p.accent;
            egui::CentralPanel::default().frame(egui::Frame::new().fill(bg).stroke(Stroke::new(2.0, border)).corner_radius(14).inner_margin(Margin::same(12))).show(ui, |ui| {
                // the panel always fills the window, so the content is measured in its own block
                let content = ui.vertical(|ui| {
                    // drag the window by pressing anywhere on it
                    let close_rect = egui::Rect::from_min_size(egui::pos2(ui.max_rect().right() - 22.0, ui.max_rect().top() - 6.0), vec2(26.0, 26.0));
                    let on_close = ui.input(|i| i.pointer.interact_pos()).is_some_and(|pt| close_rect.contains(pt));
                    if !on_close && ui.input(|i| i.pointer.primary_pressed()) {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                    // close button in the top right corner: hides the window and switches the tab's checkbox off
                    if ui.put(close_rect, egui::Button::new(RichText::new("\u{2715}").size(15.0).color(p.weak)).frame(false)).on_hover_text(t(lang, K::Close)).clicked() {
                        close = true;
                    }
                    let txt = p.text;
                    let weak = p.weak;
                    ui.label(RichText::new(format!("{}   {}", hud.title, hud.step)).small().color(weak));
                    if hud.arrived {
                        ui.add_space(14.0);
                        ui.label(RichText::new(t(lang, K::NavArrived)).strong().size(28.0).color(p.good));
                    } else {
                        ui.horizontal(|ui| {
                            let (rect, _) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::hover());
                            let v = dir_vec(&hud.dir) * 24.0;
                            ui.painter().arrow(rect.center() - v, v * 2.0, Stroke::new(6.0, p.accent));
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                ui.label(RichText::new(&hud.dir).strong().size(38.0).color(txt));
                                if !hud.then.is_empty() {
                                    ui.label(RichText::new(&hud.then).size(15.0).color(weak));
                                }
                            });
                        });
                        // where to go: big, coloured by the danger of that zone
                        let next_col = hud.next_danger.map(|d| colour(d, &p)).unwrap_or(txt);
                        ui.add(egui::Label::new(RichText::new(format!("\u{2192} {}", hud.next)).strong().size(26.0).color(next_col)).wrap());
                    }
                    if let Some(r) = &hud.risk {
                        ui.label(RichText::new(r).strong().color(p.bad));
                    }
                    if hud.waiting {
                        ui.label(RichText::new(t(lang, K::NavWaiting)).small().color(weak));
                    }
                });
                needed.set(content.response.rect.height());
            });
            // fit the window to what is shown (text size and scaling change the needed height): content + margin and border
            if (needed.get() - ui.ctx().input(|i| i.viewport().inner_rect).map(|r| r.height()).unwrap_or(0.0)).abs() > 2.0 && needed.get() > 40.0 {
                ui.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(w, needed.get() + 28.0)));
            }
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
                ui.checkbox(&mut self.route_safe, t(lang, K::RouteAvoid));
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
                        match routes::find(a, b, self.route_safe, None) {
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
