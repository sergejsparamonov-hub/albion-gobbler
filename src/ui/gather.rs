//! Gathering tab: manual resource log and its export.

use super::*;
use super::dashboard::{hero, stat_tile, Icon, GOLD, MINT, SKY};

impl App {

    pub(super) fn export_gather(&mut self, fmt: ExportFormat, lang: Lang) {
        let path = self.data_dir.join(format!("albion-gobbler-gathering.{}", fmt.ext()));
        let res = self
            .tr()
            .db()
            .all_gathers()
            .map_err(std::io::Error::other)
            .and_then(|rows| export::write_gather(&path, fmt, &rows).map(|_| rows.len()));
        self.note = Some(match res {
            Ok(rows) => {
                log::info(format!("Exported {rows} gathering rows to {}", path.display()));
                format!("{}: {}", t(lang, K::Exported), path.display())
            }
            Err(e) => {
                log::error(format!("Gathering export failed: {e}"));
                format!("{}: {e}", t(lang, K::ExportFailed))
            }
        });
    }


    pub(super) fn add_gather(&mut self) {
        let (res, tier, ench) = (RESOURCES[self.settings.gather_res.clamp(0, 4) as usize].0, self.settings.gather_tier, self.settings.gather_ench);
        let now = Local::now().timestamp();
        let note = self.gather_note.trim().to_string();
        let tr = self.tr();
        match tr.db().add_gather(tr.session_id(), now, res, tier, ench, self.gather_qty.max(1), &note) {
            Ok(()) => log::info(format!("Gathered {} x {res} T{tier}.{ench}", self.gather_qty)),
            Err(e) => log::error(format!("Gathering save failed: {e}")),
        }
        drop(tr);
        self.gather_note.clear();
    }


