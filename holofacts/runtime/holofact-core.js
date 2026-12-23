// Holofacts shared runtime core: viewport mode detection, keyboard controls,
// mirrored zero-parallax HUD/OSD, and xreal-sense WebSocket head-pose filter.

export const EYE_WIDTH_PX = 1920;
export const EYE_HEIGHT_PX = 1080;
export const EYE_ASPECT = EYE_WIDTH_PX / EYE_HEIGHT_PX; // 16 / 9
export const PX_PER_DEG_XREAL_1S = 41.74; // ~1920px / 46 deg horizontal FOV at 100 % screen size

// Live spatial screen size (1 = 100 %). A larger screen spreads the same pixels over more degrees.
let screenScale = 1;

export function setScreenScale(scale) {
  const v = Number(scale);
  if (Number.isFinite(v) && v >= 0.1 && v <= 10) screenScale = v;
  return screenScale;
}

export function pxPerDeg(scale = screenScale) {
  return PX_PER_DEG_XREAL_1S / scale;
}

export const COMFORT = Object.freeze({
  disparityWarnPx: 48,
  disparityErrorPx: 64,
  divergenceErrorPx: 64,
  cardWarnPx: 18,
  safeEdgeMargin: 0.08, // 8% horizontal bezel margin for pop-out (z > 0) objects
  popoutEdgeTriggerPx: 4.0,
  minDepthGain: 0.0,
  maxDepthGain: 1.5,
  depthGainStep: 0.1,
});

export const HOLO_PALETTE = Object.freeze({
  bg: "#000000",
  panel: "rgba(5, 13, 17, 0.88)",
  panelBorder: "rgba(85, 234, 212, 0.55)",
  accent: "#55ead4",
  gold: "#f2b84b",
  blue: "#4ec4e8",
  magenta: "#c97be8",
  red: "#ea546c",
  green: "#4fd9a8",
  fg: "#d8e6e2",
  fgBright: "#e6f2ef",
  muted: "#6f8d88",
});

export const VIEW_MODES = Object.freeze(["sbs", "mono", "anaglyph", "tb"]);

export function clamp(v, lo, hi) {
  return v < lo ? lo : v > hi ? hi : v;
}

export function getInjectedConfig() {
  if (typeof window === "undefined") return {};
  return window.__HOLOFACT_CONFIG__ && typeof window.__HOLOFACT_CONFIG__ === "object"
    ? window.__HOLOFACT_CONFIG__
    : {};
}

export function getUrlParams() {
  if (typeof window === "undefined" || !window.location) {
    return new URLSearchParams();
  }
  try {
    return new URLSearchParams(window.location.search || "");
  } catch {
    return new URLSearchParams();
  }
}

export function detectInitialMode(explicitMode = "auto") {
  const params = getUrlParams();
  const cfg = getInjectedConfig();
  const raw = (params.get("mode") || cfg.mode || explicitMode || "auto").toLowerCase();

  if (VIEW_MODES.includes(raw)) {
    return raw;
  }
  if (typeof window !== "undefined") {
    const w = window.innerWidth || 0;
    const h = Math.max(1, window.innerHeight || 1);
    if (w >= 3400 && w / h >= 3.0) {
      return "sbs";
    }
  }
  return "mono";
}

export function cycleViewMode(current) {
  const idx = VIEW_MODES.indexOf(current);
  return VIEW_MODES[(idx + 1) % VIEW_MODES.length];
}

export function isStereoFullscreenMode(mode) {
  return mode === "sbs" || mode === "tb";
}

export function formatModeLabel(mode) {
  switch (mode) {
    case "sbs":
      return "Full-SBS 3D";
    case "tb":
      return "Top/Bottom 3D";
    case "anaglyph":
      return "Anaglyph Debug";
    default:
      return "Mono Preview";
  }
}

// ---------------------------------------------------------------------------
// Scoped CSS injection (never sets background or 100vh on html/body in Mono!)
// ---------------------------------------------------------------------------

let stylesInjected = false;

