# Phoenix — notes for Claude Code

Handoff from a long claude.ai chat with frewd (the owner). Read this first.

## What Phoenix is
A lightweight Windows Discord client: Rust + Tauri 2, loading discord.com in WebView2 (no bundled Chromium),
with Vencord or Equicord injected as a userscript, a graphite "macOS colors & font" theme, debloat CSS,
tray icon, settings window, and Discord-style window buttons inside Discord's own top bar.

## How it's built and shipped
- Nobody builds locally. Every push to `main` runs `.github/workflows/build.yml` on GitHub's Windows runners and
  publishes `Phoenix-setup.exe` as release `build-N` (N = run number).
  Releases page sometimes lists out of order: use `https://github.com/lilzebra92384/phoenix/releases/download/build-N/Phoenix-setup.exe`.
- Bump `version` in `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json` on each change (shown in Phoenix Settings).
- Tell frewd to quit Phoenix from the **tray** (closing only hides it) before installing a new build.

## Layout
- `src-tauri/src/main.rs`: commands (`phx_notify` avatar toasts, `phx_open`, `phx_http` GM_xmlhttpRequest bridge,
  `phx_zoom`, `phx_open_settings`, `phx_get_config`/`phx_save_config`, `phx_restart` = destroy + `create_main`),
  CSP bypass (`load_discord` → CDP `Page.setBypassCSP` then navigate), init-script assembly (`build_init_script`).
- `src-tauri/src/config.rs`: `%APPDATA%\dev.frewd.phoenix\config.json`. `titlebar_style`: "windows" (default, one bar) | "native".
- `src-tauri/src/modloader.rs`: downloads/caches Vencord/Equicord userscripts.
- `src-tauri/inject/shell.js`: runs before Discord: GM shim, notifications shim, links → system browser, zoom keys,
  screen-share fallback, opt-in "show as desktop" (rewrites gateway op 2 IDENTIFY), mod-style safety net,
  **debug panel: Ctrl+Alt+Shift+D** (copyable JSON of the top-bar DOM, mod CSS state, errors, share log).
- `src-tauri/inject/*.css`: theme, debloat, titlebar. `dist/settings.html`: settings window.
- `src-tauri/capabilities/`: discord.com remote capability + settings window capability. New commands must be added
  to `build.rs` AppManifest and the right capability (`allow-phx-...`).

## Hard-won lessons (don't repeat these mistakes)
- **Discord overwrites `<html>`'s class list.** Never key CSS off classes on `<html>`; use `body[data-phx=...]`.
- Real top-bar DOM (from frewd's debug paste): `[data-fullscreen] > bar_* > { title_* (absolute, full width),
  leading_* (72px) > backForwardButtons_*, trailing_* (inbox/help, ~60px at right) }`, bar height 32px.
- The userscript must run inside `(function(){ ... }).call(window)`; top-level `var Vencord` made its own
  `Object.defineProperty(window,'Vencord')` throw, so its last line (`_vcUserScriptRendererCss`, all its CSS) never ran.
  Phoenix also extracts that CSS and sets it before the mod runs.
- Tauri's file-drop handler breaks Discord drag & drop → `.disable_drag_drop_handler()`.
- `app.restart()` + single-instance plugin = no restart; rebuild the window instead.
- Test page-side changes headlessly: Playwright + Chrome with `add_init_script` and a fake discord.com page that
  copies the real top-bar DOM above. Rust can't be compiled in the claude.ai sandbox, so CI is the compiler.

## Open items (as of 2026-12-09)
- v0.6.0 added: theme select (mac / windows / discord, `inject/theme-windows.css`), launch at startup
  (tauri-plugin-autostart, `--minimized` starts hidden), "Import from the Discord app" (reads
  %APPDATA%\{Vencord,Equicord,vesktop,equibop}\settings\settings.json → `pending_import` → localStorage once),
  screen share capped at 1080p/30fps. All untested on real hardware.
- frewd also asked about "plugin names" (unclear what; ask).
- Builds 13–15 (v0.5.2–0.5.4) weren't confirmed; check Actions. v0.5.3 added `tauri-winrt-notification = "0.7"`
  (round avatar toasts), the most likely compile risk.
- Untested on real Discord: "Show as desktop" toggle, avatar notifications, screen-share fallback.
- Screen share: often fails to start. The sharing bar + its taskbar entry are a Chromium privacy indicator and can't be removed.
- Unanswered: what "fix the format a lil" (screen share) means, and which "mac version" thing frewd wants removed
  (Mac window buttons are already gone; maybe the "macOS colors & font" theme).

## How frewd likes to work
- Wants things super lightweight; plays Roblox (avoid anything injected into other processes / anti-cheat risk).
- Prefers being sent only changed files, not whole packages.
- Wants honest status: say clearly what's tested vs. untested.
