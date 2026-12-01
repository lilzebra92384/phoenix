use serde::{Deserialize, Serialize};
use std::fs;
use tauri::{AppHandle, Manager};

/// Lives at %APPDATA%\dev.frewd.phoenix\config.json (created on first run).
/// Editable from the Phoenix Settings window.
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    /// "vencord" | "equicord" | "custom" | "none"
    pub client_mod: String,
    /// For "custom": a local Vencord.user.js you built yourself (e.g. with your userplugins).
    pub custom_mod_path: String,
    /// For "custom": or a URL to a userscript build.
    pub custom_mod_url: String,
    /// Dark macOS-style theme.
    pub theme: bool,
    /// Hide Nitro / Shop / Quests / gift buttons / download prompts.
    pub debloat: bool,
    /// Frameless window with traffic-light buttons. false = normal Windows title bar.
    pub mac_titlebar: bool,
    /// Route Discord notifications to real Windows toasts.
    pub native_notifications: bool,
    /// Closing the window hides it to the tray instead of quitting.
    pub close_to_tray: bool,
    /// Taskbar/tray icon color as "#rrggbb". Empty = default orange.
    pub icon_color: String,
    /// Use any .png / .ico file as the taskbar/tray icon instead.
    pub custom_icon_path: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            client_mod: "vencord".into(),
            custom_mod_path: String::new(),
            custom_mod_url: String::new(),
            theme: true,
            debloat: true,
            mac_titlebar: true,
            native_notifications: true,
            close_to_tray: true,
            icon_color: String::new(),
            custom_icon_path: String::new(),
        }
    }
}

pub fn load(app: &AppHandle) -> Config {
    let Ok(dir) = app.path().app_config_dir() else {
        return Config::default();
    };
    let path = dir.join("config.json");
    match fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_else(|e| {
            eprintln!("[phoenix] bad config.json ({e}), using defaults");
            Config::default()
        }),
        Err(_) => {
            let cfg = Config::default();
            let _ = save(app, &cfg);
            cfg
        }
    }
}

pub fn save(app: &AppHandle, cfg: &Config) -> Result<(), String> {
    let dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(dir.join("config.json"), json).map_err(|e| e.to_string())
}
