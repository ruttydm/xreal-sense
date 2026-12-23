# Holofacts — Stereoscopic 3D HTML Artifacts for XREAL 1S

> **Holofacts** (*Holographic Artifacts*) are single-file, dual-mode HTML visualizations authored by AI agents that render as interactive 3D/2.5D previews inline in T3 Code (`html_render`) and pop out into **true Full-SBS 3D floating holograms** on the XREAL 1S — with optional live head-tracked parallax from `xreal-sense`.

---

## 1. Hardware Ground Truth (Verified in Gate 1 & Gate 2)

| Property | XREAL 1S Full-SBS Reality | Design Implication for Holofacts |
| --- | --- | --- |
| **Display timing** | `3840×1080 @ 60 Hz` (`1920×1080` per eye, `16:9` aspect per eye) | Per-eye camera aspect must be `(W / 2) / H = 16/9`, never `32/9`. Render fullscreen at `scale = 1` so `x = 0..1919` maps 1:1 to Left Eye and `x = 1920..3839` maps 1:1 to Right Eye. |
| **Optical transparency** | Birdbath Micro-OLED — pure `#000000` emits zero light | Pure `#000000` canvas acts as optical transparency. With `Clear` electrochromic dimming, bright 3D diagrams and cards float directly in physical room space. |
| **Full-display split** | SBS splits the *entire* monitor, not an individual chat card | Inline `html_render` (728 px wide) cannot display native SBS directly; Holofacts must auto-detect viewport mode (**Mono** inline in chat, **Full-SBS** fullscreen on `DP-1`). |
| **Head tracking** | Live IMU quaternion/gyro via `/run/user/1000/xreal-sense.sock` | Bridging `xreal-sense` to a local WebSocket lets you physically *lean/turn around* a 3D hologram (combining binocular stereopsis + motion parallax). |

---

## 2. Two Complementary Holofact Formats (Optimized for AI Agents)

LLMs are far stronger at web/Three.js authoring than compiled 3D engines or offline Blender renders, and different conceptual explanations fit two distinct formats:

| Format | Best For | Agent Fluency | Stereo Output | Notes |
| --- | --- | --- | --- | --- |
| **Type A: Volumetric 3D (`Three.js` + `holofact-stereo.js`)** | Algorithms, neural nets, 3D graphs, pipelines, physics, geometry, animated systems, vector fields | **Very High** | True volumetric 3D (rotatable, animated, lit) | Zero build step using locally cached ES-module `three.module.js`. Text uses high-DPI `CanvasTexture` cards, never blurry WebGL fonts. |
| **Type B: 2.5D Depth-Plane (`HTML/SVG/CSS` + `data-depth`)** | Architecture diagrams, data flows, code walkthroughs, timelines, dashboards, dense text/charts | **Highest** | 3–5 physical floating planes (VisionOS-style diorama) | Native DOM/SVG typography stays razor-sharp at 1080p per eye. Harness renders synced Left/Right eye halves shifting each `data-depth` layer by `±Δx`. |

### Why NOT Other Toolchains for Agent-Authored Holofacts
- **React Three Fiber (R3F):** Requires a bundler/JSX compile step; slows down one-off artifact generation.
- **Blender Python / Godot / QtQuick3D / C++:** Slow compile/render feedback loops, hard to make interactive (scrubbing, toggling layers, live head parallax), and lower LLM spatial reliability.
- **Plain CSS `translateZ`:** Produces mono perspective only unless wrapped in Type B's synchronized dual-viewport stereo harness.

---

## 3. System Architecture

