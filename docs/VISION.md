# Multi-Device Spatial Computing Vision

> **North Star:** Evolve today's XREAL 1S + Omarchy Linux stack into a **unified, hardware-agnostic spatial workspace and holographic artifact system** that spans tethered AR glasses, locked standalone XR devices (such as XREAL Aura / Android XR, Quest, and VisionOS), and open Linux-native spatial compute — without rewriting workflows, agent skills, or Holofacts.

---

## 1. The Three Hardware Realities

| Tier | Target Hardware | OS / Bootloader Reality | Role of Omarchy & This Stack |
| --- | --- | --- | --- |
| **Tier 1 · Tethered Display Glasses** *(Today)* | XREAL 1S / One / One Pro / 1 Pro+ / Air 2, VITURE, Rokid, RayNeo, Legion Glasses | USB-C DP Alt Mode + USB IMU/control; host Linux owns display & compute | Omarchy Linux **is** the spatial host (`xreal-sense`, `hypr-xreal-sbs.so`, `holofact-view`, `xreal-panel`). |
| **Tier 2 · Standalone Android XR / XR Headsets** *(XREAL Aura, Quest, VisionOS)* | XREAL Aura (Snapdragon Reality Elite + X1S + Android XR), Meta Quest, Pico, Apple Vision Pro | **Mixed:** XREAL Aura's Compute Puck has an **unlockable bootloader** (KernelSU + custom kernels confirmed), while Quest/VisionOS are locked. Even unlocked, Qualcomm 6DoF SLAM & hand-tracking rely on Android XR blobs. | **Hybrid client + rooted bridge:** Keep native 6DoF/hand-tracking intact via a thin OpenXR/WebXR "Omarchy Portal" streaming individual Hyprland windows from your Omarchy host, running **Holofacts natively via WebXR**, and (on rooted Aura) adding custom refresh/kernel tweaks, local Linux containers, or direct X1S protocol probing. |
| **Tier 3 · Open Linux-Native Spatial Compute** *(Future Standalone Omarchy XR)* | Unlockable ARM Linux compute pucks, Steam Deck / Linux handhelds, MacBook clamshell cyberdeck, Monado + Stardust XR stacks | Full root / kernel / Wayland control | Omarchy itself **is** the standalone spatial OS running the exact same daemon, compositor, and Holofact runtime natively. |

