fn main() {
    // Declaring the app commands generates permissions (allow-phx-notify, ...)
    // so the discord.com page can only call exactly these.
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "phx_notify",
            "phx_open",
            "phx_http",
            "phx_open_settings",
            "phx_zoom",
            "phx_get_config",
            "phx_save_config",
            "phx_restart",
            "phx_import_mod_settings",
        ]),
    ))
    .expect("failed to run tauri-build");
}
