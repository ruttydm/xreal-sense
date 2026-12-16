# 3D Cinema & VR180 / 360° Video Architecture (`xreal-cinema`)

> Unified local, streaming, and browser-handoff 3D cinema & immersive video playback for the XREAL 1S on Omarchy Linux — built on the already-installed **`mpv 0.42.0` + `ffmpeg n9.1` + `yt-dlp`** stack, sharing the exact same Full-SBS lifecycle as [HOLOFACTS.md](./HOLOFACTS.md) and `hypr-xreal-sbs.so`.

---

## 1. The 3D & Immersive Video Ecosystem

| Category | Formats | Content Sources | Required Playback Behavior |
| --- | --- | --- | --- |
| **Flat 3D Cinema** | Full-SBS (`3840×1080`), Half-SBS (`1920×1080`), Over-Under (`OU` / `TB`), Apple Spatial Video (**MV-HEVC** `.mov`), 3D Blu-ray MVC *(transcoded once to Full-SBS/OU)* | Local files, Plex / Jellyfin, iPhone 15–17 Pro Spatial Video, YouTube 3D | Repack into `3840×1080` Full-SBS + keep XREAL X1 in **Anchor mode** (feels like an IMAX screen pinned to your wall). |
| **VR180 Stereo** *(best immersive quality)* | Equirectangular 180 SBS (`LR_180`), Dual-Fisheye (`FISHEYE190/200`), 4K–8K | YouTube VR180, DeoVR, local/Patreon 8K VR180, Canon/Qoocam 180 | Unwrap each eye's hemisphere in a GPU shader + rotate live from **`xreal-sense.sock` 3DoF**. Keep X1 in **Follow mode (Anchor off)** so host tracking and X1 tracking don't double-track. |
| **360° Video** | Mono 360° (`2:1`), Stereo 360° Over-Under (`1:1`), YouTube **EAC** (Equi-Angular Cubemap) | YouTube 360, Insta360, GoPro Max | Same spherical GPU shader + `xreal-sense.sock` 3DoF + EAC cubemap projection support. |
| **2D Streaming (Netflix / Disney+ / YouTube 2D)** | Standard 2D (incl. DRM) | Browser (`vivaldi-stable`) | Watch directly in browser; optionally enable XREAL 1S on-chip **Real 3D** (60 fps in fw `v2.1.0`) for zero-host-CPU 2D→3D. |

---

## 2. Browser Reality on Linux & Clean Browser Handoff

### Why Linux Browsers Struggle with VR180 / 360° Directly
- Standard Linux browsers (`vivaldi-stable` / Chromium) see the XREAL 1S as a flat external monitor, not an OpenXR HMD.
- YouTube's desktop web player serves a flat mouse-drag view (hiding the raw high-res stereo equirectangular streams), and WebXR video portals (e.g., DeoVR Web) won't enter stereo Full-SBS natively.

### What Works Cleanly Instead
1. **Flat SBS in-browser:** Works directly by fullscreening Vivaldi on `DP-1` in `3840×1080` (`mode-3d on`).
2. **YouTube VR180 / 360° / 3D (`yt-dlp` → `mpv`):**
   - Use `yt-dlp` with the Android VR client to unlock YouTube's raw high-resolution stereo equirectangular/EAC streams:
     ```bash
     yt-dlp --extractor-args "youtube:player_client=android_vr" <URL>
     ```
   - Stream directly into `mpv` (hardware-decoded on Apple M1, zero browser overhead, zero ads, instant 3DoF head tracking).
3. **One-Key Browser Handoff:**
   - Bind a Hyprland shortcut (e.g., `Super+Shift+V`) or Vivaldi Quick Command / bookmarklet that grabs the active tab / clipboard URL and invokes `xreal-cinema "<url>"`.
4. **Interactive 3D Video Inside Holofacts:**
   - When you want interactive WebGL annotations/hotspots overlaid on a 180°/360° video or Depth-Anything spatial photo, `holofact-stereo.js` can optionally expose a Three.js `Holofact.videoSphere(src)` helper using the same Full-SBS + WebSocket pose stack.

---

## 3. Player Architecture: No Separate Heavy App Needed

Already installed on this machine: **`mpv v0.42.0`**, **`ffmpeg n9.1`** (native MV-HEVC multi-view decoding), **`yt-dlp`**, and **`vivaldi-stable`**. Rather than adopting a separate VR player (such as `xrdome`, though its `libmpv` shader math is a helpful reference), build one lightweight wrapper **`xreal-cinema <file | url>`** around `mpv`.