```text
  AI Agent (guided by `holofact` Skill)
       │
       │ writes single-file HTML (scene/content + steps + animations only)
       ▼
  ┌─────────────────────────────────────────────────────────────────────┐
  │  artifact.html  (imports local ~/.local/share/holofacts/runtime/)   │
  │                                                                     │
  │  ┌──────────────────────────────┐  ┌──────────────────────────────┐ │
  │  │ Inline Mode (T3 html_render) │  │ Full-SBS Mode (?mode=sbs)    │ │
  │  │ • 728px mono interactive 3D  │  │ • 3840×1080 L/R off-axis cam │ │
  │  │ • Orbit / step / play-pause  │  │ • Pure #000000 OLED void     │ │
  │  │ • Optional depth-preview     │  │ • Live xreal-sense WS pose   │ │
  │  └──────────────────────────────┘  └──────────────────────────────┘ │
  └──────────────────────────────────────────────┬──────────────────────┘
                                                 │ launched via
                                                 ▼
  ┌─────────────────────────────────────────────────────────────────────┐
  │  holofact-view <file.html>  (launcher + local static/WS server)     │
  │  1. Saves current 2D state (mode_3d, scale, dimmer optional)        │
  │  2. Switches glasses -> `mode-3d on`, waits for 3840×1080@60 DP-1   │
  │  3. Forces DP-1 scale=1, opens borderless fullscreen Chromium/Web   │
  │  4. Bridges /run/user/1000/xreal-sense.sock -> ws://127.0.0.1:PORT  │
  │  5. On Esc / window close -> cleanly restores `mode-3d off` (1200p) │
  └─────────────────────────────────────────────────────────────────────┘
```

### Synergy with Gate 3 (`hypr-xreal-sbs.so`): 2D Mode vs. Live Hyprland SBS 3D Mode

`hypr-xreal-sbs.so` runs a headless virtual monitor **`XREAL-EYE`** (`1920×1080 @ 60 Hz`, `scale = 1.25`) mirrored onto physical **`DP-1`** (`3840×1080 @ 60 Hz`, `scale = 1.0`) with per-window stereo disparity. Holofacts adapt automatically across all 5 viewing combinations:

| Desktop Mode | Where You View It | Behavior | DP Flicker? | Per-Eye Resolution |
| --- | --- | --- | --- | --- |
| **2D Desktop** (`1920×1200@120`) | Inline in T3 Code (`html_render`) | Auto-detects small viewport → interactive **Mono 3D** preview | None | Normal 2D HiDPI |
| **2D Desktop** (`1920×1200@120`) | Fullscreen (`holofact-view`) | Sets `restore_2d = true` → `mode-3d on` → `DP-1` `3840×1080@60` (`scale=1`) → fullscreen `?mode=sbs` → `Esc` restores `mode-3d off` (`1920×1200@120`, `scale=1.25`) | ~2 s on open & close | **Full `1920×1080` / eye** |
| **Hyprland SBS 3D** (`hypr-xreal-sbs.so`) | Inline in T3 Code (`html_render`) | Stays **Mono 3D** inside T3 Code's floating 3D window plane (prevents double-vision) | None | Normal floating window |
| **Hyprland SBS 3D** (`hypr-xreal-sbs.so`) | Fullscreen (`holofact-view`) | Detects `mode_3d == true` + `XREAL-EYE` → `restore_2d = false`, skips DP switch! Opens **`3840×1080` `xreal-raw-sbs`** passthrough surface. `Esc` returns instantaneously to 3D desktop | **None (instant)** | **Full `1920×1080` / eye** |
| **Hyprland SBS 3D** (`hypr-xreal-sbs.so`) | Tiled/Floating Pane (`holofact-view --tile`) | Normal tile on `XREAL-EYE` tagged `xreal-sbs-tile`; `hypr-xreal-sbs.so` UV-crops Left/Right (or Top/Bottom) halves per eye inside that tile's rect | **None (instant)** | Tile-sized (Top/Bottom preserves full horizontal sharpness) |

**Critical `XREAL-EYE` Resolution Note for Fullscreen `xreal-raw-sbs`:**
- Because `XREAL-EYE` is `1920×1080` while `DP-1` is `3840×1080`, sizing a fullscreen `xreal-raw-sbs` browser window to `XREAL-EYE` would cap it at `960×1080` per eye (Half-SBS).
- To deliver **true Full-SBS (`1920×1080` per eye)** with zero DisplayPort flicker while `hypr-xreal-sbs.so` is active, coordinate one of two paths:
  1. **Direct `DP-1` `3840×1080` surface** (e.g. `LayerOverlay` or fullscreen surface pinned to `DP-1` at `scale = 1.0`, bypassing the `XREAL-EYE` mirror pass while visible), **or**
  2. **Instant software un-mirror on `DP-1`** (without toggling `mode-3d` on the glasses): place the fullscreen `xreal-raw-sbs` window on `DP-1` (`3840×1080`, `scale = 1.0`), then re-attach `mirror, XREAL-EYE` on close (~1 frame, zero DP drop).

