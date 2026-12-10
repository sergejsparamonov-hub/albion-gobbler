//! Dashboard tab: today's fame, silver, re-spec points, might, favor, faction points and play time,
//! each with a per-hour rate, a bar showing how today compares with your best recent day, small charts
//! of the last days and a table to compare with. Icons are drawn with the painter (no extra fonts needed).

use super::*;
use egui::{pos2, vec2, Align2, FontId, Sense, Shape};
use std::collections::HashMap;

const FACTIONS: [&str; 6] = ["Martlock", "Lymhurst", "Bridgewatch", "Fort Sterling", "Thetford", "Caerleon"];
const DAYS: i64 = 14;

pub(super) const GOLD: Color32 = Color32::from_rgb(0xF5, 0xC5, 0x42);
pub(super) const VIOLET: Color32 = Color32::from_rgb(0xB4, 0x8C, 0xFF);
pub(super) const FIRE: Color32 = Color32::from_rgb(0xFF, 0x7A, 0x59);
pub(super) const ROSE: Color32 = Color32::from_rgb(0xFF, 0x6F, 0xA8);
pub(super) const SKY: Color32 = Color32::from_rgb(0x5A, 0xB0, 0xFF);
pub(super) const MINT: Color32 = Color32::from_rgb(0x4A, 0xDE, 0x80);