### XREAL Aura Hardware Reality (Unlocked Puck vs. Direct USB-C)
- **Compute Puck bootloader is unlockable:** Confirmed via `Developer Options → OEM unlocking` → `adb reboot bootloader` → `fastboot flashing unlock` (blind hardware-button factory reset since fastboot/recovery doesn't output to the glasses). Community developers already run **KernelSU root** and custom kernels (e.g. unlocking 60/90 Hz DP-in modes).
- **Why hybrid Android XR + root beats wiping to bare-metal Linux:** Replacing Android XR completely would lose Qualcomm Snapdragon Reality Elite's proprietary 6DoF SLAM, hand tracking, and X1S tether runtime. Keeping Android XR underneath while leveraging root + custom kernels + a thin OpenXR/WebXR Omarchy client gives you full 6DoF/hand tracking *and* unrestricted Linux/Tailscale/Hyprland integration.
- **Plugging Aura glasses directly into a Linux PC (bypassing the puck):**
  - Works out of the box as a basic `70°` `1920×1200` external display with physical rocker controls, but drops Android XR, 6DoF, and hand tracking (since heavy SLAM runs on the puck).
  - Direct host USB access to Aura's X1S IMU/dimmer/cameras is not yet publicly reverse-engineered, but root on the unlocked puck makes sniffing the USB 3.1 / `cdc_ncm` protocol (`lsusb`, `usbmon`, `tcpdump`) straightforward for future `xreal-sense` direct-tether support.

---

## 2. The Mature Experience: The "Calm Netrunner OS"

A daily-driver spatial developer OS looks **far calmer** than cluttered Hollywood sci-fi. Pure `#000000` is real physical space on transparent Micro-OLEDs, so negative space is your room. Five core principles define the mature UX:

1. **Spatial Memory Replaces Window Switching:** Stop `Alt+Tab`bing or remembering workspace numbers. Your body remembers physical locations—primary code dead-center, live T3/remote agents parked to your left, live docs or a tiled 3D Holofact to your right, peripheral system metrics tucked along the upper edge. A 15° head turn beats any window switcher.
2. **Physical Depth Replaces Window Chrome:** Instead of heavy title bars, opaque panels, and drop shadows, Z-depth communicates hierarchy cleanly:
   - `Z0`: pure `#000000` AR void / subtle horizon reference
   - `Z1`: recessed peripheral context (agent logs, docs, tiled Holofacts)
   - `Z2`: elevated focused work (editor / terminal)
   - `Z3`: whisper-thin peripheral HUD & alerts that never occlude code
3. **Multimodal Input Split by Speed:**
   - **Keyboard** stays primary for coding, terminals, and Hyprland navigation (never replace typing with air-pinching).
   - **Gaze + Temple Double-Tap + Superwhisper** drives agent orchestration: glance at a session, double-tap the temple, speak a steer, nod to confirm—even reclined with no mouse.
   - **6DoF Hand Tracking** *(on Aura-class hardware)* stays focused on spatial manipulation: grabbing/rotating/slicing a 3D Holofact or pushing a window deeper into the room.
4. **Physical Reality as an OS Primitive:** Worn state, electrochromic lens tint (`Clear / Shade / Theater`), audio routing, and compass zones behave like first-class system events:
   - *Jack in (put glasses on):* laptop screen sleeps, Stay Awake engages, Bose audio activates, your spatial room layout materializes where you left it.
   - *Reality Peek (glance at desk or pause on speech):* lenses snap to `Clear`, UI ghosts to subtle outlines, media pauses for effortless eye contact.
   - *Jack out (take glasses off):* media pauses, audio returns, session locks (optionally clearing SSH keys/clipboard).
5. **Invisible, Portable Compute:** Whether driven by a MacBook in clamshell mode, a rooted XREAL Aura pocket puck over Tailscale to remote dev boxes, or future open Linux XR hardware, putting the glasses on restores the exact same Omarchy environment, agent swarm, and Holofacts identically.

### Core Daily Modes
| Mode | Default Lens Tint | Layout & Purpose |
| --- | --- | --- |
| **Holo Coding** | `Shade` / `Clear` | Center focused editor (`Z2`), left T3 agent stream (`Z1`), right live tiled 3D Holofact (`Z1`), physical desk subtly visible below. |
| **Agent Swarm Deck** | `Shade` | Curved spatial arc of active local & remote agents with live status rings, diff beams, and gaze-locked Superwhisper voice commands. |
| **Holofact 3D** | `Theater` / `Clear` | Desktop recedes to peripheral rails while a volumetric Three.js / WebXR hologram floats dead-center at `z = 0` with live head parallax. |
| **Reality Peek** | `Clear` | Instant unobstructed room view with 10% ghosted window outlines; look back up to resume immediately. |

---

## 3. Unified 4-Layer Architecture

Keeping strict boundaries between **drivers**, **daemon**, **render targets**, and **content** ensures every tool built for XREAL 1S carries forward cleanly:

```text
┌──────────────────────────────────────────────────────────────────────────────┐
│ Layer 4 · Workflows, AI Agents & Content (100% hardware-agnostic)            │
│   • Holofacts (Volumetric 3D Three.js + 2.5D depth-plane HTML/SVG)           │
│   • T3 Code multi-agent spatial cockpit · Superwhisper voice workflows       │
│   • Context-aware profiles, smart dimming, idle/audio/lock automations       │
├──────────────────────────────────────────────────────────────────────────────┤
│ Layer 3 · Universal Render Targets (same Holofact runs on all three!)        │
│   • Mono 2D/3D      → inline T3 Code (html_render) & standard monitors       │
│   • Full-SBS 3D     → tethered glasses (holofact-view & hypr-xreal-sbs.so)   │
│   • 6DoF WebXR/XR   → XREAL Aura / Android XR / Quest / VisionOS / Monado    │
├──────────────────────────────────────────────────────────────────────────────┤
│ Layer 2 · Unified Spatial Daemon (evolution of `xreal-sense`)                │
│   • Single local Unix socket + localhost/LAN WebSocket protocol:             │
│     - 3DoF / 6DoF pose + head-relative orientation + worn state              │
│     - Gestures (temple double-tap, armed nod/shake, future hand pinch)       │
│     - Capability descriptor (dof, fov, per_eye_res, dimmer, brightness, sbs) │
│     - Profiles & desktop actions                                             │
├──────────────────────────────────────────────────────────────────────────────┤
│ Layer 1 · Pluggable Hardware & Remote Drivers                                │
│   • XREAL X1 TCP driver (`169.254.2.1:52998/52999`)          [Implemented]   │
│   • USB HID glasses driver / `XRLinuxDriver` bridge          [Planned]       │
│     (VITURE, Rokid, RayNeo, XREAL Air / Air 2)                               │
│   • Remote OpenXR / Android XR telemetry client bridge       [Future]        │
│   • Native Linux Monado / OpenXR driver                      [Future]        │
└──────────────────────────────────────────────────────────────────────────────┘
```

---

## 4. Naming & Ecosystem Boundaries

To avoid overloading one word across the OS, daemon, player, and artifact files, choose one of two clean naming patterns when the project outgrows `xreal-sense`:

- **Option A — Umbrella Brand (`Holofact`):**
  - **Holofact** = the platform/ecosystem
  - `holofactd` = unified multi-device spatial daemon (successor to `xreal-sense`)
  - **Holofact Player** (`holofact-view` on Linux, native OpenXR/WebXR app on Android XR / Quest)
  - **Holofacts** = portable 3D/2.5D HTML artifact files
- **Option B — Format vs. Platform Split:**
  - **Holofacts** = strictly the open, portable 3D/2.5D artifact format & runtime (works anywhere, even outside Omarchy)
  - Separate name for the unified spatial shell/daemon (e.g., **Omarchy Spatial**, **HoloShell**, **Strata**, or **Prism**)

---

## 5. Seams to Protect Today (Zero Premature Abstraction)

Do **not** over-engineer multi-device support or an Android XR app while still perfecting XREAL 1S. Instead, protect just **three clean seams** right now so every future tier plugs in cleanly:

1. **Render-Target Seam in `holofact-stereo.js` (`mono` | `sbs` | future `webxr`):**
   - Agents only write to `Holofact.volumetric(...)` and `Holofact.layers(...)` — never raw camera splits or vendor APIs.
   - Three.js already includes `renderer.xr` (WebXR). Keeping the camera/render loop behind the `Holofact` adapter guarantees every Holofact generated today for XREAL 1S becomes a **6DoF room-scale, hand-tracked hologram on XREAL Aura / Android XR** later with zero edits to existing artifacts.
2. **Capability-Driven Daemon Schema in `xreal-sense`:**
   - Keep the IPC JSON (`connected`, `device`, `worn`, `pose`, plus an extensible `capabilities` block: `dof`, `dimmer_levels`, `brightness_levels`, `supports_sbs`, `hand_tracking`) generic rather than hardcoding XREAL-only assumptions into UIs (`xreal-panel`, `BarWidget.qml`, `holofact-view`).
   - Isolate TCP `52998`/`52999` protocol logic behind a Rust `SpatialDevice` trait when adding Device #2.
3. **Standard WebSocket Bridge for Pose & Control:**
   - Reusing one lightweight JSON-over-WebSocket schema for both local browser Holofacts and future remote XR clients means an Android XR / Quest client can connect to the exact same daemon protocol over USB-C ADB reverse or Tailscale.

---

## 6. Multi-Stage Evolution Roadmap

| Stage | Milestone | Key Deliverables |
| --- | --- | --- |
| **Stage 1 · XREAL 1S + Omarchy Foundation** *(Active)* | Rock-solid daily driver on one flagship device | `xreal-sense`, `xreal-panel`, `xreal-parallax`, `hypr-xreal-sbs.so` (Gate 3), **Holofacts** (`holofact-stereo.js`, `holofact-layers.js`, `holofact-view`, agent skill), temple double-tap + Superwhisper, audit fixes ([AUDIT_FINDINGS.md](./AUDIT_FINDINGS.md)). |
| **Stage 2 · Multi-Glasses Linux Support** | Any tethered AR glasses on Omarchy/Linux | Extract `SpatialDevice` driver trait in daemon; add `XRLinuxDriver` bridge or native USB HID backends (VITURE, Rokid, RayNeo, XREAL Air 2, direct X1S probe); dynamic UI driven by `capabilities`. |
| **Stage 3 · Standalone XR ("Omarchy Portal" & Rooted Aura)** | Full Omarchy + Holofacts on Android XR / XREAL Aura / Quest | Thin OpenXR + WebXR client app: per-window Hyprland/Wayland streaming over LAN/Tailscale/USB-C, native 6DoF WebXR Holofact playback, bidirectional 6DoF pose/worn sync; optional rooted Aura kernel tweaks & local Linux bridge. |
| **Stage 4 · Native Standalone Spatial Omarchy** | Open-hardware Linux XR cyberdeck | Omarchy spatial profile built on open Linux XR (Hyprland SBS or Monado + Stardust XR) sharing the same daemon, Holofacts runtime, and AI workflows. |

---

## Related Docs
- [HOLOFACTS.md](./HOLOFACTS.md) — Dual-mode 3D & 2.5D stereoscopic HTML artifact architecture and API sketch
- [CINEMA_AND_VR_VIDEO.md](./CINEMA_AND_VR_VIDEO.md) — 3D cinema, MV-HEVC & head-tracked VR180/360° playback (`xreal-cinema` + `mpv`)
- [RESEARCH_AND_IDEAS.md](./RESEARCH_AND_IDEAS.md) — XREAL 1S hardware research and 50+ feature/sensor concepts
- [AUDIT_FINDINGS.md](./AUDIT_FINDINGS.md) — Live stack audit and optimization findings
