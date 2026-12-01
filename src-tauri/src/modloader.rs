//! Loads the client mod (Vencord / Equicord / your own build) as a userscript.
//! The cached copy is used immediately so startup stays fast; a fresh copy is
//! downloaded in the background and used on the next launch.

use crate::config::Config;
use std::{fs, io::Read, path::PathBuf, thread, time::Duration};
use tauri::{AppHandle, Manager};

const VENCORD_URL: &str = "https://raw.githubusercontent.com/Vencord/builds/main/Vencord.user.js";
const EQUICORD_URL: &str =
    "https://github.com/Equicord/Equicord/releases/latest/download/Equicord.user.js";

pub fn load(app: &AppHandle, cfg: &Config) -> Option<String> {
    let (name, url) = match cfg.client_mod.as_str() {
        "none" => return None,
        "vencord" => ("vencord", VENCORD_URL.to_string()),
        "equicord" => ("equicord", EQUICORD_URL.to_string()),
        "custom" => {
            if !cfg.custom_mod_path.is_empty() {
                return fs::read_to_string(&cfg.custom_mod_path)
                    .map_err(|e| eprintln!("[phoenix] can't read custom mod: {e}"))
                    .ok();
            }
            if cfg.custom_mod_url.is_empty() {
                return None;
            }
            ("custom", cfg.custom_mod_url.clone())
        }
        other => {
            eprintln!("[phoenix] unknown client_mod '{other}'");
            return None;
        }
    };

    let cache = cache_path(app, name)?;

    if let Ok(cached) = fs::read_to_string(&cache) {
        // Refresh in the background for next launch.
        thread::spawn(move || {
            if let Some(fresh) = download(&url) {
                let _ = fs::write(&cache, fresh);
            }
        });
        return Some(cached);
    }

    // First launch: nothing cached yet, so wait for the download.
    let fresh = download(&url)?;
    let _ = fs::write(&cache, &fresh);
    Some(fresh)
}

fn cache_path(app: &AppHandle, name: &str) -> Option<PathBuf> {
    let dir = app.path().app_data_dir().ok()?.join("mods");
    fs::create_dir_all(&dir).ok()?;
    Some(dir.join(format!("{name}.user.js")))
}

fn download(url: &str) -> Option<String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(25))
        .build();
    let res = agent
        .get(url)
        .call()
        .map_err(|e| eprintln!("[phoenix] mod download failed: {e}"))
        .ok()?;
    let mut body = String::new();
    res.into_reader()
        .take(30 * 1024 * 1024)
        .read_to_string(&mut body)
        .ok()?;
    // Sanity check so an error page never gets cached as the mod.
    if body.len() < 50_000 || !body.contains("==UserScript==") {
        eprintln!("[phoenix] downloaded mod doesn't look like a userscript, ignoring");
        return None;
    }
    Some(body)
}