pub(super) fn dur(secs: i64) -> String {
    let s = secs.max(0);
    format!("{}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
}

fn kind_sum(m: &HashMap<String, f64>, kind: &str) -> f64 {
    m.get(kind).copied().unwrap_or(0.0)
}

fn faction_sum(m: &HashMap<String, f64>) -> f64 {
    (1..=6).map(|i| kind_sum(m, &format!("faction{i}"))).sum()
}

/// "123 /h" for a total over `secs` seconds of play (no rate for very short sessions).
fn per_hour(total: f64, secs: i64) -> String {
    if secs < 60 {
        return "- /h".to_string();
    }
    format!("{} /h", n((total * 3600.0 / secs as f64).round() as i64))
}

#[derive(Clone, Copy)]
pub(super) enum Icon {
    Star,
    Coin,
    Gem,
    Sword,
    Heart,
    Flag,
    Clock,
    Trend,
    Up,
    Down,
    Calendar,
    Skull,
    Leaf,
    Fish,
    Compass,
    Gear,
}

/// A round badge with a little picture inside, drawn with the painter.
pub(super) fn draw_icon(ui: &mut egui::Ui, icon: Icon, size: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let c = rect.center();
    let r = size * 0.5;
    let pt = ui.painter();
    pt.circle_filled(c, r, color.gamma_multiply(0.20));
    pt.circle_stroke(c, r - 0.5, Stroke::new(1.5, color.gamma_multiply(0.75)));
    let k = r * 0.52;
    let st = Stroke::new((size / 20.0).max(1.6), color);
    match icon {
        Icon::Star => {
            let pts: Vec<_> = (0..10)
                .map(|i| {
                    let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
                    let rad = if i % 2 == 0 { k * 1.15 } else { k * 0.5 };
                    pos2(c.x + rad * a.cos(), c.y + rad * a.sin())
                })
                .collect();
            pt.add(Shape::closed_line(pts, st));
            pt.circle_filled(c, k * 0.28, color);
        }
        Icon::Coin => {
            pt.circle_filled(c, k * 1.05, color.gamma_multiply(0.35));
            pt.circle_stroke(c, k * 1.05, st);
            pt.circle_stroke(c, k * 0.6, Stroke::new(1.2, color));
            pt.line_segment([pos2(c.x, c.y - k * 0.35), pos2(c.x, c.y + k * 0.35)], Stroke::new(1.6, color));
        }
        Icon::Gem => {
            let pts = vec![pos2(c.x - k * 0.7, c.y - k * 0.4), pos2(c.x - k * 0.35, c.y - k), pos2(c.x + k * 0.35, c.y - k), pos2(c.x + k * 0.7, c.y - k * 0.4), pos2(c.x, c.y + k)];
            pt.add(Shape::convex_polygon(pts, color.gamma_multiply(0.35), st));
            pt.line_segment([pos2(c.x - k * 0.7, c.y - k * 0.4), pos2(c.x + k * 0.7, c.y - k * 0.4)], Stroke::new(1.2, color));
        }
        Icon::Sword => {
            pt.line_segment([pos2(c.x - k * 0.75, c.y + k * 0.75), pos2(c.x + k * 0.85, c.y - k * 0.85)], Stroke::new(st.width + 1.0, color));
            pt.line_segment([pos2(c.x - k * 0.55, c.y + k * 0.05), pos2(c.x - k * 0.05, c.y + k * 0.55)], st);
            pt.circle_filled(pos2(c.x - k * 0.8, c.y + k * 0.8), k * 0.16, color);
        }
        Icon::Heart => {
            pt.circle_filled(pos2(c.x - k * 0.42, c.y - k * 0.25), k * 0.52, color);
            pt.circle_filled(pos2(c.x + k * 0.42, c.y - k * 0.25), k * 0.52, color);
            pt.add(Shape::convex_polygon(vec![pos2(c.x - k * 0.93, c.y - k * 0.05), pos2(c.x + k * 0.93, c.y - k * 0.05), pos2(c.x, c.y + k * 0.95)], color, Stroke::NONE));
        }
        Icon::Flag => {
            pt.line_segment([pos2(c.x - k * 0.65, c.y - k), pos2(c.x - k * 0.65, c.y + k)], st);
            pt.add(Shape::convex_polygon(vec![pos2(c.x - k * 0.65, c.y - k), pos2(c.x + k * 0.95, c.y - k * 0.4), pos2(c.x - k * 0.65, c.y + k * 0.2)], color, Stroke::NONE));
        }
        Icon::Clock => {
            pt.circle_stroke(c, k * 1.05, st);
            pt.line_segment([c, pos2(c.x, c.y - k * 0.7)], st);
            pt.line_segment([c, pos2(c.x + k * 0.5, c.y + k * 0.15)], st);
            pt.circle_filled(c, k * 0.12, color);
        }
        Icon::Up | Icon::Down => {
            let d = if matches!(icon, Icon::Up) { -1.0 } else { 1.0 };
            pt.line_segment([pos2(c.x, c.y - d * k * 0.9), pos2(c.x, c.y + d * k * 0.4)], st);
            pt.add(Shape::convex_polygon(vec![pos2(c.x - k * 0.75, c.y + d * k * 0.35), pos2(c.x + k * 0.75, c.y + d * k * 0.35), pos2(c.x, c.y + d * k * 1.05)], color, Stroke::NONE));
        }
        Icon::Calendar => {
            let r = egui::Rect::from_center_size(pos2(c.x, c.y + k * 0.1), vec2(k * 1.9, k * 1.6));
            pt.rect_stroke(r, CornerRadius::same(2), st, egui::StrokeKind::Inside);
            pt.rect_filled(egui::Rect::from_min_size(r.min, vec2(r.width(), k * 0.5)), CornerRadius::same(2), color);
            pt.line_segment([pos2(c.x - k * 0.5, r.top() - k * 0.2), pos2(c.x - k * 0.5, r.top() + k * 0.2)], st);
            pt.line_segment([pos2(c.x + k * 0.5, r.top() - k * 0.2), pos2(c.x + k * 0.5, r.top() + k * 0.2)], st);
        }
        Icon::Skull => {
            pt.circle_filled(pos2(c.x, c.y - k * 0.2), k * 0.85, color);
            pt.rect_filled(egui::Rect::from_center_size(pos2(c.x, c.y + k * 0.65), vec2(k * 0.9, k * 0.55)), CornerRadius::same(2), color);
            let dark = Color32::from_black_alpha(200);
            pt.circle_filled(pos2(c.x - k * 0.33, c.y - k * 0.2), k * 0.22, dark);
            pt.circle_filled(pos2(c.x + k * 0.33, c.y - k * 0.2), k * 0.22, dark);
            pt.line_segment([pos2(c.x - k * 0.15, c.y + k * 0.5), pos2(c.x - k * 0.15, c.y + k * 0.9)], Stroke::new(1.0, dark));
            pt.line_segment([pos2(c.x + k * 0.15, c.y + k * 0.5), pos2(c.x + k * 0.15, c.y + k * 0.9)], Stroke::new(1.0, dark));
        }
        Icon::Leaf => {
            let pts = vec![pos2(c.x - k * 0.85, c.y + k * 0.85), pos2(c.x - k * 0.6, c.y - k * 0.1), pos2(c.x + k * 0.3, c.y - k * 0.9), pos2(c.x + k * 0.95, c.y - k * 0.85), pos2(c.x + k * 0.85, c.y + k * 0.05), pos2(c.x + k * 0.05, c.y + k * 0.65)];
            pt.add(Shape::convex_polygon(pts, color.gamma_multiply(0.55), st));
            pt.line_segment([pos2(c.x - k * 0.85, c.y + k * 0.85), pos2(c.x + k * 0.45, c.y - k * 0.4)], Stroke::new(1.2, color));
        }
        Icon::Fish => {
            let body: Vec<_> = (0..16)
                .map(|i| {
                    let a = i as f32 / 16.0 * std::f32::consts::TAU;
                    pos2(c.x - k * 0.2 + k * 0.85 * a.cos(), c.y + k * 0.5 * a.sin())
                })
                .collect();
            pt.add(Shape::convex_polygon(body, color, Stroke::NONE));
            pt.add(Shape::convex_polygon(vec![pos2(c.x + k * 0.5, c.y), pos2(c.x + k * 1.05, c.y - k * 0.55), pos2(c.x + k * 1.05, c.y + k * 0.55)], color, Stroke::NONE));
            pt.circle_filled(pos2(c.x - k * 0.6, c.y - k * 0.1), k * 0.11, Color32::from_black_alpha(200));
        }
        Icon::Compass => {
            pt.circle_stroke(c, k * 1.05, st);
            let rot = |x: f32, y: f32| {
                let (s, co) = std::f32::consts::FRAC_PI_4.sin_cos();
                pos2(c.x + (x * co - y * s) * k, c.y + (x * s + y * co) * k)
            };
            pt.add(Shape::convex_polygon(vec![rot(0.0, -0.85), rot(0.25, 0.0), rot(-0.25, 0.0)], color, Stroke::NONE));
            pt.add(Shape::convex_polygon(vec![rot(0.0, 0.85), rot(0.25, 0.0), rot(-0.25, 0.0)], color.gamma_multiply(0.45), Stroke::NONE));
            pt.circle_filled(c, k * 0.1, color);
        }
        Icon::Gear => {
            for i in 0..8 {
                let a = i as f32 / 8.0 * std::f32::consts::TAU;
                pt.line_segment([pos2(c.x + k * 0.7 * a.cos(), c.y + k * 0.7 * a.sin()), pos2(c.x + k * 1.1 * a.cos(), c.y + k * 1.1 * a.sin())], Stroke::new(st.width + 1.6, color));
            }
            pt.circle_stroke(c, k * 0.72, Stroke::new(st.width + 0.6, color));
            pt.circle_filled(c, k * 0.28, color);
        }
        Icon::Trend => {
            let pts = vec![pos2(c.x - k, c.y + k * 0.6), pos2(c.x - k * 0.25, c.y - k * 0.05), pos2(c.x + k * 0.15, c.y + k * 0.3), pos2(c.x + k * 0.95, c.y - k * 0.6)];
            pt.add(Shape::line(pts, st));
            pt.add(Shape::convex_polygon(vec![pos2(c.x + k * 1.05, c.y - k * 0.75), pos2(c.x + k * 0.45, c.y - k * 0.7), pos2(c.x + k * 0.95, c.y - k * 0.1)], color, Stroke::NONE));
        }
    }
}

/// Big coloured banner at the top of a tab: round icon, title and one line of explanation.
pub(super) fn hero(ui: &mut egui::Ui, p: &Palette, icon: Icon, color: Color32, title: &str, subtitle: &str) {
    egui::Frame::new()
        .fill(color.gamma_multiply(0.14))
        .stroke(Stroke::new(1.5, color))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                draw_icon(ui, icon, 56.0, color);
                ui.vertical(|ui| {
                    ui.label(RichText::new(title).size(22.0).strong());
                    if !subtitle.is_empty() {
                        ui.label(RichText::new(subtitle).small().color(p.weak));
                    }
                });
            });
        });
    ui.add_space(10.0);
}