---

## 4. Runtime Harness API (`holofact-stereo.js`)

The core idea: **agents never write raw stereo projection math.** They author clean Three.js scenes or `data-depth` HTML, and the harness enforces optics, camera math, typography, and controls.

### Type A — Volumetric Three.js API (Sketch)
```js
import { Holofact, THREE } from "/runtime/holofact-stereo.js";

const hf = Holofact.volumetric({
  background: "#000000",     // optical transparency on XREAL 1S
  convergenceZ: 0.0,         // zero-parallax screen plane (meters)
  depthRange: [-0.35, 1.4],  // hard comfort clamp around screen plane
  headParallax: 0.35,        // subtle lean-around from xreal-sense WS
  steps: [
    { title: "1. Input Embedding", focus: [0, 0, 0], cam: [0, 0.4, 3.2] },
    { title: "2. Attention Heads", focus: [0.8, 0.2, -0.2], cam: [1.1, 0.5, 2.8] },
  ],
});

// Build scene using standard Three.js
const node = new THREE.Mesh(
  new THREE.IcosahedronGeometry(0.18, 2),
  new THREE.MeshStandardMaterial({ color: 0x55ead4, emissive: 0x114440 })
);
hf.scene.add(node);

// Crisp high-DPI floating HUD card (CanvasTexture, auto-billboarded or fixed)
hf.addCard({
  title: "Query · Key · Value",
  body: "Scaled dot-product across 8 heads",
  position: [0.6, 0.45, 0.0], // z=0 keeps text razor-sharp at zero parallax
  width: 0.9,
});

// Animation loop (paused automatically on Space)
hf.onFrame((t, dt, { stepIndex, headPose }) => {
  node.rotation.y = t * 0.6;
});
```

### Type B — 2.5D Stereoscopic HTML/SVG API (Sketch)
```html
<!-- Author normal crisp HTML/SVG with data-depth in [-1.0 (pop-out), +3.0 (recessed)] -->
<div class="holofact-stage" data-holofact="layers">
  <svg class="connections" data-depth="1.5">...</svg>
  <section class="panel" data-depth="0.0">Primary Concept (zero parallax)</section>
  <aside class="callout" data-depth="-0.4">Key Takeaway (floats forward)</aside>
</div>
<script type="module" src="/runtime/holofact-layers.js"></script>
```
- In **Mono mode** (`html_render`): renders the single DOM cleanly with optional subtle mouse-hover parallax.
- In **Full-SBS mode** (`?mode=sbs`): mounts synchronized Left and Right `1920×1080` eye halves and translates every `[data-depth]` element horizontally by `±(depth * baseDisparityPx)` (plus optional head-pose offset).

### Standard Built-In Controls (Consistent Across Every Holofact)
| Key | Action |
| --- | --- |
| `Space` | Play / pause animation |
| `←` / `→` | Previous / next narrated concept step |
| `[` / `]` | Decrease / increase stereo depth strength (`0%`–`150%`) |
| `R` | Recenter camera & head-tracking zero point |
| `M` | Cycle view mode (`Auto` / `Full-SBS` / `Mono` / `Anaglyph` debug) |
| `H` | Toggle head-coupled parallax (`xreal-sense` WebSocket) |
| `Esc` | Close viewer and immediately restore 2D `1920×1200@120Hz` |

---

## 5. Stereo Comfort & Optical Ergonomics Guardrails

Enforced automatically by the runtime so agents cannot accidentally generate painful 3D:

1. **Off-Axis Asymmetric Frustums (Never Toe-In):**
   - Toe-in cameras introduce vertical disparity near screen corners and cause rapid eye fatigue.
   - `holofact-stereo.js` computes true shifted off-axis projection matrices (`left`, `right`, `top`, `bottom`) from `ipd` (`0.063 m` default, user-configurable), `focalLength` (convergence plane), and per-eye `aspect = 16 / 9`.
