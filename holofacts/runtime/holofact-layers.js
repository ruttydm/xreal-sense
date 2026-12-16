// Holofacts Type B 2.5D Depth-Plane Runtime (HTML/SVG + data-depth)
// - Razor-sharp 1080p per-eye native DOM/SVG typography
// - Synchronized dual-viewport Left/Right eye mirroring with SVG #id rewriting
// - Exact crossed/uncrossed disparity sign convention matching XREAL 1S optics
// - Interactive click/hover/step mirroring + live head-tracked parallax + Holofact.audit()

import {
  COMFORT,
  EYE_ASPECT,
  EYE_HEIGHT_PX,
  EYE_WIDTH_PX,
  HOLO_PALETTE,
  HeadTrackerClient,
  HolofactHud,
  PX_PER_DEG_XREAL_1S,
  attachIdleCursorHider,
  bindHolofactKeys,
  clamp,
  cycleViewMode,
  detectInitialMode,
  ensureHolofactStyles,
  formatModeLabel,
  isStereoFullscreenMode,
  notifyHolofactReady,
  requestViewerClose,
} from "./holofact-core.js";

// ---------------------------------------------------------------------------
// Pure exported math & SVG rewrite helpers (unit-testable in Node)
// ---------------------------------------------------------------------------

export const MIN_LAYER_DEPTH = -1.2;
export const MAX_LAYER_DEPTH = 3.5;

export function clampDepth(depth) {
  const n = Number(depth);
  if (!Number.isFinite(n)) return 0;
  return clamp(n, MIN_LAYER_DEPTH, MAX_LAYER_DEPTH);
}

/**
 * Compute per-eye horizontal/vertical shift (px) for a depth-plane layer.
 * Convention:
 *  - depth < 0: pop-out forward (crossed disparity -> Left shifts +RIGHT, Right shifts -LEFT)
 *  - depth = 0: zero-parallax focal screen plane
 *  - depth > 0: recessed behind screen (uncrossed -> Left shifts -LEFT, Right shifts +RIGHT)
 *  - eyeSign: +1 for Left eye, -1 for Right eye
 */
export function computeLayerShiftPx({
  depth = 0,
  baseDisparityPx = 18,
  depthGain = 1.0,
  eyeSign = 1,
  headX = 0,
  headY = 0,
  parallaxPx = 28,
}) {
  const d = clampDepth(depth);
  const stereoHalf = -d * baseDisparityPx * 0.5 * depthGain * eyeSign;
  const totalDisparityPx = -d * baseDisparityPx * depthGain; // >0 crossed, <0 uncrossed
  const pX = -d * headX * parallaxPx;
  const pY = -d * headY * parallaxPx * 0.72;
  const dx = d === 0 ? 0 : stereoHalf + pX;
  const dy = d === 0 ? 0 : pY;
  return { dx, dy, totalDisparityPx };
}

/**
 * Rewrite HTML/SVG id attributes and url(#id) / href="#id" references inside a string
 * (used for unit tests and DOM cloning integrity).
 */
