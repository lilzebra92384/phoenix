//! Loads the client mod (Vencord / Equicord / your own build) as a userscript,
//! plus its stylesheet. Cached copies are used immediately so startup stays
//! fast; fresh copies download in the background for the next launch.

use crate::config::Config;
use std::{fs, io::Read, path::PathBuf, thread, time::Duration};
use tauri::{AppHandle, Manager};

const VENCORD_JS: &str = "https://raw.githubusercontent.com/Vencord/builds/main/Vencord.user.js";
const VENCORD_CSS: &str = "https://raw.githubusercontent.com/Vencord/builds/main/Vencord.user.css";
const EQUICORD_JS: &str =
    "https://github.com/Equicord/Equicord/releases/latest/download/Equicord.user.js";
const EQUICORD_CSS: &str =
    "https://github.com/Equicord/Equicord/releases/latest/download/Equicord.user.css";

pub struct ModAssets {
    pub js: String,
    pub css: Option<String>,
}

pub fn load(app: &AppHandle, cfg: &Config) -> Option<ModAssets> {
    let (name, js_url, css_url) = match cfg.client_mod.as_str() {
        "none" => return None,
        "vencord" => (
            "vencord",
            VENCORD_JS.to_string(),
            Some(VENCORD_CSS.to_string()),
        ),
        "equicord" => (
            "equicord",
            EQUICORD_JS.to_string(),
            Some(EQUICORD_CSS.to_string()),
        ),
        "custom" => {
            let path = cfg.custom_mod_path.trim();
            if !path.is_empty() {
                let js = fs::read_to_string(path)
                    .map_err(|e| eprintln!("[phoenix] can't read custom mod: {e}"))
                    .ok()?;
                // Vencord's `pnpm buildWeb` puts Vencord.user.css next to the .js
                let css = path
                    .strip_suffix(".js")
                    .and_then(|stem| fs::read_to_string(format!("{stem}.css")).ok());
                return Some(ModAssets { js, css });
            }
            let url = cfg.custom_mod_url.trim();
            if url.is_empty() {
                return None;
            }
            let css = url.strip_suffix(".js").map(|stem| format!("{stem}.css"));
            ("custom", url.to_string(), css)
        }
        other => {
            eprintln!("[phoenix] unknown client_mod '{other}'");
            return None;
        }
    };

    let js = cached_or_download(app, &format!("{name}.user.js"), js_url, is_userscript)?;
    let css = css_url.and_then(|u| cached_or_download(app, &format!("{name}.user.css"), u, is_css));
    Some(ModAssets { js, css })
}

fn is_userscript(body: &str) -> bool {
    body.len() > 50_000 && body.contains("==UserScript==")
}

fn is_css(body: &str) -> bool {
    body.len() > 1_000 && !body.trim_start().starts_with('<')
}

fn cached_or_download(
    app: &AppHandle,
    file: &str,
    url: String,
    valid: fn(&str) -> bool,
) -> Option<String> {
    let cache = cache_path(app, file)?;
    if let Ok(cached) = fs::read_to_string(&cache) {
        thread::spawn(move || {
            if let Some(fresh) = download(&url).filter(|b| valid(b)) {
                let _ = fs::write(&cache, fresh);
            }
        });
        return Some(cached);
    }
    let fresh = download(&url).filter(|b| valid(b))?;
    let _ = fs::write(&cache, &fresh);
    Some(fresh)
}

fn cache_path(app: &AppHandle, file: &str) -> Option<PathBuf> {
    let dir = app.path().app_data_dir().ok()?.join("mods");
    fs::create_dir_all(&dir).ok()?;
    Some(dir.join(file))
}

fn download(url: &str) -> Option<String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(25))
        .build();
    let res = agent
        .get(url)
        .call()
        .map_err(|e| eprintln!("[phoenix] download failed ({url}): {e}"))
        .ok()?;
    let mut body = String::new();
    res.into_reader()
        .take(30 * 1024 * 1024)
        .read_to_string(&mut body)
        .ok()?;
    Some(body)
}
