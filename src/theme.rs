//! Colour palettes (dark "Midnight" / light "Parchment" + accent colours) applied to egui.

use crate::settings::{Accent, ThemeMode};
use eframe::egui::{self, Color32, CornerRadius, Stroke};

#[derive(Clone, Copy, PartialEq)]
pub struct Palette {
    pub bg: Color32,
    pub card: Color32,
    pub card_border: Color32,
    pub text: Color32,
    pub weak: Color32,
    pub accent: Color32,
    pub accent_text: Color32,
    pub good: Color32,
    pub bad: Color32,
    pub dark: bool,
}

fn rgb(h: u32) -> Color32 {
    Color32::from_rgb((h >> 16) as u8, (h >> 8) as u8, h as u8)
}

pub fn accent_color(a: Accent, dark: bool) -> Color32 {
    match (a, dark) {
        (Accent::Gold, true) => rgb(0xF2B84B),
        (Accent::Gold, false) => rgb(0xB7791F),
        (Accent::Emerald, true) => rgb(0x3DDC97),
        (Accent::Emerald, false) => rgb(0x0F8A5F),
        (Accent::Sky, true) => rgb(0x5BB8FF),
        (Accent::Sky, false) => rgb(0x1670C7),
        (Accent::Violet, true) => rgb(0xB794F6),
        (Accent::Violet, false) => rgb(0x6B46C1),
        (Accent::Rose, true) => rgb(0xFF7A9C),
        (Accent::Rose, false) => rgb(0xC2255C),
    }
}

pub fn palette(mode: ThemeMode, accent: Accent, opacity: f32) -> Palette {
    let mut p = base_palette(mode, accent);
    // Transparent window: background fades most, cards stay a bit more solid for readability.
    p.bg = p.bg.gamma_multiply(opacity);
    p.card = p.card.gamma_multiply((opacity + 0.2).min(1.0));
    p
}

fn base_palette(mode: ThemeMode, accent: Accent) -> Palette {
    match mode {
        ThemeMode::Dark => Palette {
            bg: rgb(0x14171E),
            card: rgb(0x1E232D),
            card_border: rgb(0x2E3544),
            text: rgb(0xEEF1F7),
            weak: rgb(0x9AA4B8),
            accent: accent_color(accent, true),
            accent_text: rgb(0x14171E),
            good: rgb(0x4ADE80),
            bad: rgb(0xFF6B6B),
            dark: true,
        },
        ThemeMode::Light => Palette {
            bg: rgb(0xF4F0E6),
            card: rgb(0xFFFFFF),
            card_border: rgb(0xDDD5C3),
            text: rgb(0x1F2430),
            weak: rgb(0x6B7385),
            accent: accent_color(accent, false),
            accent_text: rgb(0xFFFFFF),
            good: rgb(0x15803D),
            bad: rgb(0xC81E1E),
            dark: false,
        },
    }
}

pub fn apply(ctx: &egui::Context, p: &Palette) {
    let mut v = if p.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = p.bg;
    v.window_fill = p.card;
    v.extreme_bg_color = p.card;
    v.faint_bg_color = if p.dark { Color32::from_white_alpha(8) } else { Color32::from_black_alpha(10) };
    v.override_text_color = Some(p.text);
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = p.accent.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0, p.accent);

    let radius = CornerRadius::same(8);
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = radius;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.card_border);
    // slider rail and handle: must stand out from the window background (buttons use weak_bg_fill)
    v.widgets.inactive.bg_fill = if p.dark { rgb(0x4A5367) } else { rgb(0xC9C1AE) };
    v.slider_trailing_fill = true;
    v.widgets.inactive.weak_bg_fill = p.card;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.card_border);
    v.widgets.hovered.bg_fill = if p.dark { rgb(0x5B6580) } else { rgb(0xB5AD98) };
    v.widgets.hovered.weak_bg_fill = p.accent.gamma_multiply(0.18);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent);
    v.widgets.active.bg_fill = p.accent;
    v.widgets.active.weak_bg_fill = p.accent.gamma_multiply(0.35);
    v.widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
    ctx.set_visuals(v);

    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(10.0, 8.0);
        s.spacing.button_padding = egui::vec2(12.0, 6.0);
    });
}
