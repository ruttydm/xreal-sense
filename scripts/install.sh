#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN_DIR="${HOME}/.local/bin"
UNIT_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
CFG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/xreal-sense"

cargo build --release --manifest-path "$REPO_ROOT/Cargo.toml"

mkdir -p "$BIN_DIR" "$UNIT_DIR" "$CFG_DIR"
install -m 0755 "$REPO_ROOT/target/release/xreal-sense" "$BIN_DIR/xreal-sense"
install -m 0644 "$REPO_ROOT/systemd/xreal-sense.service" "$UNIT_DIR/xreal-sense.service"

if [[ ! -f "$CFG_DIR/config.toml" ]]; then
  install -m 0644 "$REPO_ROOT/config/example.toml" "$CFG_DIR/config.toml"
  echo "Installed default config to $CFG_DIR/config.toml"
fi

systemctl --user daemon-reload
systemctl --user enable --now xreal-sense.service
systemctl --user restart xreal-sense.service
systemctl --user --no-pager status xreal-sense.service