export function ensureHolofactStyles() {
  if (stylesInjected || typeof document === "undefined") return;
  stylesInjected = true;
  const style = document.createElement("style");
  style.id = "holofact-core-styles";
  style.textContent = `
    html.holofact-fullscreen,
    html.holofact-fullscreen body {
      margin: 0 !important;
      padding: 0 !important;
      width: 100vw !important;
      height: 100vh !important;
      background: #000000 !important;
      overflow: hidden !important;
      user-select: none;
    }
    html.holofact-cursor-hidden,
    html.holofact-cursor-hidden * {
      cursor: none !important;
    }
    .hf-root {
      position: relative;
      width: 100%;
      background: #000000;
      overflow: hidden;
      font-family: ui-sans-serif, system-ui, -apple-system, "Segoe UI", sans-serif;
      color: ${HOLO_PALETTE.fg};
      box-sizing: border-box;
    }
    .hf-root.hf-mode-mono {
      border-radius: var(--radius, 12px);
      border: 1px solid rgba(85, 234, 212, 0.22);
    }
    .hf-root.hf-mode-sbs,
    .hf-root.hf-mode-tb {
      width: 100vw !important;
      height: 100vh !important;
      border-radius: 0 !important;
      border: none !important;
    }
    .hf-root.hf-closing {
      opacity: 0 !important;
      transition: opacity 0.12s ease-out !important;
    }
    .hf-hud-layer {
      position: absolute;
      inset: 0;
      pointer-events: none;
      z-index: 40;
    }
    .hf-hud-eye {
      position: absolute;
      overflow: hidden;
      pointer-events: none;
    }
    .hf-hud-bar {
      position: absolute;
      left: 50%;
      bottom: 14px;
      transform: translateX(-50%);
      display: flex;
      align-items: center;
      gap: 8px;
      padding: 6px 12px;
      border-radius: 999px;
      background: rgba(4, 10, 14, 0.86);
      border: 1px solid rgba(85, 234, 212, 0.34);
      color: ${HOLO_PALETTE.fgBright};
      font-size: 12px;
      line-height: 1.25;
      white-space: nowrap;
      max-width: 94%;
      overflow: hidden;
      box-shadow: 0 4px 20px rgba(0, 0, 0, 0.55);
      transition: opacity 0.28s ease;
      pointer-events: auto;
    }
    .hf-mode-mono .hf-hud-sub {
      display: none !important;
    }
    .hf-hud-bar.hf-faded {
      opacity: 0;
      pointer-events: none;
    }
    .hf-hud-title {
      font-weight: 600;
      color: ${HOLO_PALETTE.accent};
      letter-spacing: 0.01em;
    }
    .hf-hud-sub {
      color: ${HOLO_PALETTE.fg};
      opacity: 0.82;
      font-size: 11px;
    }
    .hf-hud-dots {
      display: inline-flex;
      align-items: center;
      gap: 5px;
    }
    .hf-hud-dot {
      width: 6px;
      height: 6px;
      border-radius: 50%;
      background: rgba(216, 230, 226, 0.28);
      border: none;
      padding: 0;
      cursor: pointer;
    }
    .hf-hud-dot.is-active {
      background: ${HOLO_PALETTE.accent};
      transform: scale(1.25);
    }
    .hf-hud-btn {
      background: rgba(85, 234, 212, 0.1);
      border: 1px solid rgba(85, 234, 212, 0.28);
      color: ${HOLO_PALETTE.fgBright};
      border-radius: 6px;
      padding: 2px 7px;
      font-size: 11px;
      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
      cursor: pointer;
    }
    .hf-hud-btn:hover {
      background: rgba(85, 234, 212, 0.22);
    }
    .hf-hud-badge {
      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
      font-size: 10px;
      color: ${HOLO_PALETTE.muted};
      padding-left: 4px;
      border-left: 1px solid rgba(111, 141, 136, 0.3);
    }
    .hf-toast {
      position: absolute;
      left: 50%;
      top: 18px;
      transform: translateX(-50%);
      padding: 6px 14px;
      border-radius: 8px;
      background: rgba(4, 10, 14, 0.9);
      border: 1px solid rgba(85, 234, 212, 0.5);
      color: ${HOLO_PALETTE.accent};
      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
      font-size: 12px;
      font-weight: 600;
      opacity: 0;
      transition: opacity 0.18s ease;
      pointer-events: none;
      white-space: nowrap;
    }
    .hf-toast.is-visible {
      opacity: 1;
    }
  `;
  document.head.appendChild(style);
}

// ---------------------------------------------------------------------------
// Head-tracking pose client & spring/anchor filter (matches parallax_backend.cpp)
// ---------------------------------------------------------------------------

