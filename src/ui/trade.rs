//! Trade tab: what you sold and bought on the market, read from the market mails you open in the game.

use super::*;
use crate::items;

fn item_name(lang: Lang, unique: &str) -> String {
    items::index_of(unique).and_then(items::lookup).map(|i| format!("{} {}", i.tier(), i.name(lang)).trim().to_string()).unwrap_or_else(|| unique.to_string())
}

impl App {
    pub(super) fn trade_tab(&mut self, ui: &mut egui::Ui, p: Palette, lang: Lang) {
        let today = Local::now().date_naive();
        // Premium is read from the game's fame events; until then 8 % (no premium) is used. Every sale keeps the tax it
        // had when it was saved, so a later change of the premium status does not touch old sales; sales saved before
        // the status was known are recalculated once it is.
        let premium_seen = self.tr().premium;
        let detected = premium_seen.is_some();
        let tax = premium_seen.map(|p| if p { 4 } else { 8 }).unwrap_or(8);
        let (rows, days) = {
            let tr = self.tr();
            (tr.db().day_trades(today).unwrap_or_default(), tr.db().trade_days(14, tax).unwrap_or_default())
        };
        // the mail shows the price before the market tax; the game pays price - tax, rounded down
        let net = |r: &crate::db::TradeRow| if r.kind == "sold" { r.total * (100 - r.tax.unwrap_or(tax)) / 100 } else { r.total };
        let sold: i64 = rows.iter().filter(|r| r.kind != "bought").map(|r| net(r)).sum();
        let bought: i64 = rows.iter().filter(|r| r.kind == "bought").map(|r| r.total).sum();

        card(ui, &p, |ui| {
            ui.label(RichText::new(t(lang, K::Trade)).strong().size(16.0));
            ui.label(RichText::new(t(lang, K::TradeIntro)).small().color(p.weak));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{}: +{}", t(lang, K::TradeSold), n(sold))).strong().color(p.good));
                ui.add_space(10.0);
                ui.label(RichText::new(format!("{}: -{}", t(lang, K::TradeBought), n(bought))).strong().color(p.bad));
                ui.add_space(10.0);
                ui.label(RichText::new(format!("{}: {}", t(lang, K::Net), signed(sold - bought))).strong());
            });
            ui.label(RichText::new(t(lang, K::TradeNote)).small().color(p.weak));
            let note = if detected { t(lang, K::TradeTaxAuto) } else { t(lang, K::TradePremium) };
            ui.label(RichText::new(format!("{note} {tax} %")).small().color(p.weak));
            ui.add_space(6.0);
            if rows.is_empty() {
                ui.label(RichText::new(t(lang, K::NoData)).color(p.weak));
            } else {
                egui::Grid::new("trade_today").striped(true).num_columns(6).spacing([14.0, 4.0]).show(ui, |ui| {
                    for h in [K::Time, K::TradeKind, K::Item, K::Quantity, K::TradeUnit, K::SubTotal] {
                        ui.label(RichText::new(t(lang, h)).small().color(p.weak));
                    }
                    ui.end_row();
                    for r in &rows {
                        let time = chrono::DateTime::from_timestamp(r.ts, 0).map(|d| d.with_timezone(&Local).format("%H:%M").to_string()).unwrap_or_default();
                        let unknown = r.kind == "received";
                        let (label, color) = if r.kind != "bought" { (t(lang, K::TradeSold), p.good) } else { (t(lang, K::TradeBought), p.bad) };
                        ui.label(RichText::new(time).color(p.weak));
                        ui.label(RichText::new(label).color(color));
                        if unknown {
                            ui.label(RichText::new(t(lang, K::TradeUnknown)).italics().color(p.weak));
                            ui.label("-");
                        } else {
                            ui.label(item_name(lang, &r.item));
                            ui.label(format!("x {}", n(r.qty)));
                        }
                        let total = net(r);
                        ui.label(if unknown { "-".to_string() } else { n(total / r.qty.max(1)) });
                        ui.label(RichText::new(n(total)).strong());
                        ui.end_row();
                    }
                });
            }
        });

        if !days.is_empty() {
            ui.add_space(8.0);
            card(ui, &p, |ui| {
                ui.label(RichText::new(t(lang, K::TradeDays)).strong());
                egui::Grid::new("trade_days").striped(true).num_columns(4).spacing([20.0, 4.0]).show(ui, |ui| {
                    for h in [K::Day, K::TradeSold, K::TradeBought, K::Net] {
                        ui.label(RichText::new(t(lang, h)).small().color(p.weak));
                    }
                    ui.end_row();
                    for (d, s, r, b) in &days {
                        ui.label(date_long(lang, *d));
                        let s = &(*s + r);
                        ui.label(RichText::new(n(*s)).color(p.good));
                        ui.label(RichText::new(n(*b)).color(p.bad));
                        ui.label(RichText::new(signed(s - b)).strong());
                        ui.end_row();
                    }
                });
            });
        }
    }
}
