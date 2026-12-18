//! Window chrome: menu bar, header, alert banner, log panel and status bar.

use super::*;

impl App {

    pub(super) fn alert_banner(&self, ui: &mut egui::Ui, p: Palette, lang: Lang) {
        let Some((at, delta)) = tray::last_alert() else { return };
        if at.elapsed().as_secs() > 12 {
            return;
        }
        ui.add_space(6.0);
        egui::Frame::new()
            .fill(p.card)
            .stroke(Stroke::new(1.5, if delta >= 0 { p.good } else { p.bad }))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t(lang, K::AlertTitle)).strong());
                    ui.label(RichText::new(signed(delta)).strong().size(18.0).color(if delta >= 0 { p.good } else { p.bad }));
                });
            });
    }


    pub(super) fn menu_bar(&mut self, ui: &mut egui::Ui, lang: Lang) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button(t(lang, K::File), |ui| {
                ui.menu_button(t(lang, K::Export), |ui| {
                    for f in ExportFormat::ALL {
                        if ui.button(f.label()).clicked() {
                            self.settings.export_format = f;
                            self.export(f, lang);
                            ui.close();
                        }
                    }
                });
                ui.menu_button(t(lang, K::ExportGathering), |ui| {
                    for f in ExportFormat::ALL {
                        if ui.button(f.label()).clicked() {
                            self.settings.export_format = f;
                            self.export_gather(f, lang);
                            ui.close();
                        }
                    }
                });
                if ui.button(t(lang, K::OpenFolder)).clicked() {
                    let _ = std::process::Command::new("explorer").arg(&self.data_dir).spawn();
                    ui.close();
                }
                if ui.button(t(lang, K::OpenLog)).clicked() {
                    if let Some(p) = log::path() {
                        let _ = std::process::Command::new("notepad").arg(p).spawn();
                    }
                    ui.close();
                }
                if ui.button(t(lang, K::Backup)).clicked() {
                    self.tab = Tab::Settings;
                    ui.close();
                }
                ui.separator();
                if ui.button(t(lang, K::Exit)).clicked() {
                    self.quitting = true;
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button(t(lang, K::WindowMenu), |ui| {
                ui.checkbox(&mut self.settings.always_on_top, t(lang, K::AlwaysOnTop));
                ui.checkbox(&mut self.settings.minimize_to_tray, t(lang, K::MinimizeToTray));
                ui.checkbox(&mut self.settings.start_with_windows, t(lang, K::StartWithWindows));
                ui.checkbox(&mut self.settings.alert_enabled, t(lang, K::AlertEnable));
                ui.separator();
                if ui.button(t(lang, K::ResetWindow)).clicked() {
                    let ctx = ui.ctx().clone();
                    self.reset_window(&ctx);
                    ui.close();
                }
            });
            ui.menu_button(t(lang, K::Help), |ui| {
                if ui.button(t(lang, K::CheckUpdates)).clicked() {
                    self.check_updates();
                    ui.close();
                }
                if ui.button(t(lang, K::ChangesLog)).clicked() {
                    self.show_changes = true;
                    ui.close();
                }
                if ui.button(t(lang, K::About)).clicked() {
                    self.show_about = true;
                    ui.close();
                }
            });
            ui.menu_button(t(lang, K::Language), |ui| {
                for l in Lang::ALL {
                    ui.radio_value(&mut self.settings.lang, l, l.native_name());
                }
            });
            ui.menu_button(t(lang, K::Theme), |ui| {
                ui.radio_value(&mut self.settings.theme, ThemeMode::Dark, t(lang, K::ThemeDark));
                ui.radio_value(&mut self.settings.theme, ThemeMode::Light, t(lang, K::ThemeLight));
                ui.separator();
                let names = [K::Accent0, K::Accent1, K::Accent2, K::Accent3, K::Accent4];
                for (a, name) in Accent::ALL.into_iter().zip(names) {
                    ui.radio_value(&mut self.settings.accent, a, t(lang, name));
                }
                ui.separator();
                self.appearance_sliders(ui, lang);
                ui.separator();
                if ui.button(t(lang, K::ResetLayout)).clicked() {
                    let d = Settings::default();
                    self.settings.log_h = d.log_h;
                    self.settings.sessions_h = d.sessions_h;
                    self.settings.changes_h = d.changes_h;
                    ui.close();
                }
            });
        });
    }


    /// Bottom bar: app version on the left, current date and time (Windows regional format) on the right.
    pub(super) fn status_bar(&self, ui: &mut egui::Ui, p: Palette) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Albion Gobbler {}", env!("CARGO_PKG_VERSION"))).small().color(p.weak));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(crate::sysfmt::now_string()).small().strong().color(p.text));
            });
        });
    }


    pub(super) fn log_panel(&self, ui: &mut egui::Ui, p: Palette, lang: Lang) {
        card(ui, &p, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(t(lang, K::Logs)).strong());
                if let Some(path) = log::path() {
                    ui.label(RichText::new(path.display().to_string()).small().color(p.weak));
                }
            });
            egui::ScrollArea::vertical().id_salt("log").max_height(self.settings.log_h).stick_to_bottom(true).auto_shrink([false, true]).show(ui, |ui| {
                for line in log::recent(60) {
                    ui.label(colored_log_line(&line, &p));
                }
            });
        });
    }


    pub(super) fn header(&mut self, ui: &mut egui::Ui, p: Palette, lang: Lang) {
        let now = chrono::Utc::now().timestamp();
        let last = self.capture.last_packet.load(Ordering::Relaxed);
        let live = self.capture.sources > 0 && now - last < 30;
        let (character, server, known, confirmed) = {
            let tr = self.tr();
            (tr.character.clone(), self.capture.server.lock().ok().and_then(|s| s.clone()), tr.db().characters(), tr.name_confirmed())
        };
        // every screen shows the statistics of one character (or of all)
        let filter = match &self.view_char {
            ViewChar::Auto => character.clone().filter(|c| c != "Unknown").or_else(|| known.iter().find(|c| c.as_str() != "Unknown").cloned()),
            ViewChar::All => None,
            ViewChar::Name(n) => Some(n.clone()),
        };
        self.tr().db().set_view(filter.clone());

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("Albion Gobbler").size(26.0).strong().color(p.accent));
                ui.label(RichText::new(date_long(lang, Local::now().date_naive())).color(p.weak));
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t(lang, K::StatsOf)).small().color(p.weak));
                    let shown = match &self.view_char {
                        ViewChar::All => t(lang, K::AllChars).to_string(),
                        _ => filter.clone().unwrap_or_else(|| t(lang, K::AllChars).to_string()),
                    };
                    egui::ComboBox::from_id_salt("view_char").selected_text(shown).show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.view_char, ViewChar::Auto, t(lang, K::CharAuto));
                        ui.selectable_value(&mut self.view_char, ViewChar::All, t(lang, K::AllChars));
                        for c in &known {
                            ui.selectable_value(&mut self.view_char, ViewChar::Name(c.clone()), c);
                        }
                    });
                });
            });
            // Corner badge: player name + game server, once data is being captured.
            ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                if live && (character.is_some() || server.is_some()) {
                    egui::Frame::new()
                        .fill(p.card)
                        .stroke(Stroke::new(1.0, p.accent))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(character.as_deref().unwrap_or(t(lang, K::UnknownPlayer)))
                                        .strong()
                                        .color(p.accent),
                                );
                                let srv = match &server {
                                    Some((name, ip)) => format!("{}: {name} ({ip})", t(lang, K::Server)),
                                    None => format!("{}: {}", t(lang, K::Server), t(lang, K::Detecting)),
                                };
                                ui.label(RichText::new(srv).small().color(p.weak));
                                if !confirmed {
                                    ui.label(RichText::new(t(lang, K::NameUnconfirmed)).small().color(Color32::from_rgb(0xF5, 0xA6, 0x23)));
                                }
                            });
                        });
                }
            });
        });

        // status pill
        let (color, text) = if self.capture.sources == 0 {
            (p.bad, t(lang, K::NoAdmin).to_string())
        } else if !self.game_up {
            (Color32::from_rgb(0xF5, 0xA6, 0x23), t(lang, K::GameNotRunning).to_string())
        } else if live {
            (p.good, t(lang, K::Capturing).to_string())
        } else {
            (Color32::from_rgb(0xF5, 0xA6, 0x23), t(lang, K::WaitingGame).to_string())
        };
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
            ui.painter().circle_filled(rect.center(), 5.0, color);
            ui.label(RichText::new(text).color(p.weak));
            if live && character.is_none() {
                ui.label(RichText::new(format!("- {}", t(lang, K::WaitingLogin))).color(p.weak));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| self.launch_button(ui, p, lang));
        });
    }
}