export function rewriteSvgIdsInString(markup, suffix = "-hf-r") {
  const ids = new Set();
  markup.replace(/\bid=(["'])([^"']+)\1/g, (_, _q, id) => {
    ids.add(id);
    return _;
  });
  if (ids.size === 0) return markup;

  let out = markup.replace(/\bid=(["'])([^"']+)\1/g, (_, q, id) => `id=${q}${id}${suffix}${q}`);
  for (const id of ids) {
    const esc = id.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    out = out.replace(new RegExp(`url\\(\\s*(["']?)#${esc}\\1\\s*\\)`, "g"), `url(#${id}${suffix})`);
    out = out.replace(
      new RegExp(`\\b(href|xlink:href)=(["'])#${esc}\\2`, "g"),
      `$1=$2#${id}${suffix}$2`
    );
    out = out.replace(
      new RegExp(`\\b(for|aria-labelledby|aria-describedby)=(["'])${esc}\\2`, "g"),
      `$1=$2${id}${suffix}$2`
    );
  }
  return out;
}

/**
 * Rewrite all duplicate DOM/SVG ids inside a cloned Right-eye DOM subtree in-place.
 */
export function rewriteClonedSubtreeIds(rootEl, suffix = "-hf-r") {
  const idMap = new Map();
  const withId = rootEl.querySelectorAll("[id]");
  for (const el of withId) {
    const oldId = el.getAttribute("id");
    if (!oldId) continue;
    const newId = `${oldId}${suffix}`;
    idMap.set(oldId, newId);
    el.setAttribute("id", newId);
  }
  if (idMap.size === 0) return;

  const all = [rootEl, ...rootEl.querySelectorAll("*")];
  for (const el of all) {
    if (!el.attributes) continue;
    for (const attr of Array.from(el.attributes)) {
      const name = attr.name;
      let val = attr.value;
      if (!val) continue;
      let changed = false;

      if (val.includes("url(#")) {
        val = val.replace(/url\(\s*["']?#([^)"'\s]+)["']?\s*\)/g, (m, refId) => {
          const mapped = idMap.get(refId);
          if (mapped) {
            changed = true;
            return `url(#${mapped})`;
          }
          return m;
        });
      }
      if ((name === "href" || name === "xlink:href") && val.startsWith("#")) {
        const mapped = idMap.get(val.slice(1));
        if (mapped) {
          val = `#${mapped}`;
          changed = true;
        }
      }
      if (name === "for" || name === "aria-labelledby" || name === "aria-describedby") {
        const parts = val.split(/\s+/).map((tok) => {
          const mapped = idMap.get(tok);
          if (mapped) changed = true;
          return mapped || tok;
        });
        val = parts.join(" ");
      }
      if (changed) {
        el.setAttribute(name, val);
      }
    }
  }
}

/**
 * Evaluate optical comfort telemetry for 2.5D depth-plane layers in canonical 1920x1080 space.
 * Each rect: { name, depth, left, right, top, bottom, isText }.
 */
export function evaluateLayersAudit(rects, opts = {}) {
  const eyeW = opts.eyeWidthPx || EYE_WIDTH_PX;
  const eyeH = opts.eyeHeightPx || EYE_HEIGHT_PX;
  const baseDisparityPx = opts.baseDisparityPx ?? 18;
  const depthGain = opts.depthGain ?? 1.0;
  const marginPx = eyeW * (opts.safeEdgeMargin ?? COMFORT.safeEdgeMargin);
  const warnPx = opts.disparityWarnPx ?? COMFORT.disparityWarnPx;
  const errPx = opts.disparityErrorPx ?? COMFORT.disparityErrorPx;
  const divErrPx = opts.divergenceErrorPx ?? COMFORT.divergenceErrorPx;
  const cardWarnPx = opts.cardWarnPx ?? COMFORT.cardWarnPx;

  let maxCrossedPx = 0;
  let maxUncrossedPx = 0;
  const windowEdgeViolations = [];
  const textCardIssues = [];
  const warnings = [];
  const errors = [];

  for (const r of rects) {
    const leftShift = computeLayerShiftPx({ depth: r.depth, baseDisparityPx, depthGain, eyeSign: +1 });
    const rightShift = computeLayerShiftPx({ depth: r.depth, baseDisparityPx, depthGain, eyeSign: -1 });
    const disp = leftShift.totalDisparityPx;

    if (disp > maxCrossedPx) maxCrossedPx = disp;
    if (disp < maxUncrossedPx) maxUncrossedPx = disp;

    if (disp > COMFORT.popoutEdgeTriggerPx) {
      const minX = Math.min(r.left + leftShift.dx, r.left + rightShift.dx);
      const maxX = Math.max(r.right + leftShift.dx, r.right + rightShift.dx);
      const hitsLeft = minX < marginPx && maxX > 0;
      const hitsRight = maxX > eyeW - marginPx && minX < eyeW;
      if (hitsLeft || hitsRight) {
        windowEdgeViolations.push({
          name: r.name,
          edge: hitsLeft && hitsRight ? "both" : hitsLeft ? "left" : "right",
          crossedPx: Math.round(disp * 10) / 10,
          minU: Math.round((minX / eyeW) * 1000) / 1000,
          maxU: Math.round((maxX / eyeW) * 1000) / 1000,
        });
      }
    }

    if (r.isText && Math.abs(disp) > cardWarnPx) {
      textCardIssues.push({
        name: r.name,
        disparityPx: Math.round(Math.abs(disp) * 10) / 10,
        reason: `Text layer exceeds ±${cardWarnPx}px from zero-parallax focal plane`,
      });
    }
  }

  const maxAbsPx = Math.max(maxCrossedPx, Math.abs(maxUncrossedPx));
  const maxAngularDeg = Math.round((maxAbsPx / PX_PER_DEG_XREAL_1S) * 100) / 100;
  const divergenceViolation = Math.abs(maxUncrossedPx) > divErrPx;

  if (maxCrossedPx > errPx) {
    errors.push(`Crossed disparity ${Math.round(maxCrossedPx * 10) / 10}px exceeds hard limit ${errPx}px`);
  } else if (maxCrossedPx > warnPx) {
    warnings.push(`Crossed disparity ${Math.round(maxCrossedPx * 10) / 10}px exceeds budget ${warnPx}px`);
  }
  if (divergenceViolation) {
    errors.push(`Uncrossed divergence ${Math.round(maxUncrossedPx * 10) / 10}px exceeds -${divErrPx}px`);
  } else if (Math.abs(maxUncrossedPx) > warnPx) {
    warnings.push(`Uncrossed disparity ${Math.round(maxUncrossedPx * 10) / 10}px exceeds budget -${warnPx}px`);
  }
  if (windowEdgeViolations.length > 0) {
    errors.push(
      `Window-edge violation on ${windowEdgeViolations.length} pop-out layer(s): ${windowEdgeViolations
        .map((v) => `${v.name}(${v.edge},+${v.crossedPx}px)`)
        .join(", ")}`
    );
  }
  if (textCardIssues.length > 0) {
    warnings.push(
      `${textCardIssues.length} text layer(s) sit too far from zero parallax (${textCardIssues
        .map((c) => `${c.name}:${c.disparityPx}px`)
        .join(", ")})`
    );
  }

  return {
    format: "layers",
    ok: errors.length === 0,
    eyeResolution: [eyeW, eyeH],
    eyeAspect: Math.round(EYE_ASPECT * 1000) / 1000,
    maxCrossedPx: Math.round(maxCrossedPx * 10) / 10,
    maxUncrossedPx: Math.round(maxUncrossedPx * 10) / 10,
    maxAngularDeg,
    budgetPx: warnPx,
    divergenceViolation,
    windowEdgeViolations,
    textCardIssues,
    stepCount: opts.stepCount ?? 0,
    stepIndex: opts.stepIndex ?? 0,
    warnings,
    errors,
  };
}

// ---------------------------------------------------------------------------
// Step matching helper (`data-step="0"`, `"0,2"`, `"1-3"`, `"all"`)
// ---------------------------------------------------------------------------

function matchesStepAttr(raw, stepIndex) {
  if (!raw || raw.trim() === "" || raw.trim() === "all") return true;
  const parts = raw.split(",").map((s) => s.trim());
  for (const part of parts) {
    if (part.includes("-")) {
      const [a, b] = part.split("-").map(Number);
      if (Number.isFinite(a) && Number.isFinite(b) && stepIndex >= a && stepIndex <= b) {
        return true;
      }
    } else if (Number(part) === stepIndex) {
      return true;
    }
  }
  return false;
}

// ---------------------------------------------------------------------------
// 2.5D Layers Styles
// ---------------------------------------------------------------------------

let layersStylesInjected = false;
function ensureLayersStyles() {
  if (layersStylesInjected || typeof document === "undefined") return;
  layersStylesInjected = true;
  const style = document.createElement("style");
  style.id = "holofact-layers-styles";
  style.textContent = `
    .hf-layers-host {
      position: relative;
      width: 100%;
      background: #000000;
      overflow: hidden;
    }
    .hf-layers-host.hf-mode-mono {
      aspect-ratio: 16 / 9;
      min-height: 360px;
    }
    .hf-layers-scaler {
      position: absolute;
      top: 0;
      left: 0;
      transform-origin: top left;
      background: #000000;
    }
    .hf-layers-eye {
      position: absolute;
      width: 1920px;
      height: 1080px;
      overflow: hidden;
      contain: layout style paint;
      background: #000000;
    }
    .hf-layers-eye-left { left: 0; top: 0; }
    .hf-layers-eye-right.hf-layout-sbs { left: 1920px; top: 0; }
    .hf-layers-eye-right.hf-layout-tb { left: 0; top: 1080px; }
    .hf-layers-stage-inner {
      position: relative;
      width: 1920px;
      height: 1080px;
      box-sizing: border-box;
    }
    .hf-layers-stage-inner [data-depth] {
      will-change: transform;
    }
    .hf-step-dimmed {
      opacity: 0.22 !important;
      transition: opacity 0.28s ease;
    }
    .hf-step-focus {
      opacity: 1 !important;
      transition: opacity 0.28s ease;
    }
  `;
  document.head.appendChild(style);
}

// ---------------------------------------------------------------------------
// 2.5D Depth-Plane Controller
// ---------------------------------------------------------------------------

class LayersHolofact {
  constructor(stageEl, options = {}) {
    ensureHolofactStyles();
    ensureLayersStyles();

    this.originalStage = stageEl;
    this.title =
      options.title || stageEl.getAttribute("data-title") || document.title || "Holofact 2.5D";
    this.baseDisparityPx =
      Number(options.baseDisparityPx ?? stageEl.getAttribute("data-base-disparity")) || 18;
    this.headParallaxPx =
      Number(options.headParallaxPx ?? stageEl.getAttribute("data-head-parallax")) || 28;
    this.mode = detectInitialMode(options.mode || stageEl.getAttribute("data-mode") || "auto");
    this.depthGain = clamp(options.depthGain ?? 1.0, COMFORT.minDepthGain, COMFORT.maxDepthGain);
    this.steps = this._discoverSteps(options.steps);
    this.stepIndex = 0;
    this.paused = false;
    this.hoverX = 0;
    this.hoverY = 0;
    this.disposed = false;

    // Preserve any author base inline transform on [data-depth] elements
    const depthEls = stageEl.querySelectorAll("[data-depth]");
    depthEls.forEach((el, idx) => {
      el.setAttribute("data-hf-depth-idx", String(idx));
      const baseT = el.style.transform || "";
      el.setAttribute("data-hf-base-transform", baseT);
    });
    // Tag interactive elements for mirrored event delegation
    const interactives = stageEl.querySelectorAll(
      "button, a, [data-interactive], [tabindex], [data-node]"
    );
    interactives.forEach((el, idx) => {
      el.setAttribute("data-hf-idx", String(idx));
    });

    // Wrap stage inside managed host
    this.hostEl = document.createElement("div");
    this.hostEl.className = "hf-root hf-layers-host";
    stageEl.parentNode.insertBefore(this.hostEl, stageEl);

    this.scalerEl = document.createElement("div");
    this.scalerEl.className = "hf-layers-scaler";
    this.hostEl.appendChild(this.scalerEl);

    this.leftEyeEl = document.createElement("div");
    this.leftEyeEl.className = "hf-layers-eye hf-layers-eye-left";
    stageEl.classList.add("hf-layers-stage-inner");
    this.leftEyeEl.appendChild(stageEl);
    this.scalerEl.appendChild(this.leftEyeEl);

    this.rightEyeEl = null;
    this.rightStage = null;
    this._observer = null;
    this._mirrorQueued = false;
    this._suppressObserver = false;
    this._lastAppliedHeadX = 0;
    this._lastAppliedHeadY = 0;

    this.headTracker = new HeadTrackerClient({
      enabled: this.headParallaxPx > 0 && options.headTrack !== false,
      headMode: options.headMode || "spring",
    });
    this.headTracker.start();

    this.hud = new HolofactHud(this.hostEl, {
      title: this.title,
      steps: this.steps,
      mode: this.mode,
      onAction: (act, val) => {
        if (act === "prev") this.prevStep();
        else if (act === "next") this.nextStep();
        else if (act === "togglePause") this.togglePause();
        else if (act === "step") this.goToStep(val);
      },
    });

    this._unbindKeys = bindHolofactKeys({
      togglePause: () => this.togglePause(),
      prevStep: () => this.prevStep(),
      nextStep: () => this.nextStep(),
      stepDepth: (delta) => this.setDepthGain(this.depthGain + delta),
      recenter: () => this.recenter(),
      cycleMode: () => this.setMode(cycleViewMode(this.mode)),
      toggleHeadTrack: () => this.toggleHeadTrack(),
      goToStep: (idx) => this.goToStep(idx),
      close: () => {
        if (!requestViewerClose(this.headTracker, this.hostEl)) {
          this.hud.showToast("Press Esc inside holofact-view to close");
        }
      },
    });

    this._unbindCursor = attachIdleCursorHider(() => isStereoFullscreenMode(this.mode));
    this._bindInteractions();
    this._onResize = () => this.resize();
    window.addEventListener("resize", this._onResize);

    this._applyModeLayout();
    this._applyStepHighlight();
    this._applyDepthTransforms(0, 0);

    this._frameCount = 0;
    this._rafId = requestAnimationFrame(() => this._tick());
    this._auditTimer = setTimeout(() => {
      if (!this.disposed) {
        try {
          console.log("[HOLOFACT_AUDIT]", JSON.stringify(this.audit()));
        } catch {}
      }
    }, 260);
  }

  _discoverSteps(optSteps) {
    if (Array.isArray(optSteps) && optSteps.length > 0) return optSteps;
    const jsonScript = document.querySelector('script[data-holofact-steps][type="application/json"]');
    if (jsonScript) {
      try {
        const parsed = JSON.parse(jsonScript.textContent || "[]");
        if (Array.isArray(parsed) && parsed.length > 0) return parsed;
      } catch {}
    }
    // Derive from unique data-step attributes
    const found = new Map();
    this.originalStage.querySelectorAll("[data-step]").forEach((el) => {
      const raw = el.getAttribute("data-step") || "";
      const num = Number(raw);
      if (Number.isInteger(num) && !found.has(num)) {
        found.set(num, {
          title: el.getAttribute("data-step-title") || `Step ${num + 1}`,
          subtitle: el.getAttribute("data-step-subtitle") || "",
        });
      }
    });
    return [...found.entries()].sort((a, b) => a[0] - b[0]).map(([, v]) => v);
  }

  _bindInteractions() {
    // Mouse hover parallax in Mono mode + synchronized click/hover across Left & Right eyes
    this._onPointerMove = (e) => {
      const rect = this.hostEl.getBoundingClientRect();
      if (rect.width > 0 && rect.height > 0) {
        const nx = ((e.clientX - rect.left) / rect.width) * 2 - 1;
        const ny = ((e.clientY - rect.top) / rect.height) * 2 - 1;
        this.hoverX = clamp(nx, -1, 1);
        this.hoverY = clamp(ny, -1, 1);
      }
      const target = e.target?.closest?.("[data-hf-idx]");
      this._setMirroredHover(target ? target.getAttribute("data-hf-idx") : null);
    };
    this._onPointerLeave = () => {
      this.hoverX = 0;
      this.hoverY = 0;
      this._setMirroredHover(null);
    };
    this._onClick = (e) => {
      const hit = e.target?.closest?.("[data-hf-idx]");
      if (!hit) return;
      const idx = hit.getAttribute("data-hf-idx");
      // If click came from Right-eye clone, forward once to canonical Left-eye node
      if (this.rightEyeEl && this.rightEyeEl.contains(hit)) {
        const leftNode = this.originalStage.querySelector(`[data-hf-idx="${idx}"]`);
        if (leftNode) {
          e.stopPropagation();
          leftNode.click();
        }
      }
      this._queueMirrorSync();
    };

    this.hostEl.addEventListener("pointermove", this._onPointerMove, { passive: true });
    this.hostEl.addEventListener("pointerleave", this._onPointerLeave, { passive: true });
    this.hostEl.addEventListener("click", this._onClick, true);
  }

  _setMirroredHover(idx) {
    this._suppressObserver = true;
    try {
      this.hostEl.querySelectorAll(".hf-hover").forEach((el) => el.classList.remove("hf-hover"));
      if (idx !== null) {
        this.hostEl
          .querySelectorAll(`[data-hf-idx="${idx}"]`)
          .forEach((el) => el.classList.add("hf-hover"));
      }
    } finally {
      this._suppressObserver = false;
    }
  }

  _ensureRightEyeClone() {
    if (this.rightEyeEl) return;
    this.rightEyeEl = document.createElement("div");
    this.rightEyeEl.className = "hf-layers-eye hf-layers-eye-right";
    this._rebuildRightEyeDom();
    this.scalerEl.appendChild(this.rightEyeEl);

    if (!this._observer && typeof MutationObserver !== "undefined") {
      this._observer = new MutationObserver(() => {
        if (this._suppressObserver) return;
        this._queueMirrorSync();
      });
      this._observer.observe(this.originalStage, {
        subtree: true,
        childList: true,
        characterData: true,
        attributes: true,
        attributeFilter: ["class", "data-active", "aria-selected", "hidden"],
      });
    }
  }

  _rebuildRightEyeDom() {
    if (!this.rightEyeEl) return;
    const clone = this.originalStage.cloneNode(true);
    rewriteClonedSubtreeIds(clone, "-hf-r");
    this.rightEyeEl.innerHTML = "";
    this.rightEyeEl.appendChild(clone);
    this.rightStage = clone;
    // Immediately apply Right-eye stereo transforms so the clone never flashes with Left-eye shift
    this._applyDepthTransformsToStage(this.rightStage, -1, this._lastAppliedHeadX, this._lastAppliedHeadY);
  }

  _queueMirrorSync() {
    if (!this.rightEyeEl || this._mirrorQueued) return;
    this._mirrorQueued = true;
    requestAnimationFrame(() => {
      this._mirrorQueued = false;
      if (!this.disposed && this.rightEyeEl) {
        this._rebuildRightEyeDom();
        const pose = this.headTracker.getPose();
        this._applyDepthTransforms(pose.x, pose.y);
      }
    });
  }

  _applyModeLayout() {
    const full = isStereoFullscreenMode(this.mode);
    document.documentElement.classList.toggle("holofact-fullscreen", full);
    this.hostEl.classList.remove("hf-mode-mono", "hf-mode-sbs", "hf-mode-tb", "hf-mode-anaglyph");
    this.hostEl.classList.add(`hf-mode-${this.mode}`);

    if (this.mode === "sbs" || this.mode === "tb") {
      this._ensureRightEyeClone();
      this.rightEyeEl.style.display = "block";
      this.rightEyeEl.classList.toggle("hf-layout-sbs", this.mode === "sbs");
      this.rightEyeEl.classList.toggle("hf-layout-tb", this.mode === "tb");
      this.scalerEl.style.width = this.mode === "sbs" ? "3840px" : "1920px";
      this.scalerEl.style.height = this.mode === "sbs" ? "1080px" : "2160px";
    } else {
      if (this.rightEyeEl) this.rightEyeEl.style.display = "none";
      this.scalerEl.style.width = "1920px";
      this.scalerEl.style.height = "1080px";
    }
    this.resize();
  }

  resize() {
    const full = isStereoFullscreenMode(this.mode);
    const availW = full ? window.innerWidth : Math.max(240, this.hostEl.clientWidth || 728);
    const availH = full ? window.innerHeight : availW / EYE_ASPECT;
    if (!full) {
      this.hostEl.style.height = `${Math.round(availH)}px`;
    } else {
      this.hostEl.style.height = "";
    }

    const baseW = this.mode === "sbs" ? 3840 : 1920;
    const baseH = this.mode === "tb" ? 2160 : 1080;
    const scaleX = availW / baseW;
    const scaleY = availH / baseH;
    const scale = full ? Math.min(scaleX, scaleY) : scaleX;
    const offsetX = full ? Math.round((availW - baseW * scale) * 0.5) : 0;
    const offsetY = full ? Math.round((availH - baseH * scale) * 0.5) : 0;
    this.scalerEl.style.transform = `translate3d(${offsetX}px, ${offsetY}px, 0) scale(${scale})`;
  }

  _applyStepHighlight() {
    if (this.steps.length === 0) return;
    this._suppressObserver = true;
    try {
      const updateStage = (stage) => {
        if (!stage) return;
        stage.querySelectorAll("[data-step]").forEach((el) => {
          const active = matchesStepAttr(el.getAttribute("data-step"), this.stepIndex);
          el.classList.toggle("hf-step-focus", active);
          el.classList.toggle("hf-step-dimmed", !active);
        });
      };
      updateStage(this.originalStage);
      updateStage(this.rightStage);
    } finally {
      this._suppressObserver = false;
    }
  }

  _applyDepthTransformsToStage(stage, eyeSign, headX, headY) {
    if (!stage) return;
    const isStereo = this.mode === "sbs" || this.mode === "tb";
    const effGain = isStereo ? this.depthGain : 0;
    const effHeadX = isStereo ? headX : this.hoverX * 0.45;
    const effHeadY = isStereo ? headY : this.hoverY * 0.45;

    const nodes = stage.querySelectorAll("[data-depth]");
    for (const el of nodes) {
      const depth = clampDepth(el.getAttribute("data-depth"));
      const baseT = el.getAttribute("data-hf-base-transform") || "";
      const { dx, dy } = computeLayerShiftPx({
        depth,
        baseDisparityPx: this.baseDisparityPx,
        depthGain: effGain,
        eyeSign,
        headX: effHeadX,
        headY: effHeadY,
        parallaxPx: this.headParallaxPx,
      });
      const rx = depth === 0 ? Math.round(dx) : Math.round(dx * 10) / 10;
      const ry = depth === 0 ? Math.round(dy) : Math.round(dy * 10) / 10;
      el.style.transform = baseT
        ? `${baseT} translate3d(${rx}px, ${ry}px, 0)`
        : `translate3d(${rx}px, ${ry}px, 0)`;
    }
  }

  _applyDepthTransforms(headX, headY) {
    this._lastAppliedHeadX = headX;
    this._lastAppliedHeadY = headY;
    this._applyDepthTransformsToStage(this.originalStage, +1, headX, headY);
    if ((this.mode === "sbs" || this.mode === "tb") && this.rightStage) {
      this._applyDepthTransformsToStage(this.rightStage, -1, headX, headY);
    }
  }

  _tick() {
    if (this.disposed) return;
    if (!this.paused) {
      const pose = this.headTracker.getPose();
      this._applyDepthTransforms(pose.x, pose.y);
    }
    this._frameCount += 1;
    if (this._frameCount === 2) {
      notifyHolofactReady({ format: "layers" });
    }
    this._rafId = requestAnimationFrame(() => this._tick());
  }

  goToStep(idx) {
    if (this.steps.length === 0) return this;
    this.stepIndex = ((idx % this.steps.length) + this.steps.length) % this.steps.length;
    this._applyStepHighlight();
    this.hud.setState({ stepIndex: this.stepIndex });
    return this;
  }

  nextStep() {
    return this.goToStep(this.stepIndex + 1);
  }

  prevStep() {
    return this.goToStep(this.stepIndex - 1);
  }

  togglePause() {
    this.paused = !this.paused;
    this.hud.setState({ paused: this.paused });
    this.hud.showToast(this.paused ? "Paused" : "Active");
    return this;
  }

  setDepthGain(next) {
    this.depthGain = clamp(Math.round(next * 100) / 100, COMFORT.minDepthGain, COMFORT.maxDepthGain);
    const pose = this.headTracker.getPose();
    this._applyDepthTransforms(pose.x, pose.y);
    this.hud.showToast(`Stereo Depth: ${Math.round(this.depthGain * 100)}%`);
    return this;
  }

  setMode(mode) {
    this.mode = mode === "anaglyph" ? "mono" : mode;
    this._applyModeLayout();
    this.hud.setState({ mode: this.mode });
    this.hud.showToast(`Mode: ${formatModeLabel(this.mode)}`);
    return this;
  }

  toggleHeadTrack() {
    this.headTracker.enabled = !this.headTracker.enabled;
    this.hud.showToast(`Head Parallax: ${this.headTracker.enabled ? "ON" : "OFF"}`);
    return this;
  }

  recenter() {
    this.headTracker.recenter();
    this.hoverX = 0;
    this.hoverY = 0;
    this._applyDepthTransforms(0, 0);
    this.hud.showToast("Recentered");
    return this;
  }

  audit(stepIdx = null) {
    const prevStep = this.stepIndex;
    const restoreStep = typeof stepIdx === "number" && stepIdx !== this.stepIndex;
    if (restoreStep) this.goToStep(stepIdx);

    const isStereo = this.mode === "sbs" || this.mode === "tb";
    const effGain = isStereo ? this.depthGain : 0;
    const effHeadX = isStereo ? this._lastAppliedHeadX : this.hoverX * 0.45;
    const effHeadY = isStereo ? this._lastAppliedHeadY : this.hoverY * 0.45;

    const stageRect = this.originalStage.getBoundingClientRect();
    const scaleX = stageRect.width > 0 ? EYE_WIDTH_PX / stageRect.width : 1;
    const scaleY = stageRect.height > 0 ? EYE_HEIGHT_PX / stageRect.height : 1;
    const rects = [];

    this.originalStage.querySelectorAll("[data-depth]").forEach((el, idx) => {
      const cs = window.getComputedStyle(el);
      if (cs.display === "none" || cs.visibility === "hidden" || Number(cs.opacity) < 0.05) {
        return;
      }
      const r = el.getBoundingClientRect();
      if (r.width < 1 || r.height < 1) return;
      const depth = clampDepth(el.getAttribute("data-depth"));
      // Subtract currently applied Left-eye shift so evaluateLayersAudit never double-counts stereo offset
      const applied = computeLayerShiftPx({
        depth,
        baseDisparityPx: this.baseDisparityPx,
        depthGain: effGain,
        eyeSign: +1,
        headX: effHeadX,
        headY: effHeadY,
        parallaxPx: this.headParallaxPx,
      });
      const textLen = (el.textContent || "").trim().length;
      const isText = el.tagName !== "SVG" && textLen > 24 && !el.hasAttribute("data-allow-popout-text");
      rects.push({
        name: el.getAttribute("data-name") || el.id || el.className?.toString()?.split(" ")[0] || `layer-${idx}`,
        depth,
        left: (r.left - stageRect.left) * scaleX - applied.dx,
        right: (r.right - stageRect.left) * scaleX - applied.dx,
        top: (r.top - stageRect.top) * scaleY - applied.dy,
        bottom: (r.bottom - stageRect.top) * scaleY - applied.dy,
        isText,
      });
    });

    const report = evaluateLayersAudit(rects, {
      eyeWidthPx: EYE_WIDTH_PX,
      eyeHeightPx: EYE_HEIGHT_PX,
      baseDisparityPx: this.baseDisparityPx,
      depthGain: this.depthGain,
      stepCount: this.steps.length,
      stepIndex: this.stepIndex,
    });

    if (restoreStep) this.goToStep(prevStep);
    return report;
  }

  dispose() {
    this.disposed = true;
    cancelAnimationFrame(this._rafId);
    if (this._auditTimer) clearTimeout(this._auditTimer);
    window.removeEventListener("resize", this._onResize);
    this.hostEl.removeEventListener("pointermove", this._onPointerMove);
    this.hostEl.removeEventListener("pointerleave", this._onPointerLeave);
    this.hostEl.removeEventListener("click", this._onClick, true);
    this._observer?.disconnect();
    this._unbindKeys?.();
    this._unbindCursor?.();
    this.headTracker.dispose();
    this.hud.dispose();
  }
}

export const HolofactLayers = {
  HOLO_PALETTE,
  COMFORT,
  mount(el, options = {}) {
    const stage = typeof el === "string" ? document.querySelector(el) : el;
    if (!stage) throw new Error("HolofactLayers.mount: stage element not found");
    const inst = new LayersHolofact(stage, options);
    if (typeof window !== "undefined") {
      window.__HOLOFACT_INSTANCE__ = inst;
      window.Holofact = {
        ...HolofactLayers,
        audit: (s = null) => inst.audit(s),
        goToStep: (i) => inst.goToStep(i),
      };
    }
    return inst;
  },
  audit(stepIdx = null) {
    if (typeof window !== "undefined" && window.__HOLOFACT_INSTANCE__) {
      return window.__HOLOFACT_INSTANCE__.audit(stepIdx);
    }
    return { ok: false, errors: ["No active HolofactLayers instance"] };
  },
};

function autoBootLayers() {
  if (typeof document === "undefined") return;
  const stage = document.querySelector('[data-holofact="layers"]');
  if (stage && !stage.dataset.hfMounted) {
    stage.dataset.hfMounted = "1";
    HolofactLayers.mount(stage);
  }
}

if (typeof document !== "undefined") {
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", autoBootLayers, { once: true });
  } else {
    autoBootLayers();
  }
}
