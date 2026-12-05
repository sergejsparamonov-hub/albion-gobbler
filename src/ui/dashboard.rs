//! Dashboard tab: today's fame, silver, re-spec points, might, favor, faction points and play time,
//! each with a per-hour rate, plus a table of the last days to compare with.

use super::*;
use std::collections::HashMap;

const FACTIONS: [&str; 6] = ["Martlock", "Lymhurst", "Bridgewatch", "Fort Sterling", "Thetford", "Caerleon"];

fn dur(secs: i64) -> String {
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

fn tile(ui: &mut egui::Ui, p: &Palette, label: &str, value: String, rate: String, color: Color32) {
    card(ui, p, |ui| {
        ui.label(RichText::new(label).small().color(p.weak));
        ui.label(RichText::new(value).size(26.0).strong().color(color));
        ui.label(RichText::new(rate).small().color(p.weak));
    });
}

impl App {
    /// Seconds of play on a day: every login session that overlaps it, up to now for the running one.
    fn active_secs(&self, day: chrono::NaiveDate) -> i64 {
        let now = Local::now().timestamp();
        let tr = self.tr();
        let last = tr.last_packet();
        let (a, b) = crate::db::day_bounds(day);
        tr.db()
            .day_session_spans(day)
            .unwrap_or_default()
            .into_iter()
            .map(|(start, end)| {
                // the running session counts up to now while packets still arrive, else up to the last packet
                let end = end.unwrap_or(if now - last < 120 { now } else { last.max(start) });
                end.min(b) - start.max(a)
            })
            .filter(|s| *s > 0)
            .sum()
    }

    pub(super) fn dashboard(&mut self, ui: &mut egui::Ui, p: Palette, lang: Lang) {
        let today = Local::now().date_naive();
        let (stats, (gained, spent), days) = {
            let tr = self.tr();
            (tr.db().day_stats(today).unwrap_or_default(), tr.db().day_totals(today).unwrap_or((0, 0)), tr.db().stat_days(14).unwrap_or_default())
        };
        let secs = self.active_secs(today);
        let net = gained - spent;
        let fame = kind_sum(&stats, "fame");
        let respec = kind_sum(&stats, "respec");
        let might = kind_sum(&stats, "might");
        let favor = kind_sum(&stats, "favor");
        let faction = faction_sum(&stats);

        ui.label(RichText::new(t(lang, K::DashIntro)).small().color(p.weak));
        ui.add_space(6.0);
        ui.columns(3, |c| {
            tile(&mut c[0], &p, t(lang, K::DashFame), n(fame.round() as i64), per_hour(fame, secs), p.text);
            tile(&mut c[1], &p, t(lang, K::DashReSpec), n(respec.round() as i64), per_hour(respec, secs), p.text);
            tile(&mut c[2], &p, t(lang, K::Net), signed(net), per_hour(net as f64, secs), if net >= 0 { p.good } else { p.bad });
        });
        ui.columns(3, |c| {
            tile(&mut c[0], &p, t(lang, K::DashMight), n(might.round() as i64), per_hour(might, secs), p.text);
            tile(&mut c[1], &p, t(lang, K::DashFavor), n(favor.round() as i64), per_hour(favor, secs), p.text);
            tile(&mut c[2], &p, t(lang, K::DashSession), dur(secs), format!("+{} / -{}", n(gained), n(spent)), p.accent);
        });
        card(ui, &p, |ui| {
            ui.label(RichText::new(t(lang, K::DashFaction)).small().color(p.weak));
            ui.horizontal(|ui| {
                ui.label(RichText::new(n(faction.round() as i64)).size(26.0).strong());
                ui.label(RichText::new(per_hour(faction, secs)).small().color(p.weak));
            });
            let parts: Vec<String> = FACTIONS
                .iter()
                .enumerate()
                .filter_map(|(i, name)| {
                    let v = kind_sum(&stats, &format!("faction{}", i + 1));
                    (v != 0.0).then(|| format!("{name}: {}", n(v.round() as i64)))
                })
                .collect();
            if !parts.is_empty() {
                ui.label(RichText::new(parts.join("   ")).small().color(p.weak));
            }
        });

        // last days
        ui.add_space(8.0);
        card(ui, &p, |ui| {
            ui.label(RichText::new(t(lang, K::DashDays)).strong());
            egui::Grid::new("dash_days").striped(true).num_columns(8).spacing([14.0, 4.0]).show(ui, |ui| {
                for h in [K::Day, K::DashFame, K::DashReSpec, K::Net, K::DashMight, K::DashFavor, K::DashFaction, K::DashSession] {
                    ui.label(RichText::new(t(lang, h)).small().color(p.weak));
                }
                ui.end_row();
                let mut shown = 0;
                for day_i in 0..14 {
                    let d = today - chrono::Duration::days(day_i);
                    let m = days.get(&d).cloned().unwrap_or_default();
                    let (g, s) = self.tr().db().day_totals(d).unwrap_or((0, 0));
                    let secs = if d == today { secs } else { self.active_secs(d) };
                    if m.is_empty() && g == 0 && s == 0 && secs == 0 {
                        continue;
                    }
                    shown += 1;
                    ui.label(date_long(lang, d));
                    ui.label(n(kind_sum(&m, "fame").round() as i64));
                    ui.label(n(kind_sum(&m, "respec").round() as i64));
                    ui.label(RichText::new(signed(g - s)).color(if g >= s { p.good } else { p.bad }));
                    ui.label(n(kind_sum(&m, "might").round() as i64));
                    ui.label(n(kind_sum(&m, "favor").round() as i64));
                    ui.label(n(faction_sum(&m).round() as i64));
                    ui.label(dur(secs));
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
