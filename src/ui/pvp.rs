//! PvP tab: your deaths (who killed you, where) and kills. For a death you can write down what you lost.

use super::*;
use crate::routes;
use super::dashboard::{hero, stat_tile, Icon, GOLD, MINT, ROSE};

/// Monsters come as internal names like "@MOB_T5_MOB_EXP_KEEPER_CHIEFTAIN_BOSS": show "T5 Keeper Chieftain Boss".
fn killer_name(raw: &str) -> String {
    let Some(rest) = raw.strip_prefix("@MOB_").or_else(|| raw.strip_prefix("MOB_")) else { return raw.to_string() };
    let words: Vec<String> = rest
        .split('_')
        .filter(|w| !w.is_empty() && !matches!(*w, "MOB" | "EXP"))
        .map(|w| if w.len() <= 2 && w.starts_with('T') { w.to_string() } else { w[..1].to_uppercase() + &w[1..].to_lowercase() })
        .collect();
    words.join(" ")
}

impl App {
    pub(super) fn pvp_tab(&mut self, ui: &mut egui::Ui, p: Palette, lang: Lang) {
        let rows = self.tr().db().recent_pvp(100).unwrap_or_default();
        let today_start = crate::db::day_bounds(Local::now().date_naive()).0;
        let deaths_today = rows.iter().filter(|r| r.kind == "death" && r.ts >= today_start).count();
        let kills_today = rows.iter().filter(|r| r.kind == "kill" && r.ts >= today_start).count();
        let lost_total: i64 = rows.iter().map(|r| r.loss).sum();
        let mut set_loss: Option<(i64, i64)> = None;
        let mut delete: Option<i64> = None;

        hero(ui, &p, Icon::Skull, ROSE, t(lang, K::Pvp), t(lang, K::PvpIntro));
        let all_deaths = rows.iter().filter(|r| r.kind == "death").count() as i64;
        let last_of = |kind: &str| rows.iter().find(|r| r.kind == kind).map(|r| killer_name(&r.other)).unwrap_or_else(|| "-".into());
        let share = |v: usize| v as f32 / (deaths_today + kills_today).max(1) as f32;
        ui.columns(3, |c| {
            stat_tile(&mut c[0], &p, Icon::Skull, ROSE, t(lang, K::PvpDeaths), deaths_today.to_string(), last_of("death"), share(deaths_today));
            stat_tile(&mut c[1], &p, Icon::Sword, MINT, t(lang, K::PvpKills), kills_today.to_string(), last_of("kill"), share(kills_today));
            stat_tile(&mut c[2], &p, Icon::Coin, GOLD, t(lang, K::Lost), n(lost_total), format!("~ {}", n(lost_total / all_deaths.max(1))), if lost_total > 0 { 1.0 } else { 0.0 });
        });
        card(ui, &p, |ui| {
            if rows.is_empty() {
                ui.label(RichText::new(t(lang, K::NoData)).color(p.weak));
                return;
            }
            egui::Grid::new("pvp_rows").striped(true).num_columns(7).spacing([14.0, 4.0]).show(ui, |ui| {
                for h in [K::Time, K::PvpKind, K::PvpOther, K::PvpGuild, K::Zone, K::Lost, K::Delete] {
                    ui.label(RichText::new(t(lang, h)).small().color(p.weak));
                }
                ui.end_row();
                for r in &rows {
                    let time = chrono::DateTime::from_timestamp(r.ts, 0).map(|d| d.with_timezone(&Local).format("%d.%m %H:%M").to_string()).unwrap_or_default();
                    ui.label(RichText::new(time).color(p.weak));
                    if r.kind == "death" {
                        ui.label(RichText::new(format!("\u{2020} {}", t(lang, K::Died))).color(p.bad));
                    } else {
                        ui.label(RichText::new(t(lang, K::PvpKills)).color(p.good));
                    }
                    ui.label(killer_name(&r.other));
                    ui.label(RichText::new(&r.guild).color(p.weak));
                    ui.label(routes::zone_label(&r.zone));
                    if r.kind == "death" {
                        let mut v = r.loss;
                        if ui.add(egui::DragValue::new(&mut v).range(0..=1_000_000_000_000i64).speed(1000.0).custom_formatter(|x, _| n(x as i64))).changed() {
                            set_loss = Some((r.id, v));
                        }
                    } else {
                        ui.label("");
                    }
                    if ui.small_button(t(lang, K::Delete)).clicked() {
                        delete = Some(r.id);
                    }
                    ui.end_row();
                }
            });
        });
        if set_loss.is_some() || delete.is_some() {
            let tr = self.tr();
            if let Some((id, v)) = set_loss {
                let _ = tr.db().set_pvp_loss(id, v);
            }
            if let Some(id) = delete {
                let _ = tr.db().delete_pvp(id);
            }
        }
    }
}
