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
    /// Legacy on/off for the theme (false = Discord's own look).
    pub theme: bool,
    /// "mac" | "windows" | "discord" (Discord's own look).
    pub theme_style: String,
    /// Start Phoenix (minimized to the tray) when you log in to Windows.
    pub launch_at_startup: bool,
    /// Vencord/Equicord settings JSON waiting to be imported on next load.
    pub pending_import: String,
    /// Hide Nitro / Shop / Quests / gift buttons / download prompts.
    pub debloat: bool,
    /// "windows" = Discord-desktop-style buttons inside Discord's own top bar
    /// (default, one clean bar), "native" = the standard Windows title bar.
    pub titlebar_style: String,
    /// Route Discord notifications to real Windows toasts.
    pub native_notifications: bool,
    /// Closing the window hides it to the tray instead of quitting.
    pub close_to_tray: bool,
    /// Report "desktop" instead of "web" to Discord. Spoofs the client:
    /// against Discord's terms, can get an account flagged. Off by default.
    pub spoof_desktop: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            client_mod: "vencord".into(),
            custom_mod_path: String::new(),
            custom_mod_url: String::new(),
            theme: true,
            theme_style: "mac".into(),
            launch_at_startup: false,
            pending_import: String::new(),
            debloat: true,
            titlebar_style: "windows".into(),
            native_notifications: true,
            close_to_tray: true,
            spoof_desktop: false,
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
