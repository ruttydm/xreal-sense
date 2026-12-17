// Holofacts Type A Volumetric 3D Runtime (Three.js + Off-Axis Asymmetric Stereo)
// - Auto-detects Mono inline (T3 Code html_render) vs Full-SBS 3840x1080 (XREAL 1S)
// - Parallel off-axis asymmetric frustums (never toe-in, zero vertical disparity)
// - Seam-safe per-eye UnrealBloomPass when available (bundled in Omarchy three.min.js)
// - Crisp high-DPI CanvasTexture HUD cards + integrated orbit/steps + Holofact.audit()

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
// Pure stereo math & optical audit helpers (directly unit-testable in Node)
// ---------------------------------------------------------------------------

/**
 * Compute parallel off-axis asymmetric frustums for Left and Right eyes.
 * Convergence (zero parallax) sits at distance `convergenceDist` along -Z.
 * Left camera offset = -ipd/2 (frustum shifted +shift); Right = +ipd/2 (-shift).
 */
export function computeOffAxisFrustums({
  fovDeg = 40,
  aspect = EYE_ASPECT,
  near = 0.05,
  far = 100,
  ipd = 0.1,
  convergenceDist = 3.0,
}) {
  const safeD = Math.max(near * 2, convergenceDist);
  const top = near * Math.tan((fovDeg * Math.PI) / 360);
  const bottom = -top;
  const halfW = top * aspect;
  const halfIpd = ipd * 0.5;
  const shift = (halfIpd * near) / safeD;

  return {
    left: {
      left: -halfW + shift,
      right: halfW + shift,
      top,
      bottom,
      near,
      far,
      eyeOffsetX: -halfIpd,
    },
    right: {
      left: -halfW - shift,
      right: halfW - shift,
      top,
      bottom,
      near,
      far,
      eyeOffsetX: +halfIpd,
    },
  };
}

/**
 * Project a 3D point in camera-local space (looking down -Z, +X right, +Y up)
 * through an asymmetric frustum centered at eyeOffsetX.
 */
export function projectCamLocalPoint(pt, frustum) {
  const x = pt[0] - frustum.eyeOffsetX;
  const y = pt[1];
  const z = pt[2]; // Negative in front of camera
  if (z >= -frustum.near * 0.5) {
    return { ndcX: NaN, ndcY: NaN, ndcZ: NaN, behindCamera: true };
  }
  const negZ = -z;
  const l = frustum.left;
  const r = frustum.right;
  const b = frustum.bottom;
  const t = frustum.top;
  const n = frustum.near;
  const f = frustum.far;

  const ndcX = ((2 * n) / (r - l)) * (x / negZ) - (r + l) / (r - l);
  const ndcY = ((2 * n) / (t - b)) * (y / negZ) - (t + b) / (t - b);
  const ndcZ = (-(f + n) * z - 2 * f * n) / ((f - n) * negZ);
  return { ndcX, ndcY, ndcZ, behindCamera: false };
}

/**
 * Evaluate optical comfort telemetry from projected stereo item samples.
 * Each item: { name, isCard, points: Array<{ ndcLx, ndcLy, ndcRx, ndcRy }> }.
 */
