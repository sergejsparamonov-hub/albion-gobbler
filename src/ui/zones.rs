//! Zones tab: every zone you visited today with the time spent and what you earned there,
//! and a ranking of today's zones per hour.

use super::*;
use crate::{items, routes};
use std::collections::HashMap;

fn dur(secs: i64) -> String {
    let s = secs.max(0);
    format!("{}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
}

/// Totals of one zone: seconds, silver, fame, loot value.
type Agg = (i64, i64, f64, i64);

struct Visit {
    start: i64,
    zone: String,
    secs: i64,
    silver: i64,
    fame: f64,
    loot: i64,
}

impl App {
    pub(super) fn zones_tab(&mut self, ui: &mut egui::Ui, p: Palette, lang: Lang) {
        let now = Local::now().timestamp();
        let today = Local::now().date_naive();
        let visits: Vec<Visit> = {
            let tr = self.tr();
            let db = tr.db();
            let raw = db.zone_visits(today).unwrap_or_default();
            let prices = db.prices().unwrap_or_default();
            raw.iter()
                .enumerate()
                .map(|(i, (start, zone))| {
                    let end = raw.get(i + 1).map(|v| v.0).unwrap_or(now).max(*start);
                    let (silver, fame) = db.range_stats(*start, end + 1).unwrap_or((0, 0.0));
                    let loot: i64 = db
                        .range_loot(*start, end + 1)
                        .unwrap_or_default()
                        .iter()
                        .map(|(item, q)| q * items::lookup(*item).and_then(|it| prices.get(it.unique)).copied().unwrap_or(0))
                        .sum();
                    Visit { start: *start, zone: zone.clone(), secs: end - start, silver, fame, loot }
                })
                .collect()
        };

        card(ui, &p, |ui| {
            ui.label(RichText::new(t(lang, K::Zones)).strong().size(16.0));
            ui.label(RichText::new(t(lang, K::ZonesIntro)).small().color(p.weak));
        });
        if visits.is_empty() {
            ui.add_space(8.0);
            ui.label(RichText::new(t(lang, K::NoData)).color(p.weak));
            return;
        }

        // ranking: totals per zone, best per hour first
        let mut by_zone: HashMap<&str, Agg> = HashMap::new();
        for v in &visits {
            let e = by_zone.entry(v.zone.as_str()).or_default();
            e.0 += v.secs;
            e.1 += v.silver;
            e.2 += v.fame;
            e.3 += v.loot;
        }
        let mut rank: Vec<(&str, Agg)> = by_zone.into_iter().filter(|(_, v)| v.0 >= 60).collect();
        rank.sort_by(|a, b| {
            let rate = |v: &Agg| (v.1 + v.3) as f64 / v.0.max(1) as f64;
            rate(&b.1).partial_cmp(&rate(&a.1)).unwrap_or(std::cmp::Ordering::Equal)
        });
        if !rank.is_empty() {
            ui.add_space(8.0);
            card(ui, &p, |ui| {
                ui.label(RichText::new(t(lang, K::ZonesBest)).strong());
                egui::Grid::new("zones_rank").striped(true).num_columns(5).spacing([16.0, 4.0]).show(ui, |ui| {
                    for h in [K::Zone, K::ZonesTime, K::ZonesSilverH, K::ZonesFameH, K::ZonesLootH] {
                        ui.label(RichText::new(t(lang, h)).small().color(p.weak));
                    }
                    ui.end_row();
                    for (zone, (secs, silver, fame, loot)) in rank.iter().take(8) {
                        let hours = *secs as f64 / 3600.0;
                        ui.label(routes::zone_label(zone));
                        ui.label(dur(*secs));
                        ui.label(RichText::new(signed((*silver as f64 / hours).round() as i64)).color(if *silver >= 0 { p.good } else { p.bad }));
                        ui.label(n((*fame / hours).round() as i64));
                        ui.label(n((*loot as f64 / hours).round() as i64));
                        ui.end_row();
                    }
                });
            });
        }

        ui.add_space(8.0);
        card(ui, &p, |ui| {
            ui.label(RichText::new(t(lang, K::ZonesVisits)).strong());
            egui::Grid::new("zones_visits").striped(true).num_columns(6).spacing([16.0, 4.0]).show(ui, |ui| {
                for h in [K::Time, K::Zone, K::ZonesTime, K::Net, K::DashFame, K::ZonesLoot] {
                    ui.label(RichText::new(t(lang, h)).small().color(p.weak));
                }
                ui.end_row();
                for v in visits.iter().rev() {
                    let time = chrono::DateTime::from_timestamp(v.start, 0).map(|d| d.with_timezone(&Local).format("%H:%M").to_string()).unwrap_or_default();
                    ui.label(RichText::new(time).color(p.weak));
                    ui.label(routes::zone_label(&v.zone));
                    ui.label(dur(v.secs));
                    ui.label(RichText::new(signed(v.silver)).color(if v.silver >= 0 { p.good } else { p.bad }));
                    ui.label(n(v.fame.round() as i64));
                    ui.label(n(v.loot));
                    ui.end_row();
                }
            });
        });
    }
}