### Shared Full-SBS Display Lifecycle (Same Contract as `holofact-view`)
| Starting Desktop Mode | `xreal-cinema` Entry | `xreal-cinema` Exit (`q` / `Esc` / `SIGTERM`) |
| --- | --- | --- |
| **2D Desktop** (`1920×1200@120Hz`) | Saves current `dimmer` & `mode_3d` → sets `mode-3d on` (`3840×1080@60Hz`, `scale=1.0`) + optional `dimmer theater` → launches fullscreen `mpv` on `DP-1`. | Restores `mode-3d off` (`1920×1200@120Hz`, `scale=1.25`) + previous electrochromic dimmer cleanly. |
| **Hyprland SBS 3D** (`hypr-xreal-sbs.so` active) | Detects `mode_3d == true` + `XREAL-EYE` → **skips DisplayPort mode switch (zero flicker)** → optionally sets `dimmer theater` → launches `mpv` tagged `xreal-raw-sbs` for 1:1 `3840×1080` passthrough. | Closes `mpv` instantaneously back to your 3D desktop + restores previous dimmer. |

### Automatic Format Detection & `mpv` Pipeline
Inspect filename tags (`_SBS`, `_HSBS`, `_FSBS`, `_OU`, `_HOU`, `_TB`, `_180`, `_360`, `_FISHEYE`, `_LR`) + `ffprobe` stream metadata (`stereo_mode`, spherical metadata, aspect ratio, multi-view HEVC):

1. **Full-SBS (`3840×1080`):** Direct 1:1 playback (`--video-aspect-override=32:9` if container metadata is off).
2. **Half-SBS (`1920×1080`):** `--video-aspect-override=32:9` so each `960×1080` half fills its `1920×1080` eye cleanly.
3. **Over-Under / Top-Bottom (`OU` / `TB`):** `--vf=stereo3d=abl:sbsl` (or lightweight GPU shader repack to Full-SBS).
4. **Apple Spatial Video (MV-HEVC `.mov`):** Decode base + secondary views with `ffmpeg n9.1` / `mpv` filter graph into Full-SBS `3840×1080`.
5. **VR180 & 360° (Equirectangular, Dual-Fisheye, YouTube EAC):**
   - Load a ~120-line dual-eye GLSL `user-shader` (`mpv360`-style) that unwraps Left Eye into `[0..0.5]` and Right Eye into `[0.5..1.0]` with proper per-eye `16:9` FOV.
   - Attach a ~50-line **mpv Lua script** reading `yaw`/`pitch`/`roll` directly from `/run/user/1000/xreal-sense.sock` (no OpenTrack UDP middleman needed) and updating the shader uniforms at 60 Hz.
   - **Critical X1 Chip Note:** For VR180/360° with host head-tracking, keep the glasses in **Follow mode** (X1 Anchor off) so head motion rotates the spherical camera rather than fighting an anchored virtual rectangle.
6. **3D Subtitles:** Duplicate/offset subtitles across both eye halves (`0..1920` and `1920..3840`) with a subtle stereo convergence shift so text floats cleanly in front of the scene without double-vision.

### Standard `mpv` Cinema Keybindings
| Key | Action |
| --- | --- |
| `R` | Recenter 3DoF head-look forward vector |
| `M` | Cycle projection (`Flat SBS` → `OU→SBS` → `VR180` → `360° Mono` → `360° Stereo` → `Dual Fisheye` → `EAC`) |
| `S` | Swap Left / Right eyes (for RL-encoded files) |
| `[` / `]` | Adjust virtual FOV / zoom & stereo convergence |
| `T` | Toggle electrochromic lens tint (`Theater` ↔ `Clear`) |
| `q` / `Esc` | Quit and cleanly restore 2D / previous desktop state |

---

## 4. Future Standalone XR Note (XREAL Aura / Android XR)
On Tier 2 standalone hardware ([VISION.md](./VISION.md)), native Android XR players (**YouTube VR**, **DeoVR**, **Skybox / Moon VR** over Plex/Jellyfin/SMB) handle VR180/360° and 3D cinema natively at `70°` FOV and `1920×1200` per eye — so `xreal-cinema` specifically fills the Linux/tethered gap (Tier 1 & Tier 3).

---

## Related Docs
- [HOLOFACTS.md](./HOLOFACTS.md) — Shared Full-SBS launcher contract (`holofact-view`) & `xreal-raw-sbs` passthrough
- [VISION.md](./VISION.md) — Multi-device spatial computing roadmap
- [RESEARCH_AND_IDEAS.md](./RESEARCH_AND_IDEAS.md) — Hardware research & feature catalog