export class HeadPoseFilter {
  constructor(options = {}) {
    this.mode = options.mode === "anchor" ? "anchor" : "spring";
    this.invert = !!options.invert;
    this.springYaw = 0;
    this.springPitch = 0;
    this.smoothX = 0;
    this.smoothY = 0;
    this.smoothRoll = 0;
    this.lastTs = null;
    this.connected = false;
    this.worn = false;
    this.active = false;
    this.rawRel = [0, 0, 0];
    this.rawQuat = [1, 0, 0, 0];
  }

  recenter() {
    this.springYaw = 0;
    this.springPitch = 0;
  }

  ingest(msg, nowMs = Date.now()) {
    const dt =
      this.lastTs === null
        ? 1 / 60
        : clamp((nowMs - this.lastTs) / 1000, 0.002, 0.1);
    this.lastTs = nowMs;

    this.connected = !!msg.connected;
    this.worn = !!msg.worn;
    this.active = this.connected && this.worn;

    let targetX = 0;
    let targetY = 0;
    let targetRoll = 0;

    if (this.active) {
      const rel = Array.isArray(msg.rel) ? msg.rel : [0, 0, 0];
      const gyro = Array.isArray(msg.gyro) ? msg.gyro : [0, 0, 0];
      const quat = Array.isArray(msg.quat) ? msg.quat : [1, 0, 0, 0];
      this.rawRel = rel;
      this.rawQuat = quat;

      const relYaw = Number(rel[0]) || 0;
      const relPitch = Number(rel[1]) || 0;
      const relRoll = Number(rel[2]) || 0;

      if (this.mode === "anchor") {
        targetX = Math.tanh(relYaw / 18.0);
        targetY = Math.tanh(relPitch / 13.0);
        targetRoll = clamp(relRoll * 0.25, -6.0, 6.0);
      } else {
        const gxDeg = (Number(gyro[0]) || 0) * 57.2957795;
        const gyDeg = (Number(gyro[1]) || 0) * 57.2957795;
        const decay = Math.exp(-dt / 3.5);
        this.springYaw = this.springYaw * decay + gyDeg * dt;
        this.springPitch = this.springPitch * decay + gxDeg * dt;

        targetX = Math.tanh(this.springYaw / 14.0);
        targetY = Math.tanh(this.springPitch / 10.0);
        targetRoll = clamp(relRoll * 0.18, -5.0, 5.0);
      }
    } else {
      const decay = Math.exp(-dt / 0.8);
      this.springYaw *= decay;
      this.springPitch *= decay;
    }

    const sign = this.invert ? -1 : 1;
    targetX *= sign;
    targetY *= sign;

    const alpha = 1 - Math.exp(-dt / 0.045);
    this.smoothX += (targetX - this.smoothX) * alpha;
    this.smoothY += (targetY - this.smoothY) * alpha;
    this.smoothRoll += (targetRoll - this.smoothRoll) * alpha;

    return this.snapshot();
  }

  snapshot() {
    return {
      x: this.smoothX,
      y: this.smoothY,
      roll: this.smoothRoll,
      yawDeg: this.rawRel[0] || 0,
      pitchDeg: this.rawRel[1] || 0,
      rollDeg: this.rawRel[2] || 0,
      quat: this.rawQuat,
      connected: this.connected,
      worn: this.worn,
      active: this.active,
    };
  }
}

export class HeadTrackerClient {
  constructor(options = {}) {
    this.enabled = options.enabled !== false;
    this.filter = new HeadPoseFilter({
      mode: options.headMode || "spring",
      invert: !!options.invert,
    });
    this.ws = null;
    this.closed = false;
    this.reconnectTimer = null;
    const cfg = getInjectedConfig();
    const params = getUrlParams();
    this.wsUrl = options.wsUrl || cfg.wsUrl || params.get("ws") || "";
    this.onEvent = options.onEvent || null;
  }

  start() {
    if (!this.wsUrl || typeof WebSocket === "undefined" || this.closed) return;
    this._connect();
  }

  _connect() {
    if (this.closed || !this.wsUrl) return;
    try {
      const ws = new WebSocket(this.wsUrl);
      this.ws = ws;
      ws.onmessage = (ev) => {
        try {
          const msg = JSON.parse(ev.data);
          if (msg.type === "pose") {
            this.filter.ingest(msg, performance.now());
          } else if (msg.type === "screen") {
            setScreenScale(msg.scale);
          } else if (msg.type === "event") {
            if (msg.event === "recentered") {
              this.filter.recenter();
            }
            if (this.onEvent) this.onEvent(msg);
          }
        } catch {
          // Ignore malformed message
        }
      };
      ws.onclose = () => {
        this.ws = null;
        if (!this.closed) {
          this.reconnectTimer = setTimeout(() => this._connect(), 1000);
        }
      };
      ws.onerror = () => {
        try {
          ws.close();
        } catch {}
      };
    } catch {
      // Ignore connection errors when running standalone/offline
    }
  }

