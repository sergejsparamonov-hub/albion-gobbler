//! Fishing tab: every catch is recorded automatically (fish, amount) and valued with the item prices.

use super::pve::{lines, Line};
use super::*;
use super::dashboard::{hero, stat_tile, Icon, GOLD, ROSE, SKY};
use crate::items;

impl App {
    /// Small always-on-top window in the corner of the screen, shown while the Fishing tab is open.
    pub(super) fn fish_overlay_window(&mut self, ctx: &egui::Context, lang: Lang) {
        if self.tab != Tab::Fishing || !self.fish_overlay {
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
        let today = Local::now().date_naive();
        let (raw, lost, recent, price_map) = {
            let tr = self.tr();
            let db = tr.db();
            (db.day_fish(today).unwrap_or_default(), db.day_fish_lost(today).unwrap_or(0), db.recent_fish(today, 6).unwrap_or_default(), db.prices().unwrap_or_default())
        };
        let caught: i64 = raw.iter().map(|&(_, q)| q).sum();
        let price_of = |item: i64| items::lookup(item).and_then(|i| price_map.get(i.unique)).copied();
        let rows: Vec<(String, String, String)> = recent
            .iter()
            .map(|&(ts, item, qty)| {
                let time = chrono::DateTime::from_timestamp(ts, 0).map(|d| d.with_timezone(&Local).format("%H:%M").to_string()).unwrap_or_default();
                if item < 0 {
                    (time, t(lang, K::FishLost).to_string(), String::new())
                } else {
                    let name = items::lookup(item).map(|i| i.name(lang).to_string()).unwrap_or_else(|| format!("#{item}"));
                    let price = price_of(item).map(|p| n(p * qty)).unwrap_or_else(|| "-".into());
                    (time, format!("{name}  x {}", n(qty)), price)
                }
            })
            .collect();
        let p = self.pal;
        let ppp = ctx.input(|i| i.viewport().native_pixels_per_point).unwrap_or(1.0).max(0.5);
        let screen_w = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetSystemMetrics(windows_sys::Win32::UI::WindowsAndMessaging::SM_CXSCREEN) } as f32;
        let (w, h) = (330.0, 215.0);
        let builder = egui::ViewportBuilder::default()
            .with_title("Albion Gobbler - fishing")
            .with_inner_size([w, h])
            .with_position([(screen_w / ppp - w - 24.0).max(0.0), 24.0])
            .with_always_on_top()
            .with_decorations(false)
            .with_resizable(false)
            .with_taskbar(false);
        let mut close = false;
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("fish_overlay"), builder, |ui, _| {
            if ui.input(|i| i.viewport().close_requested()) {
                close = true;
            }
            let bg = Color32::from_rgb(p.bg.r(), p.bg.g(), p.bg.b());
            egui::CentralPanel::default().frame(egui::Frame::new().fill(bg).stroke(Stroke::new(2.0, p.accent)).inner_margin(Margin::same(10))).show(ui, |ui| {
                // drag the window by pressing anywhere on it
                if ui.input(|i| i.pointer.primary_pressed()) {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t(lang, K::FishCaught)).color(p.weak));
                    ui.label(RichText::new(n(caught)).strong().size(30.0).color(p.good));
                    ui.add_space(14.0);
                    ui.label(RichText::new(t(lang, K::FishLost)).color(p.weak));
                    ui.label(RichText::new(n(lost)).strong().size(30.0).color(p.bad));
                });
                ui.add_space(4.0);
                if rows.is_empty() {
                    ui.label(RichText::new(t(lang, K::NoData)).color(p.weak));
                }
                egui::Grid::new("fish_ov").num_columns(3).spacing([10.0, 3.0]).show(ui, |ui| {
                    for (time, what, price) in &rows {
                        ui.label(RichText::new(time).small().color(p.weak));
                        ui.label(RichText::new(what).color(p.text));
                        ui.label(RichText::new(price).color(p.accent));
                        ui.end_row();
                    }
                });
            });
        });
        if close {
            self.fish_overlay = false;
        }
    }

    pub(super) fn fishing(&mut self, ui: &mut egui::Ui, p: Palette, lang: Lang) {
        let ctx = ui.ctx().clone();
        self.poll_prices(lang);
        let today = Local::now().date_naive();
        let (raw, lost, recent, price_map, (gained, spent)) = {
            let tr = self.tr();
            let db = tr.db();
            (
                db.day_fish(today).unwrap_or_default(),
                db.day_fish_lost(today).unwrap_or(0),
                db.recent_fish(today, 15).unwrap_or_default(),
                db.prices().unwrap_or_default(),
                db.day_totals(today).unwrap_or((0, 0)),
            )
        };
        let days: Vec<(chrono::NaiveDate, i64, i64, i64)> = {
            let tr = self.tr();
            tr.db()
                .fish_days(30)
                .unwrap_or_default()
                .into_iter()
                .map(|(d, c, l)| {
                    let v: i64 = tr.db().day_fish(d).unwrap_or_default().iter().map(|(i, q)| q * items::lookup(*i).and_then(|it| price_map.get(it.unique)).copied().unwrap_or(0)).sum();
                    (d, c, l, v)
                })
                .collect()
        };
        let raw3: Vec<(i64, i64, Option<i64>)> = raw.iter().map(|&(i, q)| (i, q, None)).collect();
        let ls: Vec<Line> = lines(lang, &raw3, &price_map, false);
        let value: i64 = ls.iter().map(Line::value).sum();
        let count: i64 = ls.iter().map(|l| l.qty).sum();
        let unknown = ls.iter().filter(|l| l.price.is_none()).count();
        let mut edits: Vec<(String, i64)> = Vec::new();
        // fetch market prices by itself for fish that have none yet (once per fish per run of the program)
        let missing: Vec<String> = ls.iter().filter(|l| l.price.is_none()).filter_map(|l| l.unique).map(str::to_string).filter(|u| !self.fish_priced.contains(u)).collect();
        if !missing.is_empty() && !self.price_busy.load(Ordering::SeqCst) {
            self.fish_priced.extend(missing.iter().cloned());
            self.start_price_update(&ctx, missing);
        }
        let mut update_prices = false;

        hero(ui, &p, Icon::Fish, SKY, t(lang, K::Fishing), t(lang, K::FishingIntro));
        let tries = (count + lost).max(1) as f32;
        ui.columns(3, |c| {
            stat_tile(&mut c[0], &p, Icon::Fish, SKY, t(lang, K::FishTotalToday), n(count), String::new(), count as f32 / tries);
            stat_tile(&mut c[1], &p, Icon::Coin, GOLD, t(lang, K::FishValue), n(value), String::new(), if value > 0 { 1.0 } else { 0.0 });
            stat_tile(&mut c[2], &p, Icon::Down, ROSE, t(lang, K::FishLost), n(lost), String::new(), lost as f32 / tries);
        });
        card(ui, &p, |ui| {
            ui.checkbox(&mut self.fish_overlay, t(lang, K::FishOverlay));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(t(lang, K::FishValue)).strong());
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
                self.loot_table(ui, p, lang, "fish", &ls, true, &mut edits);
            }
            if let Some(note) = &self.note {
                ui.add_space(4.0);
                ui.label(RichText::new(note).small().color(p.accent));
            }
        });

        ui.add_space(8.0);
        card(ui, &p, |ui| {
            ui.label(RichText::new(t(lang, K::FishSilver)).strong());
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("+{}", n(gained))).color(p.good).strong());
                ui.label(RichText::new(format!("-{}", n(spent))).color(p.bad).strong());
                ui.label(RichText::new(format!("= {}", n(gained - spent))).strong());
            });
        });

        if !days.is_empty() {
            ui.add_space(8.0);
            card(ui, &p, |ui| {
                ui.label(RichText::new(t(lang, K::FishByDay)).strong());
                // one collapsible block per day: totals in the title, the fish of that day inside
                for (day, caught, lost_n, val) in &days {
                    let title = format!("{}   -   {} {}   {} {}   {} {}", date_long(lang, *day), t(lang, K::FishCaught), n(*caught), t(lang, K::FishLost), n(*lost_n), t(lang, K::SubTotal), n(*val));
                    egui::CollapsingHeader::new(RichText::new(title).strong()).id_salt(format!("fday_{day}")).show(ui, |ui| {
                        let raw_day = self.tr().db().day_fish(*day).unwrap_or_default();
                        let raw_day3: Vec<(i64, i64, Option<i64>)> = raw_day.iter().map(|&(i, q)| (i, q, None)).collect();
                        let day_lines = lines(lang, &raw_day3, &price_map, false);
                        if day_lines.is_empty() {
                            ui.label(RichText::new(t(lang, K::NoData)).color(p.weak));
                        } else {
                            let mut unused: Vec<(String, i64)> = Vec::new();
                            self.loot_table(ui, p, lang, &format!("fishday_{day}"), &day_lines, false, &mut unused);
                        }
                    });
                }
            });
        }

        if !recent.is_empty() {
            ui.add_space(8.0);
            card(ui, &p, |ui| {
                ui.label(RichText::new(t(lang, K::FishRecent)).strong());
                egui::Grid::new("fish_recent").striped(true).num_columns(3).spacing([16.0, 4.0]).show(ui, |ui| {
                    for (ts, item, qty) in &recent {
                        let time = chrono::DateTime::from_timestamp(*ts, 0).map(|d| d.with_timezone(&Local).format("%H:%M:%S").to_string()).unwrap_or_default();
                        ui.label(RichText::new(time).color(p.weak));
                        if *item < 0 {
                            ui.label(RichText::new(t(lang, K::FishLost)).color(p.bad));
                            ui.label("");
                        } else {
                            ui.label(items::lookup(*item).map(|i| i.name(lang).to_string()).unwrap_or_else(|| format!("#{item}")));
                            ui.label(format!("x {}", n(*qty)));
                        }
                        ui.end_row();
                    }
                });
            });
        }

        if update_prices {
            let names = ls.iter().filter_map(|l| l.unique.map(str::to_string)).collect();
            self.start_price_update(&ctx, names);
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