/// Heading of a card: small round icon and bold text.
pub(super) fn section_title(ui: &mut egui::Ui, icon: Icon, color: Color32, text: &str) {
    ui.horizontal(|ui| {
        draw_icon(ui, icon, 26.0, color);
        ui.label(RichText::new(text).strong().size(16.0));
    });
    ui.add_space(4.0);
}

/// One statistic: icon, name, big value, rate per hour and a bar against your best recent day.
#[allow(clippy::too_many_arguments)]
pub(super) fn stat_tile(ui: &mut egui::Ui, p: &Palette, icon: Icon, color: Color32, label: &str, value: String, rate: String, frac: f32) {
    egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.55)))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                draw_icon(ui, icon, 46.0, color);
                ui.vertical(|ui| {
                    ui.label(RichText::new(label).small().color(p.weak));
                    ui.label(RichText::new(value).size(26.0).strong().color(color));
                    ui.label(RichText::new(rate).small().color(p.weak));
                });
            });
            ui.add_space(4.0);
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 7.0), Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::same(4), color.gamma_multiply(0.18));
            let mut fill = rect;
            fill.set_width((rect.width() * frac.clamp(0.0, 1.0)).max(if frac > 0.0 { 6.0 } else { 0.0 }));
            ui.painter().rect_filled(fill, CornerRadius::same(4), color);
        });
    ui.add_space(8.0);
}

