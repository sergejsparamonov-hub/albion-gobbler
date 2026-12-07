//! Launch Albion Online, game status card, autostart and behaviour settings.

use super::*;
use super::dashboard::{section_title, Icon, GOLD, MINT};

impl App {

    /// Why the launch button is disabled (None = it can be pressed).
    pub(super) fn launch_block(&self, lang: Lang) -> Option<&'static str> {
        let path = self.settings.game_path.trim();
        if path.is_empty() {
            Some(t(lang, K::HintNoPath))
        } else if !crate::game::valid_launcher(path) {
            Some(t(lang, K::HintBadPath))
        } else if self.game_running {
            Some(t(lang, K::HintRunning))
        } else {
            None
        }
    }


    pub(super) fn launch_button(&mut self, ui: &mut egui::Ui, p: Palette, lang: Lang) {
        let block = self.launch_block(lang);
        let btn = egui::Button::new(RichText::new(format!("\u{25B6} {}", t(lang, K::LaunchGame))).strong().color(p.accent_text)).fill(p.accent);
        let mut resp = ui.add_enabled(block.is_none(), btn);
        if let Some(why) = block {
            resp = resp.on_disabled_hover_text(why);
        }
        if resp.clicked() {
            match crate::game::launch(&self.settings.game_path) {
                Ok(()) => {
                    log::info("Launching Albion Online");
                    // show "running" right away instead of waiting for the next check
                    self.game_running = true;
                    self.game_checked = Some(std::time::Instant::now());
                }
                Err(e) => {
                    log::error(format!("Game launch failed: {e}"));
                    self.note = Some(format!("{}: {e}", t(lang, K::LaunchFailed)));
                }
            }
        }
    }


    pub(super) fn game_card(&mut self, ui: &mut egui::Ui, p: Palette, lang: Lang) {
        card(ui, &p, |ui| {
            section_title(ui, Icon::Flag, MINT, t(lang, K::GameSection));
            ui.label(RichText::new(t(lang, K::GamePath)).color(p.weak).small());
            ui.horizontal(|ui| {
                let w = (ui.available_width() - 100.0).max(100.0);
                ui.add(egui::TextEdit::singleline(&mut self.settings.game_path).desired_width(w).hint_text(crate::game::LAUNCHER_EXE));
                if ui.button(t(lang, K::Browse)).clicked()
                    && let Some(path) = crate::game::browse(t(lang, K::GamePath))
                {
                    self.settings.game_path = path;
                }
            });
            let path = self.settings.game_path.trim();
            if !path.is_empty() {
                let ok = crate::game::valid_launcher(path);
                let (text, color) = if ok { (t(lang, K::HintReady), p.good) } else { (t(lang, K::HintBadPath), p.bad) };
                ui.label(RichText::new(text).small().color(color));
            }
            if self.game_running {
                ui.label(RichText::new(t(lang, K::HintRunning)).small().color(p.weak));
            }
            ui.add_space(6.0);
            self.launch_button(ui, p, lang);
        });
    }


    pub(super) fn apply_autostart(&mut self, lang: Lang) {
        let want = self.settings.start_with_windows;
        match autostart::set(want) {
            Ok(()) => log::info(format!("Autostart {}", if want { "enabled" } else { "disabled" })),
            Err(e) => {
                log::error(format!("Autostart change failed: {e}"));
                self.settings.start_with_windows = !want;
                self.note = Some(format!("{}: {e}", t(lang, K::AutostartFailed)));
            }
        }
    }


    pub(super) fn behavior_card(&mut self, ui: &mut egui::Ui, p: Palette, lang: Lang) {
        card(ui, &p, |ui| {
            section_title(ui, Icon::Gear, GOLD, t(lang, K::Behavior));
            ui.checkbox(&mut self.settings.always_on_top, t(lang, K::AlwaysOnTop));
            ui.checkbox(&mut self.settings.minimize_to_tray, t(lang, K::MinimizeToTray));
            ui.checkbox(&mut self.settings.start_with_windows, t(lang, K::StartWithWindows));
            if ui.button(t(lang, K::ResetWindow)).clicked() {
                let ctx = ui.ctx().clone();
                self.reset_window(&ctx);
            }
            ui.add_space(8.0);
            ui.label(RichText::new(t(lang, K::Alerts)).strong());
            ui.checkbox(&mut self.settings.alert_enabled, t(lang, K::AlertEnable));
            ui.add_enabled_ui(self.settings.alert_enabled, |ui| {
                ui.horizontal(|ui| {
                    ui.label(t(lang, K::AlertThreshold));
                    ui.add(egui::DragValue::new(&mut self.settings.alert_threshold).range(1..=1_000_000_000_000i64).speed(1000.0).custom_formatter(|v, _| n(v as i64)));
                });
                ui.checkbox(&mut self.settings.alert_sound, t(lang, K::AlertSound));
            });
        });
    }
}
