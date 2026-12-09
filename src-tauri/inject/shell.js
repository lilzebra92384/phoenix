// Phoenix shell — runs before Discord's own code on every page load.
(() => {
  if (window.__PHX_SHELL__) return;
  window.__PHX_SHELL__ = true;
  if (!/(^|\.)discord\.com$/.test(location.hostname)) return;

  const cfg = window.__PHX__ || {};
  const ERRORS = [];
  window.addEventListener("error", (e) => {
    if (ERRORS.length < 8) ERRORS.push(`${String(e.message).slice(0, 160)} @${String(e.filename || "").split("/").pop()}:${e.lineno}`);
  });
  window.addEventListener("unhandledrejection", (e) => {
    if (ERRORS.length < 8) ERRORS.push("promise: " + String(e.reason && (e.reason.stack || e.reason.message) || e.reason).slice(0, 160));
  });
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

  // ---------- screen share: retry with simpler settings, log what happens ----------
  // Discord asks for specific capture settings; if WebView2 refuses them the
  // share silently never starts. Fall back step by step instead.
  const SHARE_LOG = [];
  const md = navigator.mediaDevices;
  if (md && md.getDisplayMedia) {
    const nativeGDM = md.getDisplayMedia.bind(md);
    md.getDisplayMedia = async function (opts = {}) {
      const tries = [
        // Capped at 1080p / 30fps so sharing stays light on CPU and GPU.
        {
          ...opts,
          video: {
            ...(opts.video && typeof opts.video === "object" ? opts.video : {}),
            width: { max: 1920 },
            height: { max: 1080 },
            frameRate: { ideal: 30, max: 30 },
          },
          selfBrowserSurface: "exclude",
          surfaceSwitching: "include",
          systemAudio: "include",
        },
        { video: { frameRate: { ideal: 30 } }, audio: !!opts.audio },
        { video: true },
      ];
      let lastErr;
      for (const t of tries) {
        try {
          const stream = await nativeGDM(t);
          SHARE_LOG.push("ok: " + JSON.stringify(t).slice(0, 120));
          return stream;
        } catch (e) {
          lastErr = e;
          SHARE_LOG.push(`${e && e.name}: ${String(e && e.message).slice(0, 100)} | ${JSON.stringify(t).slice(0, 120)}`);
          // The person cancelled the picker: don't pop it up again.
          if (e && e.name === "NotAllowedError" && SHARE_LOG.length > 0 && /denied|cancel|dismiss/i.test(String(e.message))) break;
        }
      }
      while (SHARE_LOG.length > 12) SHARE_LOG.shift();
      throw lastErr;
    };
  }

  // ---------- optional: show as "desktop" instead of "web" ----------
  // Rewrites the client info in Discord's gateway login (op 2 IDENTIFY) so
  // Discord treats this session as the desktop app. Opt-in only.
  if (cfg.spoofDesktop) {
    const nativeSend = WebSocket.prototype.send;
    WebSocket.prototype.send = function (data) {
      try {
        if (typeof data === "string" && data.indexOf('"op":2') !== -1) {
          const msg = JSON.parse(data);
          if (msg && msg.op === 2 && msg.d && msg.d.properties) {
            Object.assign(msg.d.properties, {
              os: "Windows",
              browser: "Discord Client",
              device: "",
              release_channel: "stable",
              os_arch: "x64",
              app_arch: "x64",
            });
            data = JSON.stringify(msg);
          }
        }
      } catch {}
      return nativeSend.call(this, data);
    };
  }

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
      this.icon = opts.icon ? String(opts.icon) : "";
      invoke("phx_notify", { title: this.title, body: this.body, icon: this.icon || null }).catch(() => {});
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

  // ---------- one-time import of plugins/settings from the Discord app ----------
  if (typeof cfg.importSettings === "string" && cfg.importSettings) {
    try {
      const key = cfg.clientMod === "equicord" ? "EquicordSettings" : "VencordSettings";
      window.localStorage.setItem(key, cfg.importSettings);
    } catch {}
  }

  // ---------- switching Vencord -> Equicord keeps your setup ----------
  if (cfg.clientMod === "equicord") {
    try {
      const ls = window.localStorage;
      if (!ls.getItem("EquicordSettings") && ls.getItem("VencordSettings")) {
        ls.setItem("EquicordSettings", ls.getItem("VencordSettings"));
      }
    } catch {}
  }

  // ---------- safety net: make sure Vencord/Equicord styles are on the page ----------
  // Their stylesheet lives in a <vencord-root> element that they attach on
  // DOMContentLoaded. If that ever gets missed, the settings pages render
  // unstyled (giant icons). Re-attach it, or load the CSS ourselves.
  const INIT_STATE = document.readyState;
  const fixModStyles = () => {
    try {
      const css = window._vcUserScriptRendererCss;
      let root = document.querySelector("vencord-root");
      if (!root && window.VencordStyles) {
        for (const st of window.VencordStyles.values()) {
          const r = st && st.dom && st.dom.closest && st.dom.closest("vencord-root");
          if (r) { root = r; break; }
        }
      }
      if (root && !root.isConnected) document.documentElement.append(root);
      const core = root && root.querySelector("#vencord-css-core");
      if (core && !core.textContent && typeof css === "string") core.textContent = css;
      if ((!root || !root.isConnected) && typeof css === "string" && !document.getElementById("phx-mod-css")) {
        const s = document.createElement("style");
        s.id = "phx-mod-css";
        s.textContent = css;
        document.head.prepend(s);
      }
    } catch {}
  };
  if (cfg.modLoaded) {
    onReady(() => {
      fixModStyles();
      let n = 0;
      const t = setInterval(() => { fixModStyles(); if (++n > 15) clearInterval(t); }, 2000);
    });
  }

  // ---------- debug info: Ctrl+Alt+Shift+D ----------
  const describe = (el) => {
    if (!el || !el.getBoundingClientRect) return null;
    const r = el.getBoundingClientRect();
    return {
      tag: el.tagName.toLowerCase(),
      cls: String(el.className && el.className.baseVal !== undefined ? el.className.baseVal : el.className || "").slice(0, 90),
      label: el.getAttribute("aria-label") || undefined,
      role: el.getAttribute("role") || undefined,
      rect: [Math.round(r.left), Math.round(r.top), Math.round(r.width), Math.round(r.height)],
    };
  };
  const debugInfo = () => {
    const info = { phx: cfg.clientMod, titlebar: cfg.titlebar, initState: INIT_STATE, w: innerWidth, h: innerHeight };
    const root = document.querySelector("vencord-root");
    info.mod = {
      vencordRoot: root ? root.isConnected : false,
      coreCss: (document.querySelector("#vencord-css-core") || {}).textContent?.length || 0,
      runtimeCss: typeof window._vcUserScriptRendererCss,
      styles: window.VencordStyles ? window.VencordStyles.size : -1,
      fallback: !!document.getElementById("phx-mod-css"),
    };
    info.points = {};
    for (const [x, y] of [[20, 10], [45, 20], [70, 20], [95, 20], [120, 20], [70, 40], [innerWidth / 2, 10]]) {
      info.points[`${Math.round(x)},${y}`] = document.elementsFromPoint(x, y).slice(0, 6).map(describe);
    }
    const center = document.elementsFromPoint(innerWidth / 2, 10).find((e) => e.id !== "phx-controls" && !e.closest("#phx-controls"));
    info.chain = [];
    for (let e = center, i = 0; e && i < 10; e = e.parentElement, i++) info.chain.push(describe(e));
    info.fullscreen = [...document.querySelectorAll("[data-fullscreen]")].slice(0, 3).map((e) => ({
      self: describe(e),
      kids: [...e.children].slice(0, 6).map((k) => ({ ...describe(k), kids: [...k.children].slice(0, 6).map(describe) })),
    }));
    info.errors = ERRORS;
    info.share = SHARE_LOG;
    info.backFwd = [...document.querySelectorAll('[class*="backForwardButtons_"]')].map((e) => ({ ...describe(e), parents: [e.parentElement, e.parentElement?.parentElement].map(describe) }));
    return JSON.stringify(info);
  };
  window.addEventListener("keydown", (e) => {
    if (!(e.ctrlKey && e.altKey && e.shiftKey && e.code === "KeyD")) return;
    e.preventDefault();
    const text = debugInfo();
    document.getElementById("phx-debug")?.remove();
    const box = document.createElement("div");
    box.id = "phx-debug";
    box.style.cssText = "position:fixed;inset:auto 20px 20px auto;width:420px;z-index:2147483647;background:#1c1c1e;color:#f2f2f7;border:1px solid #3a3a3c;border-radius:12px;padding:14px;font:13px system-ui;box-shadow:0 12px 40px rgba(0,0,0,.6)";
    box.innerHTML = '<div style="font-weight:600;margin-bottom:8px">Phoenix debug info</div><div style="opacity:.7;margin-bottom:8px">Click Copy, then paste it to Claude.</div><textarea readonly style="width:100%;height:120px;background:#0d0d0e;color:#aeaeb2;border:1px solid #3a3a3c;border-radius:8px;font:11px monospace"></textarea><div style="display:flex;gap:8px;margin-top:10px"><button data-a="copy" style="flex:1;padding:8px;border:0;border-radius:8px;background:#0a84ff;color:#fff;font-weight:600;cursor:pointer">Copy</button><button data-a="close" style="padding:8px 14px;border:0;border-radius:8px;background:#3a3a3c;color:#fff;cursor:pointer">Close</button></div>';
    box.querySelector("textarea").value = text;
    box.querySelector('[data-a="copy"]').onclick = async (ev) => {
      const ta = box.querySelector("textarea");
      ta.select();
      try { await navigator.clipboard.writeText(text); } catch { document.execCommand("copy"); }
      ev.target.textContent = "Copied ✓";
    };
    box.querySelector('[data-a="close"]').onclick = () => box.remove();
    document.body.appendChild(box);
  }, true);

  // ---------- styles + title bar ----------
  onReady(() => {
    if (cfg.css) {
      const s = document.createElement("style");
      s.id = "phoenix-css";
      s.textContent = cfg.css;
      document.head.appendChild(s);
    }
    if (cfg.titlebar === "windows") buildTitlebar();
  });

  const ICONS = {
    min: '<svg width="10" height="10" viewBox="0 0 10 10"><path d="M0 5h10" stroke="currentColor" stroke-width="1"/></svg>',
    max: '<svg width="10" height="10" viewBox="0 0 10 10"><rect x="0.5" y="0.5" width="9" height="9" fill="none" stroke="currentColor" stroke-width="1"/></svg>',
    close: '<svg width="10" height="10" viewBox="0 0 10 10"><path d="M0 0l10 10M10 0L0 10" stroke="currentColor" stroke-width="1.1"/></svg>',
    gear: '<svg width="13" height="13" viewBox="0 0 24 24"><path fill="currentColor" d="M19.4 13a7.7 7.7 0 0 0 0-2l2.1-1.6-2-3.5-2.5 1a7.6 7.6 0 0 0-1.7-1L15 3.3h-4l-.4 2.6a7.6 7.6 0 0 0-1.7 1l-2.5-1-2 3.5L6.6 11a7.7 7.7 0 0 0 0 2l-2.1 1.6 2 3.5 2.5-1a7.6 7.6 0 0 0 1.7 1l.4 2.6h4l.4-2.6a7.6 7.6 0 0 0 1.7-1l2.5 1 2-3.5zM13 15.5a3.5 3.5 0 1 1 0-7 3.5 3.5 0 0 1 0 7z" transform="translate(-1 0)"/></svg>',
  };

  function buildTitlebar() {
    const root = document.documentElement;
    // Discord rewrites <html>'s classes, so mark <body> instead.
    document.body.dataset.phx = "windows";

    const box = document.createElement("div");
    box.id = "phx-controls";
    box.innerHTML =
      `<button class="phx-w phx-min" aria-label="Minimize" tabindex="-1">${ICONS.min}</button>` +
      `<button class="phx-w phx-max" aria-label="Maximize" tabindex="-1">${ICONS.max}</button>` +
      `<button class="phx-w phx-close" aria-label="Close" tabindex="-1">${ICONS.close}</button>`;
    document.body.appendChild(box);

    // Match Discord's real top-bar height so the buttons sit centered in it.
    const BAR_SEL = '[data-fullscreen] > [class^="bar_"], [data-fullscreen] > [class*=" bar_"]';
    const syncBar = () => {
      const bar = document.querySelector(BAR_SEL);
      const h = bar ? Math.round(bar.getBoundingClientRect().height) : 0;
      if (h > 10 && h < 80) root.style.setProperty("--phx-bar-h", h + "px");
    };
    syncBar();
    setInterval(syncBar, 2000);

    box.querySelector(".phx-close").addEventListener("click", () => win()?.close());
    box.querySelector(".phx-min").addEventListener("click", () => win()?.minimize());
    box.querySelector(".phx-max").addEventListener("click", () => win()?.toggleMaximize());

    const setFocus = (f) => { if (f) delete document.body.dataset.phxBlur; else document.body.dataset.phxBlur = "1"; };
    window.addEventListener("focus", () => setFocus(true));
    window.addEventListener("blur", () => setFocus(false));

    // Drag the window from any empty spot in Discord's top bar.
    const topBarBottom = () => {
      const bar = document.querySelector(BAR_SEL);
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
