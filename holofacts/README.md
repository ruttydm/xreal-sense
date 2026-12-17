# Holofacts — Stereoscopic 3D & 2.5D HTML Artifacts for XREAL 1S

Dual-mode HTML visualizations that render as interactive Mono previews inline in T3 Code (`html_render`) and launch into **true Full-SBS `3840×1080 @ 60 Hz` (`1920×1080` per eye)** floating AR holograms on the XREAL 1S with live 60 Hz `xreal-sense` head-tracked parallax.

## Quick Start

```bash
# Install `holofact-view`, runtime, templates, and the `holofact` agent skill
./scripts/install.sh

# Launch showcase volumetric 3D holograms & arcade game (pure #000000 floats in Clear AR tint; Esc restores 2D)
holofact-view holofacts/templates/game-hyper-prism.html --clear
holofact-view holofacts/templates/volumetric-quantum-circuit.html --clear
holofact-view holofacts/templates/volumetric-spacetime-kerr.html --clear
holofact-view holofacts/templates/volumetric-transformer.html --clear
holofact-view holofacts/templates/volumetric-surface.html --clear

# Launch interactive 2.5D depth-plane dioramas (1080p per-eye typography)
holofact-view holofacts/templates/layers-gpu-frame-pipeline.html --clear
holofact-view holofacts/templates/layers-architecture.html --clear

# Headless optical & console audit (zero display mode switch)
holofact-view --audit holofacts/templates/volumetric-transformer.html --all-steps

# Pack a self-contained single-file HTML for T3 Code html_render
holofact-view --pack holofacts/templates/volumetric-transformer.html --out /tmp/transformer-packed.html
```

## Layout
- `bin/holofact-view` — Zero-dependency `/usr/bin/node` CLI (HTTP server, ephemeral RFC 6455 WebSocket pose bridge, crash-safe DP-1 3D lifecycle, Gate 3 detection hooks, `--audit`, `--pack`, `--recover`).
- `lib/` — Modular `ws-bridge.mjs`, `lifecycle.mjs`, `packer.mjs`, and `auditor.mjs`.
- `runtime/` — `holofact-core.js`, `holofact-stereo.js` (Type A volumetric Three.js), `holofact-layers.js` (Type B 2.5D DOM/SVG), `holofact-loader.js`.
- `templates/` — 7 reference Holofacts (volumetric 3D, 2.5D layered diagrams, and stereoscopic 3D arcade game).
- `tests/` — Automated `node --test` suites (`stereo-math`, `layers-disparity`, `ws-bridge`, `lifecycle-mock`).
- `../skills/holofact/` — Agent skill (`SKILL.md` + `REFERENCE.md`) installed across all local coding agent harnesses.

## Controls
| Key | Action |
| --- | --- |
| `Space` | Play / pause animation |
| `←` / `→` or `1`–`9` | Previous / next / direct narrated step |
| `[` / `]` | Decrease / increase stereo depth (`0%`–`150%`) |
| `R` | Recenter camera & `xreal-sense` head pose |
| `M` | Cycle `Full-SBS` / `Mono` / `Anaglyph` / `Top-Bottom` |
| `H` | Toggle live `xreal-sense` head-coupled parallax |
| `Esc` | Close viewer and immediately restore 2D `1920×1200@120Hz` |
