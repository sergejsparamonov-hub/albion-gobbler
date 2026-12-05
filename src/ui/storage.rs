//! Storage tab: what was in each bank tab / chest the last time you opened it, with the estimated value.

use super::pve::{lines, Line};
use super::*;
use crate::routes;

impl App {
    pub(super) fn storage_tab(&mut self, ui: &mut egui::Ui, p: Palette, lang: Lang) {
        let ctx = ui.ctx().clone();
        self.poll_prices(lang);
        let (vaults, price_map) = {
            let tr = self.tr();
            (tr.db().vaults().unwrap_or_default(), tr.db().prices().unwrap_or_default())
        };
        // lines for every container, to value them and to look up missing prices
        let mut all: Vec<Line> = Vec::new();
        let per: Vec<Vec<Line>> = vaults
            .iter()
            .map(|v| {
                let raw: Vec<(i64, i64, Option<i64>)> = v.items.iter().map(|&(i, q)| (i, q, None)).collect();
                lines(lang, &raw, &price_map, false)
            })
            .collect();
        let total: i64 = vaults.iter().zip(&per).filter(|(v, _)| !v.hidden).map(|(_, ls)| ls.iter().map(Line::value).sum::<i64>()).sum();
        for (v, ls) in vaults.iter().zip(&per) {
            if !v.hidden {
                all.extend(ls.iter().map(|l| Line { name: l.name.clone(), tier: l.tier.clone(), unique: l.unique, qty: l.qty, price: l.price }));
            }
        }
        self.auto_prices(&ctx, &all);

        let mut rename: Option<(String, String)> = None;
        let mut hide: Option<(String, bool)> = None;
        let mut delete: Option<String> = None;
        let mut edits: Vec<(String, i64)> = Vec::new();

        card(ui, &p, |ui| {
            ui.label(RichText::new(t(lang, K::Storage)).strong().size(16.0));
            ui.label(RichText::new(t(lang, K::StorageIntro)).small().color(p.weak));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(t(lang, K::StorageTotal)).strong());
                ui.label(RichText::new(n(total)).strong().size(22.0).color(p.accent));
            });
        });
        if vaults.is_empty() {
            ui.add_space(8.0);
            ui.label(RichText::new(t(lang, K::NoData)).color(p.weak));
        }
        for (v, ls) in vaults.iter().zip(&per) {
            ui.add_space(8.0);
            card(ui, &p, |ui| {
                let default_name = format!("{} ({})", routes::zone_label(&v.zone), &v.guid[..4.min(v.guid.len())]);
                ui.horizontal(|ui| {
                    let mut name = if v.name.is_empty() { default_name.clone() } else { v.name.clone() };
                    if ui.add(egui::TextEdit::singleline(&mut name).desired_width(220.0)).changed() {
                        rename = Some((v.guid.clone(), if name == default_name { String::new() } else { name }));
                    }
                    let value: i64 = ls.iter().map(Line::value).sum();
                    ui.label(RichText::new(n(value)).strong().color(p.accent));
                    let when = chrono::DateTime::from_timestamp(v.ts, 0).map(|d| d.with_timezone(&Local).format("%d.%m %H:%M").to_string()).unwrap_or_default();
                    ui.label(RichText::new(format!("{} - {}", routes::zone_label(&v.zone), when)).small().color(p.weak));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button(t(lang, K::Delete)).clicked() {
                            delete = Some(v.guid.clone());
                        }
                        if ui.small_button(if v.hidden { t(lang, K::StorageShow) } else { t(lang, K::StorageHide) }).clicked() {
                            hide = Some((v.guid.clone(), !v.hidden));
                        }
                    });
                });
                if !v.hidden {
                    egui::CollapsingHeader::new(format!("{} ({})", t(lang, K::Item), ls.len())).id_salt(&v.guid).show(ui, |ui| {
                        self.loot_table(ui, p, lang, &format!("vault_{}", v.guid), ls, true, &mut edits);
                    });
                }
            });
        }

        if rename.is_some() || hide.is_some() || delete.is_some() || !edits.is_empty() {
            let now = Local::now().timestamp();
            let tr = self.tr();
            if let Some((g, name)) = rename {
                let _ = tr.db().rename_vault(&g, &name);
            }
            if let Some((g, h)) = hide {
                let _ = tr.db().hide_vault(&g, h);
            }
            if let Some(g) = delete {
                let _ = tr.db().delete_vault(&g);
            }
            for (u, v) in &edits {
                let _ = tr.db().set_manual_price(u, *v, now);
            }
        }
    }
}
