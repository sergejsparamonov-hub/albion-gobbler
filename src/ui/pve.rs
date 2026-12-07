//! PvE tab: start a named run (dungeon, XP farm, Mists...), the program counts the loot you pick up,
//! estimates its value, and you log what you lost if you get ganked.

use super::*;
use super::dashboard::{hero, stat_tile, Icon, FIRE, GOLD, ROSE, SKY};
use crate::db::{PveRunRow, PVE_SILVER};
use crate::{items, prices};
use std::collections::HashMap;

fn dur(secs: i64) -> String {
    let s = secs.max(0);
    format!("{}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60)
}

/// One loot line of a run.
pub(super) struct Line {
    pub(super) name: String,
    pub(super) tier: String,
    pub(super) unique: Option<&'static str>,
    pub(super) qty: i64,
    pub(super) price: Option<i64>,
}

impl Line {
    pub(super) fn value(&self) -> i64 {
        self.qty * self.price.unwrap_or(0)
    }
}

pub(super) fn lines(lang: Lang, raw: &[(i64, i64, Option<i64>)], prices: &HashMap<String, i64>, frozen: bool) -> Vec<Line> {
    let mut v: Vec<Line> = raw
        .iter()
        .map(|&(index, qty, saved)| {
            if index == PVE_SILVER {
                return Line { name: t(lang, K::PveSilver).to_string(), tier: String::new(), unique: None, qty, price: Some(1) };
            }
            let item = items::lookup(index);
            let unique = item.map(|i| i.unique);
            let price = if frozen { saved } else { unique.and_then(|u| prices.get(u).copied()) };
            Line {
                name: item.map(|i| i.name(lang).to_string()).unwrap_or_else(|| format!("#{index}")),
                tier: item.map(|i| i.tier()).unwrap_or_default(),
                unique,
                qty,
                price,
            }
        })
        .collect();
    v.sort_by_key(|l| std::cmp::Reverse(l.value()));
    v
}

impl App {
    /// Picks up the result of a running price update.
    pub(super) fn poll_prices(&mut self, lang: Lang) {
        let done = self.price_job.lock().ok().and_then(|mut j| j.take());
        if let Some(res) = done {
            self.note = Some(match res {
                Ok(map) => {
                    let n = map.len();
                    let r = self.tr().db().set_auto_prices(&map, Local::now().timestamp());
                    match r {
                        Ok(()) => {
                            log::info(format!("Prices updated: {n} items"));
                            format!("{}: {n}", t(lang, K::PricesUpdated))
                        }
                        Err(e) => format!("{}: {e}", t(lang, K::PricesFailed)),
                    }
                }
                Err(e) => {
                    log::error(format!("Price update failed: {e}"));
                    format!("{}: {e}", t(lang, K::PricesFailed))
                }
            });
        }
    }

    pub(super) fn start_price_update(&mut self, ctx: &egui::Context, names: Vec<String>) {
        if names.is_empty() || self.price_busy.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        let region = self.capture.server.lock().ok().and_then(|s| s.clone()).map(|(r, _)| r);
        let host = prices::host(region.as_deref());
        let (job, busy, ctx) = (self.price_job.clone(), self.price_busy.clone(), ctx.clone());
        std::thread::spawn(move || {
            let res = prices::fetch(host, &names);
            if let Ok(mut j) = job.lock() {
                *j = Some(res);
            }
            busy.store(false, std::sync::atomic::Ordering::SeqCst);
            ctx.request_repaint();
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn loot_table(&self, ui: &mut egui::Ui, p: Palette, lang: Lang, id: &str, ls: &[Line], editable: bool, edits: &mut Vec<(String, i64)>) {
        egui::Grid::new(id).striped(true).num_columns(5).spacing([16.0, 6.0]).show(ui, |ui| {
            for h in [K::Item, K::Tier, K::Quantity, K::Price, K::SubTotal] {
                ui.label(RichText::new(t(lang, h)).color(p.weak).small());
            }
            ui.end_row();
            for l in ls {
                ui.label(&l.name);
                ui.label(RichText::new(&l.tier).color(p.accent));
                ui.label(format!("x {}", n(l.qty)));
                match (editable, l.unique) {
                    (true, Some(u)) => {
                        let mut v = l.price.unwrap_or(0);
                        if ui.add(egui::DragValue::new(&mut v).range(0..=1_000_000_000i64).speed(10.0).custom_formatter(|x, _| if x == 0.0 { t(lang, K::NoPrice).to_string() } else { n(x as i64) })).changed() {
                            edits.push((u.to_string(), v));
                        }
                    }
                    _ => {
                        ui.label(match l.price {
                            Some(v) => n(v),
                            None => t(lang, K::NoPrice).to_string(),
                        });
                    }
                }
                ui.label(RichText::new(n(l.value())).strong().color(if l.price.is_some() { p.text } else { p.weak }));
                ui.end_row();
            }
        });
    }

    pub(super) fn pve(&mut self, ui: &mut egui::Ui, p: Palette, lang: Lang) {
        let ctx = ui.ctx().clone();
        self.poll_prices(lang);
        let now = Local::now().timestamp();
        let (active, finished, price_map) = {
            let tr = self.tr();
            (tr.db().active_pve().ok().flatten(), tr.db().finished_pve(50).unwrap_or_default(), tr.db().prices().unwrap_or_default())
        };
        let mut edits: Vec<(String, i64)> = Vec::new();
        let mut start: Option<String> = None;
        let mut stop = false;
        let mut save_loss: Option<(i64, i64, String)> = None;
        let mut update_prices = false;
        let mut delete: Option<i64> = None;

        // ---------- control card ----------
        hero(ui, &p, Icon::Sword, FIRE, t(lang, K::Pve), t(lang, K::PveIntro));
        let runs_total: i64 = finished.iter().filter_map(|r| r.total).sum();
        let runs_died = finished.iter().filter(|r| r.died).count();
        ui.columns(3, |c| {
            stat_tile(&mut c[0], &p, Icon::Flag, SKY, t(lang, K::RunsHistory), finished.len().to_string(), String::new(), if finished.is_empty() { 0.0 } else { 1.0 });
            stat_tile(&mut c[1], &p, Icon::Coin, GOLD, t(lang, K::NetResult), signed(runs_total), String::new(), if runs_total > 0 { 1.0 } else { 0.0 });
            stat_tile(&mut c[2], &p, Icon::Skull, ROSE, t(lang, K::Died), runs_died.to_string(), String::new(), runs_died as f32 / finished.len().max(1) as f32);
        });
        card(ui, &p, |ui| {
            match &active {
                None => {
                    ui.horizontal(|ui| {
                        ui.label(t(lang, K::RunName));
                        let w = (ui.available_width() - 150.0).max(100.0);
                        let r = ui.add(egui::TextEdit::singleline(&mut self.pve_name).hint_text(t(lang, K::RunNameHint)).desired_width(w));
                        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let ok = !self.pve_name.trim().is_empty();
                        let b = egui::Button::new(RichText::new(format!("\u{25B6} {}", t(lang, K::RunStart))).strong().color(p.accent_text)).fill(p.accent);
                        if (ui.add_enabled(ok, b).clicked() || (enter && ok)) && ok {
                            start = Some(self.pve_name.trim().to_string());
                        }
                    });
                }
                Some(run) => {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&run.name).strong().size(18.0).color(p.accent));
                        ui.label(RichText::new(format!("{} {}", t(lang, K::Elapsed), dur(now - run.start_ts))).color(p.weak));
                        if run.died {
                            ui.label(RichText::new(format!("\u{2020} {}", t(lang, K::Died))).color(p.bad).strong());
                        }
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new(RichText::new(t(lang, K::Ganked)).strong().color(p.text)).fill(p.card_border)).clicked() {
                            self.pve_loss_open = !self.pve_loss_open;
                            self.pve_loss_loot = run.loss_loot;
                            self.pve_loss_gear = run.loss_gear;
                            self.pve_loss_note = run.note.clone();
                        }
                        let b = egui::Button::new(RichText::new(format!("\u{25A0} {}", t(lang, K::RunStop))).strong().color(p.accent_text)).fill(p.accent);
                        if ui.add(b).clicked() {
                            stop = true;
                        }
                    });
                }
            }
        });

        // ---------- loss form ----------
        if let Some(run) = &active
            && run.died && !self.pve_loss_open && run.loss_loot == 0 && run.loss_gear == 0 {
                ui.add_space(6.0);
                card(ui, &p, |ui| {
                    ui.label(RichText::new(t(lang, K::DeathDetected)).strong().color(p.bad));
                    if ui.button(t(lang, K::Ganked)).clicked() {
                        self.pve_loss_open = true;
                    }
                });
            }

        // ---------- live loot of the active run ----------
        if let Some(run) = &active {
            let raw = self.tr().db().pve_items(run.id).unwrap_or_default();
            let ls = lines(lang, &raw, &price_map, false);
            let value: i64 = ls.iter().map(Line::value).sum();
            let unknown = ls.iter().filter(|l| l.price.is_none()).count();

            if self.pve_loss_open {
                ui.add_space(8.0);
                card(ui, &p, |ui| {
                    ui.label(RichText::new(t(lang, K::LossTitle)).strong().color(p.bad));
                    ui.add_space(4.0);
                    egui::Grid::new("loss").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
                        ui.label(t(lang, K::LossLoot));
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut self.pve_loss_loot).range(0..=1_000_000_000_000i64).speed(1000.0).custom_formatter(|x, _| n(x as i64)));
                            if ui.small_button(format!("= {}", n(value))).clicked() {
                                self.pve_loss_loot = value;
                            }
                        });
                        ui.end_row();
                        ui.label(t(lang, K::LossGear));
                        ui.add(egui::DragValue::new(&mut self.pve_loss_gear).range(0..=1_000_000_000_000i64).speed(1000.0).custom_formatter(|x, _| n(x as i64)));
                        ui.end_row();
                        ui.label(t(lang, K::Note));
                        ui.add(egui::TextEdit::singleline(&mut self.pve_loss_note).desired_width(260.0));
                        ui.end_row();
                    });
                    ui.add_space(4.0);
                    if ui.button(t(lang, K::LossSave)).clicked() {
                        save_loss = Some((self.pve_loss_loot, self.pve_loss_gear, self.pve_loss_note.trim().to_string()));
                    }
                });
            }

            ui.add_space(8.0);
            card(ui, &p, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t(lang, K::LootValue)).strong());
                    ui.label(RichText::new(n(value)).strong().size(20.0).color(p.good));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let busy = self.price_busy.load(Ordering::SeqCst);
                        if ui.add_enabled(!busy && !ls.is_empty(), egui::Button::new(if busy { t(lang, K::PricesWorking) } else { t(lang, K::UpdatePrices) })).clicked() {
                            update_prices = true;
                        }
                    });
                });
                if unknown > 0 {
                    ui.label(RichText::new(format!("{unknown} x {}", t(lang, K::NoPrice))).small().color(p.weak));
                }
                ui.label(RichText::new(t(lang, K::PvePriceHint)).small().color(p.weak));
                ui.add_space(6.0);
                if ls.is_empty() {
                    ui.label(RichText::new(t(lang, K::NoData)).color(p.weak));
                } else {
                    self.loot_table(ui, p, lang, "live", &ls, true, &mut edits);
                }
                if let Some(note) = &self.note {
                    ui.add_space(4.0);
                    ui.label(RichText::new(note).small().color(p.accent));
                }
            });
            if update_prices {
                let names = ls.iter().filter_map(|l| l.unique.map(str::to_string)).collect();
                self.start_price_update(&ctx, names);
            }
        }

        // ---------- finished runs ----------
        ui.add_space(8.0);
        card(ui, &p, |ui| {
            ui.label(RichText::new(t(lang, K::RunsHistory)).strong());
            ui.add_space(4.0);
            if finished.is_empty() {
                ui.label(RichText::new(t(lang, K::NoData)).color(p.weak));
                return;
            }
            egui::Grid::new("pve_hist").striped(true).num_columns(6).spacing([14.0, 6.0]).show(ui, |ui| {
                for h in [K::Day, K::RunName, K::Duration, K::SubTotal, K::Lost, K::NetResult] {
                    ui.label(RichText::new(t(lang, h)).color(p.weak).small());
                }
                ui.end_row();
                for r in &finished {
                    let when = chrono::DateTime::<chrono::Utc>::from_timestamp(r.start_ts, 0).unwrap_or_default().with_timezone(&Local);
                    let sel = self.pve_selected == Some(r.id);
                    if ui.selectable_label(sel, when.format("%d.%m %H:%M").to_string()).clicked() {
                        self.pve_selected = if sel { None } else { Some(r.id) };
                    }
                    ui.label(format!("{}{}", r.name, if r.died { " \u{2020}" } else { "" }));
                    ui.label(dur(r.end_ts.unwrap_or(r.start_ts) - r.start_ts));
                    ui.label(n(r.total.unwrap_or(0)));
                    ui.label(RichText::new(n(r.loss_loot + r.loss_gear)).color(if r.loss_loot + r.loss_gear > 0 { p.bad } else { p.weak }));
                    let net = r.total.unwrap_or(0) - r.loss_loot - r.loss_gear;
                    ui.label(RichText::new(signed(net)).strong().color(if net >= 0 { p.good } else { p.bad }));
                    ui.end_row();
                }
            });
        });

        // ---------- details of the selected finished run ----------
        if let Some(run) = self.pve_selected.and_then(|id| finished.iter().find(|r| r.id == id)) {
            let (raw, silver_net) = {
                let tr = self.tr();
                (tr.db().pve_items(run.id).unwrap_or_default(), tr.db().silver_net(run.start_ts, run.end_ts.unwrap_or(run.start_ts)).unwrap_or(0))
            };
            let ls = lines(lang, &raw, &price_map, true);
            ui.add_space(8.0);
            card(ui, &p, |ui| {
                self.run_summary(ui, p, lang, run, silver_net);
                ui.add_space(6.0);
                if ls.is_empty() {
                    ui.label(RichText::new(t(lang, K::NoData)).color(p.weak));
                } else {
                    let mut unused = Vec::new();
                    self.loot_table(ui, p, lang, "detail", &ls, false, &mut unused);
                }
                ui.add_space(6.0);
                if ui.button(t(lang, K::Delete)).clicked() {
                    delete = Some(run.id);
                }
            });
        }

        // ---------- apply the clicks (after all UI borrows) ----------
        if !edits.is_empty() || start.is_some() || stop || save_loss.is_some() || delete.is_some() {
            let mut tr = self.tracker.lock().unwrap_or_else(|e| e.into_inner());
            for (unique, v) in &edits {
                let _ = tr.db().set_manual_price(unique, *v, now);
            }
            if let Some(name) = &start {
                tr.start_pve(name, now);
            }
            if let (Some((loot, gear, note)), Some(run)) = (&save_loss, &active) {
                let _ = tr.db().set_pve_loss(run.id, *loot, *gear, note);
            }
            if stop
                && let Some(run) = &active {
                    let raw = tr.db().pve_items(run.id).unwrap_or_default();
                    let map: HashMap<i64, i64> = raw.iter().filter_map(|(i, _, _)| items::lookup(*i).and_then(|it| price_map.get(it.unique)).map(|p| (*i, *p))).collect();
                    tr.stop_pve(now, &map);
                    self.pve_selected = Some(run.id);
                }
            if let Some(id) = delete {
                let _ = tr.db().delete_pve(id);
            }
            drop(tr);
            if start.is_some() {
                self.pve_name.clear();
                self.note = None;
            }
            if save_loss.is_some() || stop {
                self.pve_loss_open = false;
            }
            if delete.is_some() {
                self.pve_selected = None;
            }
        }
    }

    fn run_summary(&self, ui: &mut egui::Ui, p: Palette, lang: Lang, run: &PveRunRow, silver_net: i64) {
        let value = run.total.unwrap_or(0);
        let lost = run.loss_loot + run.loss_gear;
        let net = value - lost;
        let secs = run.end_ts.unwrap_or(run.start_ts) - run.start_ts;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(&run.name).strong().size(16.0).color(p.accent));
            ui.label(RichText::new(format!("{}: {}", t(lang, K::Duration), dur(secs))).color(p.weak));
            if run.died {
                ui.label(RichText::new(format!("\u{2020} {}", t(lang, K::Died))).color(p.bad));
            }
        });
        ui.label(format!("{}: {}", t(lang, K::LootValue), n(value)));
        if lost > 0 {
            ui.label(RichText::new(format!("{}: -{}", t(lang, K::Lost), n(lost))).color(p.bad));
        }
        ui.label(RichText::new(format!("{}: {}", t(lang, K::NetResult), signed(net))).strong().color(if net >= 0 { p.good } else { p.bad }));
        if secs >= 60 {
            let per_h = net * 3600 / secs;
            ui.label(RichText::new(format!("\u{2248} {} {}", signed(per_h), t(lang, K::PerHour))).color(p.weak));
        }
        ui.label(RichText::new(format!("{}: {}", t(lang, K::SilverChange), signed(silver_net))).small().color(p.weak));
        if !run.note.is_empty() {
            ui.label(RichText::new(&run.note).small().color(p.weak));
        }
    }
}
