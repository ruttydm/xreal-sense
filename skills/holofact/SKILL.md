---
name: holofact
description: Author, verify, and launch stereoscopic 3D & 2.5D HTML Holofacts (Holographic Artifacts) that render interactively inline in T3 Code (html_render) and pop out into Full-SBS 3840x1080 floating AR holograms on the XREAL 1S with live xreal-sense head-tracked parallax.
---

# Holofact Authoring & Verification Skill

Use this skill whenever the user asks for a **Holofact**, **3D hologram**, **stereoscopic diagram**, **spatial visualization**, or **XREAL 1S 3D artifact**.

> For simple 2D charts or flat tables that don't benefit from spatial depth, use regular `html_render` instead.

---

## 1. Choose the Right Holofact Format

| Format | Runtime Import | Best For |
| --- | --- | --- |
| **Type A — Volumetric 3D** | `import { Holofact, THREE } from "/runtime/holofact-stereo.js";` | Neural nets, pipelines, 3D graphs, math surfaces, vector fields, physics, geometry, animated spatial systems |
| **Type B — 2.5D Depth-Plane** | `<script type="module" src="/runtime/holofact-layers.js"></script>` | Architecture diagrams, dataflows, timelines, code walkthroughs, dashboards, dense 1080p typography & SVG diagrams |

Reference gold-standard templates live in `~/.local/share/holofacts/templates/`:
- `volumetric-transformer.html` (Type A: 3D multi-head attention + bloom + steps + `addCard`)
- `volumetric-surface.html` (Type A: 3D non-convex loss landscape + live-updating telemetry card)
- `volumetric-quantum-circuit.html` (Type A: 2-qubit complex state vector, reduced density matrices, dual Bloch spheres & entanglement bridge)
- `volumetric-spacetime-kerr.html` (Type A: Flamm's paraboloid gravity well, Kerr ergosphere, Doppler-beamed accretion disk & lensed geodesics)
- `layers-architecture.html` (Type B: 4-plane system diorama + SVG gradients/markers + interactive nodes)
- `layers-gpu-frame-pipeline.html` (Type B: 5-plane 16.67 ms Full-SBS frame pipeline + dynamic flamegraph & stage inspector)

---

## 2. Non-Negotiable Authoring Invariants

1. **Never hand-roll stereo optics:** Never construct your own `StereoCamera`, toe-in dual cameras, or SBS viewport splits. Always use `Holofact.volumetric(...)` (Type A) or `[data-holofact="layers"]` + `holofact-layers.js` (Type B).
2. **Design for XREAL 1S Birdbath Micro-OLED Optics:**
   - Use pure `#000000` stage background (0 nits = optically transparent glass in `Clear` tint).
   - Use luminous anti-halation accents (`#55ead4` cyan, `#4ec4e8` blue, `#f2b84b` gold, `#c97be8` violet, `#ea546c` coral, `#d8e6e2` soft white). **Avoid large solid `#ffffff` fills** (causes birdbath lens halation).
   - Prefer emissive rims, wireframes, and subtle `bloom: true` (`bloomStrength: 0.35..0.50`) over flat dark PBR surfaces.
3. **Respect T3 Code `html_render` Layout Rules:**
   - **Never** set `background`, `height: 100vh`, or `height: 100%` on `html` or `body` in your stylesheet. The runtime handles Mono inline sizing cleanly and only enables fullscreen `100vw×100vh` `#000000` in Full-SBS mode.
4. **Stereo Comfort Guardrails (Enforced by `Holofact.audit()`):**
   - Keep **primary text / `hf.addCard(...)` / `[data-depth="0.0"]`** at or near the zero-parallax convergence plane (`|disparity| <= 18 px`).
   - Keep **all visible geometry/layers within `±48 px` disparity** (never exceed `±64 px` or cause wall-eyed divergence).
   - **Prevent window-edge violations:** Keep pop-out foreground objects (`z > 0` in camera space, or negative `data-depth`) inside the **8% horizontal bezel safe margin** (`154 px` from left/right edges at `1920 px` per eye).
5. **Narrative Structure:** Include **3–5 `steps`** with clear titles, distinct camera/focus views (Type A) or `data-step` focus groups (Type B), and subtle continuous animation pausable with `Space`.

---

## 3. Mandatory Verification & Delivery Loop

Always run **both stages** before presenting a Holofact to the user:

### Stage 1 — Headless Full-SBS Optical Audit (Zero Display Switch)
Run the automated GPU WebGL2/DOM auditor across all steps:
```bash
holofact-view --audit /abs/path/to/artifact.html --all-steps
```
- **Must exit `0`** (`ok: true`, zero `consoleErrors`, zero `pageErrors`, zero `failedLoads`, zero `windowEdgeViolations`, `maxCrossedPx <= 48`, `divergenceViolation === false`).
- If any check fails, adjust object depth, card `z`, camera distance, or horizontal margins and re-run `--audit` until clean.
- Optionally pass `--out-sbs /tmp/sbs.png --out-mono /tmp/mono.png` to visually inspect the rendered frames.

### Stage 2 — Inline T3 Code Preview + Launch Command
1. Produce a self-contained 100% offline single-file version for T3 Code's sandboxed `html_render`:
   ```bash
   holofact-view --pack /abs/path/to/artifact.html --out /tmp/artifact-packed.html
   ```
   *(Default `--pack` inlines Omarchy's local `three.min.js` + `UnrealBloomPass` + Holofact runtime for Type A, and the ~15 KB layers runtime for Type B, so both render instantaneously offline in T3 Code `html_preview` / `html_render(path=...)` with zero CDN dependency. Pass `--cdn-three` if you need a compact CDN-backed variant.)*
2. Call `html_preview` (`path: "/tmp/artifact-packed.html"`, `width: 728`) to verify `contentHeight`, contrast, framing, and zero console errors.
3. Call `html_render` with the verified `height` to show the interactive Mono preview inline.
4. Provide the 1-line launch command to float it in true Full-SBS 3D on the XREAL 1S:
   ```bash
   holofact-view /abs/path/to/artifact.html          # or add --clear for transparent AR glass
   ```

---

## 4. Standard Keyboard Controls (Automatic)

Every Holofact automatically supports: `Space` (play/pause), `←`/`→` or `1`–`9` (steps), `[`/`]` (stereo depth `0%`–`150%`), `R` (recenter camera & head pose), `M` (cycle `Full-SBS` / `Mono` / `Anaglyph` / `Top-Bottom`), `H` (toggle `xreal-sense` head parallax), `Esc` (exit & restore 2D `1920×1200@120Hz`).

See [REFERENCE.md](REFERENCE.md) for the full API cheatsheet.
