#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod http;
mod modloader;

use config::Config;
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_window_state::StateFlags;

const DISCORD_URL: &str = "https://discord.com/app";

const SHELL_JS: &str = include_str!("../inject/shell.js");
const THEME_CSS: &str = include_str!("../inject/theme.css");
const DEBLOAT_CSS: &str = include_str!("../inject/debloat.css");
const TITLEBAR_CSS: &str = include_str!("../inject/titlebar.css");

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

// ---------- helpers ----------

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn build_init_script(cfg: &Config, mod_js: Option<&str>) -> String {
    let mut css = String::new();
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
        "modLoaded": mod_js.is_some(),
        "defaultPlugins": cfg.default_plugins,
    });

    let mut script = format!("window.__PHX__ = {phx};\n");
    script.push_str(SHELL_JS);
    script.push('\n');

    if let Some(m) = mod_js {
        // Userscript environment the mod expects. Must stay top-level so the
        // mod's `var Vencord = ...` becomes a real global.
        script.push_str(
            "var unsafeWindow = window;\n\
             var GM_xmlhttpRequest = window.__PHX_GM_XHR__;\n\
             var GM_info = { script: { name: 'Phoenix' }, scriptHandler: 'Phoenix', version: '0.1.0' };\n",
        );
        script.push_str(m);
        script.push('\n');
    }
    script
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
                .build(),
        )
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![phx_notify, phx_open, phx_http])
        .setup(|app| {
            let handle = app.handle().clone();
            let cfg = config::load(&handle);
            let mod_js = modloader::load(&handle, &cfg);
            let init = build_init_script(&cfg, mod_js.as_deref());

            WebviewWindowBuilder::new(
                app,
                "main",
                WebviewUrl::External(DISCORD_URL.parse().expect("valid url")),
            )
            .title("Phoenix")
            .inner_size(1280.0, 800.0)
            .min_inner_size(940.0, 560.0)
            .decorations(!cfg.mac_titlebar)
            .initialization_script(&init)
            .build()?;

            // Tray: Open / Quit
            let open_i = MenuItem::with_id(app, "open", "Open Phoenix", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit Phoenix", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open_i, &quit_i])?;
            let mut tray = TrayIconBuilder::with_id("phoenix-tray")
                .tooltip("Phoenix")
                .menu(&menu)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => show_main(app),
                    "quit" => app.exit(0),
                    _ => {}
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;

            app.manage(cfg);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let to_tray = window
                    .app_handle()
                    .try_state::<Config>()
                    .map(|c| c.close_to_tray)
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
