//! Loot tab: everything you picked up, harvested or fished today (not only inside a PvE run), valued.

use super::pve::{lines, Line};
use super::*;

impl App {
    /// Looks up market prices by itself for items that have none yet (once per item per run of the program).
    pub(super) fn auto_prices(&mut self, ctx: &egui::Context, ls: &[Line]) {
        let missing: Vec<String> = ls.iter().filter(|l| l.price.is_none()).filter_map(|l| l.unique).map(str::to_string).filter(|u| !self.fish_priced.contains(u)).collect();
        if !missing.is_empty() && !self.price_busy.load(Ordering::SeqCst) {
            self.fish_priced.extend(missing.iter().cloned());
            self.start_price_update(ctx, missing);
        }
    }

    pub(super) fn loot_tab(&mut self, ui: &mut egui::Ui, p: Palette, lang: Lang) {
        let ctx = ui.ctx().clone();
        self.poll_prices(lang);
        let today = Local::now().date_naive();
        let (raw, days, price_map) = {
            let tr = self.tr();
            (tr.db().day_loot(today).unwrap_or_default(), tr.db().loot_days(14).unwrap_or_default(), tr.db().prices().unwrap_or_default())
        };
        let raw3: Vec<(i64, i64, Option<i64>)> = raw.iter().map(|&(i, q)| (i, q, None)).collect();
        let ls = lines(lang, &raw3, &price_map, false);
        let value: i64 = ls.iter().map(Line::value).sum();
        let count: i64 = ls.iter().map(|l| l.qty).sum();
        self.auto_prices(&ctx, &ls);
        let mut edits: Vec<(String, i64)> = Vec::new();

        card(ui, &p, |ui| {
            ui.label(RichText::new(t(lang, K::Loot)).strong().size(16.0));
            ui.label(RichText::new(t(lang, K::LootIntro)).small().color(p.weak));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(t(lang, K::LootToday)).strong());
                ui.label(RichText::new(n(count)).strong().size(22.0).color(p.good));
                ui.add_space(12.0);
                ui.label(RichText::new(t(lang, K::SubTotal)).strong());
                ui.label(RichText::new(n(value)).strong().size(22.0).color(p.accent));
            });
            ui.label(RichText::new(t(lang, K::PvePriceHint)).small().color(p.weak));
            ui.add_space(6.0);
            if ls.is_empty() {
                ui.label(RichText::new(t(lang, K::NoData)).color(p.weak));
            } else {
                self.loot_table(ui, p, lang, "loot_today", &ls, true, &mut edits);
            }
            if let Some(note) = &self.note {
                ui.label(RichText::new(note).small().color(p.accent));
            }
        });

        if !days.is_empty() {
            ui.add_space(8.0);
            card(ui, &p, |ui| {
                ui.label(RichText::new(t(lang, K::LootDays)).strong());
                egui::Grid::new("loot_days").striped(true).num_columns(2).spacing([20.0, 4.0]).show(ui, |ui| {
                    for (d, q) in &days {
                        ui.label(date_long(lang, *d));
                        ui.label(RichText::new(n(*q)).strong());
                        ui.end_row();
                    }
                });
            });
        }
        if !edits.is_empty() {
            let now = Local::now().timestamp();
            let tr = self.tr();
            for (u, v) in &edits {
                let _ = tr.db().set_manual_price(u, *v, now);
            }
        }
    }
}