  sendCommand(cmd) {
    if (this.ws && this.ws.readyState === 1) {
      try {
        this.ws.send(JSON.stringify({ cmd }));
        return true;
      } catch {
        return false;
      }
    }
    return false;
  }

  recenter() {
    this.filter.recenter();
    this.sendCommand("recenter");
  }

  getPose() {
    if (!this.enabled) {
      return {
        x: 0,
        y: 0,
        roll: 0,
        yawDeg: 0,
        pitchDeg: 0,
        rollDeg: 0,
        quat: [1, 0, 0, 0],
        connected: this.filter.connected,
        worn: this.filter.worn,
        active: false,
      };
    }
    return this.filter.snapshot();
  }

  dispose() {
    this.closed = true;
    if (this.reconnectTimer) {
      clearTimeout(this.reconnectTimer);
      this.reconnectTimer = null;
    }
    if (this.ws) {
      try {
        this.ws.close();
      } catch {}
      this.ws = null;
    }
  }
}

// ---------------------------------------------------------------------------
// Clean viewer shutdown on Esc
// ---------------------------------------------------------------------------

let holofactReadySent = false;
let holofactClosing = false;

export function notifyHolofactReady(meta = {}) {
  if (holofactReadySent || typeof window === "undefined") return;
  const cfg = getInjectedConfig();
  if (!cfg.readyUrl) return;
  const minW = Number(cfg.expectWidth) || 0;
  const minH = Number(cfg.expectHeight) || 0;
  const deadline = performance.now() + 1400;

  const checkAndSend = () => {
    if (holofactReadySent) return;
    const w = window.innerWidth || 0;
    const h = window.innerHeight || 0;
    if ((minW > 0 && w < minW) || (minH > 0 && h < minH)) {
      if (performance.now() < deadline) {
        requestAnimationFrame(checkAndSend);
        return;
      }
    }
    holofactReadySent = true;
    try {
      if (typeof fetch !== "undefined") {
        fetch(cfg.readyUrl, {
          method: "POST",
          keepalive: true,
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ w, h, dpr: window.devicePixelRatio || 1, ...meta }),
        }).catch(() => {});
      }
    } catch {
      // Ignore
    }
  };
  requestAnimationFrame(() => requestAnimationFrame(checkAndSend));
}

export function requestViewerClose(headTracker = null, rootEl = null) {
  const cfg = getInjectedConfig();
  if (!cfg.closeUrl && !headTracker) return false;
  if (holofactClosing) return true;

  const dispatchClose = () => {
    if (headTracker) {
      headTracker.sendCommand("close");
    }
    if (cfg.closeUrl) {
      try {
        if (typeof navigator !== "undefined" && navigator.sendBeacon) {
          navigator.sendBeacon(cfg.closeUrl, "close");
        }
        if (typeof fetch !== "undefined") {
          fetch(cfg.closeUrl, { method: "POST", keepalive: true }).catch(() => {});
        }
      } catch {
        // Ignore
      }
    }
  };

  if (cfg.closeUrl) {
    holofactClosing = true;
    if (rootEl && isStereoFullscreenMode(cfg.mode || detectInitialMode())) {
      rootEl.classList.add("hf-closing");
      setTimeout(dispatchClose, 130);
    } else {
      dispatchClose();
    }
    return true;
  }
  return false;
}

// ---------------------------------------------------------------------------
// Mirrored Zero-Parallax HUD + Toast
// ---------------------------------------------------------------------------

export class HolofactHud {
  constructor(rootEl, options = {}) {
    this.rootEl = rootEl;
    this.steps = Array.isArray(options.steps) ? options.steps : [];
    this.title = options.title || "";
    this.mode = options.mode || "mono";
    this.showBar = options.showBar !== false;
    this.stepIndex = 0;
    this.paused = false;
    this.onAction = options.onAction || (() => {});
    this.idleTimer = null;
    this.toastTimer = null;

    this.layer = document.createElement("div");
    this.layer.className = "hf-hud-layer";
    this.rootEl.appendChild(this.layer);

    this.eyes = [];
    this._rebuildEyes();
  }