    pub(super) fn gathering(&mut self, ui: &mut egui::Ui, p: Palette, lang: Lang) {
        let today = Local::now().date_naive();
        let mut to_delete: Option<i64> = None;
        let mut add = false;
        let mut undo = false;

        hero(ui, &p, Icon::Leaf, MINT, t(lang, K::Gathering), t(lang, K::GatherIntro));
        card(ui, &p, |ui| {
            ui.checkbox(&mut self.settings.auto_gather, t(lang, K::AutoGather));
            if self.settings.auto_gather && self.tr().user_object_id.is_none() {
                ui.label(RichText::new(t(lang, K::AutoHint)).small().color(p.weak));
            }
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                let ri = self.settings.gather_res.clamp(0, 4) as usize;
                egui::ComboBox::from_id_salt("g_res").selected_text(t(lang, RESOURCES[ri].1)).show_ui(ui, |ui| {
                    for (i, (_, k)) in RESOURCES.iter().enumerate() {
                        ui.selectable_value(&mut self.settings.gather_res, i as i64, t(lang, *k));
                    }
                });
                egui::ComboBox::from_id_salt("g_tier").selected_text(format!("T{}", self.settings.gather_tier)).show_ui(ui, |ui| {
                    for tr in 2..=8 {
                        ui.selectable_value(&mut self.settings.gather_tier, tr, format!("T{tr}"));
                    }
                });
                egui::ComboBox::from_id_salt("g_ench").selected_text(format!(".{}", self.settings.gather_ench)).show_ui(ui, |ui| {
                    for e in 0..=4 {
                        ui.selectable_value(&mut self.settings.gather_ench, e, format!(".{e}"));
                    }
                });
                ui.add(egui::DragValue::new(&mut self.gather_qty).range(1..=1_000_000).speed(1.0).prefix(format!("{}: ", t(lang, K::Quantity))));
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 190.0).max(80.0);
                let r = ui.add(egui::TextEdit::singleline(&mut self.gather_note).hint_text(t(lang, K::Note)).desired_width(w));
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.add(egui::Button::new(RichText::new(t(lang, K::Add)).strong().color(p.accent_text)).fill(p.accent)).clicked() || enter {
                    add = true;
                }
                if ui.button(t(lang, K::UndoLast)).clicked() {
                    undo = true;
                }
            });
        });

        if add {
            self.add_gather();
        }
        let (rows, totals, days) = {
            let tr = self.tr();
            if undo
                && let Some(first) = tr.db().day_gathers(today).ok().and_then(|r| r.first().map(|g| g.id)) {
                    let _ = tr.db().delete_gather(first);
                }
            (tr.db().day_gathers(today).unwrap_or_default(), tr.db().day_gather_totals(today).unwrap_or_default(), tr.db().last_gather_days(30).unwrap_or_default())
        };

        ui.add_space(8.0);
        let today_qty: i64 = totals.iter().map(|t| t.3).sum();
        let month_qty: i64 = days.iter().map(|d| d.1).sum();
        let best_day = days.iter().max_by_key(|d| d.1).filter(|d| d.1 > 0);
        let top = totals.iter().max_by_key(|t| t.3);
        ui.columns(3, |c| {
            stat_tile(&mut c[0], &p, Icon::Leaf, MINT, t(lang, K::GatherToday), n(today_qty), date_long(lang, today), if best_day.is_some_and(|d| d.1 > 0) { today_qty as f32 / best_day.map(|d| d.1).unwrap_or(1).max(1) as f32 } else { 0.0 });
            stat_tile(&mut c[1], &p, Icon::Calendar, SKY, t(lang, K::Last30), n(month_qty), best_day.map(|d| format!("{}: {} ({})", t(lang, K::BestDay), d.0.format("%d.%m"), n(d.1))).unwrap_or_else(|| "-".into()), 1.0);
            stat_tile(&mut c[2], &p, Icon::Star, GOLD, t(lang, K::Item), top.map(|t| res_label(lang, &t.0)).unwrap_or_else(|| "-".into()), top.map(|t| format!("T{}.{}  x {}", t.1, t.2, n(t.3))).unwrap_or_default(), if today_qty > 0 { top.map(|t| t.3 as f32 / today_qty as f32).unwrap_or(0.0) } else { 0.0 });
        });
        card(ui, &p, |ui| {
            ui.label(RichText::new(t(lang, K::GatherTotals)).strong());
            ui.add_space(4.0);
            if totals.is_empty() {
                ui.label(RichText::new(t(lang, K::NoData)).color(p.weak));
                return;
            }
            egui::Grid::new("gtotals").striped(true).num_columns(3).spacing([24.0, 6.0]).show(ui, |ui| {
                for (res, tier, ench, qty) in &totals {
                    ui.label(res_label(lang, res));
                    ui.label(RichText::new(format!("T{tier}.{ench}")).color(p.accent).strong());
                    ui.label(RichText::new(format!("x {}", n(*qty))).strong());
                    ui.end_row();
                }
            });
        });
        ui.add_space(8.0);

        card(ui, &p, |ui| {
            ui.label(RichText::new(t(lang, K::GatherToday)).strong());
            ui.add_space(4.0);
            if rows.is_empty() {
                ui.label(RichText::new(t(lang, K::NoData)).color(p.weak));
                return;
            }
            egui::ScrollArea::vertical().id_salt("glist").max_height(self.settings.changes_h).auto_shrink([false, true]).show(ui, |ui| {
                egui::Grid::new("gentries").striped(true).num_columns(7).spacing([16.0, 6.0]).show(ui, |ui| {
                    for g in &rows {
                        ui.label(RichText::new(g.time.format("%H:%M").to_string()).color(p.weak));
                        ui.label(&g.character);
                        ui.label(res_label(lang, &g.resource));
                        ui.label(RichText::new(format!("T{}.{}", g.tier, g.enchant)).color(p.accent));
                        ui.label(RichText::new(format!("x {}", n(g.quantity))).strong());
                        if g.note == crate::db::AUTO_NOTE {
                            ui.label(RichText::new(t(lang, K::AutoMark)).color(p.accent).small());
                        } else {
                            ui.label(RichText::new(&g.note).color(p.weak).small());
                        }
                        if ui.small_button("\u{00D7}").clicked() {
                            to_delete = Some(g.id);
                        }
                        ui.end_row();
                    }
                });
            });
            grip(ui, &p, &mut self.settings.changes_h, 50.0, 600.0, true);
        });
        if let Some(id) = to_delete {
            let _ = self.tr().db().delete_gather(id);
        }
        ui.add_space(8.0);

        card(ui, &p, |ui| {
            ui.label(RichText::new(t(lang, K::Last30)).strong());
            ui.add_space(4.0);
            let shown: Vec<_> = days.iter().rev().filter(|(_, q)| *q > 0).collect();
            if shown.is_empty() {
                ui.label(RichText::new(t(lang, K::NoData)).color(p.weak));
                return;
            }
            // one collapsible block per day: total in the title, the resources of that day inside
            for (d, q) in shown {
                let per_day = self.tr().db().day_gather_totals(*d).unwrap_or_default();
                let title = format!("{}   -   x {}", d.format("%d.%m.%Y"), n(*q));
                egui::CollapsingHeader::new(RichText::new(title).strong()).id_salt(format!("gday_{d}")).show(ui, |ui| {
                    egui::Grid::new(format!("gdayg_{d}")).striped(true).num_columns(3).spacing([24.0, 4.0]).show(ui, |ui| {
                        for (res, tier, ench, qty) in &per_day {
                            ui.label(res_label(lang, res));
                            ui.label(RichText::new(format!("T{tier}.{ench}")).color(p.accent).strong());
                            ui.label(RichText::new(format!("x {}", n(*qty))).strong());
                            ui.end_row();
                        }
                    });
                });
            }
        });
    }
}
