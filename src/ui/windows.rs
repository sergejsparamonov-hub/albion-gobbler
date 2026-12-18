//! Window size/position memory, About and Changes windows.

use super::*;

impl App {
    /// Remember window size/position once they stay unchanged for a moment (not on every drag frame).
    pub(super) fn track_window(&mut self, ui: &egui::Ui) {
        // right after the splash the window is still changing size: do not save that
        if self.splash_done.map(|t| t.elapsed().as_millis() < 1500).unwrap_or(false) {
            return;
        }
        let zoom = ui.ctx().zoom_factor();
        let (inner, outer, minimized, maximized) =
            ui.input(|i| (i.viewport().inner_rect, i.viewport().outer_rect, i.viewport().minimized, i.viewport().maximized));
        if minimized == Some(true) || maximized == Some(true) {
            return;
        }
        let (Some(inner), Some(outer)) = (inner, outer) else { return };
        // egui reports points divided by the zoom factor; the window builder wants native points
        let (w, h) = (inner.width() * zoom, inner.height() * zoom);
        let (x, y) = (outer.min.x * zoom, outer.min.y * zoom);
        if w < 300.0 || h < 300.0 || x < -3000.0 || y < -3000.0 {
            return;
        }
        let cur = (w.round() as i32, h.round() as i32, x.round() as i32, y.round() as i32);
        if cur != self.win_seen {
            self.win_seen = cur;
            self.win_changed = std::time::Instant::now();
        } else if self.win_changed.elapsed().as_millis() > 600 {
            let s = &mut self.settings;
            if (s.win_w.round() as i32, s.win_h.round() as i32) != (cur.0, cur.1) || s.win_pos.map(|(a, b)| (a.round() as i32, b.round() as i32)) != Some((cur.2, cur.3)) {
                s.win_w = cur.0 as f32;
                s.win_h = cur.1 as f32;
                s.win_pos = Some((cur.2 as f32, cur.3 as f32));
            }
        }
    }


