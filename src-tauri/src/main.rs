#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod http;
mod modloader;

use config::Config;
use std::sync::Mutex;
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_window_state::StateFlags;

const DISCORD_URL: &str = "https://discord.com/app";
const TRAY_ID: &str = "phoenix-tray";

const SHELL_JS: &str = include_str!("../inject/shell.js");
const THEME_CSS: &str = include_str!("../inject/theme.css");
const THEME_WIN_CSS: &str = include_str!("../inject/theme-windows.css");
const DEBLOAT_CSS: &str = include_str!("../inject/debloat.css");
const TITLEBAR_CSS: &str = include_str!("../inject/titlebar.css");

type SharedConfig = Mutex<Config>;

// ---------- commands callable from the Discord page ----------

#[tauri::command]
async fn phx_notify(app: AppHandle, title: String, body: String, icon: Option<String>) {
    let shown = {
        let app = app.clone();
        let (title, body) = (title.clone(), body.clone());
        tauri::async_runtime::spawn_blocking(move || toast_with_avatar(&app, &title, &body, icon))
            .await
            .unwrap_or(false)
    };
    if !shown {
        let _ = app.notification().builder().title(title).body(body).show();
    }
}

/// Downloads the sender's avatar (Discord CDN only) into a temp folder so the
/// toast can show it. Returns the local path.
fn fetch_avatar(url: &str) -> Option<std::path::PathBuf> {
    use std::io::Read;
    let mut u = url::Url::parse(url).ok()?;
    let host = u.host_str()?.to_string();
    if u.scheme() != "https"
        || !(host == "cdn.discordapp.com"
            || host == "media.discordapp.net"
            || host == "discord.com")
    {
        return None;
    }
    // Toasts need PNG/JPG, not WebP; ask the CDN for a small PNG.
    let path = u.path().replace(".webp", ".png").replace(".gif", ".png");
    u.set_path(&path);
    u.set_query(Some("size=128"));

    let dir = std::env::temp_dir().join("phoenix-avatars");
    std::fs::create_dir_all(&dir).ok()?;
    let name: String = path
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let file = dir.join(name);
    if file.exists() {
        return Some(file);
    }
    let res = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(8))
        .build()
        .get(u.as_str())
        .call()
        .ok()?;
    let mut buf = Vec::new();
    res.into_reader()
        .take(2 * 1024 * 1024)
        .read_to_end(&mut buf)
        .ok()?;
    std::fs::write(&file, buf).ok()?;
    Some(file)
}

#[cfg(windows)]
fn toast_with_avatar(app: &AppHandle, title: &str, body: &str, icon: Option<String>) -> bool {
    use tauri_winrt_notification::{IconCrop, Toast};
    let Some(avatar) = icon.as_deref().and_then(fetch_avatar) else {
        return false;
    };
    Toast::new(&app.config().identifier)
        .title(title)
        .text1(body)
        .icon(&avatar, IconCrop::Circular, "")
        .show()
        .is_ok()
}

#[cfg(not(windows))]
fn toast_with_avatar(_app: &AppHandle, _title: &str, _body: &str, _icon: Option<String>) -> bool {
    false
}

#[tauri::command]
fn phx_open(app: AppHandle, url: String) {
    if url.starts_with("https://") || url.starts_with("http://") {
        let _ = app.opener().open_url(url, None::<&str>);
    }
}

#[tauri::command]
async fn phx_http(req: http::HttpReq) -> Result<http::HttpResp, String> {
    tauri::async_runtime::spawn_blocking(move || http::perform(req))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn phx_zoom(app: AppHandle, level: f64) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_zoom(level.clamp(0.5, 2.0));
    }
}

// async so the new window isn't created on a blocked thread (Windows quirk)
#[tauri::command]
async fn phx_open_settings(app: AppHandle) {
    open_settings(&app);
}

// ---------- commands for the Settings window ----------

#[tauri::command]
fn phx_get_config(state: State<'_, SharedConfig>) -> Config {
    let cfg = state.lock().map(|c| c.clone()).unwrap_or_default();
    cfg
}

#[tauri::command]
fn phx_save_config(
    app: AppHandle,
    state: State<'_, SharedConfig>,
    cfg: Config,
) -> Result<(), String> {
    // Keep a queued plugin import that the settings page doesn't know about.
    let mut cfg = cfg;
    if cfg.pending_import.is_empty() {
        if let Ok(c) = state.lock() {
            cfg.pending_import = c.pending_import.clone();
        }
    }
    config::save(&app, &cfg)?;
    {
        use tauri_plugin_autostart::ManagerExt;
        let auto = app.autolaunch();
        let _ = if cfg.launch_at_startup {
            auto.enable()
        } else {
            auto.disable()
        };
    }
    if let Ok(mut c) = state.lock() {
        *c = cfg;
    }
    Ok(())
}

