//! History tab: the last 30 days of silver with a summary banner, colour tiles, a chart of gained and spent
//! silver per day and a table with a net bar and the fame of each day. Same look as the Dashboard.

use super::dashboard::{draw_icon, stat_tile, Icon, GOLD, MINT};
use super::*;
use egui::{pos2, vec2, Align2, FontId, Sense};

const DAYS: i64 = 30;

impl App {
    pub(super) fn history(&mut self, ui: &mut egui::Ui, p: Palette, lang: Lang) {
        let (days, fame_by_day) = {
            let tr = self.tr();
            (tr.db().last_days(DAYS).unwrap_or_default(), tr.db().stat_days(DAYS).unwrap_or_default())
        };
        let fame_of = |d: chrono::NaiveDate| fame_by_day.get(&d).and_then(|m| m.get("fame")).copied().unwrap_or(0.0);
        let total_g: i64 = days.iter().map(|d| d.1).sum();
        let total_s: i64 = days.iter().map(|d| d.2).sum();
        let net = total_g - total_s;
        let active: Vec<&(chrono::NaiveDate, i64, i64)> = days.iter().filter(|(_, g, s)| *g > 0 || *s > 0).collect();
        let best = active.iter().max_by_key(|(_, g, s)| g - s).copied();
        let avg = if active.is_empty() { 0 } else { net / active.len() as i64 };
        let max_net = days.iter().map(|(_, g, s)| (g - s).abs()).max().unwrap_or(0).max(1);

        // ---- banner
        egui::Frame::new()
            .fill(p.accent.gamma_multiply(0.16))
            .stroke(Stroke::new(1.5, p.accent))
            .corner_radius(CornerRadius::same(16))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    draw_icon(ui, Icon::Calendar, 64.0, p.accent);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(t(lang, K::Last30)).small().color(p.weak));
                        ui.label(RichText::new(signed(net)).size(36.0).strong().color(if net >= 0 { p.good } else { p.bad }));
                        ui.label(RichText::new(format!("{}  +{} / -{}", t(lang, K::Net), n(total_g), n(total_s))).small().color(p.weak));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        draw_icon(ui, Icon::Trend, 48.0, if net >= 0 { MINT } else { p.bad });
                    });
                });
            });
        ui.add_space(10.0);

        // ---- tiles
        let frac = |v: i64, max: i64| (v.max(0) as f64 / max.max(1) as f64) as f32;
        ui.columns(3, |c| {
            stat_tile(&mut c[0], &p, Icon::Up, MINT, t(lang, K::Gained), format!("+{}", n(total_g)), format!("{} / {}", n(if active.is_empty() { 0 } else { total_g / active.len() as i64 }), t(lang, K::Day)), frac(total_g, total_g));
            stat_tile(&mut c[1], &p, Icon::Down, p.bad, t(lang, K::Spent), format!("-{}", n(total_s)), format!("{} / {}", n(if active.is_empty() { 0 } else { total_s / active.len() as i64 }), t(lang, K::Day)), frac(total_s, total_g.max(total_s)));
            stat_tile(&mut c[2], &p, Icon::Coin, GOLD, t(lang, K::Net), signed(net), format!("{} / {}", signed(avg), t(lang, K::Day)), frac(net, total_g));
        });

        if let Some((d, g, s)) = best {
            ui.horizontal(|ui| {
                draw_icon(ui, Icon::Star, 26.0, GOLD);
                ui.label(RichText::new(format!("{}: {}  ({})", t(lang, K::BestDay), date_long(lang, *d), signed(g - s))).strong().color(GOLD));
            });
            ui.add_space(6.0);
        }

        // ---- chart
        card(ui, &p, |ui| {
            ui.horizontal(|ui| {
                draw_icon(ui, Icon::Calendar, 26.0, p.accent);
                ui.label(RichText::new(t(lang, K::Last30)).strong());
                ui.add_space(12.0);
                ui.label(RichText::new(format!("\u{25A0} {}", t(lang, K::Gained))).small().color(MINT));
                ui.label(RichText::new(format!("\u{25A0} {}", t(lang, K::Spent))).small().color(p.bad));
            });
            ui.add_space(4.0);
            let h = 150.0;
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), h + 16.0), Sense::hover());
            let plot = egui::Rect::from_min_size(rect.min, vec2(rect.width(), h));
            let max = days.iter().map(|(_, g, s)| (*g).max(*s)).max().unwrap_or(0).max(1) as f32;
            let slot = plot.width() / days.len().max(1) as f32;
            let pt = ui.painter().clone();
            for q in 1..=3 {
                let y = plot.bottom() - plot.height() * q as f32 / 4.0;
                pt.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(1.0, p.card_border.gamma_multiply(0.5)));
            }
            pt.line_segment([pos2(plot.left(), plot.bottom()), pos2(plot.right(), plot.bottom())], Stroke::new(1.0, p.card_border));
            for (i, (d, g, s)) in days.iter().enumerate() {
                let x0 = plot.left() + i as f32 * slot;
                let w = slot * 0.36;
                for (j, (v, c)) in [(*g, MINT), (*s, p.bad)].into_iter().enumerate() {
                    let bh = (v as f32 / max * (h - 6.0)).max(if v > 0 { 3.0 } else { 0.0 });
                    let r = egui::Rect::from_min_max(pos2(x0 + slot * 0.12 + j as f32 * w, plot.bottom() - bh), pos2(x0 + slot * 0.12 + (j as f32 + 1.0) * w - 1.0, plot.bottom()));
                    pt.rect_filled(r, CornerRadius::same(2), c.gamma_multiply(if i + 1 == days.len() { 1.0 } else { 0.75 }));
                }
                if i % 3 == 0 || i + 1 == days.len() {
                    pt.text(pos2(x0 + slot / 2.0, plot.bottom() + 8.0), Align2::CENTER_CENTER, d.format("%d.%m").to_string(), FontId::proportional(9.0), p.weak);
                }
                let hit = egui::Rect::from_min_max(pos2(x0, plot.top()), pos2(x0 + slot, plot.bottom()));
                ui.interact(hit, ui.make_persistent_id(("hist_bar", i)), Sense::hover()).on_hover_text(format!("{}: +{} / -{}", d.format("%d.%m.%Y"), n(*g), n(*s)));
            }
        });
        ui.add_space(8.0);

        // ---- table
        card(ui, &p, |ui| {
            if active.is_empty() {
                ui.label(RichText::new(t(lang, K::NoData)).color(p.weak));
                return;
            }
            egui::Grid::new("hist").striped(true).num_columns(5).spacing([22.0, 6.0]).show(ui, |ui| {
                for h in [K::Day, K::Gained, K::Spent, K::Net] {
                    ui.label(RichText::new(t(lang, h)).color(p.weak).small());
                }
                ui.label(RichText::new(t(lang, K::DashFame)).color(p.weak).small());
                ui.end_row();
                for (d, g, s) in days.iter().rev().filter(|(_, g, s)| *g > 0 || *s > 0) {
                    ui.label(date_long(lang, *d));
                    ui.label(RichText::new(format!("+{}", n(*g))).color(MINT));
                    ui.label(RichText::new(format!("-{}", n(*s))).color(p.bad));
                    // net as a bar from the middle: right = profit, left = loss
                    let net_d = g - s;
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(90.0, 14.0), Sense::hover());
                        let mid = rect.center().x;
                        let half = (net_d.abs() as f32 / max_net as f32 * 44.0).max(if net_d != 0 { 2.0 } else { 0.0 });
                        let (a, b, col) = if net_d >= 0 { (mid, mid + half, p.good) } else { (mid - half, mid, p.bad) };
                        ui.painter().rect_filled(egui::Rect::from_min_max(pos2(rect.left(), rect.center().y - 1.0), pos2(rect.right(), rect.center().y + 1.0)), CornerRadius::ZERO, p.card_border);
                        ui.painter().rect_filled(egui::Rect::from_min_max(pos2(a, rect.top() + 2.0), pos2(b, rect.bottom() - 2.0)), CornerRadius::same(3), col);
                        ui.label(RichText::new(signed(net_d)).strong().color(col));
                    });
                    let f = fame_of(*d);
                    ui.label(if f > 0.0 { RichText::new(n(f.round() as i64)).color(GOLD) } else { RichText::new("-").color(p.weak) });
                    ui.end_row();
                }
            });
        });
    }
}
