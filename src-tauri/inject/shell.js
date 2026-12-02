// Phoenix shell — runs before Discord's own code on every page load.
(() => {
  if (window.__PHX_SHELL__) return;
  window.__PHX_SHELL__ = true;
  if (!/(^|\.)discord\.com$/.test(location.hostname)) return;

  const cfg = window.__PHX__ || {};
  const tauri = () => window.__TAURI__;
  const invoke = (cmd, args) => {
    const t = tauri();
    return t && t.core ? t.core.invoke(cmd, args) : Promise.reject(new Error("tauri not ready"));
  };
  const win = () => {
    const t = tauri();
    return t && t.window ? t.window.getCurrentWindow() : null;
  };
  const onReady = (fn) =>
    document.readyState === "loading"
      ? document.addEventListener("DOMContentLoaded", fn, { once: true })
      : fn();

  // ---------- zoom: Ctrl+= / Ctrl+- / Ctrl+0 and Ctrl+scroll ----------
  // Discord removes window.localStorage later, so keep a reference now.
  const store = (() => { try { return window.localStorage; } catch { return null; } })();
  let zoom = parseFloat((store && store.getItem("phx-zoom")) || "1") || 1;
  const setZoom = (z) => {
    zoom = Math.min(2, Math.max(0.5, Math.round(z * 10) / 10));
    try { store && store.setItem("phx-zoom", String(zoom)); } catch {}
    invoke("phx_zoom", { level: zoom }).catch(() => {});
  };
  window.addEventListener("keydown", (e) => {
    if (!e.ctrlKey || e.altKey || e.metaKey) return;
    let next = null;
    if (e.code === "Equal" || e.code === "NumpadAdd" || e.key === "+" || e.key === "=") next = zoom + 0.1;
    else if (e.code === "Minus" || e.code === "NumpadSubtract" || e.key === "-") next = zoom - 0.1;
    else if (e.code === "Digit0" || e.code === "Numpad0") next = 1;
    if (next === null) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    setZoom(next);
  }, true);
  window.addEventListener("wheel", (e) => {
    if (!e.ctrlKey) return;
    e.preventDefault();
    setZoom(zoom + (e.deltaY < 0 ? 0.1 : -0.1));
  }, { capture: true, passive: false });
  if (zoom !== 1) setTimeout(() => setZoom(zoom), 300);

  // ---------- GM_xmlhttpRequest for the client mod ----------
  window.__PHX_GM_XHR__ = function (d) {
    let aborted = false;
    const req = {
      method: d.method || "GET",
      url: new URL(String(d.url), location.href).href,
      headers: d.headers || {},
      body: d.data == null ? null : typeof d.data === "string" ? d.data : JSON.stringify(d.data),
    };
    invoke("phx_http", { req })
      .then((r) => {
        if (aborted) return;
        const bin = atob(r.body_b64);
        const bytes = new Uint8Array(bin.length);
        for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
        let text;
        const getText = () => (text ??= new TextDecoder().decode(bytes));
        let response;
        switch (d.responseType) {
          case "arraybuffer": response = bytes.buffer; break;
          case "blob": response = new Blob([bytes], { type: r.content_type || "" }); break;
          case "json": try { response = JSON.parse(getText()); } catch { response = null; } break;
          default: response = getText();
        }
        const res = {
          status: r.status,
          statusText: r.status_text,
          responseHeaders: r.headers,
          finalUrl: r.final_url,
          readyState: 4,
          response,
          get responseText() { return getText(); },
        };
        d.onload && d.onload(res);
        d.onloadend && d.onloadend(res);
      })
      .catch((err) => {
        if (aborted) return;
        const res = { status: 0, statusText: String(err), error: String(err), readyState: 4,
                      responseHeaders: "", response: null, responseText: "" };
        d.onerror && d.onerror(res);
        d.onloadend && d.onloadend(res);
      });
    return { abort() { aborted = true; d.onabort && d.onabort({}); } };
  };

  // ---------- native Windows notifications ----------
  if (cfg.nativeNotifications) {
    function PhxNotification(title, opts = {}) {
      this.title = String(title);
      this.body = opts.body ? String(opts.body) : "";
      this.onclick = this.onclose = this.onerror = this.onshow = null;
      invoke("phx_notify", { title: this.title, body: this.body }).catch(() => {});
    }
    PhxNotification.permission = "granted";
    PhxNotification.requestPermission = (cb) => { cb && cb("granted"); return Promise.resolve("granted"); };
    PhxNotification.prototype.close = function () {};
    PhxNotification.prototype.addEventListener = function () {};
    PhxNotification.prototype.removeEventListener = function () {};
    try {
      Object.defineProperty(window, "Notification", { value: PhxNotification, configurable: true, writable: true });
    } catch {}
  }

  // ---------- links open in your real browser ----------
  const isDiscordHost = (h) =>
    /(^|\.)(discord\.com|discordapp\.com|discord\.gg|discord\.new|discordapp\.net|discord\.media)$/.test(h);

  const nativeOpen = window.open.bind(window);
  window.open = function (url, target, features) {
    try {
      const u = new URL(String(url), location.href);
      if (/^https?:$/.test(u.protocol) && !(isDiscordHost(u.hostname) && target === "_self")) {
        invoke("phx_open", { url: u.href }).catch(() => {});
        return null;
      }
    } catch {}
    return nativeOpen(url, target, features);
  };

  // Bubble phase: Discord's own handlers (internal navigation, "leaving Discord"
  // warning) run first; we only catch clicks it didn't handle.
  document.addEventListener("click", (e) => {
    if (e.defaultPrevented || e.button !== 0) return;
    const a = e.target && e.target.closest && e.target.closest("a[href]");
    if (!a) return;
    let u;
    try { u = new URL(a.href, location.href); } catch { return; }
    if (!/^https?:$/.test(u.protocol)) return;
    const external = !isDiscordHost(u.hostname);
    if (external || a.target === "_blank") {
      e.preventDefault();
      invoke("phx_open", { url: u.href }).catch(() => {});
    }
  });

  // ---------- switching Vencord -> Equicord keeps your setup ----------
  if (cfg.clientMod === "equicord") {
    try {
      const ls = window.localStorage;
      if (!ls.getItem("EquicordSettings") && ls.getItem("VencordSettings")) {
        ls.setItem("EquicordSettings", ls.getItem("VencordSettings"));
      }
    } catch {}
  }

  // ---------- styles + title bar ----------
  onReady(() => {
    if (cfg.css) {
      const s = document.createElement("style");
      s.id = "phoenix-css";
      s.textContent = cfg.css;
      document.head.appendChild(s);
    }
    if (cfg.titlebar === "mac" || cfg.titlebar === "windows") buildTitlebar(cfg.titlebar);
  });

  const ICONS = {
    min: '<svg width="10" height="10" viewBox="0 0 10 10"><path d="M0 5h10" stroke="currentColor" stroke-width="1"/></svg>',
    max: '<svg width="10" height="10" viewBox="0 0 10 10"><rect x="0.5" y="0.5" width="9" height="9" fill="none" stroke="currentColor" stroke-width="1"/></svg>',
    close: '<svg width="10" height="10" viewBox="0 0 10 10"><path d="M0 0l10 10M10 0L0 10" stroke="currentColor" stroke-width="1.1"/></svg>',
    gear: '<svg width="13" height="13" viewBox="0 0 24 24"><path fill="currentColor" d="M19.4 13a7.7 7.7 0 0 0 0-2l2.1-1.6-2-3.5-2.5 1a7.6 7.6 0 0 0-1.7-1L15 3.3h-4l-.4 2.6a7.6 7.6 0 0 0-1.7 1l-2.5-1-2 3.5L6.6 11a7.7 7.7 0 0 0 0 2l-2.1 1.6 2 3.5 2.5-1a7.6 7.6 0 0 0 1.7 1l.4 2.6h4l.4-2.6a7.6 7.6 0 0 0 1.7-1l2.5 1 2-3.5zM13 15.5a3.5 3.5 0 1 1 0-7 3.5 3.5 0 0 1 0 7z" transform="translate(-1 0)"/></svg>',
  };

  function buildTitlebar(style) {
    const root = document.documentElement;
    root.classList.add("phx-frameless", style === "mac" ? "phx-style-mac" : "phx-style-windows");

    const box = document.createElement("div");
    box.id = "phx-controls";
    if (style === "mac") {
      box.innerHTML =
        '<button class="phx-l phx-close" aria-label="Close" tabindex="-1"></button>' +
        '<button class="phx-l phx-min" aria-label="Minimize" tabindex="-1"></button>' +
        '<button class="phx-l phx-max" aria-label="Zoom" tabindex="-1"></button>' +
        '<button class="phx-l phx-gear" aria-label="Phoenix Settings" title="Phoenix Settings" tabindex="-1"></button>';
    } else {
      box.innerHTML =
        `<button class="phx-w phx-gear" aria-label="Phoenix Settings" title="Phoenix Settings" tabindex="-1">${ICONS.gear}</button>` +
        `<button class="phx-w phx-min" aria-label="Minimize" tabindex="-1">${ICONS.min}</button>` +
        `<button class="phx-w phx-max" aria-label="Maximize" tabindex="-1">${ICONS.max}</button>` +
        `<button class="phx-w phx-close" aria-label="Close" tabindex="-1">${ICONS.close}</button>`;
    }
    document.body.appendChild(box);

    box.querySelector(".phx-close").addEventListener("click", () => win()?.close());
    box.querySelector(".phx-min").addEventListener("click", () => win()?.minimize());
    box.querySelector(".phx-max").addEventListener("click", () => win()?.toggleMaximize());
    box.querySelector(".phx-gear").addEventListener("click", () => invoke("phx_open_settings").catch(() => {}));

    const setFocus = (f) => root.classList.toggle("phx-blurred", !f);
    window.addEventListener("focus", () => setFocus(true));
    window.addEventListener("blur", () => setFocus(false));

    // Drag the window from any empty spot in Discord's top bar.
    const topBarBottom = () => {
      const bar = document.querySelector('[data-fullscreen] > [class*="bar_"]');
      const h = bar ? bar.getBoundingClientRect().bottom : 0;
      return h > 10 && h < 80 ? h : 32;
    };
    const INTERACTIVE =
      'button, a, input, textarea, select, [role="button"], [role="tab"], [role="link"], ' +
      '[role="textbox"], [role="menuitem"], [contenteditable="true"], [class*="clickable"], ' +
      '[class*="search"], [class*="iconWrapper"], #phx-controls';
    document.addEventListener(
      "mousedown",
      (e) => {
        if (e.button !== 0 || e.clientY > topBarBottom()) return;
        if (e.target.closest && e.target.closest(INTERACTIVE)) return;
        if (document.querySelector('[class*="layerContainer"] [role="dialog"]')) return;
        e.preventDefault();
        if (e.detail === 2) win()?.toggleMaximize();
        else win()?.startDragging();
      },
      true
    );
  }
})();
