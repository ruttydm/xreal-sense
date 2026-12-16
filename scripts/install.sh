#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN_DIR="${HOME}/.local/bin"
UNIT_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
CFG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/xreal-sense"
APP_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"

cargo build --release --manifest-path "$REPO_ROOT/Cargo.toml"

mkdir -p "$BIN_DIR" "$UNIT_DIR" "$CFG_DIR" "$APP_DIR"
install -m 0755 "$REPO_ROOT/target/release/xreal-sense" "$BIN_DIR/xreal-sense"
install -m 0644 "$REPO_ROOT/systemd/xreal-sense.service" "$UNIT_DIR/xreal-sense.service"

if [[ ! -f "$CFG_DIR/config.toml" ]]; then
  install -m 0644 "$REPO_ROOT/config/example.toml" "$CFG_DIR/config.toml"
  echo "Installed default config to $CFG_DIR/config.toml"
fi

if command -v cmake >/dev/null 2>&1 && [[ -f "$REPO_ROOT/panel/CMakeLists.txt" ]]; then
  cmake -S "$REPO_ROOT/panel" -B "$REPO_ROOT/panel/build" -DCMAKE_BUILD_TYPE=Release
  cmake --build "$REPO_ROOT/panel/build" -j"$(nproc)"
  install -m 0755 "$REPO_ROOT/panel/build/xreal-panel" "$BIN_DIR/xreal-panel"
  install -m 0644 "$REPO_ROOT/panel/xreal-panel.desktop" "$APP_DIR/xreal-panel.desktop"
  echo "Installed XREAL Control Panel to $BIN_DIR/xreal-panel"
  if [[ -f "$REPO_ROOT/panel/build/xreal-parallax" ]]; then
    install -m 0755 "$REPO_ROOT/panel/build/xreal-parallax" "$BIN_DIR/xreal-parallax"
    echo "Installed XREAL 3D Parallax layer to $BIN_DIR/xreal-parallax"
  fi
fi

systemctl --user daemon-reload
systemctl --user enable --now xreal-sense.service
systemctl --user restart xreal-sense.service
systemctl --user --no-pager status xreal-sense.service
