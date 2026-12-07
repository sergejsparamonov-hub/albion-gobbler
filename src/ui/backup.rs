//! Backup and restore of all program data (statistics, history, prices and settings) in one file.

use super::*;
use super::dashboard::{section_title, Icon, MINT};
use std::path::PathBuf;

/// Where backups are written: the Documents folder, so the file is easy to find and copy to a USB stick.
fn backup_dir(data_dir: &std::path::Path) -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(|h| PathBuf::from(h).join("Documents"))
        .filter(|d| d.is_dir())
        .map(|d| d.join("Albion Gobbler backups"))
        .unwrap_or_else(|| data_dir.join("backups"))
}

/// Backup files in a folder, newest first.
fn backups_in(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|r| r.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "db")).collect())
        .unwrap_or_default();
    v.sort();
    v.reverse();
    v
}

impl App {
    pub(super) fn backup_section(&mut self, ui: &mut egui::Ui, p: Palette, lang: Lang) {
        let dir = backup_dir(&self.data_dir);
        section_title(ui, Icon::Up, MINT, t(lang, K::Backup));
        ui.label(RichText::new(t(lang, K::BackupHint)).small().color(p.weak));
        ui.horizontal(|ui| {
            if ui.button(t(lang, K::BackupNow)).clicked() {
                let name = format!("albion-gobbler-backup-{}.db", Local::now().format("%Y%m%d-%H%M%S"));
                let path = dir.join(name);
                let res = self.tr().db().backup_to(&path, &self.settings.to_ini());
                self.note = Some(match res {
                    Ok(()) => {
                        log::info(format!("Backup written: {}", path.display()));
                        self.restore_path = path.display().to_string();
                        // show the new file in Explorer so it is clear where it is
                        use std::os::windows::process::CommandExt;
                        let _ = std::process::Command::new("explorer").raw_arg(format!("/select,\"{}\"", path.display())).spawn();
                        format!("{}: {}", t(lang, K::BackupDone), path.display())
                    }
                    Err(e) => {
                        log::error(format!("Backup failed: {e}"));
                        format!("{}: {e}", t(lang, K::BackupFailed))
                    }
                });
            }
            if ui.button(t(lang, K::BackupFolder)).clicked() {
                match std::fs::create_dir_all(&dir) {
                    Ok(()) => {
                        let _ = std::process::Command::new("explorer").arg(&dir).spawn();
                    }
                    Err(e) => self.note = Some(format!("{}: {e}", t(lang, K::BackupFailed))),
                }
            }
        });

        ui.add_space(4.0);
        ui.label(RichText::new(t(lang, K::RestoreFrom)).small().color(p.weak));
        let files = backups_in(&dir);
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("restore_pick").width(260.0).selected_text(t(lang, K::RestoreChoose)).show_ui(ui, |ui| {
                for f in &files {
                    let label = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    if ui.selectable_label(false, label).clicked() {
                        self.restore_path = f.display().to_string();
                    }
                }
            });
            ui.add(egui::TextEdit::singleline(&mut self.restore_path).hint_text(t(lang, K::RestorePath)).desired_width(360.0));
        });
        ui.checkbox(&mut self.restore_confirm, t(lang, K::RestoreConfirm));
        let ready = self.restore_confirm && !self.restore_path.trim().is_empty();
        if ui.add_enabled(ready, egui::Button::new(RichText::new(t(lang, K::Restore)).strong())).clicked() {
            let path = PathBuf::from(self.restore_path.trim().trim_matches('"'));
            let res = self.tr().db().restore_from(&path);
            match res {
                Ok(settings) => {
                    log::info(format!("Restored data from {}", path.display()));
                    if let Some(text) = settings {
                        let mut s = Settings::from_ini(&text);
                        // keep the window where it is on this PC
                        (s.win_w, s.win_h, s.win_pos) = (self.settings.win_w, self.settings.win_h, self.settings.win_pos);
                        s.game_path = if s.game_path.is_empty() || !std::path::Path::new(&s.game_path).exists() { self.settings.game_path.clone() } else { s.game_path };
                        self.settings = s;
                        let _ = std::fs::write(&self.tab_settings_path, self.settings.to_ini());
                    }
                    self.restore_confirm = false;
                    // the running state (login session, PvE run) belongs to the old data: start fresh
                    self.quitting = true;
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Err(e) => {
                    log::error(format!("Restore failed: {e}"));
                    self.note = Some(format!("{}: {e}", t(lang, K::RestoreFailed)));
                }
            }
        }
    }
}
