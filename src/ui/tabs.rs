//! Today, History and Settings tabs, plus the silver export.

use super::*;
use super::dashboard::{draw_icon, hero, section_title, stat_tile, Icon, GOLD, MINT, ROSE, SKY, VIOLET};

impl App {

    pub(super) fn today(&mut self, ui: &mut egui::Ui, p: Palette, lang: Lang) {
        let today = Local::now().date_naive();
        let (totals, sessions, changes, balance) = {
            let tr = self.tr();
            (
                tr.db().day_totals(today).unwrap_or((0, 0)),
                tr.db().day_sessions(today).unwrap_or_default(),
                tr.db().recent_changes(today, 100).unwrap_or_default(),
                tr.balance,
            )
        };
        let (gained, spent) = totals;
        let net = gained - spent;

        // banner: the silver you have right now
        egui::Frame::new()
            .fill(GOLD.gamma_multiply(0.14))
            .stroke(Stroke::new(1.5, GOLD))
            .corner_radius(CornerRadius::same(16))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    draw_icon(ui, Icon::Coin, 64.0, GOLD);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(t(lang, K::CurrentSilver)).small().color(p.weak));
                        ui.label(RichText::new(balance.map(n).unwrap_or_else(|| t(lang, K::UnknownYet).to_string())).size(36.0).strong().color(GOLD));
                        ui.label(RichText::new(date_long(lang, today)).small().color(p.weak));
                    });
                });
            });
        ui.add_space(10.0);
        let top = gained.max(spent).max(1) as f32;
        ui.columns(3, |c| {
            stat_tile(&mut c[0], &p, Icon::Up, MINT, t(lang, K::Gained), format!("+{}", n(gained)), String::new(), gained as f32 / top);
            stat_tile(&mut c[1], &p, Icon::Down, p.bad, t(lang, K::Spent), format!("-{}", n(spent)), String::new(), spent as f32 / top);
            stat_tile(&mut c[2], &p, Icon::Trend, if net >= 0 { MINT } else { p.bad }, t(lang, K::Net), signed(net), String::new(), net.unsigned_abs() as f32 / top);
        });

        card(ui, &p, |ui| {
            section_title(ui, Icon::Clock, SKY, t(lang, K::SessionsToday));
            if sessions.is_empty() {
                ui.label(RichText::new(t(lang, K::NoData)).color(p.weak));
                return;
            }
            egui::ScrollArea::vertical().id_salt("sess").max_height(self.settings.sessions_h).auto_shrink([false, true]).show(ui, |ui| {
                egui::Grid::new("sessions").striped(true).num_columns(4).spacing([24.0, 6.0]).show(ui, |ui| {
                    for h in [K::Character, K::Start] {
                        ui.label(RichText::new(t(lang, h)).color(p.weak).small());
                    }
                    ui.label(RichText::new("+").color(p.weak).small());
                    ui.label(RichText::new("-").color(p.weak).small());
                    ui.end_row();
                    for s in &sessions {
                        ui.label(&s.character);
                        ui.label(s.start.format("%H:%M").to_string());
                        ui.label(RichText::new(format!("+{}", n(s.gained))).color(p.good));
                        ui.label(RichText::new(format!("-{}", n(s.spent))).color(p.bad));
                        ui.end_row();
                    }
                });
            });
            grip(ui, &p, &mut self.settings.sessions_h, 50.0, 500.0, true);
        });
        ui.add_space(8.0);

        card(ui, &p, |ui| {
            section_title(ui, Icon::Trend, VIOLET, t(lang, K::LatestChanges));
            if changes.is_empty() {
                ui.label(RichText::new(t(lang, K::NoData)).color(p.weak));
                return;
            }
            egui::ScrollArea::vertical().id_salt("chg").max_height(self.settings.changes_h).auto_shrink([false, true]).show(ui, |ui| {
                egui::Grid::new("changes").striped(true).num_columns(3).spacing([24.0, 6.0]).show(ui, |ui| {
                    for c in &changes {
                        ui.label(RichText::new(c.time.format("%H:%M:%S").to_string()).color(p.weak));
                        ui.label(RichText::new(signed(c.delta)).strong().color(if c.delta >= 0 { p.good } else { p.bad }));
                        ui.label(n(c.balance_after));
                        ui.end_row();
                    }
                });
            });
            grip(ui, &p, &mut self.settings.changes_h, 50.0, 600.0, true);
        });
    }


    pub(super) fn settings_tab(&mut self, ui: &mut egui::Ui, p: Palette, lang: Lang) {
        hero(ui, &p, Icon::Gear, p.accent, t(lang, K::Settings), t(lang, K::SettingsIntro));
        // backup and restore (the import of your data) first, so it is easy to find
        card(ui, &p, |ui| self.backup_section(ui, p, lang));
        ui.add_space(8.0);
        self.game_card(ui, p, lang);
        ui.add_space(8.0);
        self.behavior_card(ui, p, lang);
        ui.add_space(8.0);
        card(ui, &p, |ui| {
            section_title(ui, Icon::Gem, VIOLET, t(lang, K::Appearance));
            egui::Grid::new("appearance").num_columns(2).spacing([20.0, 12.0]).show(ui, |ui| {
                ui.label(t(lang, K::Language));
                egui::ComboBox::from_id_salt("lang").selected_text(self.settings.lang.native_name()).show_ui(ui, |ui| {
                    for l in Lang::ALL {
                        ui.selectable_value(&mut self.settings.lang, l, l.native_name());
                    }
                });
                ui.end_row();

                ui.label(t(lang, K::Theme));
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.settings.theme, ThemeMode::Dark, t(lang, K::ThemeDark));
                    ui.selectable_value(&mut self.settings.theme, ThemeMode::Light, t(lang, K::ThemeLight));
                });
                ui.end_row();

                ui.label(t(lang, K::Accent));
                ui.horizontal(|ui| {
                    let names = [K::Accent0, K::Accent1, K::Accent2, K::Accent3, K::Accent4];
                    for (a, name) in Accent::ALL.into_iter().zip(names) {
                        let (rect, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                        let col = theme::accent_color(a, p.dark);
                        ui.painter().circle_filled(rect.center(), 11.0, col);
                        if self.settings.accent == a {
                            ui.painter().circle_stroke(rect.center(), 13.5, Stroke::new(2.0, p.text));
                        }
                        if resp.on_hover_text(t(lang, name)).clicked() {
                            self.settings.accent = a;
                        }
                    }
                });
                ui.end_row();

                ui.label("");
                ui.vertical(|ui| self.appearance_sliders(ui, lang));
                ui.end_row();
            });
        });
        ui.add_space(8.0);

        card(ui, &p, |ui| {
            section_title(ui, Icon::Calendar, SKY, t(lang, K::Data));
            ui.label(RichText::new(format!("{}: {}", t(lang, K::DataFolder), self.data_dir.display())).color(p.weak).small());
            ui.horizontal(|ui| {
                if ui.button(t(lang, K::OpenFolder)).clicked() {
                    let _ = std::process::Command::new("explorer").arg(&self.data_dir).spawn();
                }
                egui::ComboBox::from_id_salt("exportfmt")
                    .selected_text(self.settings.export_format.label())
                    .show_ui(ui, |ui| {
                        for f in ExportFormat::ALL {
                            ui.selectable_value(&mut self.settings.export_format, f, f.label());
                        }
                    });
                if ui.button(t(lang, K::Export)).clicked() {
                    let f = self.settings.export_format;
                    self.export(f, lang);
                }
                if ui.button(t(lang, K::ExportGathering)).clicked() {
                    let f = self.settings.export_format;
                    self.export_gather(f, lang);
                }
            });
            if let Some(note) = &self.note {
                ui.label(RichText::new(note).color(p.accent).small());
            }
        });
        ui.add_space(8.0);

        card(ui, &p, |ui| {
            section_title(ui, Icon::Heart, ROSE, t(lang, K::About));
            ui.label(RichText::new(t(lang, K::AboutText)).color(p.weak));
            ui.label(RichText::new(format!("{}: {}", t(lang, K::Version), env!("CARGO_PKG_VERSION"))).color(p.weak).small());
        });
    }


    pub(super) fn export(&mut self, fmt: ExportFormat, lang: Lang) {
        let path = self.data_dir.join(format!("albion-gobbler-export.{}", fmt.ext()));
        let res = self
            .tr()
            .db()
            .all_changes()
            .map_err(std::io::Error::other)
            .and_then(|rows| export::write(&path, fmt, &rows).map(|_| rows.len()));
        self.note = Some(match res {
            Ok(rows) => {
                log::info(format!("Exported {rows} rows to {}", path.display()));
                format!("{}: {}", t(lang, K::Exported), path.display())
            }
            Err(e) => {
                log::error(format!("Export failed: {e}"));
                format!("{}: {e}", t(lang, K::ExportFailed))
            }
        });
    }
}

impl App {
    /// Transparency and text size sliders with the value shown in percent and a reset button.
    /// The text size is applied when the slider is released, because resizing the whole window
    /// while it is dragged makes the slider run away from the mouse.
    pub(super) fn appearance_sliders(&mut self, ui: &mut egui::Ui, lang: Lang) {
        let pct = |v: f64, _: std::ops::RangeInclusive<usize>| format!("{:.0} %", v * 100.0);
        let parse = |s: &str| s.trim().trim_end_matches('%').trim().parse::<f64>().ok().map(|v| v / 100.0);
        ui.spacing_mut().slider_width = 170.0;

        ui.label(t(lang, K::Opacity));
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut self.settings.opacity, 0.35..=1.0).custom_formatter(pct).custom_parser(parse));
        });

        ui.label(t(lang, K::TextSize));
        ui.horizontal(|ui| {
            let r = ui.add(egui::Slider::new(&mut self.zoom_edit, 0.8..=1.5).custom_formatter(pct).custom_parser(parse));
            if r.drag_stopped() || (r.changed() && !r.dragged()) {
                self.settings.zoom = self.zoom_edit;
            }
        });
    }
}
