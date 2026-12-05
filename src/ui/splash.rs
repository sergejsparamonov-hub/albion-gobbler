//! Start-up splash screen: the first window is a small borderless card with the logo, an animated
//! progress bar and loading messages. When it finishes, the same window turns into the normal main window.

use super::*;
use crate::{items, resources, routes};
use egui::{Align2, CornerRadius, FontId, Pos2, Rect};

/// Size of the splash card (logical points).
pub const SPLASH_SIZE: (f32, f32) = (560.0, 330.0);
/// How long the progress bar takes to fill.
const SPLASH_SECS: f32 = 2.8;

impl App {
    /// Draws one frame of the splash; ends it when the bar is full (click or Esc skips it).
    pub(super) fn splash_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let Some(start) = self.splash else { return };
        let (lang, p) = (self.settings.lang, self.pal);
        let el = start.elapsed().as_secs_f32();
        ctx.request_repaint();

        if self.splash_tex.is_none()
            && let Ok(img) = eframe::icon_data::from_png_bytes(include_bytes!("../../icon.png")) {
                let ci = egui::ColorImage::from_rgba_unmultiplied([img.width as usize, img.height as usize], &img.rgba);
                self.splash_tex = Some(ctx.load_texture("splash_icon", ci, egui::TextureOptions::LINEAR));
            }

        // progress: smooth ease-in-out; the real data tables are loaded while the bar moves
        let tt = (el / SPLASH_SECS).clamp(0.0, 1.0);
        let prog = tt * tt * (3.0 - 2.0 * tt);
        if prog > 0.05 {
            let _ = items::lookup(1);
        }
        if prog > 0.35 {
            let _ = routes::zones();
        }
        if prog > 0.6 {
            let _ = resources::lookup(1);
        }
        let status = match prog {
            x if x < 0.35 => K::SplashItems,
            x if x < 0.7 => K::SplashZones,
            x if x < 1.0 => K::SplashCapture,
            _ => K::SplashReady,
        };

        let fade_in = (el / 0.35).min(1.0);
        let fade_out = if el > SPLASH_SECS - 0.3 { ((SPLASH_SECS - el) / 0.3).clamp(0.0, 1.0) } else { 1.0 };
        let alpha = fade_in.min(fade_out);

        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            ui.set_opacity(alpha);
            let rect = ui.max_rect().shrink(2.0);
            let painter = ui.painter().clone();
            let round = CornerRadius::same(18);
            painter.rect_filled(rect, round, Color32::from_rgb(p.bg.r(), p.bg.g(), p.bg.b()));
            painter.rect_stroke(rect, round, Stroke::new(2.0, p.accent), egui::StrokeKind::Inside);

            // logo: bounces like a happy chomp, with little coins orbiting around it
            let c = Pos2::new(rect.center().x, rect.top() + 100.0 - 9.0 * (el * 5.0).sin().abs());
            for i in 0..6 {
                let a = el * 2.4 + i as f32 * std::f32::consts::TAU / 6.0;
                let pos = Pos2::new(c.x + a.cos() * 78.0, c.y + 6.0 + a.sin() * 30.0);
                let r = 3.5 + 1.5 * (a * 2.0).sin().abs();
                painter.circle_filled(pos, r, p.accent.gamma_multiply(0.85));
            }
            if let Some(tex) = &self.splash_tex {
                let s = 92.0 * (1.0 + 0.04 * (el * 5.0).sin());
                painter.image(tex.id(), Rect::from_center_size(c, vec2(s, s)), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            }

            painter.text(Pos2::new(rect.center().x, rect.top() + 178.0), Align2::CENTER_CENTER, "Albion Gobbler", FontId::proportional(34.0), p.accent);
            painter.text(
                Pos2::new(rect.center().x, rect.top() + 208.0),
                Align2::CENTER_CENTER,
                format!("{} {}", t(lang, K::Version), env!("CARGO_PKG_VERSION")),
                FontId::proportional(13.0),
                p.weak,
            );

            // progress bar with a moving shine
            let bw = 400.0;
            let bar = Rect::from_min_size(Pos2::new(rect.center().x - bw / 2.0, rect.top() + 238.0), vec2(bw, 12.0));
            painter.rect_filled(bar, CornerRadius::same(6), p.card_border);
            let fill = Rect::from_min_size(bar.min, vec2((bw * prog).max(12.0), 12.0));
            painter.rect_filled(fill, CornerRadius::same(6), p.accent);
            let shine_x = bar.left() + ((el * 1.1) % 1.6 - 0.3) * bw;
            let shine = Rect::from_min_size(Pos2::new(shine_x, bar.top()), vec2(70.0, 12.0));
            painter.with_clip_rect(fill).rect_filled(shine, CornerRadius::same(6), Color32::from_white_alpha(70));
            painter.text(Pos2::new(bar.left(), bar.bottom() + 12.0), Align2::LEFT_CENTER, t(lang, status), FontId::proportional(12.5), p.weak);
            painter.text(Pos2::new(bar.right(), bar.bottom() + 12.0), Align2::RIGHT_CENTER, format!("{}%", (prog * 100.0).round() as i32), FontId::proportional(12.5), p.text);
            painter.text(Pos2::new(rect.center().x, rect.bottom() - 14.0), Align2::CENTER_CENTER, t(lang, K::Developer), FontId::proportional(11.0), p.weak);
        });

        let skip = ctx.input(|i| i.pointer.any_click() || i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space));
        if el >= SPLASH_SECS || (skip && el > 0.4) || el > 8.0 {
            self.finish_splash(&ctx);
        }
    }

    /// Turns the splash card into the normal main window (saved size and position).
    fn finish_splash(&mut self, ctx: &egui::Context) {
        self.splash = None;
        self.splash_done = Some(std::time::Instant::now());
        self.applied_top = None; // re-apply the always-on-top setting
        let z = ctx.zoom_factor();
        ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Resizable(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(vec2(420.0, 460.0)));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(vec2(self.settings.win_w / z, self.settings.win_h / z)));
        match self.settings.win_pos {
            Some((x, y)) => ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(x / z, y / z))),
            None => {
                if let Some(cmd) = egui::ViewportCommand::center_on_screen(ctx) {
                    ctx.send_viewport_cmd(cmd);
                }
            }
        }
        log::info("Splash finished");
    }
}
