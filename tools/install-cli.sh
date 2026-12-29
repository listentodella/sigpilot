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
sync_dir "$REPO_ROOT/resources/hlas" "$DATA_DIR/bundled/hlas"
sync_dir "$REPO_ROOT/resources/native" "$DATA_DIR/native"

BIN_SIZE="$(stat -c%s "$BIN_DIR/sigpilot" 2>/dev/null || wc -c < "$BIN_DIR/sigpilot")"
echo "==> Installed $BIN_DIR/sigpilot ($BIN_SIZE bytes)"
"$BIN_DIR/sigpilot" --version

if [[ "$(uname -s)" == "Linux" && "${SIGPILOT_SKIP_UDEV:-0}" != "1" ]]; then
  UDEV_RULES="$REPO_ROOT/packaging/linux/70-sigpilot-usb.rules"
  UDEV_DST="/etc/udev/rules.d/70-sigpilot-usb.rules"
  if [[ -f "$UDEV_RULES" ]]; then
    if [[ "$(id -u)" -eq 0 ]]; then
      echo "==> Installing Linux USB udev rules to $UDEV_DST..."
      install -D -m 0644 "$UDEV_RULES" "$UDEV_DST"
      command -v udevadm >/dev/null 2>&1 && { udevadm control --reload-rules || true; udevadm trigger --subsystem-match=usb --action=change || true; }
    elif command -v sudo >/dev/null 2>&1 && (sudo -n true 2>/dev/null || [[ -t 0 ]]); then
      echo "==> Installing Linux USB udev rules to $UDEV_DST (sudo)..."
      if sudo install -D -m 0644 "$UDEV_RULES" "$UDEV_DST"; then
        command -v udevadm >/dev/null 2>&1 && { sudo udevadm control --reload-rules || true; sudo udevadm trigger --subsystem-match=usb --action=change || true; }
      else
        echo "Note: run \`sudo sigpilot udev install\` to grant non-root USB access for PXLogic / Saleae / Kingst."
      fi
    else
      echo "Note: run \`sudo sigpilot udev install\` to grant non-root USB access for PXLogic / Saleae / Kingst."
    fi
  fi
fi

"$BIN_DIR/sigpilot" devices
echo "Tip: run \`sigpilot skill install\` to install the embedded Agent skill for Claude Code / Codex / Cursor."
