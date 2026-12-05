//! Today, History and Settings tabs, plus the silver export.

use super::*;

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

        ui.columns(3, |c| {
            stat(&mut c[0], &p, &format!("{} +", t(lang, K::Gained)), format!("+{}", n(gained)), p.good);
            stat(&mut c[1], &p, &format!("{} -", t(lang, K::Spent)), format!("-{}", n(spent)), p.bad);
            stat(&mut c[2], &p, t(lang, K::Net), signed(net), if net >= 0 { p.good } else { p.bad });
        });
        ui.add_space(4.0);
        ui.label(RichText::new(format!(
            "{}: {}",
            t(lang, K::CurrentSilver),
            balance.map(n).unwrap_or_else(|| t(lang, K::UnknownYet).to_string())
        ))
        .color(p.weak));
        ui.add_space(6.0);

        card(ui, &p, |ui| {
            ui.label(RichText::new(t(lang, K::SessionsToday)).strong());
            ui.add_space(4.0);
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
            ui.label(RichText::new(t(lang, K::LatestChanges)).strong());
            ui.add_space(4.0);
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


    pub(super) fn history(&mut self, ui: &mut egui::Ui, p: Palette, lang: Lang) {
        let days = self.tr().db().last_days(30).unwrap_or_default();
        let max = days.iter().map(|(_, g, s)| (*g).max(*s)).max().unwrap_or(0).max(1) as f32;
        let total_g: i64 = days.iter().map(|d| d.1).sum();
        let total_s: i64 = days.iter().map(|d| d.2).sum();

        card(ui, &p, |ui| {
            ui.label(RichText::new(t(lang, K::Last30)).strong());
            ui.add_space(6.0);
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 140.0), Sense::hover());
            let painter = ui.painter_at(rect);
            let slot = rect.width() / days.len().max(1) as f32;
            for (i, (_, g, s)) in days.iter().enumerate() {
                let x0 = rect.left() + i as f32 * slot + slot * 0.1;
                let w = slot * 0.4;
                for (j, (v, c)) in [(*g, p.good), (*s, p.bad)].into_iter().enumerate() {
                    let h = (v as f32 / max * (rect.height() - 6.0)).max(if v > 0 { 2.0 } else { 0.0 });
                    let r = egui::Rect::from_min_max(
                        egui::pos2(x0 + j as f32 * w, rect.bottom() - h),
                        egui::pos2(x0 + (j as f32 + 1.0) * w - 1.0, rect.bottom()),
                    );
                    painter.rect_filled(r, CornerRadius::same(2), c);
                }
            }
            painter.hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, p.card_border));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{} +{}", t(lang, K::Total), n(total_g))).color(p.good));
                ui.label(RichText::new(format!("-{}", n(total_s))).color(p.bad));
                ui.label(RichText::new(signed(total_g - total_s)).strong());
            });
        });
        ui.add_space(8.0);

        card(ui, &p, |ui| {
            if total_g == 0 && total_s == 0 {
                ui.label(RichText::new(t(lang, K::NoData)).color(p.weak));
                return;
            }
            egui::Grid::new("hist").striped(true).num_columns(4).spacing([28.0, 6.0]).show(ui, |ui| {
                ui.label(RichText::new(t(lang, K::Day)).color(p.weak).small());
                ui.label(RichText::new("+").color(p.weak).small());
                ui.label(RichText::new("-").color(p.weak).small());
                ui.label(RichText::new(t(lang, K::Net)).color(p.weak).small());
                ui.end_row();
                for (d, g, s) in days.iter().rev().filter(|(_, g, s)| *g > 0 || *s > 0) {
                    ui.label(d.format("%d.%m.%Y").to_string());
                    ui.label(RichText::new(format!("+{}", n(*g))).color(p.good));
                    ui.label(RichText::new(format!("-{}", n(*s))).color(p.bad));
                    let net = g - s;
                    ui.label(RichText::new(signed(net)).strong().color(if net >= 0 { p.good } else { p.bad }));
                    ui.end_row();
                }
            });
        });
    }


    pub(super) fn settings_tab(&mut self, ui: &mut egui::Ui, p: Palette, lang: Lang) {
        self.game_card(ui, p, lang);
        ui.add_space(8.0);
        self.behavior_card(ui, p, lang);
        ui.add_space(8.0);
        card(ui, &p, |ui| {
            ui.label(RichText::new(t(lang, K::Appearance)).strong());
            ui.add_space(6.0);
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

                ui.label(t(lang, K::Opacity));
                ui.add(egui::Slider::new(&mut self.settings.opacity, 0.35..=1.0).show_value(false));
                ui.end_row();

                ui.label(t(lang, K::TextSize));
                ui.add(egui::Slider::new(&mut self.settings.zoom, 0.8..=1.5).show_value(false));
                ui.end_row();
            });
        });
        ui.add_space(8.0);

        card(ui, &p, |ui| {
            ui.label(RichText::new(t(lang, K::Data)).strong());
            ui.add_space(6.0);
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
            ui.label(RichText::new(t(lang, K::About)).strong());
            ui.add_space(4.0);
            ui.label(RichText::new(t(lang, K::AboutText)).color(p.weak));
            ui.label(RichText::new(format!("{}: {}", t(lang, K::Version), env!("CARGO_PKG_VERSION"))).color(p.weak).small());
        });
    }


    pub(super) fn export(&mut self, fmt: ExportFormat, lang: Lang) {
        let path = self.data_dir.join(format!("albion-gobbler-export.{}", fmt.ext()));
        let res = self
            .tracker
            .lock()
            .unwrap()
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
