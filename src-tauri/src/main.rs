#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod http;
mod icon;
mod modloader;

use config::Config;
use std::sync::Mutex;
use tauri::{
    image::Image,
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
const DEBLOAT_CSS: &str = include_str!("../inject/debloat.css");
const TITLEBAR_CSS: &str = include_str!("../inject/titlebar.css");

type SharedConfig = Mutex<Config>;

// ---------- commands callable from the Discord page ----------

#[tauri::command]
fn phx_notify(app: AppHandle, title: String, body: String) {
    let _ = app.notification().builder().title(title).body(body).show();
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
    config::save(&app, &cfg)?;
    apply_icon(&app, &cfg);
    if let Ok(mut c) = state.lock() {
        *c = cfg;
    }
    Ok(())
}

#[tauri::command]
fn phx_restart(app: AppHandle) {
    app.restart();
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

fn owned(img: &Image<'_>) -> Image<'static> {
    Image::new_owned(img.rgba().to_vec(), img.width(), img.height())
}

fn apply_icon(app: &AppHandle, cfg: &Config) {
    let img = icon::build(cfg).or_else(|| app.default_window_icon().map(owned));
    let Some(img) = img else { return };
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_icon(img.clone());
    }
    if let Some(t) = app.tray_by_id(TRAY_ID) {
        let _ = t.set_icon(Some(img));
    }
}

fn build_init_script(cfg: &Config, assets: Option<&modloader::ModAssets>) -> String {
    let mut css = String::new();
    if let Some(mod_css) = assets.and_then(|a| a.css.as_deref()) {
        css.push_str(mod_css);
        css.push('\n');
    }
    if cfg.theme {
        css.push_str(THEME_CSS);
    }
    if cfg.debloat {
        css.push_str(DEBLOAT_CSS);
    }
    if cfg.mac_titlebar {
        css.push_str(TITLEBAR_CSS);
    }

    let phx = serde_json::json!({
        "css": css,
        "titlebar": cfg.mac_titlebar,
        "nativeNotifications": cfg.native_notifications,
        "clientMod": cfg.client_mod,
        "modLoaded": assets.is_some(),
    });

    let mut script = format!("window.__PHX__ = {phx};\n");
    script.push_str(SHELL_JS);
    script.push('\n');

    if let Some(a) = assets {
        // Userscript environment the mod expects. Must stay top-level so the
        // mod's `var Vencord = ...` becomes a real global.
        script.push_str(
            "var unsafeWindow = window;\n\
             var GM_xmlhttpRequest = window.__PHX_GM_XHR__;\n\
             var GM_info = { script: { name: 'Phoenix' }, scriptHandler: 'Phoenix', version: '0.2.0' };\n",
        );
        script.push_str(&a.js);
        script.push('\n');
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
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            phx_notify,
            phx_open,
            phx_http,
            phx_open_settings,
            phx_get_config,
            phx_save_config,
            phx_restart
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            let cfg = config::load(&handle);
            let assets = modloader::load(&handle, &cfg);
            let init = build_init_script(&cfg, assets.as_ref());

            // Starts on a blank dark page, then switches to Discord once the
            // CSP bypass is in place.
            let win = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("Phoenix")
                .inner_size(1280.0, 800.0)
                .min_inner_size(940.0, 560.0)
                .decorations(!cfg.mac_titlebar)
                .initialization_script(&init)
                .build()?;
            load_discord(&win);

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
                tray = tray.icon(owned(icon));
            }
            tray.build(app)?;

            apply_icon(&handle, &cfg);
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