2. **Vergence-Accommodation Comfort Budget:**
   - Default safe zone keeps objects within `~±1.5°` angular disparity (`≈ ±35–45 px` horizontal shift at `1920 px` per eye). On the glasses, the launcher sends the current screen size (e.g. `130 %`) to the page, so the angle the audit reports (`maxAngularDeg`) follows it. The warning and error limits are fixed in pixels.
   - **Never exceed eye separation** for distant background objects (no wall-eyed divergence).
   - **Keep primary body text near `z = 0`** (zero parallax) so text stays effortless to fuse and read.
3. **Window-Edge Violation Prevention:**
   - Objects protruding *in front* of the screen plane (`z > 0` / negative `data-depth`) must stay inside a horizontal safe margin (e.g., `≥ 8%` from left/right edges) so they never get clipped by the display bezel and break stereopsis.
4. **OLED Contrast & Halo Control (XREAL 1S Birdbath):**
   - Pure `#000000` background (`Clear` dimming friendly).
   - Prefer luminous mid-high chroma accents (e.g., `#55ead4`, `#f2c14e`, `#9eb8ff`) over harsh 100% `#ffffff` solid blocks to minimize internal birdbath lens reflections/halos.
   - Subtle Fresnel rim lighting / emissive edges read much better in AR than flat dark PBR materials.

---

## 6. Agent Skill & Automated Verification Loop

To make any agent reliably produce great Holofacts on the first try, ship a dedicated skill (e.g. `~/.config/antigravity/skills/holofact/SKILL.md` or project skill):

### What the Skill Teaches the Agent
1. **Pick the right type:** Use **Type A (Three.js)** for inherently 3D/spatial/animated systems; use **Type B (`data-depth` HTML/SVG)** for text-heavy diagrams, architectures, or tables.
2. **Use the local runtime:** Never hand-roll stereo cameras, IPD math, or SBS viewport splitting; always import `holofact-stereo.js` / `holofact-layers.js`.
3. **Design for floating AR space:** Pure `#000000` background, generous spacing, 3–5 narrative `steps`, crisp `Holofact.card()` labels, keep foreground elements away from viewport edges.
4. **Verify before presenting:**
   - Run `html_preview` (or headless check) in **Mono mode** to verify framing, contrast, and zero text overlap.
   - Read the harness's console telemetry (`Holofact.audit()`), which reports:
     - Max crossed / uncrossed pixel disparity across all visible meshes/layers (flags anything `> 48 px`).
     - Any foreground (`z > 0`) bounding box intersecting the left/right `8%` edge margin (window-edge violation).
     - Per-eye aspect ratio sanity check.
5. **Present cleanly:** Render the inline mono preview via `html_render` in T3 Code, and include the 1-line command (`holofact-view /path/to/artifact.html`) to view it floating in Full-SBS 3D.

---

## 7. Phased Build Roadmap

| Phase | Deliverable | Value Unlocked |
| --- | --- | --- |
| **Phase 1 — MVP Runtime + Launcher** | Local `three.module.js` + `holofact-stereo.js` (off-axis SBS + Mono auto-switch + `Holofact.card()` + `Holofact.audit()`) + `holofact-view` CLI (`mode-3d on` → fullscreen `DP-1` `scale=1` → `mode-3d off` on `Esc`) | Any Three.js Holofact works inline in T3 Code and pops out into comfortable 60 fps Full-SBS 3D today. |
| **Phase 2 — 2.5D Depth-Plane Mode** | `holofact-layers.js` (`data-depth` dual-viewport DOM/SVG renderer) | Crisp stereoscopic architecture diagrams, timelines, and code maps with zero WebGL text compromises. |
| **Phase 3 — Live Head-Tracked Parallax** | Tiny `xreal-sense` → WebSocket bridge (or optional `--ws` flag in `xreal-sense`) | Lean/turn your head to peek around 3D Holofacts (binocular 3D + 3DoF motion parallax). |
| **Phase 4 — Agent Skill + Templates** | `holofact` skill + 2–3 gold-standard reference templates (e.g. 3D pipeline, 3D math surface, 2.5D system architecture) | One-prompt reliable Holofact generation by any coding agent. |
| **Phase 5 — Gate 3 Compositor Passthrough** | Auto-detect `hypr-xreal-sbs.so` already active in `holofact-view` | Instantaneous Full-SBS Holofacts without the ~2 s DisplayPort mode switch. |