/// Bars for the last days (oldest left). Values below zero hang under the baseline in the "bad" colour.
fn bar_chart(ui: &mut egui::Ui, p: &Palette, id: &str, title: &str, icon: Icon, color: Color32, bars: &[(chrono::NaiveDate, f64)]) {
    card(ui, p, |ui| {
        ui.horizontal(|ui| {
            draw_icon(ui, icon, 26.0, color);
            ui.label(RichText::new(title).strong());
        });
        ui.add_space(4.0);
        let h = 110.0;
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), h + 16.0), Sense::hover());
        let plot = egui::Rect::from_min_size(rect.min, vec2(rect.width(), h));
        let max = bars.iter().map(|b| b.1.abs()).fold(0.0, f64::max).max(1.0);
        let has_neg = bars.iter().any(|b| b.1 < 0.0);
        let base_y = if has_neg { plot.center().y } else { plot.bottom() };
        let half = if has_neg { h / 2.0 } else { h };
        let step = plot.width() / bars.len().max(1) as f32;
        let pt = ui.painter().clone();
        pt.line_segment([pos2(plot.left(), base_y), pos2(plot.right(), base_y)], Stroke::new(1.0, p.card_border));
        for (i, (d, v)) in bars.iter().enumerate() {
            let x = plot.left() + step * i as f32;
            let bar_h = ((v.abs() / max) as f32 * (half - 4.0)).max(if *v != 0.0 { 3.0 } else { 0.0 });
            let w = step * 0.62;
            let left = x + (step - w) / 2.0;
            let (top, bottom, col) = if *v >= 0.0 { (base_y - bar_h, base_y, color) } else { (base_y, base_y + bar_h, p.bad) };
            let r = egui::Rect::from_min_max(pos2(left, top), pos2(left + w, bottom));
            pt.rect_filled(r, CornerRadius::same(3), col.gamma_multiply(if i + 1 == bars.len() { 1.0 } else { 0.7 }));
            pt.text(pos2(x + step / 2.0, plot.bottom() + 8.0), Align2::CENTER_CENTER, d.format("%d").to_string(), FontId::proportional(10.0), p.weak);
            let hit = egui::Rect::from_min_max(pos2(x, plot.top()), pos2(x + step, plot.bottom()));
            ui.interact(hit, ui.make_persistent_id((id, i)), Sense::hover()).on_hover_text(format!("{}: {}", d.format("%d.%m"), signed(v.round() as i64)));
        }
    });
}

