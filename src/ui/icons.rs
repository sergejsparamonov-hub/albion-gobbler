//! Item icons for the Prices tab. Icons come from the game's public render service, are downloaded once
//! (a few at a time, in the background) into `%APPDATA%\SilverGobbler\icons` and then kept as textures.

use crate::prices;
use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Downloads that may run at the same time.
const MAX_DOWNLOADS: usize = 4;

pub struct IconCache {
    dir: PathBuf,
    /// Ready textures; None = this icon does not exist or could not be loaded (not retried).
    tex: HashMap<String, Option<TextureHandle>>,
    loading: HashSet<String>,
    /// Icons whose download just finished (true = file is there).
    done: Arc<Mutex<Vec<(String, bool)>>>,
    running: Arc<AtomicUsize>,
}

impl Default for IconCache {
    fn default() -> Self {
        Self { dir: PathBuf::new(), tex: HashMap::new(), loading: HashSet::new(), done: Default::default(), running: Default::default() }
    }
}

fn file_name(unique: &str) -> String {
    format!("{}.png", unique.replace('@', "_e"))
}

/// Reads a PNG file into an egui image.
fn decode(path: &std::path::Path) -> Option<ColorImage> {
    let file = std::fs::File::open(path).ok()?;
    let mut dec = png::Decoder::new(std::io::BufReader::new(file));
    dec.set_transformations(png::Transformations::EXPAND);
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    let data = &buf[..info.buffer_size()];
    Some(match info.color_type {
        png::ColorType::Rgba => ColorImage::from_rgba_unmultiplied([w, h], data),
        png::ColorType::Rgb => ColorImage::from_rgb([w, h], data),
        png::ColorType::GrayscaleAlpha => {
            let rgba: Vec<u8> = data.chunks(2).flat_map(|c| [c[0], c[0], c[0], c[1]]).collect();
            ColorImage::from_rgba_unmultiplied([w, h], &rgba)
        }
        png::ColorType::Grayscale => {
            let rgb: Vec<u8> = data.iter().flat_map(|g| [*g, *g, *g]).collect();
            ColorImage::from_rgb([w, h], &rgb)
        }
        png::ColorType::Indexed => return None,
    })
}

impl IconCache {
    pub fn set_dir(&mut self, data_dir: &std::path::Path) {
        if self.dir.as_os_str().is_empty() {
            self.dir = data_dir.join("icons");
            let _ = std::fs::create_dir_all(&self.dir);
        }
    }

    /// The icon texture, or None while it is loading or missing (the caller draws a placeholder).
    pub fn get(&mut self, ctx: &egui::Context, unique: &str) -> Option<&TextureHandle> {
        if self.dir.as_os_str().is_empty() {
            return None;
        }
        // downloads that finished since the last call
        if let Ok(mut d) = self.done.lock() {
            for (name, ok) in d.drain(..) {
                self.loading.remove(&name);
                if !ok {
                    self.tex.insert(name, None);
                }
            }
        }
        if !self.tex.contains_key(unique) {
            let path = self.dir.join(file_name(unique));
            if path.exists() {
                let tex = decode(&path).map(|img| ctx.load_texture(format!("icon-{unique}"), img, TextureOptions::LINEAR));
                if tex.is_none() {
                    let _ = std::fs::remove_file(&path); // damaged file: try again next start
                }
                self.tex.insert(unique.to_string(), tex);
            } else if !self.loading.contains(unique) && self.running.load(Ordering::SeqCst) < MAX_DOWNLOADS {
                self.loading.insert(unique.to_string());
                self.running.fetch_add(1, Ordering::SeqCst);
                let (name, done, running, ctx2) = (unique.to_string(), self.done.clone(), self.running.clone(), ctx.clone());
                std::thread::spawn(move || {
                    let ok = prices::download_icon(&name, &path).is_ok();
                    if let Ok(mut d) = done.lock() {
                        d.push((name, ok));
                    }
                    // a finished download leaves the file; the next frame loads it
                    running.fetch_sub(1, Ordering::SeqCst);
                    ctx2.request_repaint();
                });
            }
        }
        self.tex.get(unique).and_then(|t| t.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_a_png() {
        let path = std::env::temp_dir().join("gobbler-icon-test.png");
        {
            let file = std::fs::File::create(&path).unwrap();
            let mut enc = png::Encoder::new(file, 2, 2);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut w = enc.write_header().unwrap();
            w.write_image_data(&[255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 1, 2, 3, 0]).unwrap();
        }
        let img = decode(&path).unwrap();
        assert_eq!(img.size(), [2, 2]);
        assert_eq!(img.pixels()[0], egui::Color32::from_rgb(255, 0, 0));
        let _ = std::fs::remove_file(&path);
        assert_eq!(file_name("T5_MAIN_SWORD@2"), "T5_MAIN_SWORD_e2.png");
    }
}
