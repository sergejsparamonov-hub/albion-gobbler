//! User settings, stored as a plain INI file: %APPDATA%\SilverGobbler\settings.ini

use std::path::Path;

fn parse_bool(s: &str) -> Option<bool> {
    match s.to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    En,
    Ru,
    Lv,
}

impl Lang {
    pub const ALL: [Lang; 3] = [Lang::En, Lang::Ru, Lang::Lv];
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Ru => "Русский",
            Lang::Lv => "Latviešu",
        }
    }
    fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Ru => "ru",
            Lang::Lv => "lv",
        }
    }
    fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.code() == s.to_ascii_lowercase())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeMode {
    Dark,
    Light,
}

impl ThemeMode {
    fn code(self) -> &'static str {
        match self {
            ThemeMode::Dark => "dark",
            ThemeMode::Light => "light",
        }
    }
    fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "dark" => Some(Self::Dark),
            "light" => Some(Self::Light),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Accent {
    Gold,
    Emerald,
    Sky,
    Violet,
    Rose,
}

impl Accent {
    pub const ALL: [Accent; 5] = [Accent::Gold, Accent::Emerald, Accent::Sky, Accent::Violet, Accent::Rose];
    fn code(self) -> &'static str {
        match self {
            Accent::Gold => "gold",
            Accent::Emerald => "emerald",
            Accent::Sky => "sky",
            Accent::Violet => "violet",
            Accent::Rose => "rose",
        }
    }
    fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.code() == s.to_ascii_lowercase())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ExportFormat {
    Csv,
    Json,
    Xml,
    Xlsx,
}

impl ExportFormat {
    pub const ALL: [ExportFormat; 4] = [ExportFormat::Csv, ExportFormat::Json, ExportFormat::Xml, ExportFormat::Xlsx];
    pub fn label(self) -> &'static str {
        match self {
            ExportFormat::Csv => "CSV",
            ExportFormat::Json => "JSON",
            ExportFormat::Xml => "XML",
            ExportFormat::Xlsx => "Excel (.xlsx)",
        }
    }
    pub fn ext(self) -> &'static str {
        match self {
            ExportFormat::Csv => "csv",
            ExportFormat::Json => "json",
            ExportFormat::Xml => "xml",
            ExportFormat::Xlsx => "xlsx",
        }
    }
    fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.ext() == s.to_ascii_lowercase())
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Settings {
    pub lang: Lang,
    pub theme: ThemeMode,
    pub accent: Accent,
    /// UI zoom factor (text size), 0.8 ..= 1.5
    pub zoom: f32,
    /// Window opacity, 0.35 ..= 1.0 (1.0 = solid)
    pub opacity: f32,
    pub export_format: ExportFormat,
    /// Heights (in points) of resizable blocks.
    pub log_h: f32,
    pub sessions_h: f32,
    pub changes_h: f32,
    pub always_on_top: bool,
    pub minimize_to_tray: bool,
    pub start_with_windows: bool,
    pub alert_enabled: bool,
    /// Silver amount (absolute change) that triggers an alert.
    pub alert_threshold: i64,
    pub alert_sound: bool,
    /// Market tax in percent that is taken off your sales in the Trade tab (4 with premium, 8 without).
    pub trade_tax: i64,
    /// Window size (logical points) and position, remembered between runs.
    pub win_w: f32,
    pub win_h: f32,
    pub win_pos: Option<(f32, f32)>,
    /// Last choices in the Gathering entry row (resource index, tier 2..=8, enchant 0..=4).
    pub gather_res: i64,
    pub gather_tier: i64,
    pub gather_ench: i64,
    /// Full path to AlbionLauncher.exe (empty = not set).
    pub game_path: String,
    /// Record resources automatically from the game traffic.
    pub auto_gather: bool,
}

pub const DEFAULT_WIN: (f32, f32) = (520.0, 640.0);

