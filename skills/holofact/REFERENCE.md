# Holofact Runtime API Reference

## Type A — Volumetric 3D (`holofact-stereo.js`)

```html
<!DOCTYPE html>
<html lang="en">
<head><meta charset="utf-8" /><title>My Holofact</title></head>
<body>
  <div id="holofact-root"></div>
  <script type="module">
    import { Holofact, THREE } from "/runtime/holofact-stereo.js";

    const hf = Holofact.volumetric({
      title: "Scene Title",
      background: "#000000",     // optical transparency on XREAL 1S
      fov: 40,                   // vertical FOV (deg)
      bloom: true,               // seam-safe per-eye UnrealBloomPass (bundled offline)
      bloomStrength: 0.42,
      headParallax: 0.35,        // 0..1 peek-around amplitude from xreal-sense WS
      headMode: "spring",        // "spring" (drift-free default) | "anchor"
      monoHeight: 430,           // inline T3 Code html_render height (px)
      steps: [
        { title: "1. Overview", subtitle: "Optional subtitle", focus: [0, 0, 0], cam: [0, 0.45, 3.6] },
        { title: "2. Detail",   focus: [0.5, 0.1, 0], cam: [1.1, 0.6, 3.2] },
      ],
    });

    // Add standard Three.js objects to hf.scene
    // Keep foreground meshes within z <= +0.55 and inside x ∈ [-1.2, +1.2] to avoid bezel clips

    const card = hf.addCard({
      badge: "Step 1",
      title: "Crisp CanvasTexture Card",
      body: "Word-wrapped anti-halation typography.",
      code: "optional monospace block",
      position: [0, 0.95, 0.0],  // z = 0 sits at zero-parallax focal plane
      width: 1.45,
      accent: "#55ead4",
      step: 0,                   // optional: number | number[] | omit for always visible
      billboard: false,          // false | "y" | true
    });

    hf.onFrame((t, dt, { stepIndex, paused, mode, depthGain, headPose }) => {
      // Update scene animations; paused automatically when Space is pressed
    });
  </script>
</body>
</html>
```

### Controller Methods
- `hf.addCard(opts)` → `{ mesh, texture, canvas, update(patch), setVisible(bool), dispose() }`
- `hf.onFrame(fn)`
- `hf.goToStep(idx, instant?)` / `hf.nextStep()` / `hf.prevStep()`
- `hf.setDepthGain(0.0..1.5)` / `hf.setMode("sbs"|"mono"|"anaglyph"|"tb")`
- `hf.togglePause()` / `hf.toggleHeadTrack()` / `hf.recenter()`
- `hf.audit(stepIdx?)` → optical telemetry JSON (`ok`, `maxCrossedPx`, `maxUncrossedPx`, `maxAngularDeg`, `divergenceViolation`, `windowEdgeViolations`, `textCardIssues`, `warnings`, `errors`)

---

## Type B — 2.5D Depth-Plane (`holofact-layers.js`)

```html
<script type="application/json" data-holofact-steps>
  [
    { "title": "1. Overview", "subtitle": "All depth planes" },
    { "title": "2. Core Flow", "subtitle": "Highlighted layer" }
  ]
</script>

<div class="stage" data-holofact="layers" data-title="Diagram" data-base-disparity="16" data-head-parallax="24">
  <svg data-depth="1.5" viewBox="0 0 1920 1080"><!-- Recessed backdrop (-24px) --></svg>
  <svg data-depth="0.75" viewBox="0 0 1920 1080"><!-- Recessed arrows (-12px); SVG #ids auto-rewritten for Right eye --></svg>
  <section data-depth="0.0" data-step="0,1"><!-- Primary 1080p text cards (0px zero parallax) --></section>
  <aside data-depth="-0.45" data-allow-popout-text><!-- Pop-out badge (+7.2px crossed; keep >=154px from left/right edges!) --></aside>
</div>
<script type="module" src="/runtime/holofact-layers.js"></script>
```

### Depth Convention
- `data-depth="0.0"`: Focal screen plane (`0 px` disparity) — required for dense body text.
- `data-depth < 0` (`-1.0..-0.1`): Pops forward toward viewer (crossed disparity). Keep `>= 154 px` (`8%`) from left/right edges of the `1920×1080` stage!
- `data-depth > 0` (`+0.1..+3.0`): Recedes behind screen (uncrossed disparity). Clamped to `[-1.2, +3.5]`.

---

## `holofact-view` CLI Cheatsheet

```bash
holofact-view <file.html>                        # Full-SBS 3840x1080 on DP-1, Esc restores 2D
holofact-view <file.html> --clear                # Same, temporarily switching lenses to Clear AR glass
holofact-view <file.html> --mode mono            # Local desktop Mono preview (no DP switch)
holofact-view <file.html> --tile [tb|sbs]        # Gate 3 tiled 3D pane on XREAL-EYE
holofact-view --audit <file.html> --all-steps    # Headless GPU Chrome optical + console audit
holofact-view --pack <file.html> --out out.html  # Single-file HTML ready for T3 Code html_render
holofact-view --recover                          # Restore display if an earlier session was SIGKILLed
```