#[tauri::command]
async fn phx_restart(app: AppHandle) {
    let cfg = app
        .state::<SharedConfig>()
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default();
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.destroy();
    }
    for _ in 0..60 {
        if app.get_webview_window("main").is_none() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let _ = create_main(&app, &cfg);
}

// ---------- helpers ----------

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn open_settings(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("settings") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let _ = WebviewWindowBuilder::new(app, "settings", WebviewUrl::App("settings.html".into()))
        .title("Phoenix Settings")
        .inner_size(480.0, 700.0)
        .resizable(false)
        .theme(Some(tauri::Theme::Dark))
        .build();
}

/// Builds (or rebuilds) the main Discord window from the current config.
fn create_main(app: &AppHandle, cfg: &Config) -> tauri::Result<()> {
    let assets = modloader::load(app, cfg);
    let init = build_init_script(cfg, assets.as_ref());
    // Starts on a blank dark page, then switches to Discord once the CSP
    // bypass is in place.
    let start_hidden = std::env::args().any(|a| a == "--minimized")
        && app.get_webview_window("settings").is_none()
        && STARTED.set(()).is_ok();
    let win = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Phoenix")
        .visible(!start_hidden)
        .inner_size(1280.0, 800.0)
        .min_inner_size(940.0, 560.0)
        .decorations(cfg.titlebar_style == "native")
        .theme(Some(tauri::Theme::Dark))
        // Tauri's file-drop handler breaks Discord's own drag & drop
        // (moving servers, dragging files into chat), so turn it off.
        .disable_drag_drop_handler()
        .initialization_script(&init)
        .build()?;
    load_discord(&win);
    if !cfg.pending_import.is_empty() {
        if let Some(state) = app.try_state::<SharedConfig>() {
            if let Ok(mut c) = state.lock() {
                c.pending_import.clear();
                let _ = config::save(app, &c);
            }
        } else {
            let mut c = cfg.clone();
            c.pending_import.clear();
            let _ = config::save(app, &c);
        }
    }
    Ok(())
}

static STARTED: std::sync::OnceLock<()> = std::sync::OnceLock::new();

/// Finds Vencord/Equicord settings from the regular Discord app (or Vesktop /
/// Equibop) and queues them for import. Returns where they came from.
#[tauri::command]
fn phx_import_mod_settings(
    app: AppHandle,
    state: State<'_, SharedConfig>,
) -> Result<String, String> {
    let appdata = std::env::var("APPDATA").map_err(|_| "APPDATA not found".to_string())?;
    let base = std::path::PathBuf::from(appdata);
    let candidates = [
        (
            "Vencord",
            base.join("Vencord").join("settings").join("settings.json"),
        ),
        (
            "Equicord",
            base.join("Equicord").join("settings").join("settings.json"),
        ),
        (
            "Vesktop",
            base.join("vesktop").join("settings").join("settings.json"),
        ),
        (
            "Equibop",
            base.join("equibop").join("settings").join("settings.json"),
        ),
    ];
    for (name, path) in candidates {
        if let Ok(text) = std::fs::read_to_string(&path) {
            if serde_json::from_str::<serde_json::Value>(&text).is_ok() {
                let mut c = state.lock().map_err(|e| e.to_string())?;
                c.pending_import = text;
                config::save(&app, &c)?;
                return Ok(name.to_string());
            }
        }
    }
    Err("No Vencord or Equicord settings found from the Discord app on this PC.".into())
}

/// Vencord/Equicord userscripts keep their stylesheet on the file's very last
/// line (`_vcUserScriptRendererCss = `...``). If anything stops the script
/// before that line, the mod runs unstyled. Pull the CSS out so Phoenix can
/// hand it over up front.
fn extract_runtime_css(js: &str) -> Option<String> {
    let marker = "_vcUserScriptRendererCss=`";
    let start = js.rfind(marker)? + marker.len();
    let end = js.rfind('`')?;
    if end <= start {
        return None;
    }
    Some(js[start..end].replace("\\`", "`"))
}