/// Everything known about one day.
struct DayRow {
    day: chrono::NaiveDate,
    m: HashMap<String, f64>,
    gained: i64,
    spent: i64,
    secs: i64,
}

impl App {
    /// Seconds of play on a day: every login session that overlaps it, up to now for the running one.
    fn active_secs(&self, day: chrono::NaiveDate) -> i64 {
        let now = Local::now().timestamp();
        let tr = self.tr();
        let last = tr.last_packet();
        let (a, b) = crate::db::day_bounds(day);
        // overlapping sessions (old ones that were never closed) are merged so time is never counted twice
        let mut total = 0;
        let mut covered_to = a;
        for (start, end) in tr.db().day_session_spans(day).unwrap_or_default() {
            // the running session counts up to now while packets still arrive, else up to the last packet
            let end = end.unwrap_or(if now - last < 120 { now } else { last.max(start) }).min(b);
            let start = start.max(a).max(covered_to);
            if end > start {
                total += end - start;
                covered_to = end;
            }
        }
        total
    }

    pub(super) fn dashboard(&mut self, ui: &mut egui::Ui, p: Palette, lang: Lang) {
        let today = Local::now().date_naive();
        let stats_by_day = self.tr().db().stat_days(DAYS).unwrap_or_default();
        // oldest first, today last
        let rows: Vec<DayRow> = (0..DAYS)
            .rev()
            .map(|i| {
                let day = today - chrono::Duration::days(i);
                let (gained, spent) = self.tr().db().day_totals(day).unwrap_or((0, 0));
                DayRow { day, m: stats_by_day.get(&day).cloned().unwrap_or_default(), gained, spent, secs: self.active_secs(day) }
            })
            .collect();
        let Some(me) = rows.last() else { return };
        let (gained, spent, secs) = (me.gained, me.spent, me.secs);
        let net = gained - spent;
        let fame = kind_sum(&me.m, "fame");
        let respec = kind_sum(&me.m, "respec");
        let might = kind_sum(&me.m, "might");
        let favor = kind_sum(&me.m, "favor");
        let faction = faction_sum(&me.m);
        // how today compares with the best of the last days (0..1)
        let frac = |v: f64, f: &dyn Fn(&DayRow) -> f64| (v / rows.iter().map(f).fold(0.0, f64::max).max(1.0)) as f32;

        // ---- hero banner
        egui::Frame::new()
            .fill(p.accent.gamma_multiply(0.16))
            .stroke(Stroke::new(1.5, p.accent))
            .corner_radius(CornerRadius::same(16))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    draw_icon(ui, Icon::Clock, 64.0, p.accent);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(format!("{}  -  {}", t(lang, K::DashSession), date_long(lang, today))).small().color(p.weak));
                        ui.label(RichText::new(dur(secs)).size(36.0).strong().color(p.accent));
                        ui.label(RichText::new(t(lang, K::DashIntro)).small().color(p.weak));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(t(lang, K::Net)).small().color(p.weak));
                            ui.label(RichText::new(signed(net)).size(30.0).strong().color(if net >= 0 { p.good } else { p.bad }));
                            ui.label(RichText::new(format!("{}   +{} / -{}", per_hour(net as f64, secs), n(gained), n(spent))).small().color(p.weak));
                        });
                        draw_icon(ui, Icon::Coin, 48.0, MINT);
                    });
                });
            });
        ui.add_space(10.0);

        // ---- statistic tiles
        ui.columns(3, |c| {
            stat_tile(&mut c[0], &p, Icon::Star, GOLD, t(lang, K::DashFame), n(fame.round() as i64), per_hour(fame, secs), frac(fame, &|r| kind_sum(&r.m, "fame")));
            stat_tile(&mut c[1], &p, Icon::Gem, VIOLET, t(lang, K::DashReSpec), n(respec.round() as i64), per_hour(respec, secs), frac(respec, &|r| kind_sum(&r.m, "respec")));
            stat_tile(&mut c[2], &p, Icon::Trend, if net >= 0 { MINT } else { p.bad }, t(lang, K::Net), signed(net), per_hour(net as f64, secs), frac(net.max(0) as f64, &|r| (r.gained - r.spent).max(0) as f64));
        });
        ui.columns(3, |c| {
            stat_tile(&mut c[0], &p, Icon::Sword, FIRE, t(lang, K::DashMight), n(might.round() as i64), per_hour(might, secs), frac(might, &|r| kind_sum(&r.m, "might")));
            stat_tile(&mut c[1], &p, Icon::Heart, ROSE, t(lang, K::DashFavor), n(favor.round() as i64), per_hour(favor, secs), frac(favor, &|r| kind_sum(&r.m, "favor")));
            stat_tile(&mut c[2], &p, Icon::Flag, SKY, t(lang, K::DashFaction), n(faction.round() as i64), per_hour(faction, secs), frac(faction, &|r| faction_sum(&r.m)));
        });
        let parts: Vec<String> = FACTIONS
            .iter()
            .enumerate()
            .filter_map(|(i, name)| {
                let v = kind_sum(&me.m, &format!("faction{}", i + 1));
                (v != 0.0).then(|| format!("{name}: {}", n(v.round() as i64)))
            })
            .collect();
        if !parts.is_empty() {
            ui.label(RichText::new(format!("\u{25CF} {}", parts.join("     \u{25CF} "))).small().color(SKY));
            ui.add_space(6.0);
        }

        // ---- charts of the last days
        let fame_bars: Vec<_> = rows.iter().map(|r| (r.day, kind_sum(&r.m, "fame"))).collect();
        let net_bars: Vec<_> = rows.iter().map(|r| (r.day, (r.gained - r.spent) as f64)).collect();
        ui.columns(2, |c| {
            bar_chart(&mut c[0], &p, "chart_fame", t(lang, K::DashFame), Icon::Star, GOLD, &fame_bars);
            bar_chart(&mut c[1], &p, "chart_net", t(lang, K::Net), Icon::Coin, MINT, &net_bars);
        });

        // ---- table of the last days
        ui.add_space(8.0);
        card(ui, &p, |ui| {
            ui.horizontal(|ui| {
                draw_icon(ui, Icon::Clock, 26.0, p.accent);
                ui.label(RichText::new(t(lang, K::DashDays)).strong());
            });
            ui.add_space(4.0);
            egui::Grid::new("dash_days").striped(true).num_columns(8).spacing([14.0, 4.0]).show(ui, |ui| {
                for h in [K::Day, K::DashFame, K::DashReSpec, K::Net, K::DashMight, K::DashFavor, K::DashFaction, K::DashSession] {
                    ui.label(RichText::new(t(lang, h)).small().color(p.weak));
                }
                ui.end_row();
                let mut shown = 0;
                for r in rows.iter().rev() {
                    if r.m.is_empty() && r.gained == 0 && r.spent == 0 && r.secs == 0 {
                        continue;
                    }
                    shown += 1;
                    ui.label(date_long(lang, r.day));
                    ui.label(RichText::new(n(kind_sum(&r.m, "fame").round() as i64)).color(GOLD));
                    ui.label(RichText::new(n(kind_sum(&r.m, "respec").round() as i64)).color(VIOLET));
                    ui.label(RichText::new(signed(r.gained - r.spent)).color(if r.gained >= r.spent { p.good } else { p.bad }));
                    ui.label(RichText::new(n(kind_sum(&r.m, "might").round() as i64)).color(FIRE));
                    ui.label(RichText::new(n(kind_sum(&r.m, "favor").round() as i64)).color(ROSE));
                    ui.label(RichText::new(n(faction_sum(&r.m).round() as i64)).color(SKY));
                    ui.label(dur(r.secs));
                    ui.end_row();
                }
                if shown == 0 {
                    ui.label(RichText::new(t(lang, K::NoData)).color(p.weak));
                    ui.end_row();
                }
            });
        });
    }
}