export function evaluateStereoAudit(items, opts = {}) {
  const eyeW = opts.eyeWidthPx || EYE_WIDTH_PX;
  const eyeH = opts.eyeHeightPx || EYE_HEIGHT_PX;
  const eyeAspect = eyeW / eyeH;
  const margin = opts.safeEdgeMargin ?? COMFORT.safeEdgeMargin;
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

  for (const item of items) {
    if (!item.points || item.points.length === 0) continue;
    let itemMaxCrossed = -Infinity;
    let itemMaxAbs = 0;
    let popoutMinX = Infinity;
    let popoutMaxX = -Infinity;
    let anyInFrame = false;

    for (const p of item.points) {
      if (
        !Number.isFinite(p.ndcLx) ||
        !Number.isFinite(p.ndcRx) ||
        !Number.isFinite(p.ndcLy) ||
        !Number.isFinite(p.ndcRy)
      ) {
        continue;
      }
      // Skip points completely outside vertical frame
      if (Math.min(Math.abs(p.ndcLy), Math.abs(p.ndcRy)) > 1.05) continue;
      if (Math.min(Math.abs(p.ndcLx), Math.abs(p.ndcRx)) > 1.15) continue;
      anyInFrame = true;

      // Crossed (+): Left eye shifts right (ndcLx > ndcRx)
      const dispPx = (p.ndcLx - p.ndcRx) * 0.5 * eyeW;
      if (dispPx > maxCrossedPx) maxCrossedPx = dispPx;
      if (dispPx < maxUncrossedPx) maxUncrossedPx = dispPx;
      if (dispPx > itemMaxCrossed) itemMaxCrossed = dispPx;
      if (Math.abs(dispPx) > itemMaxAbs) itemMaxAbs = Math.abs(dispPx);

      // Only protruding vertices (crossed > trigger) can trigger bezel window-edge violations
      if (dispPx > COMFORT.popoutEdgeTriggerPx) {
        const uL = (p.ndcLx + 1) * 0.5;
        const uR = (p.ndcRx + 1) * 0.5;
        popoutMinX = Math.min(popoutMinX, uL, uR);
        popoutMaxX = Math.max(popoutMaxX, uL, uR);
      }
    }

    if (!anyInFrame) continue;

    // Window-edge violation: protruding points clipping/touching left/right 8% bezel
    if (popoutMinX < Infinity) {
      const hitsLeft = popoutMinX < margin && popoutMaxX > 0;
      const hitsRight = popoutMaxX > 1 - margin && popoutMinX < 1;
      if (hitsLeft || hitsRight) {
        windowEdgeViolations.push({
          name: item.name,
          edge: hitsLeft && hitsRight ? "both" : hitsLeft ? "left" : "right",
          crossedPx: round1(itemMaxCrossed),
          minU: round3(popoutMinX),
          maxU: round3(popoutMaxX),
        });
      }
    }

    if (item.isCard && itemMaxAbs > cardWarnPx) {
      textCardIssues.push({
        name: item.name,
        disparityPx: round1(itemMaxAbs),
        reason: `Text card exceeds ±${cardWarnPx}px from zero-parallax plane`,
      });
    }
  }

  const maxAbsPx = Math.max(maxCrossedPx, Math.abs(maxUncrossedPx));
  const maxAngularDeg = maxAbsPx / PX_PER_DEG_XREAL_1S;
  const divergenceViolation = Math.abs(maxUncrossedPx) > divErrPx;

  if (Math.abs(eyeAspect - EYE_ASPECT) > 0.01) {
    errors.push(`Invalid per-eye aspect ratio ${round3(eyeAspect)} (expected 16/9 = 1.778)`);
  }
  if (maxCrossedPx > errPx) {
    errors.push(`Crossed disparity ${round1(maxCrossedPx)}px exceeds hard limit ${errPx}px`);
  } else if (maxCrossedPx > warnPx) {
    warnings.push(`Crossed disparity ${round1(maxCrossedPx)}px exceeds comfort budget ${warnPx}px`);
  }
  if (divergenceViolation) {
    errors.push(
      `Wall-eyed divergence: uncrossed disparity ${round1(maxUncrossedPx)}px exceeds -${divErrPx}px`
    );
  } else if (Math.abs(maxUncrossedPx) > warnPx) {
    warnings.push(`Uncrossed disparity ${round1(maxUncrossedPx)}px exceeds comfort budget -${warnPx}px`);
  }
  if (windowEdgeViolations.length > 0) {
    errors.push(
      `Window-edge violation on ${windowEdgeViolations.length} foreground object(s): ${windowEdgeViolations
        .map((v) => `${v.name}(${v.edge},+${v.crossedPx}px)`)
        .join(", ")}`
    );
  }
  if (textCardIssues.length > 0) {
    warnings.push(
      `${textCardIssues.length} text card(s) sit too far from zero-parallax plane (${textCardIssues
        .map((c) => `${c.name}:${c.disparityPx}px`)
        .join(", ")})`
    );
  }

  return {
    format: "volumetric",
    ok: errors.length === 0,
    eyeResolution: [eyeW, eyeH],
    eyeAspect: round3(eyeAspect),
    maxCrossedPx: round1(maxCrossedPx),
    maxUncrossedPx: round1(maxUncrossedPx),
    maxAngularDeg: round2(maxAngularDeg),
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

function round1(n) {
  return Math.round(n * 10) / 10;
}
function round2(n) {
  return Math.round(n * 100) / 100;
}
function round3(n) {
  return Math.round(n * 1000) / 1000;
}

// ---------------------------------------------------------------------------
// Automatic Three.js loader (local offline Omarchy bundle -> jsDelivr fallback)
// ---------------------------------------------------------------------------

const CDN_THREE_URL = "https://cdn.jsdelivr.net/npm/three@0.180.0/build/three.module.min.js";

function loadClassicScript(src) {
  return new Promise((resolve, reject) => {
    const s = document.createElement("script");
    s.src = src;
    s.async = false;
    s.onload = () => resolve();
    s.onerror = () => reject(new Error(`Failed to load script ${src}`));
    document.head.appendChild(s);
  });
}

async function ensureThreeLoaded() {
  if (typeof globalThis === "undefined") return null;
  if (globalThis.THREE) return globalThis.THREE;
  if (typeof document === "undefined") return null;

  const isLocalServer =
    typeof window !== "undefined" &&
    window.location &&
    (window.location.hostname === "127.0.0.1" || window.location.hostname === "localhost");

  if (isLocalServer) {
    try {
      await loadClassicScript("/runtime/three.min.js");
      if (globalThis.THREE) return globalThis.THREE;
    } catch {
      // Fall through to CDN fallback
    }
  }

  const mod = await import(CDN_THREE_URL);
  const copy = { ...mod };
  globalThis.THREE = copy;
  return copy;
}

export const THREE = await ensureThreeLoaded();

// ---------------------------------------------------------------------------
// High-DPI Crisp CanvasTexture Floating Card Builder
// ---------------------------------------------------------------------------

function wrapCanvasText(ctx, text, maxW) {
  const out = [];
  const paragraphs = String(text || "").split("\n");
  for (const para of paragraphs) {
    if (!para.trim()) {
      out.push("");
      continue;
    }
    const words = para.split(/\s+/);
    let line = "";
    for (const word of words) {
      const test = line ? `${line} ${word}` : word;
      if (ctx.measureText(test).width > maxW && line) {
        out.push(line);
        line = word;
      } else {
        line = test;
      }
    }
    if (line) out.push(line);
  }
  return out;
}

function drawRoundedRect(ctx, x, y, w, h, r) {
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.lineTo(x + w - r, y);
  ctx.quadraticCurveTo(x + w, y, x + w, y + r);
  ctx.lineTo(x + w, y + h - r);
  ctx.quadraticCurveTo(x + w, y + h, x + w - r, y + h);
  ctx.lineTo(x + r, y + h);
  ctx.quadraticCurveTo(x, y + h, x, y + h - r);
  ctx.lineTo(x, y + r);
  ctx.quadraticCurveTo(x, y, x + r, y);
  ctx.closePath();
}

function createCardObject(opts, maxAnisotropy = 8) {
  const widthWorld = Number(opts.width) || 1.05;
  const isCompactLabel = !opts.body && !opts.code && !opts.badge;
  const pxW = isCompactLabel
    ? clamp(Math.round(widthWorld * 1200), 384, 768)
    : clamp(Math.round(widthWorld * 960), 640, 1536);
  const canvas = document.createElement("canvas");
  const ctx = canvas.getContext("2d");

  const state = {
    title: opts.title || "",
    body: opts.body || "",
    code: opts.code || "",
    badge: opts.badge || "",
    accent: opts.accent || HOLO_PALETTE.accent,
    bg: opts.bg || "rgba(3, 9, 13, 0.95)",
    widthWorld,
  };

  let mesh = null;
  let texture = null;
  let lastPxH = 0;

  function renderCanvas() {
    const compact = !state.body && !state.code && !state.badge;
    if (compact) {
      const pxH = Math.round(pxW * 0.34);
      canvas.width = pxW;
      canvas.height = pxH;
      ctx.clearRect(0, 0, pxW, pxH);
      drawRoundedRect(ctx, 4, 4, pxW - 8, pxH - 8, Math.round(pxH * 0.24));
      ctx.fillStyle = state.bg;
      ctx.fill();
      ctx.lineWidth = 3;
      ctx.strokeStyle = state.accent;
      ctx.globalAlpha = 0.72;
      ctx.stroke();
      ctx.globalAlpha = 1.0;

      const fontSize = Math.round(pxH * 0.54);
      ctx.font = `700 ${fontSize}px ui-sans-serif, system-ui, -apple-system, sans-serif`;
      ctx.fillStyle = "#e2f2ee";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(state.title, pxW * 0.5, pxH * 0.52, pxW - 36);
      ctx.textAlign = "left";
      finalizeTexture(pxH);
      return;
    }

    const padX = 44;
    const padY = 34;
    const innerW = pxW - padX * 2;
    const titleFont = "700 46px ui-sans-serif, system-ui, -apple-system, sans-serif";
    const bodyFont = "400 31px ui-sans-serif, system-ui, -apple-system, sans-serif";
    const codeFont = "500 28px ui-monospace, SFMono-Regular, Menlo, monospace";
    const badgeFont = "700 23px ui-monospace, SFMono-Regular, Menlo, monospace";

    ctx.font = titleFont;
    const titleLines = state.title ? wrapCanvasText(ctx, state.title, innerW) : [];
    ctx.font = bodyFont;
    const bodyLines = state.body ? wrapCanvasText(ctx, state.body, innerW) : [];
    const codeLines = state.code ? String(state.code).split("\n") : [];

    let h = padY * 2;
    if (state.badge) h += 38;
    if (titleLines.length) h += titleLines.length * 56 + 12;
    if (bodyLines.length) h += bodyLines.length * 42 + 8;
    if (codeLines.length) h += codeLines.length * 36 + 34;
    const pxH = Math.max(168, Math.ceil(h));

    canvas.width = pxW;
    canvas.height = pxH;

    ctx.clearRect(0, 0, pxW, pxH);
    drawRoundedRect(ctx, 5, 5, pxW - 10, pxH - 10, 28);
    ctx.fillStyle = state.bg;
    ctx.fill();

    // Subtle hairline border (reduced alpha prevents OLED/birdbath halation around card edges)
    ctx.lineWidth = 3;
    ctx.strokeStyle = state.accent;
    ctx.globalAlpha = 0.65;
    ctx.stroke();
    ctx.globalAlpha = 1.0;

    let y = padY;
    ctx.textAlign = "left";
    ctx.textBaseline = "top";

    if (state.badge) {
      ctx.font = badgeFont;
      ctx.fillStyle = state.accent;
      ctx.fillText(state.badge.toUpperCase(), padX, y);
      y += 38;
    }
    if (titleLines.length) {
      ctx.font = titleFont;
      ctx.fillStyle = "#e2f2ee";
      for (const line of titleLines) {
        ctx.fillText(line, padX, y);
        y += 56;
      }
      y += 10;
    }
    if (bodyLines.length) {
      ctx.font = bodyFont;
      ctx.fillStyle = "#bdd4ce";
      for (const line of bodyLines) {
        ctx.fillText(line, padX, y);
        y += 42;
      }
      y += 10;
    }
    if (codeLines.length) {
      const boxH = codeLines.length * 36 + 24;
      drawRoundedRect(ctx, padX - 10, y, innerW + 20, boxH, 14);
      ctx.fillStyle = "rgba(0, 0, 0, 0.72)";
      ctx.fill();
      ctx.strokeStyle = "rgba(111, 141, 136, 0.42)";
      ctx.lineWidth = 2;
      ctx.stroke();
      ctx.font = codeFont;
      ctx.fillStyle = state.accent;
      let cy = y + 12;
      for (const line of codeLines) {
        ctx.fillText(line, padX + 6, cy);
        cy += 36;
      }
    }

    finalizeTexture(pxH);
  }

  function buildTexture() {
    const tex = new THREE.CanvasTexture(canvas);
    tex.colorSpace = THREE.SRGBColorSpace;
    tex.anisotropy = maxAnisotropy;
    tex.minFilter = THREE.LinearMipmapLinearFilter;
    tex.magFilter = THREE.LinearFilter;
    return tex;
  }

  function finalizeTexture(pxH) {
    const worldH = (pxH / pxW) * state.widthWorld;
    if (!texture) {
      texture = buildTexture();
      lastPxH = pxH;
      const geom = new THREE.PlaneGeometry(state.widthWorld, worldH);
      const mat = new THREE.MeshBasicMaterial({
        map: texture,
        transparent: true,
        depthWrite: false,
        toneMapped: false, // Keep card text razor-sharp and unaffected by ACES tone mapping
        side: THREE.DoubleSide,
      });
      mesh = new THREE.Mesh(geom, mat);
      mesh.name = opts.name || `card:${state.title || "untitled"}`;
      mesh.userData.__holofactCard = true;
      mesh.userData.__stepFilter = opts.step ?? null;
      mesh.userData.__billboard = opts.billboard ?? false;
      const pos = opts.position || [0, 0, 0];
      mesh.position.set(pos[0] || 0, pos[1] || 0, pos[2] ?? 0);
    } else if (pxH !== lastPxH) {
      // Recreate CanvasTexture cleanly when canvas height changes to avoid WebGL texSubImage2D mismatch
      const prevTex = texture;
      texture = buildTexture();
      lastPxH = pxH;
      mesh.material.map = texture;
      mesh.material.needsUpdate = true;
      prevTex.dispose();
      mesh.geometry.dispose();
      mesh.geometry = new THREE.PlaneGeometry(state.widthWorld, worldH);
    } else {
      texture.needsUpdate = true;
    }
  }

  renderCanvas();

  return {
    mesh,
    texture,
    canvas,
    update(patch = {}) {
      Object.assign(state, patch);
      renderCanvas();
      return this;
    },
    setVisible(v) {
      mesh.visible = !!v;
      return this;
    },
    dispose() {
      mesh.geometry.dispose();
      mesh.material.dispose();
      texture.dispose();
    },
  };
}

// ---------------------------------------------------------------------------
// Volumetric Controller Implementation
// ---------------------------------------------------------------------------

class VolumetricHolofact {
  constructor(options = {}) {
    if (!THREE) {
      throw new Error("Three.js failed to load in Holofact.volumetric()");
    }
    ensureHolofactStyles();

    this.options = options;
    this.THREE = THREE;
    this.title = options.title || document.title || "Holofact";
    this.steps = Array.isArray(options.steps) ? options.steps : [];
    this.mode = detectInitialMode(options.mode || "auto");
    this.depthGain = clamp(options.depthGain ?? 1.0, COMFORT.minDepthGain, COMFORT.maxDepthGain);
    this.fovDeg = options.fov ?? 40;
    this.near = options.near ?? 0.05;
    this.far = options.far ?? 100;
    this.explicitIpd = typeof options.ipd === "number" ? options.ipd : null;
    this.stereoBaseRatio = options.stereoBaseRatio ?? 1 / 28;
    this.convergenceZ = typeof options.convergenceZ === "number" ? options.convergenceZ : null;
    this.explicitConvergenceDist =
      typeof options.convergenceDistance === "number" ? options.convergenceDistance : null;
    this.headParallax = clamp(options.headParallax ?? 0.35, 0, 1);
    this.monoHeight = options.monoHeight ?? 420;
    this.bloomEnabled = !!options.bloom;
    this.bloomStrength = options.bloomStrength ?? 0.48;
    this.bloomRadius = options.bloomRadius ?? 0.32;
    this.bloomThreshold = options.bloomThreshold ?? 0.22;
    this.gameMode = !!options.gameMode;
    this.showHud = options.showHud ?? !this.gameMode;
    this.pointerOrbit = options.pointerOrbit ?? !this.gameMode;

    this.stepIndex = 0;
    this.paused = false;
    this.simTime = 0;
    this.frameCallbacks = [];
    this.cards = [];
    this.disposed = false;

    // Mount root container (strictly html_render compliant in Mono mode!)
    this.rootEl = this._mountRoot(options.container);
    this._applyModeClasses();

    // Renderer
    this.renderer = new THREE.WebGLRenderer({
      antialias: true,
      alpha: false,
      powerPreference: "high-performance",
      preserveDrawingBuffer: true,
    });
    this.renderer.outputColorSpace = THREE.SRGBColorSpace;
    this.renderer.toneMapping = THREE.ACESFilmicToneMapping;
    this.renderer.toneMappingExposure = options.exposure ?? 1.08;
    this.renderer.setClearColor(new THREE.Color(options.background || HOLO_PALETTE.bg), 1);
    this.renderer.domElement.style.display = "block";
    this.renderer.domElement.style.width = "100%";
    this.renderer.domElement.style.height = "100%";
    this.rootEl.appendChild(this.renderer.domElement);

    // Scene & dedicated post-bloom UI scene (keeps CanvasTexture cards 100% bloom-free & razor sharp!)
    this.scene = new THREE.Scene();
    this.scene.background = new THREE.Color(options.background || HOLO_PALETTE.bg);
    this.uiScene = new THREE.Scene();
    if (options.ambientLight !== false) {
      const hemi = new THREE.HemisphereLight(0x9ee8f5, 0x0b1622, 0.9);
      const key = new THREE.DirectionalLight(0xe6f8ff, 1.35);
      key.position.set(2.8, 3.6, 4.2);
      const rim = new THREE.DirectionalLight(0x55ead4, 0.75);
      rim.position.set(-3.2, 1.5, -2.5);
      this.scene.add(hemi, key, rim);
    }

    // Cameras
    this.camera = new THREE.PerspectiveCamera(this.fovDeg, EYE_ASPECT, this.near, this.far);
    this.camL = new THREE.PerspectiveCamera(this.fovDeg, EYE_ASPECT, this.near, this.far);
    this.camR = new THREE.PerspectiveCamera(this.fovDeg, EYE_ASPECT, this.near, this.far);

    // Spherical orbit + smooth step transition state
    const firstStep = this.steps[0];
    const initCam = firstStep?.cam || options.cam || [0, 0.35, 3.2];
    const initFocus = firstStep?.focus || options.focus || [0, 0, 0];

    this.targetFocus = new THREE.Vector3(...initFocus);
    this.currentFocus = this.targetFocus.clone();
    this.baseCamPos = new THREE.Vector3(...initCam);

    const offset = this.baseCamPos.clone().sub(this.targetFocus);
    this.orbit = {
      radius: Math.max(0.4, offset.length()),
      theta: Math.atan2(offset.x, offset.z),
      phi: Math.acos(clamp(offset.y / Math.max(0.0001, offset.length()), -0.99, 0.99)),
      targetRadius: Math.max(0.4, offset.length()),
      targetTheta: Math.atan2(offset.x, offset.z),
      targetPhi: Math.acos(clamp(offset.y / Math.max(0.0001, offset.length()), -0.99, 0.99)),
    };

    // Scratch vectors (zero GC per frame)
    this._vRight = new THREE.Vector3();
    this._vForward = new THREE.Vector3();
    this._vPos = new THREE.Vector3();
    this._vTarget = new THREE.Vector3();
    this._vBox = new THREE.Box3();
    this._vCorner = new THREE.Vector3();
    this._invCamMat = new THREE.Matrix4();

    // Seam-safe per-eye bloom resources (lazy initialized if bloom: true)
    this._bloom = null;
    this._blitScene = null;
    this._blitCam = null;
    this._blitMat = null;

    // Head tracker + HUD + controls
    this.headTracker = new HeadTrackerClient({
      enabled: this.headParallax > 0 && options.headTrack !== false,
      headMode: options.headMode || "spring",
    });
    this.headTracker.start();

    this.hud = new HolofactHud(this.rootEl, {
      title: this.title,
      steps: this.steps,
      mode: this.mode,
      showBar: this.showHud,
      onAction: (act, val) => {
        if (act === "prev") this.prevStep();
        else if (act === "next") this.nextStep();
        else if (act === "togglePause") this.togglePause();
        else if (act === "step") this.goToStep(val);
      },
    });

    this._unbindKeys = bindHolofactKeys(
      {
        togglePause: () => this.togglePause(),
        prevStep: () => this.prevStep(),
        nextStep: () => this.nextStep(),
        stepDepth: (delta) => this.setDepthGain(this.depthGain + delta),
        recenter: () => this.recenter(),
        cycleMode: () => this.setMode(cycleViewMode(this.mode)),
        toggleHeadTrack: () => this.toggleHeadTrack(),
        goToStep: (idx) => this.goToStep(idx),
        close: () => {
          if (!requestViewerClose(this.headTracker, this.rootEl)) {
            this.hud.showToast("Press Esc inside holofact-view to close");
          }
        },
      },
      { gameMode: this.gameMode }
    );

    this._unbindPointer = this.pointerOrbit ? this._bindPointerOrbit() : () => {};
    this._unbindCursor = attachIdleCursorHider(() => isStereoFullscreenMode(this.mode));
    this._onResize = () => this.resize();
    window.addEventListener("resize", this._onResize);

    this.resize();
    this._updateCameras(0, true);
    this._syncCardSteps();

    // Start RAF loop
    this._frameCount = 0;
    this._lastFrameMs = performance.now();
    this._rafId = requestAnimationFrame((now) => this._tick(now));

    // Emit initial audit telemetry shortly after first rendered frame
    this._auditTimer = setTimeout(() => {
      if (!this.disposed) {
        try {
          console.log("[HOLOFACT_AUDIT]", JSON.stringify(this.audit()));
        } catch {
          // Ignore audit log errors
        }
      }
    }, 320);
  }

  _mountRoot(containerOpt) {
    let el = null;
    if (typeof containerOpt === "string") {
      el = document.querySelector(containerOpt);
    } else if (containerOpt && containerOpt.nodeType === 1) {
      el = containerOpt;
    } else {
      el = document.getElementById("holofact-root");
    }
    if (!el) {
      el = document.createElement("div");
      el.id = "holofact-root";
      document.body.appendChild(el);
    }
    el.classList.add("hf-root");
    return el;
  }

  _applyModeClasses() {
    const full = isStereoFullscreenMode(this.mode);
    document.documentElement.classList.toggle("holofact-fullscreen", full);
    this.rootEl.classList.remove("hf-mode-mono", "hf-mode-sbs", "hf-mode-tb", "hf-mode-anaglyph");
    this.rootEl.classList.add(`hf-mode-${this.mode}`);
    if (!full) {
      this.rootEl.style.height = `${this.monoHeight}px`;
    } else {
      this.rootEl.style.height = "";
    }
  }

  _bindPointerOrbit() {
    const dom = this.renderer.domElement;
    let dragging = false;
    let lastX = 0;
    let lastY = 0;

    const onDown = (e) => {
      if (e.button !== 0) return;
      dragging = true;
      lastX = e.clientX;
      lastY = e.clientY;
      dom.setPointerCapture?.(e.pointerId);
      this.hud.bumpActivity();
    };
    const onMove = (e) => {
      if (!dragging) return;
      const dx = e.clientX - lastX;
      const dy = e.clientY - lastY;
      lastX = e.clientX;
      lastY = e.clientY;
      this.orbit.targetTheta -= dx * 0.0065;
      this.orbit.targetPhi = clamp(this.orbit.targetPhi - dy * 0.0055, 0.22, Math.PI - 0.22);
    };
    const onUp = (e) => {
      dragging = false;
      dom.releasePointerCapture?.(e.pointerId);
    };
    const onWheel = (e) => {
      e.preventDefault();
      this.orbit.targetRadius = clamp(this.orbit.targetRadius * (1 + e.deltaY * 0.0009), 0.9, 18.0);
    };

    dom.addEventListener("pointerdown", onDown);
    dom.addEventListener("pointermove", onMove);
    dom.addEventListener("pointerup", onUp);
    dom.addEventListener("pointercancel", onUp);
    dom.addEventListener("wheel", onWheel, { passive: false });
    return () => {
      dom.removeEventListener("pointerdown", onDown);
      dom.removeEventListener("pointermove", onMove);
      dom.removeEventListener("pointerup", onUp);
      dom.removeEventListener("pointercancel", onUp);
      dom.removeEventListener("wheel", onWheel);
    };
  }

  _ensureBloomPipeline(eyeW, eyeH) {
    if (
      !this.bloomEnabled ||
      typeof THREE.EffectComposer !== "function" ||
      typeof THREE.RenderPass !== "function" ||
      typeof THREE.UnrealBloomPass !== "function"
    ) {
      return null;
    }

    const w = Math.max(2, Math.floor(eyeW));
    const h = Math.max(2, Math.floor(eyeH));

    if (!this._bloom) {
      const rt = new THREE.WebGLRenderTarget(w, h, {
        type: THREE.HalfFloatType,
        minFilter: THREE.LinearFilter,
        magFilter: THREE.LinearFilter,
      });
      const composer = new THREE.EffectComposer(this.renderer, rt);
      composer.setPixelRatio(1);
      composer.setSize(w, h);
      const renderPass = new THREE.RenderPass(this.scene, this.camera);
      const bloomPass = new THREE.UnrealBloomPass(
        new THREE.Vector2(w, h),
        this.bloomStrength,
        this.bloomRadius,
        this.bloomThreshold
      );
      composer.addPass(renderPass);
      composer.addPass(bloomPass);
      if (typeof THREE.OutputPass === "function") {
        composer.addPass(new THREE.OutputPass());
      }
      composer.renderToScreen = false;

      // Fullscreen quad to blit isolated per-eye bloom texture to Left or Right half
      this._blitScene = new THREE.Scene();
      this._blitCam = new THREE.OrthographicCamera(-1, 1, 1, -1, 0, 1);
      this._blitMat = new THREE.MeshBasicMaterial({ map: null, depthTest: false, depthWrite: false });
      const quad = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), this._blitMat);
      this._blitScene.add(quad);

      this._bloom = { composer, renderPass, bloomPass, w, h };
    } else if (this._bloom.w !== w || this._bloom.h !== h) {
      this._bloom.composer.setSize(w, h);
      this._bloom.bloomPass.setSize(w, h);
      this._bloom.w = w;
      this._bloom.h = h;
    }

    return this._bloom;
  }

  resize() {
    const full = isStereoFullscreenMode(this.mode);
    const w = full ? window.innerWidth : Math.max(240, this.rootEl.clientWidth || 728);
    const h = full ? window.innerHeight : this.monoHeight;
    const dpr = full ? 1 : Math.min(window.devicePixelRatio || 1, 2);
    this.renderer.setPixelRatio(dpr);
    this.renderer.setSize(w, h, false);
    this._renderW = Math.round(w * dpr);
    this._renderH = Math.round(h * dpr);
    this._cssW = w;
    this._cssH = h;
  }

  /**
   * Convert client pointer coordinates into eye-local normalized coordinates [-1, 1] x [-1, 1]
   * (+Y up), seamlessly handling Full-SBS (Left or Right half), Top-Bottom, and Mono viewports.
   */
  eyeNormalizedPointer(clientX, clientY) {
    const rect = this.renderer.domElement.getBoundingClientRect();
    const w = Math.max(1, rect.width);
    const h = Math.max(1, rect.height);
    let u = (clientX - rect.left) / w;
    let v = (clientY - rect.top) / h;
    if (this.mode === "sbs") {
      u = u >= 0.5 ? (u - 0.5) * 2 : u * 2;
    } else if (this.mode === "tb") {
      v = v >= 0.5 ? (v - 0.5) * 2 : v * 2;
    }
    return {
      x: clamp(u * 2 - 1, -1, 1),
      y: clamp(1 - v * 2, -1, 1),
    };
  }

  addCard(opts = {}) {
    const card = createCardObject(opts, this.renderer.capabilities.getMaxAnisotropy());
    this.uiScene.add(card.mesh);
    this.cards.push(card);
    this._syncCardSteps();
    return card;
  }

  onFrame(fn) {
    if (typeof fn === "function") {
      this.frameCallbacks.push(fn);
    }
    return this;
  }

  goToStep(idx, instant = false) {
    if (this.steps.length === 0) return this;
    const clamped = ((idx % this.steps.length) + this.steps.length) % this.steps.length;
    this.stepIndex = clamped;
    const st = this.steps[clamped];
    if (st.focus) {
      this.targetFocus.set(st.focus[0], st.focus[1], st.focus[2]);
    }
    if (st.cam) {
      const targetCam = new THREE.Vector3(st.cam[0], st.cam[1], st.cam[2]);
      const off = targetCam.sub(this.targetFocus);
      const rad = Math.max(0.4, off.length());
      this.orbit.targetRadius = rad;
      this.orbit.targetTheta = Math.atan2(off.x, off.z);
      this.orbit.targetPhi = Math.acos(clamp(off.y / rad, -0.99, 0.99));
    }
    if (instant) {
      this.currentFocus.copy(this.targetFocus);
      this.orbit.radius = this.orbit.targetRadius;
      this.orbit.theta = this.orbit.targetTheta;
      this.orbit.phi = this.orbit.targetPhi;
      this._updateCameras(0, true);
    }
    this._syncCardSteps();
    this.hud.setState({ stepIndex: this.stepIndex });
    if (typeof st.onEnter === "function") {
      st.onEnter(this);
    }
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
    this.hud.showToast(this.paused ? "Paused" : "Playing");
    return this;
  }

  setDepthGain(next) {
    this.depthGain = clamp(Math.round(next * 100) / 100, COMFORT.minDepthGain, COMFORT.maxDepthGain);
    this.hud.showToast(`Stereo Depth: ${Math.round(this.depthGain * 100)}%`);
    return this;
  }

  setMode(mode) {
    this.mode = mode;
    this._applyModeClasses();
    this.resize();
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
    this.goToStep(this.stepIndex);
    this.hud.showToast("Recentered");
    return this;
  }

  _syncCardSteps() {
    for (const c of this.cards) {
      const f = c.mesh.userData.__stepFilter;
      if (f === null || f === undefined) continue;
      const show = Array.isArray(f) ? f.includes(this.stepIndex) : f === this.stepIndex;
      c.mesh.visible = show;
    }
  }

  _computeEffectiveStereoParams(aspect) {
    let convDist = this.explicitConvergenceDist;
    if (convDist === null) {
      if (this.convergenceZ !== null) {
        // Project (convergencePoint - camPos) onto camera forward axis for exact perpendicular depth D
        this._vTarget
          .set(this.currentFocus.x, this.currentFocus.y, this.convergenceZ)
          .sub(this.camera.position);
        this._vForward.setFromMatrixColumn(this.camera.matrixWorld, 2).negate().normalize();
        convDist = Math.max(0.6, this._vTarget.dot(this._vForward));
      } else {
        convDist = Math.max(0.6, this.camera.position.distanceTo(this.currentFocus));
      }
    }
    const baseIpd =
      this.explicitIpd !== null ? this.explicitIpd : convDist * this.stereoBaseRatio;
    const ipd = baseIpd * this.depthGain;
    return {
      ipd,
      convergenceDist: convDist,
      frustums: computeOffAxisFrustums({
        fovDeg: this.fovDeg,
        aspect,
        near: this.near,
        far: this.far,
        ipd,
        convergenceDist: convDist,
      }),
    };
  }

  _updateCameras(dt, snap = false) {
    const smooth = snap ? 1 : 1 - Math.exp(-dt / 0.14);
    this.currentFocus.lerp(this.targetFocus, smooth);
    this.orbit.radius += (this.orbit.targetRadius - this.orbit.radius) * smooth;
    // Shortest-arc azimuth interpolation avoids 300+ deg long-way spins across +-pi
    const dTheta = Math.atan2(
      Math.sin(this.orbit.targetTheta - this.orbit.theta),
      Math.cos(this.orbit.targetTheta - this.orbit.theta)
    );
    this.orbit.theta += dTheta * smooth;
    this.orbit.phi += (this.orbit.targetPhi - this.orbit.phi) * smooth;

    // Combine user orbit + live head-tracked peek-around parallax (+yaw left -> peek left)
    const pose = this.headTracker.getPose();
    const maxAngleRad = this.headParallax * 0.36; // up to ~20 deg at 1.0, ~7.2 deg at 0.35
    const effTheta = this.orbit.theta - pose.x * maxAngleRad;
    const effPhi = clamp(this.orbit.phi - pose.y * maxAngleRad * 0.72, 0.22, Math.PI - 0.22);

    const sinPhi = Math.sin(effPhi);
    this.camera.position.set(
      this.currentFocus.x + this.orbit.radius * sinPhi * Math.sin(effTheta),
      this.currentFocus.y + this.orbit.radius * Math.cos(effPhi),
      this.currentFocus.z + this.orbit.radius * sinPhi * Math.cos(effTheta)
    );
    this.camera.lookAt(this.currentFocus);
    this.camera.updateMatrixWorld(true);

    // Optional card billboarding
    for (const c of this.cards) {
      const bb = c.mesh.userData.__billboard;
      if (bb === true) {
        c.mesh.quaternion.copy(this.camera.quaternion);
      } else if (bb === "y") {
        c.mesh.lookAt(this.camera.position.x, c.mesh.position.y, this.camera.position.z);
      }
    }

    const eyeAspect =
      this.mode === "sbs"
        ? (this._cssW * 0.5) / Math.max(1, this._cssH)
        : this.mode === "tb"
          ? this._cssW / Math.max(1, this._cssH * 0.5)
          : this._cssW / Math.max(1, this._cssH);

    this.camera.aspect = eyeAspect;
    this.camera.updateProjectionMatrix();

    const { frustums } = this._computeEffectiveStereoParams(eyeAspect);
    this._applyFrustumsToStereoCameras(frustums);
  }

  _applyFrustumsToStereoCameras(frustums) {
    this._vRight.setFromMatrixColumn(this.camera.matrixWorld, 0).normalize();

    this.camL.position
      .copy(this.camera.position)
      .addScaledVector(this._vRight, frustums.left.eyeOffsetX);
    this.camL.quaternion.copy(this.camera.quaternion);
    this.camL.projectionMatrix.makePerspective(
      frustums.left.left,
      frustums.left.right,
      frustums.left.top,
      frustums.left.bottom,
      frustums.left.near,
      frustums.left.far
    );
    this.camL.projectionMatrixInverse.copy(this.camL.projectionMatrix).invert();
    this.camL.updateMatrixWorld(true);

    this.camR.position
      .copy(this.camera.position)
      .addScaledVector(this._vRight, frustums.right.eyeOffsetX);
    this.camR.quaternion.copy(this.camera.quaternion);
    this.camR.projectionMatrix.makePerspective(
      frustums.right.left,
      frustums.right.right,
      frustums.right.top,
      frustums.right.bottom,
      frustums.right.near,
      frustums.right.far
    );
    this.camR.projectionMatrixInverse.copy(this.camR.projectionMatrix).invert();
    this.camR.updateMatrixWorld(true);
  }

  _renderEyeToViewport(cam, vx, vy, vw, vh, useBloom) {
    if (useBloom) {
      const bp = this._ensureBloomPipeline(vw, vh);
      if (bp) {
        bp.renderPass.camera = cam;
        this.renderer.setScissorTest(false);
        bp.composer.render();
        this._blitMat.map = bp.composer.readBuffer.texture;
        this.renderer.setRenderTarget(null);
        this.renderer.setScissorTest(true);
        this.renderer.setViewport(vx, vy, vw, vh);
        this.renderer.setScissor(vx, vy, vw, vh);
        this.renderer.render(this._blitScene, this._blitCam);
        // Render crisp CanvasTexture cards cleanly on top with ZERO bloom
        if (this.uiScene.children.length > 0) {
          const prevAuto = this.renderer.autoClear;
          this.renderer.autoClear = false;
          this.renderer.clearDepth();
          this.renderer.render(this.uiScene, cam);
          this.renderer.autoClear = prevAuto;
        }
        return;
      }
    }
    this.renderer.setRenderTarget(null);
    this.renderer.setScissorTest(true);
    this.renderer.setViewport(vx, vy, vw, vh);
    this.renderer.setScissor(vx, vy, vw, vh);
    this.renderer.render(this.scene, cam);
    if (this.uiScene.children.length > 0) {
      const prevAuto = this.renderer.autoClear;
      this.renderer.autoClear = false;
      this.renderer.clearDepth();
      this.renderer.render(this.uiScene, cam);
      this.renderer.autoClear = prevAuto;
    }
  }

  _renderFrame() {
    const W = this._cssW;
    const H = this._cssH;
    const gl = this.renderer.getContext();

    if (this.mode === "sbs") {
      // Keep identical halfW for both eyes to avoid per-frame bloom RT resize on odd widths
      const halfW = Math.floor(W * 0.5);
      this._renderEyeToViewport(this.camL, 0, 0, halfW, H, this.bloomEnabled);
      this._renderEyeToViewport(this.camR, halfW, 0, halfW, H, this.bloomEnabled);
      this.renderer.setScissorTest(false);
    } else if (this.mode === "tb") {
      const halfH = Math.floor(H * 0.5);
      // WebGL viewport origin is bottom-left: Top half = Left eye, Bottom half = Right eye
      this._renderEyeToViewport(this.camL, 0, H - halfH, W, halfH, this.bloomEnabled);
      this._renderEyeToViewport(this.camR, 0, 0, W, halfH, this.bloomEnabled);
      this.renderer.setScissorTest(false);
    } else if (this.mode === "anaglyph") {
      this.renderer.setScissorTest(false);
      this.renderer.setRenderTarget(null);
      this.renderer.setViewport(0, 0, W, H);
      this.renderer.autoClear = false;
      gl.colorMask(true, true, true, true);
      this.renderer.clear(true, true, true);
      gl.colorMask(true, false, false, true);
      this.renderer.render(this.scene, this.camL);
      this.renderer.clearDepth();
      this.renderer.render(this.uiScene, this.camL);
      this.renderer.clearDepth();
      gl.colorMask(false, true, true, true);
      this.renderer.render(this.scene, this.camR);
      this.renderer.clearDepth();
      this.renderer.render(this.uiScene, this.camR);
      gl.colorMask(true, true, true, true);
      this.renderer.autoClear = true;
    } else {
      // Mono mode
      if (this.bloomEnabled) {
        const bp = this._ensureBloomPipeline(this._renderW, this._renderH);
        if (bp) {
          bp.renderPass.camera = this.camera;
          this.renderer.setScissorTest(false);
          bp.composer.render();
          this._blitMat.map = bp.composer.readBuffer.texture;
          this.renderer.setRenderTarget(null);
          this.renderer.setViewport(0, 0, W, H);
          this.renderer.render(this._blitScene, this._blitCam);
          if (this.uiScene.children.length > 0) {
            const prevAuto = this.renderer.autoClear;
            this.renderer.autoClear = false;
            this.renderer.clearDepth();
            this.renderer.render(this.uiScene, this.camera);
            this.renderer.autoClear = prevAuto;
          }
          return;
        }
      }
      this.renderer.setScissorTest(false);
      this.renderer.setRenderTarget(null);
      this.renderer.setViewport(0, 0, W, H);
      this.renderer.render(this.scene, this.camera);
      if (this.uiScene.children.length > 0) {
        const prevAuto = this.renderer.autoClear;
        this.renderer.autoClear = false;
        this.renderer.clearDepth();
        this.renderer.render(this.uiScene, this.camera);
        this.renderer.autoClear = prevAuto;
      }
    }
  }

  _tick(nowMs) {
    if (this.disposed) return;
    const dt = clamp((nowMs - this._lastFrameMs) / 1000, 0.001, 0.08);
    this._lastFrameMs = nowMs;

    if (!this.paused) {
      this.simTime += dt;
      const ctx = {
        stepIndex: this.stepIndex,
        paused: this.paused,
        mode: this.mode,
        depthGain: this.depthGain,
        headPose: this.headTracker.getPose(),
      };
      for (const cb of this.frameCallbacks) {
        cb(this.simTime, dt, ctx);
      }
    }

    this._updateCameras(dt);
    this._renderFrame();
    this._frameCount += 1;
    if (this._frameCount === 2) {
      notifyHolofactReady({ format: "volumetric" });
    }
    this._rafId = requestAnimationFrame((t) => this._tick(t));
  }

  /**
   * Optical comfort audit evaluated against exact virtual 1920x1080 Full-SBS matrices,
   * even when currently viewing in 728px Mono mode.
   */
  audit(stepIdx = null) {
    const prevStep = this.stepIndex;
    const restoreStep = typeof stepIdx === "number" && stepIdx !== this.stepIndex;
    if (restoreStep) {
      this.goToStep(stepIdx, true);
    } else {
      this._updateCameras(0, true);
    }

    // Always evaluate against the true 1920x1080 (16:9) Full-SBS eye frustum!
    const { frustums } = this._computeEffectiveStereoParams(EYE_ASPECT);
    this.scene.updateMatrixWorld(true);
    this.uiScene.updateMatrixWorld(true);
    this._invCamMat.copy(this.camera.matrixWorld).invert();

    const items = [];
    const visit = (obj) => {
      if (!obj.isMesh && !obj.isLine && !obj.isPoints) return;
      if (obj.userData && obj.userData.holofactAuditIgnore) return;
      this._vBox.setFromObject(obj);
      if (this._vBox.isEmpty()) return;

      const min = this._vBox.min;
      const max = this._vBox.max;
      const corners = [
        [min.x, min.y, min.z],
        [min.x, min.y, max.z],
        [min.x, max.y, min.z],
        [min.x, max.y, max.z],
        [max.x, min.y, min.z],
        [max.x, min.y, max.z],
        [max.x, max.y, min.z],
        [max.x, max.y, max.z],
      ];

      const points = [];
      for (const c of corners) {
        this._vCorner.set(c[0], c[1], c[2]).applyMatrix4(this._invCamMat);
        const pL = projectCamLocalPoint([this._vCorner.x, this._vCorner.y, this._vCorner.z], frustums.left);
        const pR = projectCamLocalPoint([this._vCorner.x, this._vCorner.y, this._vCorner.z], frustums.right);
        if (!pL.behindCamera && !pR.behindCamera) {
          points.push({ ndcLx: pL.ndcX, ndcLy: pL.ndcY, ndcRx: pR.ndcX, ndcRy: pR.ndcY });
        }
      }
      if (points.length > 0) {
        items.push({
          name: obj.name || obj.type || "mesh",
          isCard: !!(obj.userData && obj.userData.__holofactCard),
          points,
        });
      }
    };
    this.scene.traverseVisible(visit);
    this.uiScene.traverseVisible(visit);

    const report = evaluateStereoAudit(items, {
      eyeWidthPx: EYE_WIDTH_PX,
      eyeHeightPx: EYE_HEIGHT_PX,
      stepCount: this.steps.length,
      stepIndex: this.stepIndex,
    });

    if (restoreStep) {
      this.goToStep(prevStep, true);
    }
    return report;
  }

  dispose() {
    this.disposed = true;
    cancelAnimationFrame(this._rafId);
    if (this._auditTimer) clearTimeout(this._auditTimer);
    window.removeEventListener("resize", this._onResize);
    this._unbindKeys?.();
    this._unbindPointer?.();
    this._unbindCursor?.();
    this.headTracker.dispose();
    this.hud.dispose();
    for (const c of this.cards) c.dispose();
    if (this._bloom) {
      this._bloom.composer.dispose?.();
      this._bloom.bloomPass.dispose?.();
      this._blitMat?.dispose?.();
      this._bloom = null;
    }
    this.renderer.dispose();
  }
}

export const Holofact = {
  HOLO_PALETTE,
  COMFORT,
  volumetric(options = {}) {
    const inst = new VolumetricHolofact(options);
    if (typeof window !== "undefined") {
      window.__HOLOFACT_INSTANCE__ = inst;
      window.Holofact = Holofact;
    }
    return inst;
  },
  card(options = {}) {
    return createCardObject(options);
  },
  audit(stepIdx = null) {
    if (typeof window !== "undefined" && window.__HOLOFACT_INSTANCE__) {
      return window.__HOLOFACT_INSTANCE__.audit(stepIdx);
    }
    return { ok: false, errors: ["No active Holofact instance"] };
  },
  goToStep(idx, instant = true) {
    if (typeof window !== "undefined" && window.__HOLOFACT_INSTANCE__) {
      window.__HOLOFACT_INSTANCE__.goToStep(idx, instant);
    }
  },
};

if (typeof window !== "undefined") {
  window.Holofact = Holofact;
}