  setMode(mode) {
    if (this.mode !== mode) {
      this.mode = mode;
      this._rebuildEyes();
    }
    this.bumpActivity();
  }

  setState({ stepIndex, paused, mode }) {
    if (typeof mode === "string" && mode !== this.mode) {
      this.mode = mode;
      this._rebuildEyes();
    }
    if (typeof stepIndex === "number") this.stepIndex = stepIndex;
    if (typeof paused === "boolean") this.paused = paused;
    this._syncText();
    this.bumpActivity();
  }

  _rebuildEyes() {
    this.layer.innerHTML = "";
    this.eyes = [];

    const rects =
      this.mode === "sbs"
        ? [
            { left: "0%", top: "0%", width: "50%", height: "100%" },
            { left: "50%", top: "0%", width: "50%", height: "100%" },
          ]
        : this.mode === "tb"
          ? [
              { left: "0%", top: "0%", width: "100%", height: "50%" },
              { left: "0%", top: "50%", width: "100%", height: "50%" },
            ]
          : [{ left: "0%", top: "0%", width: "100%", height: "100%" }];

    for (const r of rects) {
      const eye = document.createElement("div");
      eye.className = "hf-hud-eye";
      Object.assign(eye.style, r);

      const toast = document.createElement("div");
      toast.className = "hf-toast";
      eye.appendChild(toast);

      const bar = document.createElement("div");
      bar.className = "hf-hud-bar";
      if (!this.showBar) bar.style.display = "none";

      const prevBtn = document.createElement("button");
      prevBtn.className = "hf-hud-btn";
      prevBtn.textContent = "←";
      prevBtn.title = "Previous step (←)";
      prevBtn.onclick = (e) => {
        e.stopPropagation();
        this.onAction("prev");
      };

      const nextBtn = document.createElement("button");
      nextBtn.className = "hf-hud-btn";
      nextBtn.textContent = "→";
      nextBtn.title = "Next step (→)";
      nextBtn.onclick = (e) => {
        e.stopPropagation();
        this.onAction("next");
      };

      const playBtn = document.createElement("button");
      playBtn.className = "hf-hud-btn";
      playBtn.textContent = "❚❚";
      playBtn.title = "Play/Pause (Space)";
      playBtn.onclick = (e) => {
        e.stopPropagation();
        this.onAction("togglePause");
      };

      const titleEl = document.createElement("span");
      titleEl.className = "hf-hud-title";

      const subEl = document.createElement("span");
      subEl.className = "hf-hud-sub";

      const dotsEl = document.createElement("span");
      dotsEl.className = "hf-hud-dots";

      const badgeEl = document.createElement("span");
      badgeEl.className = "hf-hud-badge";

      if (this.steps.length > 1) {
        bar.appendChild(prevBtn);
        bar.appendChild(nextBtn);
      }
      bar.appendChild(playBtn);
      bar.appendChild(titleEl);
      bar.appendChild(subEl);
      if (this.steps.length > 1) {
        bar.appendChild(dotsEl);
      }
      bar.appendChild(badgeEl);
      eye.appendChild(bar);
      this.layer.appendChild(eye);

      this.eyes.push({ eye, toast, bar, playBtn, titleEl, subEl, dotsEl, badgeEl });
    }
    this._syncText();
  }

  _syncText() {
    const step = this.steps[this.stepIndex] || null;
    const heading = step?.title || this.title || "Holofact";
    const sub = step?.subtitle || "";
    const badge =
      this.mode === "mono"
        ? "Mono · holofact-view"
        : `${formatModeLabel(this.mode)} · Esc exit`;

    for (const e of this.eyes) {
      e.titleEl.textContent = heading;
      e.subEl.textContent = sub;
      e.subEl.style.display = sub ? "" : "none";
      e.playBtn.textContent = this.paused ? "▶" : "❚❚";
      e.badgeEl.textContent = badge;

      if (this.steps.length > 1) {
        e.dotsEl.innerHTML = "";
        this.steps.forEach((_, idx) => {
          const d = document.createElement("button");
          d.className = "hf-hud-dot" + (idx === this.stepIndex ? " is-active" : "");
          d.title = this.steps[idx]?.title || `Step ${idx + 1}`;
          d.onclick = (ev) => {
            ev.stopPropagation();
            this.onAction("step", idx);
          };
          e.dotsEl.appendChild(d);
        });
      }
    }
  }

