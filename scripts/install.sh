#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN_DIR="${HOME}/.local/bin"
UNIT_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
CFG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/xreal-sense"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}"
APP_DIR="${DATA_DIR}/applications"
HOLO_DIR="${DATA_DIR}/holofacts"

cargo build --release --manifest-path "$REPO_ROOT/Cargo.toml"

mkdir -p "$BIN_DIR" "$UNIT_DIR" "$CFG_DIR" "$APP_DIR"
install -m 0755 "$REPO_ROOT/target/release/xreal-sense" "$BIN_DIR/xreal-sense"
install -m 0644 "$REPO_ROOT/systemd/xreal-sense.service" "$UNIT_DIR/xreal-sense.service"

if [[ ! -f "$CFG_DIR/config.toml" ]]; then
  install -m 0644 "$REPO_ROOT/config/example.toml" "$CFG_DIR/config.toml"
  echo "Installed default config to $CFG_DIR/config.toml"
fi

if [[ -d "$REPO_ROOT/holofacts" ]]; then
  mkdir -p "$HOLO_DIR/bin" "$HOLO_DIR/lib" "$HOLO_DIR/runtime" "$HOLO_DIR/templates"
  install -m 0755 "$REPO_ROOT/holofacts/bin/holofact-view" "$HOLO_DIR/bin/holofact-view"
  install -m 0644 "$REPO_ROOT/holofacts/lib/"*.mjs "$HOLO_DIR/lib/"
  install -m 0644 "$REPO_ROOT/holofacts/runtime/"*.js "$HOLO_DIR/runtime/"
  install -m 0644 "$REPO_ROOT/holofacts/templates/"*.html "$HOLO_DIR/templates/"
  if [[ -f /usr/share/omarchy/default/games/vibes/three.min.js ]]; then
    ln -sfn /usr/share/omarchy/default/games/vibes/three.min.js "$HOLO_DIR/runtime/three.min.js"
  fi
  ln -sfn "$HOLO_DIR/bin/holofact-view" "$BIN_DIR/holofact-view"
  echo "Installed Holofacts runtime & CLI to $HOLO_DIR and $BIN_DIR/holofact-view"
fi

if [[ -d "$REPO_ROOT/skills/holofact" ]]; then
  skill_dirs=(
    "$HOME/.agents/skills"
    "$HOME/.claude/skills"
    "$HOME/.codex/skills"
    "$HOME/.gemini/config/skills"
  )
  for agy_dir in "$HOME"/.t3/userdata/providers/antigravity/*/config/skills; do
    [[ -d "$agy_dir" ]] && skill_dirs+=("$agy_dir")
  done
  for sdir in "${skill_dirs[@]}"; do
    mkdir -p "$sdir"
    ln -sfn "$REPO_ROOT/skills/holofact" "$sdir/holofact"
  done
  echo "Linked holofact agent skill into ${#skill_dirs[@]} harness directories"
fi

# The first build fetches the Rune UI framework and takes several minutes. Two jobs, since its
# larger crates need about 1 GB each. The daemon doesn't wait for it to succeed.
if cargo build --release --locked --manifest-path "$REPO_ROOT/panel/Cargo.toml" -j "${XREAL_PANEL_JOBS:-2}"; then
  install -m 0755 "$REPO_ROOT/panel/target/release/xreal-panel" "$BIN_DIR/xreal-panel"
  install -m 0644 "$REPO_ROOT/panel/xreal-panel.desktop" "$APP_DIR/xreal-panel.desktop"
  echo "Installed XREAL Control Panel to $BIN_DIR/xreal-panel"
else
  echo "Could not build the XREAL Control Panel; everything else is still installed" >&2
fi

if command -v cmake >/dev/null 2>&1 && [[ -f "$REPO_ROOT/panel/CMakeLists.txt" ]]; then
  cmake -S "$REPO_ROOT/panel" -B "$REPO_ROOT/panel/build" -DCMAKE_BUILD_TYPE=Release
  cmake --build "$REPO_ROOT/panel/build" -j"$(nproc)"
  if [[ -f "$REPO_ROOT/panel/build/xreal-parallax" ]]; then
    install -m 0755 "$REPO_ROOT/panel/build/xreal-parallax" "$BIN_DIR/xreal-parallax"
    echo "Installed XREAL 3D Parallax layer to $BIN_DIR/xreal-parallax"
  fi
fi

# Omarchy bar widget + its `xreal` helper. Linked, not copied, so edits land back in this repo.
if [[ -d "$REPO_ROOT/omarchy/plugins/ruttydm.xreal" ]]; then
  PLUGIN_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/omarchy/plugins"
  # Quickshell won't load a plugin folder that resolves outside ~/.config, so keep a real
  # folder and link each file into it (as Stow does for the dotfiles plugins).
  [[ -L "$PLUGIN_DIR/ruttydm.xreal" ]] && rm "$PLUGIN_DIR/ruttydm.xreal"
  mkdir -p "$PLUGIN_DIR/ruttydm.xreal"
  for f in "$REPO_ROOT/omarchy/plugins/ruttydm.xreal/"*; do
    ln -sfn "$f" "$PLUGIN_DIR/ruttydm.xreal/$(basename "$f")"
  done
  ln -sfn "$REPO_ROOT/omarchy/bin/xreal" "$BIN_DIR/xreal"
  echo "Linked ruttydm.xreal bar widget and $BIN_DIR/xreal"
fi

systemctl --user daemon-reload
systemctl --user enable --now xreal-sense.service
systemctl --user restart xreal-sense.service
systemctl --user --no-pager status xreal-sense.service
