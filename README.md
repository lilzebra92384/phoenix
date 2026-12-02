# Phoenix

A lightweight Discord client written in Rust (Tauri). It runs the real Discord inside Windows' built-in WebView2, so it doesn't bundle its own copy of Chromium or Node.js like the official Electron app. It comes with:

- **Vencord built in.** It's downloaded on first launch and kept up to date in the background (Equicord or your own build also work).
- **A dark macOS-style theme.** Graphite greys, a blue accent, the system font, rounded menus and traffic-light window buttons.
- **Debloat.** Nitro, Shop, Quests, the gift button, "Download Apps" / "Discover" and upsell banners are hidden.
- **Ctrl+= / Ctrl+- / Ctrl+0 zoom**, like the normal app.
- **Real Windows notifications**, a tray icon (closing the window hides it to the tray), one instance only, and window size/position remembered between launches.
- **Links open in your normal browser.**

## Get the installer (no setup on your PC)

GitHub builds `Phoenix-setup.exe` for you, for free:

1. Sign in at https://github.com (make a free account if you need one).
2. Click **+** (top right) → **New repository**. Name it `phoenix`, keep it **Public** (Private works too, but its free build minutes are limited), then click **Create repository**.
3. On the new repo page, click **uploading an existing file**. Drag in **everything inside** the `phoenix` folder, including the `.github` folder. In Windows Explorer, turn on View → Show → Hidden items if you can't see `.github`. Then click **Commit changes**.
4. Open the **Actions** tab and wait for the "Build Phoenix" run to go green. The first build takes about 10–15 minutes.
5. On the repo's main page, open **Releases** on the right and download **Phoenix-setup.exe**. Run it and you're done.

If a build goes red, open it, copy the red error text and send it to Claude.

Building on your own PC instead: install Rust (rustup.rs) and the MSVC Build Tools, run `cargo install tauri-cli --version "^2" --locked`, then run `cargo tauri build` in this folder.

## Staying up to date

- **Discord itself:** always current. Phoenix loads discord.com live, so every Discord update shows up on its own.
- **Vencord:** refreshes itself in the background and uses the new version from the next launch.
- **Phoenix:** only needs rebuilding if you change its theme or code.

## Settings

Click the grey ⚙ dot next to the traffic lights, or use **Phoenix Settings…** in the tray menu. From there you can pick macOS or Windows-style window buttons, turn the theme / debloat on or off, and switch between Vencord, Equicord, or your own build.

Everything is also stored in a plain file:

After the first launch, edit `%APPDATA%\dev.frewd.phoenix\config.json`, then restart Phoenix (Quit from the tray first):

```json
{
  "client_mod": "vencord",        // "vencord" | "equicord" | "custom" | "none"
  "custom_mod_path": "",          // for "custom": path to your own Vencord.user.js
  "custom_mod_url": "",           // ...or a URL to one
  "theme": true,                  // dark macOS theme
  "debloat": true,                // hide Nitro/Shop/Quests/etc.
  "titlebar_style": "mac",        // "mac" | "windows" (Discord-style) | "native"
  "native_notifications": true,
  "close_to_tray": true
}
```

(The real file has no comments.)

## Your Vencord plugins & settings

- **Built-in Vencord plugins** are all included. Nothing is pre-enabled, so everyone who installs Phoenix starts clean and picks their own. To bring over a setup you already have:
  1. In your current Discord, go to **Settings → Vencord → Backup & Restore → Export**.
  2. In Phoenix, go to **Settings → Vencord → Backup & Restore → Import**.
- **Custom/third-party plugins** (a `userplugins` folder) need your own Vencord build:
  ```
  git clone https://github.com/Vendicated/Vencord
  cd Vencord
  pnpm install --frozen-lockfile
  (copy your plugin folders into src\userplugins\)
  pnpm buildWeb
  ```
  Then set `"client_mod": "custom"` and point `"custom_mod_path"` at the built `Vencord.user.js` in `dist\`.
- **Equicord** (300+ plugins built in): set `"client_mod": "equicord"`.

## Changing the look

The theme lives in `src-tauri/inject/theme.css`. Change the `--phx-*` colors at the top and rebuild. To test quickly, paste CSS into **Vencord → QuickCSS** first; it applies instantly.

## Notes

- Voice, video and screen share use WebView2's browser support. Windows may ask for mic/camera permission the first time.
- Discord renames its CSS classes now and then. If something in the debloat or theme stops applying, check `inject/debloat.css` / `inject/theme.css`.
- Any client mod is technically against Discord's ToS. Vencord is widely used, but that's the deal.
