//! Taskbar / tray icon: default, recolored, or a file the user picked.

use crate::config::Config;
use tauri::image::Image;

const BASE_PNG: &[u8] = include_bytes!("../icons/icon.png");

fn parse_hex(s: &str) -> Option<(u8, u8, u8)> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let p = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some((p(0)?, p(2)?, p(4)?))
}

/// Returns the icon to use, or None to keep the built-in one.
pub fn build(cfg: &Config) -> Option<Image<'static>> {
    let custom = cfg.custom_icon_path.trim();
    if !custom.is_empty() {
        match Image::from_path(custom) {
            Ok(img) => return Some(img),
            Err(e) => eprintln!("[phoenix] can't load custom icon: {e}"),
        }
    }

    let (tr, tg, tb) = parse_hex(&cfg.icon_color)?;
    let base = Image::from_bytes(BASE_PNG).ok()?;
    let (w, h) = (base.width(), base.height());
    let mut px = base.rgba().to_vec();

    for p in px.chunks_exact_mut(4) {
        let (r, g, b, a) = (p[0] as f32, p[1] as f32, p[2] as f32, p[3]);
        if a == 0 {
            continue;
        }
        // The flame is the warm part of the icon; the dark tile stays as is.
        let warmth = ((r - b - 40.0) / 140.0).clamp(0.0, 1.0);
        if warmth == 0.0 {
            continue;
        }
        // Keep the flame's top-to-bottom gradient as light/dark shading.
        let shade = 0.6 + 0.4 * ((g - 60.0) / 160.0).clamp(0.0, 1.0);
        let mix = |orig: f32, target: u8| orig + (target as f32 * shade - orig) * warmth;
        p[0] = mix(r, tr).round() as u8;
        p[1] = mix(g, tg).round() as u8;
        p[2] = mix(b, tb).round() as u8;
    }
    Some(Image::new_owned(px, w, h))
}