impl Default for Settings {
    fn default() -> Self {
        Self { lang: Lang::En, theme: ThemeMode::Dark, accent: Accent::Gold, zoom: 1.0, opacity: 1.0, export_format: ExportFormat::Csv, log_h: 90.0, sessions_h: 130.0, changes_h: 220.0, always_on_top: false, minimize_to_tray: false, start_with_windows: false, alert_enabled: true, alert_threshold: 100_000, alert_sound: true, trade_tax: 4, win_w: DEFAULT_WIN.0, win_h: DEFAULT_WIN.1, win_pos: None, gather_res: 0, gather_tier: 4, gather_ench: 0, game_path: String::new(), auto_gather: true }
    }
}

impl Settings {
    pub fn to_ini(&self) -> String {
        format!(
            "; Albion Gobbler settings - safe to edit by hand\n[ui]\nlanguage={}\ntheme={}\naccent={}\ntext_size={:.2}\nopacity={:.2}\nexport_format={}\nalways_on_top={}\nminimize_to_tray={}\nstart_with_windows={}\nalert_enabled={}\nalert_threshold={}\nalert_sound={}\ntrade_tax={}\ngather_resource={}\ngather_tier={}\ngather_enchant={}\nauto_gather={}\ngame_path={}\n\n[layout]\nlog_height={:.0}\nsessions_height={:.0}\nchanges_height={:.0}\n\n[window]\nwidth={:.0}\nheight={:.0}\n{}",
            self.lang.code(),
            self.theme.code(),
            self.accent.code(),
            self.zoom,
            self.opacity,
            self.export_format.ext(),
            self.always_on_top,
            self.minimize_to_tray,
            self.start_with_windows,
            self.alert_enabled,
            self.alert_threshold,
            self.alert_sound,
            self.trade_tax,
            self.gather_res,
            self.gather_tier,
            self.gather_ench,
            self.auto_gather,
            self.game_path,
            self.log_h,
            self.sessions_h,
            self.changes_h,
            self.win_w,
            self.win_h,
            self.win_pos.map(|(x, y)| format!("x={x:.0}\ny={y:.0}\n")).unwrap_or_default()
        )
    }

    /// Lenient parser: unknown keys / bad values are ignored and keep their defaults.
    pub fn from_ini(text: &str) -> Self {
        let mut s = Self::default();
        let (mut px, mut py): (Option<f32>, Option<f32>) = (None, None);
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') || line.starts_with('[') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim().to_ascii_lowercase(), v.trim());
            match k.as_str() {
                "language" => s.lang = Lang::parse(v).unwrap_or(s.lang),
                "theme" => s.theme = ThemeMode::parse(v).unwrap_or(s.theme),
                "accent" => s.accent = Accent::parse(v).unwrap_or(s.accent),
                "text_size" => s.zoom = v.parse().unwrap_or(s.zoom),
                "opacity" => s.opacity = v.parse().unwrap_or(s.opacity),
                "export_format" => s.export_format = ExportFormat::parse(v).unwrap_or(s.export_format),
                "always_on_top" => s.always_on_top = parse_bool(v).unwrap_or(s.always_on_top),
                "minimize_to_tray" => s.minimize_to_tray = parse_bool(v).unwrap_or(s.minimize_to_tray),
                "start_with_windows" => s.start_with_windows = parse_bool(v).unwrap_or(s.start_with_windows),
                "alert_enabled" => s.alert_enabled = parse_bool(v).unwrap_or(s.alert_enabled),
                "alert_threshold" => s.alert_threshold = v.replace([' ', '_'], "").parse().unwrap_or(s.alert_threshold),
                "alert_sound" => s.alert_sound = parse_bool(v).unwrap_or(s.alert_sound),
                "trade_tax" => s.trade_tax = v.parse::<i64>().map(|x| x.clamp(0, 50)).unwrap_or(s.trade_tax),
                "width" => s.win_w = v.parse().unwrap_or(s.win_w),
                "height" => s.win_h = v.parse().unwrap_or(s.win_h),
                "x" => px = v.parse().ok(),
                "y" => py = v.parse().ok(),
                "gather_resource" => s.gather_res = v.parse().unwrap_or(s.gather_res),
                "gather_tier" => s.gather_tier = v.parse().unwrap_or(s.gather_tier),
                "gather_enchant" => s.gather_ench = v.parse().unwrap_or(s.gather_ench),
                "auto_gather" => s.auto_gather = parse_bool(v).unwrap_or(s.auto_gather),
                "game_path" => s.game_path = v.trim_matches('"').to_string(),
                "log_height" => s.log_h = v.parse().unwrap_or(s.log_h),
                "sessions_height" => s.sessions_h = v.parse().unwrap_or(s.sessions_h),
                "changes_height" => s.changes_h = v.parse().unwrap_or(s.changes_h),
                _ => {}
            }
        }
        s.win_w = if s.win_w.is_finite() { s.win_w.clamp(420.0, 4000.0) } else { DEFAULT_WIN.0 };
        s.win_h = if s.win_h.is_finite() { s.win_h.clamp(460.0, 4000.0) } else { DEFAULT_WIN.1 };
        s.win_pos = match (px, py) {
            (Some(x), Some(y)) if x.is_finite() && y.is_finite() && (-3000.0..8000.0).contains(&x) && (-3000.0..8000.0).contains(&y) => Some((x, y)),
            _ => None,
        };
        s.gather_res = s.gather_res.clamp(0, 4);
        s.gather_tier = s.gather_tier.clamp(2, 8);
        s.gather_ench = s.gather_ench.clamp(0, 4);
        s.alert_threshold = s.alert_threshold.clamp(1, 1_000_000_000_000);
        s.zoom = if s.zoom.is_finite() { s.zoom.clamp(0.8, 1.5) } else { 1.0 };
        s.opacity = if s.opacity.is_finite() { s.opacity.clamp(0.35, 1.0) } else { 1.0 };
        let d = Self::default();
        let fix = |v: f32, lo: f32, hi: f32, dv: f32| if v.is_finite() { v.clamp(lo, hi) } else { dv };
        s.log_h = fix(s.log_h, 40.0, 500.0, d.log_h);
        s.sessions_h = fix(s.sessions_h, 50.0, 500.0, d.sessions_h);
        s.changes_h = fix(s.changes_h, 50.0, 600.0, d.changes_h);
        s
    }