/// One log line ("2026-12-07 21:35:48 INFO  message") as coloured text: dim time, level badge, message coloured by topic.
fn colored_log_line(line: &str, p: &Palette) -> egui::text::LayoutJob {
    use super::dashboard::{GOLD, MINT, SKY, VIOLET};
    use egui::text::{LayoutJob, TextFormat};
    let font = egui::FontId::monospace(11.0);
    let fmt = |color: Color32| TextFormat { font_id: font.clone(), color, ..Default::default() };
    let mut job = LayoutJob::default();
    let (Some(time), Some(level), Some(msg)) = (line.get(11..19), line.get(20..25), line.get(26..)) else {
        job.append(line, 0.0, fmt(p.weak));
        return job;
    };
    let orange = Color32::from_rgb(0xF5, 0xA6, 0x23);
    let (level_color, msg_color) = match level.trim() {
        "ERROR" => (p.bad, p.bad),
        "WARN" => (orange, orange),
        _ => {
            let color = if msg.starts_with("Silver +") {
                MINT
            } else if msg.starts_with("Silver -") {
                p.bad
            } else if msg.starts_with("Trade") || msg.starts_with("Prices") || msg.starts_with("Price") {
                GOLD
            } else if msg.starts_with("Mail") || msg.starts_with("Market") || msg.starts_with("Taking") {
                VIOLET
            } else if msg.starts_with("Join") || msg.starts_with("Zone") {
                SKY
            } else if msg.starts_with("Seen ") {
                p.weak
            } else if ["arvest", "ish", "oot", "Died", "Kill"].iter().any(|k| msg.contains(k)) {
                MINT
            } else {
                p.text
            };
            (SKY, color)
        }
    };
    job.append(time, 0.0, fmt(p.weak));
    job.append(&format!(" {:<5} ", level.trim()), 0.0, TextFormat { background: level_color.gamma_multiply(0.22), ..fmt(level_color) });
    job.append(" ", 0.0, fmt(p.weak));
    job.append(msg, 0.0, fmt(msg_color));
    job
}
