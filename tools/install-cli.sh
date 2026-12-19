#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd -- "$SCRIPT_DIR/.." && pwd)"
BIN_DIR="${SIGPILOT_BIN_DIR:-$HOME/.local/bin}"
DATA_DIR="${SIGPILOT_HOME:-${XDG_DATA_HOME:-$HOME/.local/share}/sigpilot}"

echo "==> Building sigpilot-cli (release)..."
cargo build --manifest-path "$REPO_ROOT/Cargo.toml" --release -p sigpilot-cli

mkdir -p "$BIN_DIR" "$DATA_DIR" "$DATA_DIR/hlas"
install -m 0755 "$REPO_ROOT/target/release/sigpilot" "$BIN_DIR/sigpilot"

sync_dir() {
  local src="$1"
  local dst="$2"
  if [[ -d "$src" ]]; then
    mkdir -p "$dst"
    cp -a "$src/." "$dst/"
    echo "    synced $(basename "$src") -> $dst"
  fi
}

echo "==> Syncing runtime resources into $DATA_DIR..."
sync_dir "$REPO_ROOT/resources/firmware" "$DATA_DIR/firmware"
sync_dir "$REPO_ROOT/resources/bitstreams" "$DATA_DIR/bitstreams"
sync_dir "$REPO_ROOT/resources/native" "$DATA_DIR/native"

BIN_SIZE="$(stat -c%s "$BIN_DIR/sigpilot" 2>/dev/null || wc -c < "$BIN_DIR/sigpilot")"
echo "==> Installed $BIN_DIR/sigpilot ($BIN_SIZE bytes)"
"$BIN_DIR/sigpilot" --version
"$BIN_DIR/sigpilot" devices
echo "Tip: run \`sigpilot skill install\` to install the embedded Agent skill for Claude Code / Codex / Cursor."