    /// Loads the INI. Until the user picks a language (no `language=` key saved yet),
    /// the Windows display language is used.
    pub fn load(path: &Path) -> Self {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let mut s = Self::from_ini(&text);
        let has_lang = text.lines().any(|l| l.trim_start().to_ascii_lowercase().starts_with("language") && Lang::parse(l.split_once('=').map(|x| x.1.trim()).unwrap_or("")).is_some());
        if !has_lang {
            s.lang = crate::sysfmt::system_lang();
        }
        s
    }

    pub fn save(&self, path: &Path) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(path, self.to_ini());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ini_roundtrip() {
        let s = Settings { lang: Lang::Lv, theme: ThemeMode::Light, accent: Accent::Violet, zoom: 1.2, opacity: 0.7, export_format: ExportFormat::Xml, log_h: 120.0, sessions_h: 200.0, changes_h: 300.0, always_on_top: true, minimize_to_tray: false, start_with_windows: true, alert_enabled: false, alert_threshold: 2_500_000, alert_sound: false, trade_tax: 8, win_w: 700.0, win_h: 800.0, win_pos: Some((120.0, 80.0)), gather_res: 3, gather_tier: 6, gather_ench: 2, game_path: r"C:\Users\Bob Smith\AppData\Local\AlbionOnline\launcher\AlbionLauncher.exe".into(), auto_gather: false };
        assert_eq!(Settings::from_ini(&s.to_ini()), s);
    }

    #[test]
    fn lenient_parsing_and_clamping() {
        let s = Settings::from_ini("[ui]\nLanguage = RU\nopacity=0.01\ntext_size=abc\nfoo=bar\n; comment\ntheme=blue\n");
        assert_eq!(s.lang, Lang::Ru);
        assert_eq!(s.theme, ThemeMode::Dark); // bad value keeps default
        assert_eq!(s.opacity, 0.35); // clamped
        assert_eq!(s.zoom, 1.0);
        assert_eq!(Settings::from_ini(""), Settings::default());
    }
}