fn build_init_script(cfg: &Config, assets: Option<&modloader::ModAssets>) -> String {
    let mut css = String::new();
    if let Some(mod_css) = assets.and_then(|a| a.css.as_deref()) {
        css.push_str(mod_css);
        css.push('\n');
    }
    if cfg.theme {
        match cfg.theme_style.as_str() {
            "windows" => css.push_str(THEME_WIN_CSS),
            "discord" => {}
            _ => css.push_str(THEME_CSS),
        }
    }
    if cfg.debloat {
        css.push_str(DEBLOAT_CSS);
    }
    let frameless = cfg.titlebar_style != "native";
    let titlebar = if frameless {
        "windows".to_string()
    } else {
        "native".to_string()
    };
    if frameless {
        css.push_str(TITLEBAR_CSS);
    }

    let import_settings = if cfg.pending_import.is_empty() {
        serde_json::Value::Null
    } else {
        serde_json::Value::String(cfg.pending_import.clone())
    };
    let phx = serde_json::json!({
        "css": css,
        "titlebar": titlebar,
        "nativeNotifications": cfg.native_notifications,
        "spoofDesktop": cfg.spoof_desktop,
        "importSettings": import_settings,
        "clientMod": cfg.client_mod,
        "modLoaded": assets.is_some(),
    });

    let mut script = format!("window.__PHX__ = {phx};\n");
    script.push_str(SHELL_JS);
    script.push('\n');

    if let Some(a) = assets {
        if let Some(rcss) = extract_runtime_css(&a.js) {
            let v = serde_json::Value::String(rcss);
            script.push_str(&format!("window._vcUserScriptRendererCss = {v};\n"));
        }
        // Userscript environment the mod expects. Must stay top-level so the
        // mod's `var Vencord = ...` becomes a real global.
        script.push_str(
            "var unsafeWindow = window;\n\
             var GM_xmlhttpRequest = window.__PHX_GM_XHR__;\n\
             var GM_info = { script: { name: 'Phoenix' }, scriptHandler: 'Phoenix', version: '0.2.0' };\n",
        );
        // Run it in its own function scope, like userscript managers do, so its
        // `var Vencord` doesn't block its own Object.defineProperty(window, "Vencord").
        script.push_str("(function () {\n");
        script.push_str(&a.js);
        script.push_str("\n}).call(window);\n");
    }
    script
}

/// Discord's Content-Security-Policy blocks Vencord's stylesheet and online
/// themes. On Windows we ask WebView2 (via DevTools protocol) to ignore CSP
/// for this window, then load Discord.
#[cfg(windows)]
fn load_discord(win: &WebviewWindow) {
    use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
    use windows::core::HSTRING;

    let fallback = win.clone();
    let result = win.with_webview(|wv| unsafe {
        let Ok(core) = wv.controller().CoreWebView2() else {
            return;
        };
        let nav = core.clone();
        let handler =
            CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_result, _json| {
                let _ = nav.Navigate(&HSTRING::from(DISCORD_URL));
                Ok(())
            }));
        let method = HSTRING::from("Page.setBypassCSP");
        let params = HSTRING::from(r#"{"enabled":true}"#);
        if core
            .CallDevToolsProtocolMethod(&method, &params, &handler)
            .is_err()
        {
            let _ = core.Navigate(&HSTRING::from(DISCORD_URL));
        }
    });
    if result.is_err() {
        let _ = fallback.navigate(DISCORD_URL.parse().expect("valid url"));
    }
}

#[cfg(not(windows))]
fn load_discord(win: &WebviewWindow) {
    let _ = win.navigate(DISCORD_URL.parse().expect("valid url"));
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            show_main(app)
        }))
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(
                    StateFlags::all() & !(StateFlags::VISIBLE | StateFlags::DECORATIONS),
                )
                .with_denylist(&["settings"])
                .build(),
        )
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            phx_notify,
            phx_open,
            phx_http,
            phx_open_settings,
            phx_zoom,
            phx_get_config,
            phx_save_config,
            phx_restart,
            phx_import_mod_settings
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            let cfg = config::load(&handle);
            create_main(&handle, &cfg)?;

            // Tray: Open / Settings / Quit
            let open_i = MenuItem::with_id(app, "open", "Open Phoenix", true, None::<&str>)?;
            let settings_i =
                MenuItem::with_id(app, "settings", "Phoenix Settings…", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit Phoenix", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open_i, &settings_i, &quit_i])?;
            let mut tray = TrayIconBuilder::with_id(TRAY_ID)
                .tooltip("Phoenix")
                .menu(&menu)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => show_main(app),
                    "settings" => open_settings(app),
                    "quit" => app.exit(0),
                    _ => {}
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;

            app.manage::<SharedConfig>(Mutex::new(cfg));
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            if let WindowEvent::CloseRequested { api, .. } = event {
                let to_tray = window
                    .app_handle()
                    .try_state::<SharedConfig>()
                    .map(|state| {
                        let v = state.lock().map(|c| c.close_to_tray).unwrap_or(false);
                        v
                    })
                    .unwrap_or(false);
                if to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running Phoenix");
}
