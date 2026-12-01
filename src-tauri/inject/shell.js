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

  // ---------- styles + macOS title bar ----------
  onReady(() => {
    if (cfg.css) {
      const s = document.createElement("style");
      s.id = "phoenix-css";
      s.textContent = cfg.css;
      document.head.appendChild(s);
    }
    if (cfg.titlebar) buildTitlebar();
  });

  function buildTitlebar() {
    document.documentElement.classList.add("phx-frameless");

    const lights = document.createElement("div");
    lights.id = "phx-lights";
    lights.innerHTML =
      '<button class="phx-l phx-close" aria-label="Close" tabindex="-1"></button>' +
      '<button class="phx-l phx-min" aria-label="Minimize" tabindex="-1"></button>' +
      '<button class="phx-l phx-max" aria-label="Zoom" tabindex="-1"></button>' +
      '<button class="phx-l phx-gear" aria-label="Phoenix Settings" title="Phoenix Settings" tabindex="-1"></button>';
    document.body.appendChild(lights);

    lights.querySelector(".phx-close").addEventListener("click", () => win()?.close());
    lights.querySelector(".phx-min").addEventListener("click", () => win()?.minimize());
    lights.querySelector(".phx-max").addEventListener("click", () => win()?.toggleMaximize());
    lights.querySelector(".phx-gear").addEventListener("click", () => invoke("phx_open_settings").catch(() => {}));

    // Keep Discord's top-bar content (back / forward arrows) clear of the lights.
    // Finds the top bar by its shape, then slides whatever sits under the lights
    // to the right. Works even when the arrows are disabled.
    const LIGHTS_END = lights.getBoundingClientRect().right || 100;
    const findTopBar = () => {
      const start = document
        .elementsFromPoint(window.innerWidth / 2, 6)
        .find((el) => !lights.contains(el) && el !== document.body && el !== document.documentElement);
      for (let el = start; el && el !== document.body; el = el.parentElement) {
        const r = el.getBoundingClientRect();
        if (r.top <= 1 && r.height >= 20 && r.height <= 64 && r.width >= window.innerWidth * 0.6) return el;
      }
      return null;
    };
    const clearTopBar = () => {
      const bar = findTopBar();
      const items = bar
        ? bar.querySelectorAll('svg, button, [role="button"]')
        : document.querySelectorAll('[aria-label="Back"], [aria-label="Forward"]');
      for (const el of items) {
        if (lights.contains(el)) continue;
        const r = el.getBoundingClientRect();
        if (!r.width || r.top > 44 || r.left > LIGHTS_END + 4) continue;
        if (el.closest('nav, [class*="guilds_"]')) continue; // server list, not the top bar
        // Move the largest left-side group holding this item, never the whole bar
        // (so the inbox / help icons on the right stay put).
        const limit = (bar ? bar.getBoundingClientRect().width : window.innerWidth) * 0.4;
        let box = el;
        while (
          box.parentElement &&
          box.parentElement !== bar &&
          box.parentElement !== document.body &&
          box.parentElement.getBoundingClientRect().width < limit
        ) box = box.parentElement;
        const current = parseFloat(box.dataset.phxShift || "0");
        const extra = LIGHTS_END + 12 - r.left;
        if (extra <= 0) continue;
        const shift = current + extra;
        box.dataset.phxShift = String(shift);
        box.style.setProperty("transform", `translateX(${shift}px)`, "important");
      }
    };
    setInterval(clearTopBar, 1000);

    const setFocus = (f) => document.documentElement.classList.toggle("phx-blurred", !f);
    window.addEventListener("focus", () => setFocus(true));
    window.addEventListener("blur", () => setFocus(false));

    // If Discord's layout has no top bar (server list reaches the very top),
    // nudge the server list down so the lights don't sit on the Home button.
    let checks = 0;
    const probe = setInterval(() => {
      if (++checks > 60) return clearInterval(probe);
      const under = document.elementsFromPoint(38, 17).find((el) => !lights.contains(el));
      if (!under || under === document.documentElement || under === document.body) return;
      const inRail = under.closest('nav[aria-label*="erver"], [class*="guilds_"]');
      document.documentElement.classList.toggle("phx-no-topbar", !!inRail);
      clearInterval(probe);
    }, 1000);

    // Drag the window from any empty spot in Discord's top bar.
    const DRAG_ZONE = 34;
    const INTERACTIVE =
      'button, a, input, textarea, select, [role="button"], [role="tab"], [role="link"], ' +
      '[role="textbox"], [role="menuitem"], [contenteditable="true"], [class*="clickable"], ' +
      '[class*="search"], [class*="iconWrapper"], #phx-lights';
    document.addEventListener(
      "mousedown",
      (e) => {
        if (e.button !== 0 || e.clientY > DRAG_ZONE) return;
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