    pub(super) fn reset_window(&mut self, ctx: &egui::Context) {
        let (w, h) = crate::settings::DEFAULT_WIN;
        let z = ctx.zoom_factor();
        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(w / z, h / z)));
        self.settings.win_w = w;
        self.settings.win_h = h;
        log::info("Window size reset to default");
    }


    pub(super) fn about_window(&mut self, ctx: &egui::Context, lang: Lang) {
        if !self.show_about {
            return;
        }
        if self.about_tex.is_none()
            && let Ok(img) = eframe::icon_data::from_png_bytes(include_bytes!("../../about.png")) {
                let ci = egui::ColorImage::from_rgba_unmultiplied([img.width as usize, img.height as usize], &img.rgba);
                self.about_tex = Some(ctx.load_texture("about", ci, egui::TextureOptions::LINEAR));
            }
        let (p, tex) = (self.pal, self.about_tex.clone());
        let mut close = false;
        let mut update = false;
        let builder = egui::ViewportBuilder::default()
            .with_title(format!("{} - Albion Gobbler", t(lang, K::About)))
            .with_inner_size([660.0, 760.0])
            .with_min_inner_size([420.0, 360.0]);
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("about"), builder, |ui, _| {
            if ui.input(|i| i.viewport().close_requested()) {
                close = true;
            }
            let bg = Color32::from_rgb(p.bg.r(), p.bg.g(), p.bg.b());
            egui::CentralPanel::default().frame(egui::Frame::new().fill(bg).inner_margin(Margin::same(20))).show(ui, |ui| {
                // Close button stays visible at the bottom; everything else scrolls when the window is small
                egui::Panel::bottom("about_bottom").frame(egui::Frame::new()).show(ui, |ui| {
                    ui.add_space(8.0);
                    ui.vertical_centered(|ui| {
                        if ui.button(t(lang, K::Close)).clicked() {
                            close = true;
                        }
                    });
                });
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        if let Some(tex) = &tex {
                            ui.add(egui::Image::from_texture((tex.id(), tex.resolution_vec2())));
                        }
                        ui.add_space(10.0);
                        ui.label(RichText::new("Albion Gobbler").size(24.0).strong().color(p.accent));
                        ui.label(RichText::new(format!("{} {}", t(lang, K::Version), env!("CARGO_PKG_VERSION"))).color(p.text));
                        ui.add_space(6.0);
                        ui.label(RichText::new(t(lang, K::AboutDesc)).color(p.weak));
                        ui.add_space(6.0);
                        ui.label(RichText::new(t(lang, K::Developer)).strong());
                        ui.add_space(8.0);
                        if ui.button(t(lang, K::CheckUpdates)).clicked() {
                            update = true;
                        }
                    });
                    ui.add_space(14.0);
                    card(ui, &p, |ui| {
                        ui.label(RichText::new(t(lang, K::ReqTitle)).strong().size(16.0).color(p.accent));
                        ui.add_space(6.0);
                        for k in [K::Req1, K::Req2, K::Req3, K::Req4, K::Req5, K::Req6, K::Req7] {
                            ui.horizontal_top(|ui| {
                                ui.label(RichText::new("\u{2022}").color(p.accent));
                                ui.add(egui::Label::new(t(lang, k)).wrap());
                            });
                            ui.add_space(3.0);
                        }
                    });
                });
            });
        });
        if update {
            self.check_updates();
        }
        if close {
            self.show_about = false;
        }
    }


    pub(super) fn check_updates(&mut self) {
        self.show_update = true;
        crate::updater::start(self.update.clone());
    }


    pub(super) fn update_window(&mut self, ctx: &egui::Context, lang: Lang) {
        use crate::updater::State;
        let state = self.update.lock().unwrap().clone();
        if state == State::Restart {
            // the new version is already started and waits for this one to close
            self.quitting = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if !self.show_update {
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(200));
        let p = self.pal;
        let mut close = false;
        let builder = egui::ViewportBuilder::default()
            .with_title(format!("{} - Albion Gobbler", t(lang, K::CheckUpdates)))
            .with_inner_size([420.0, 180.0])
            .with_resizable(false)
            .with_always_on_top();
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("update"), builder, |ui, _| {
            if ui.input(|i| i.viewport().close_requested()) {
                close = true;
            }
            let bg = Color32::from_rgb(p.bg.r(), p.bg.g(), p.bg.b());
            egui::CentralPanel::default().frame(egui::Frame::new().fill(bg).inner_margin(Margin::same(20))).show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(format!("{} {}", t(lang, K::Version), env!("CARGO_PKG_VERSION"))).color(p.weak));
                    ui.add_space(12.0);
                    match &state {
                        State::Idle | State::Restart => {}
                        State::Checking => {
                            ui.spinner();
                            ui.label(t(lang, K::UpdateChecking));
                        }
                        State::Installing(v) => {
                            ui.spinner();
                            ui.label(format!("{} {v}", t(lang, K::UpdateInstalling)));
                        }
                        State::UpToDate => {
                            ui.label(RichText::new(t(lang, K::UpdateLatest)).size(16.0).color(p.good));
                        }
                        State::Failed(e) => {
                            ui.label(RichText::new(t(lang, K::UpdateFailed)).color(p.bad));
                            ui.add(egui::Label::new(RichText::new(e).small()).wrap());
                        }
                    }
                    ui.add_space(12.0);
                    if ui.button(t(lang, K::Close)).clicked() {
                        close = true;
                    }
                });
            });
        });
        if close {
            self.show_update = false; // a running download goes on and restarts the program when ready
        }
    }


    pub(super) fn changes_window(&mut self, ctx: &egui::Context, lang: Lang) {
        if !self.show_changes {
            return;
        }
        const TEXT: &str = include_str!("../../CHANGELOG.md");
        let p = self.pal;
        let path = self.data_dir.join("CHANGELOG.md");
        let mut close = false;
        let builder = egui::ViewportBuilder::default()
            .with_title(format!("{} - Albion Gobbler", t(lang, K::ChangesLog)))
            .with_inner_size([560.0, 520.0])
            .with_min_inner_size([360.0, 260.0]);
        ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("changes"), builder, |ui, _| {
            if ui.input(|i| i.viewport().close_requested()) {
                close = true;
            }
            let bg = Color32::from_rgb(p.bg.r(), p.bg.g(), p.bg.b());
            egui::CentralPanel::default().frame(egui::Frame::new().fill(bg).inner_margin(Margin::same(16))).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.button(t(lang, K::OpenFile)).clicked() {
                        let _ = std::fs::create_dir_all(&self.data_dir);
                        if std::fs::write(&path, TEXT).is_ok() {
                            let _ = std::process::Command::new("notepad").arg(&path).spawn();
                        }
                    }
                    if ui.button(t(lang, K::Close)).clicked() {
                        close = true;
                    }
                });
                ui.add_space(6.0);
                // tabs by major version: v 1.x shows all 1.* entries, v 0.x all 0.* entries (newest first)
                let major_of = |h: &str| h.split(|c: char| !c.is_ascii_digit()).next().and_then(|d| d.parse::<u32>().ok());
                let mut majors: Vec<u32> = TEXT.lines().filter_map(|l| l.strip_prefix("## ").and_then(major_of)).collect();
                majors.sort_unstable_by(|a, b| b.cmp(a));
                majors.dedup();
                #[allow(deprecated)]
                let key = egui::Id::new("changes_major");
                let mut sel: u32 = ui.data(|d| d.get_temp(key)).filter(|m| majors.contains(m)).or(majors.first().copied()).unwrap_or(0);
                ui.horizontal(|ui| {
                    for m in &majors {
                        ui.selectable_value(&mut sel, *m, format!("v {m}.x"));
                    }
                });
                ui.data_mut(|d| d.insert_temp(key, sel));
                ui.add_space(4.0);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let mut cur: Option<u32> = None;
                    for line in TEXT.lines() {
                        if let Some(h) = line.strip_prefix("## ") {
                            cur = major_of(h);
                        }
                        if cur.is_some() && cur != Some(sel) {
                            continue;
                        }
                        if let Some(h) = line.strip_prefix("# ") {
                            ui.label(RichText::new(h).size(22.0).strong().color(p.accent));
                        } else if let Some(h) = line.strip_prefix("## ") {
                            ui.add_space(8.0);
                            ui.label(RichText::new(h).size(16.0).strong().color(p.text));
                        } else if let Some(b) = line.strip_prefix("- ") {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new("\u{2022}").color(p.accent));
                                ui.label(b.replace("**", ""));
                            });
                        } else if !line.trim().is_empty() {
                            ui.label(line);
                        }
                    }
                });
            });
        });
        if close {
            self.show_changes = false;
        }
    }
}