  showToast(message, durationMs = 1500) {
    for (const e of this.eyes) {
      e.toast.textContent = message;
      e.toast.classList.add("is-visible");
    }
    if (this.toastTimer) clearTimeout(this.toastTimer);
    this.toastTimer = setTimeout(() => {
      for (const e of this.eyes) {
        e.toast.classList.remove("is-visible");
      }
    }, durationMs);
  }

  bumpActivity() {
    for (const e of this.eyes) {
      e.bar.classList.remove("hf-faded");
    }
    if (this.idleTimer) clearTimeout(this.idleTimer);
    if (isStereoFullscreenMode(this.mode)) {
      this.idleTimer = setTimeout(() => {
        for (const e of this.eyes) {
          e.bar.classList.add("hf-faded");
        }
      }, 3500);
    }
  }

  dispose() {
    if (this.idleTimer) clearTimeout(this.idleTimer);
    if (this.toastTimer) clearTimeout(this.toastTimer);
    this.layer.remove();
  }
}

// ---------------------------------------------------------------------------
// Standard keyboard controls & auto-hide cursor in fullscreen stereo
// ---------------------------------------------------------------------------

export function bindHolofactKeys(handlers, opts = {}) {
  if (typeof window === "undefined") return () => {};
  const gameMode = !!opts.gameMode;
  const onKeyDown = (ev) => {
    const tag = (ev.target && ev.target.tagName) || "";
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
    if (ev.metaKey || ev.ctrlKey || ev.altKey) return;

    if (gameMode) {
      switch (ev.key) {
        case "[":
          ev.preventDefault();
          handlers.stepDepth?.(-COMFORT.depthGainStep);
          break;
        case "]":
          ev.preventDefault();
          handlers.stepDepth?.(+COMFORT.depthGainStep);
          break;
        case "R":
          if (ev.shiftKey) {
            ev.preventDefault();
            handlers.recenter?.();
          }
          break;
        case "m":
        case "M":
          ev.preventDefault();
          handlers.cycleMode?.();
          break;
        case "h":
        case "H":
          ev.preventDefault();
          handlers.toggleHeadTrack?.();
          break;
        case "Escape":
          ev.preventDefault();
          handlers.close?.();
          break;
      }
      return;
    }

    switch (ev.key) {
      case " ":
        ev.preventDefault();
        handlers.togglePause?.();
        break;
      case "ArrowLeft":
        ev.preventDefault();
        handlers.prevStep?.();
        break;
      case "ArrowRight":
        ev.preventDefault();
        handlers.nextStep?.();
        break;
      case "[":
        ev.preventDefault();
        handlers.stepDepth?.(-COMFORT.depthGainStep);
        break;
      case "]":
        ev.preventDefault();
        handlers.stepDepth?.(+COMFORT.depthGainStep);
        break;
      case "r":
      case "R":
        ev.preventDefault();
        handlers.recenter?.();
        break;
      case "m":
      case "M":
        ev.preventDefault();
        handlers.cycleMode?.();
        break;
      case "h":
      case "H":
        ev.preventDefault();
        handlers.toggleHeadTrack?.();
        break;
      case "Escape":
        ev.preventDefault();
        handlers.close?.();
        break;
      default:
        if (ev.key >= "1" && ev.key <= "9" && handlers.goToStep) {
          const idx = Number(ev.key) - 1;
          handlers.goToStep(idx);
        }
        break;
    }
  };

  window.addEventListener("keydown", onKeyDown);
  return () => window.removeEventListener("keydown", onKeyDown);
}

export function attachIdleCursorHider(enabledGetter) {
  if (typeof window === "undefined" || typeof document === "undefined") return () => {};
  let timer = null;
  const reset = () => {
    document.documentElement.classList.remove("holofact-cursor-hidden");
    if (timer) clearTimeout(timer);
    if (enabledGetter()) {
      timer = setTimeout(() => {
        if (enabledGetter()) {
          document.documentElement.classList.add("holofact-cursor-hidden");
        }
      }, 2000);
    }
  };
  window.addEventListener("pointermove", reset, { passive: true });
  window.addEventListener("pointerdown", reset, { passive: true });
  reset();
  return () => {
    if (timer) clearTimeout(timer);
    document.documentElement.classList.remove("holofact-cursor-hidden");
    window.removeEventListener("pointermove", reset);
    window.removeEventListener("pointerdown", reset);
  };
}
