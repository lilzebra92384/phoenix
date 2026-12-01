use serde::{Deserialize, Serialize};
use std::fs;
use tauri::{AppHandle, Manager};

/// Lives at %APPDATA%\dev.frewd.phoenix\config.json (created on first run).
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
    /// Vencord plugins switched on automatically the very first time Phoenix runs.
    pub default_plugins: Vec<String>,
}

const DEFAULT_PLUGINS: &[&str] = &[
    "CallTimer",
    "CrashHandler",
    "GameActivityToggle",
    "MemberCount",
    "MessageClickActions",
    "MessageLogger",
    "PlatformIndicators",
    "ReadAllNotificationsButton",
    "SilentTyping",
    "VoiceDownload",
    "VoiceMessages",
    "VolumeBooster",
    "WhoReacted",
];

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
            default_plugins: DEFAULT_PLUGINS.iter().map(|s| s.to_string()).collect(),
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
            let _ = fs::create_dir_all(&dir);
            if let Ok(json) = serde_json::to_string_pretty(&cfg) {
                let _ = fs::write(&path, json);
            }
            cfg
        }
    }
}
