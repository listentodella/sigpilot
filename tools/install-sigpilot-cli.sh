#!/bin/sh
# Standalone installer for the SigPilot headless CLI (`sigpilot`).
# Downloads a prebuilt release archive (binary + firmware + bitstreams + native decoders)
# with no source repository checkout required.
#
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/listentodella/sigpilot/main/tools/install-sigpilot-cli.sh | sh
#   sh install-sigpilot-cli.sh [--version v0.1.0] [--repo owner/name] [--with-skill] [--bin-dir DIR] [--install-dir DIR]
set -eu

REPO="${SIGPILOT_RELEASE_REPO:-listentodella/sigpilot}"
VERSION="${SIGPILOT_VERSION:-latest}"
BIN_DIR="${SIGPILOT_BIN_DIR:-$HOME/.local/bin}"
INSTALL_DIR="${SIGPILOT_CLI_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/sigpilot/cli}"
WITH_SKILL=0
SKIP_UDEV=0

while [ "$#" -gt 0 ]; do
  case "$1" in
    --version)
      VERSION="$2"
      shift 2
      ;;
    --repo)
      REPO="$2"
      shift 2
      ;;
    --bin-dir)
      BIN_DIR="$2"
      shift 2
      ;;
    --install-dir)
      INSTALL_DIR="$2"
      shift 2
      ;;
    --with-skill)
      WITH_SKILL=1
      shift 1
      ;;
    --skip-udev)
      SKIP_UDEV=1
      shift 1
      ;;
    -h|--help)
      cat <<'EOF'
Usage: install-sigpilot-cli.sh [OPTIONS]

Options:
  --version <TAG|latest>  Release tag to download (default: latest)
  --repo <OWNER/REPO>     GitHub repository (default: listentodella/sigpilot)
  --bin-dir <DIR>         Directory for the `sigpilot` symlink (default: ~/.local/bin)
  --install-dir <DIR>     Directory for unpacked CLI bundle (default: ~/.local/share/sigpilot/cli)
  --with-skill            Also run `sigpilot skill install` for detected AI agents
  --skip-udev             Skip automatic Linux USB udev rules installation
EOF
      exit 0
      ;;
    *)
      echo "error: unknown option '$1'" >&2
      exit 1
      ;;
  esac
done

OS="$(uname -s)"
ARCH="$(uname -m)"

case "$OS" in
  Linux)  PLATFORM_OS="linux" ;;
  Darwin) PLATFORM_OS="macos" ;;
  *)
    echo "error: unsupported OS '$OS'. On Windows, download sigpilot-cli-windows-x64.zip from GitHub Releases." >&2
    exit 1
    ;;
esac

case "$ARCH" in
  x86_64|amd64)  PLATFORM_ARCH="x64" ;;
  aarch64|arm64) PLATFORM_ARCH="arm64" ;;
  *)
    echo "error: unsupported CPU architecture '$ARCH'" >&2
    exit 1
    ;;
esac

if [ "$PLATFORM_OS" = "linux" ] && [ "$PLATFORM_ARCH" != "x64" ]; then
  echo "error: prebuilt Linux CLI archive is currently published for x64 (detected $ARCH)" >&2
  exit 1
fi

ARCHIVE="sigpilot-cli-${PLATFORM_OS}-${PLATFORM_ARCH}.tar.gz"
if [ "$VERSION" = "latest" ]; then
  URL="https://github.com/${REPO}/releases/latest/download/${ARCHIVE}"
else
  URL="https://github.com/${REPO}/releases/download/${VERSION}/${ARCHIVE}"
fi

TMP_DIR="$(mktemp -d)"
cleanup() {
  rm -rf "$TMP_DIR"
}
trap cleanup EXIT INT TERM

echo "==> Downloading ${ARCHIVE} from ${URL}..."
if command -v curl >/dev/null 2>&1; then
  curl -fL --retry 3 --progress-bar -o "${TMP_DIR}/${ARCHIVE}" "$URL"
elif command -v wget >/dev/null 2>&1; then
  wget -O "${TMP_DIR}/${ARCHIVE}" "$URL"
else
  echo "error: either curl or wget is required to download ${ARCHIVE}" >&2
  exit 1
fi

echo "==> Extracting into ${INSTALL_DIR}..."
EXTRACT_DIR="${TMP_DIR}/unpacked"
mkdir -p "$EXTRACT_DIR"
tar -xzf "${TMP_DIR}/${ARCHIVE}" -C "$EXTRACT_DIR"

if [ ! -x "${EXTRACT_DIR}/sigpilot" ]; then
  echo "error: archive did not contain an executable 'sigpilot' binary" >&2
  exit 1
fi

PARENT_DIR="$(dirname "$INSTALL_DIR")"
mkdir -p "$PARENT_DIR" "$BIN_DIR"

STAGE_NEXT="${INSTALL_DIR}.next.$$"
rm -rf "$STAGE_NEXT"
mv "$EXTRACT_DIR" "$STAGE_NEXT"
rm -rf "$INSTALL_DIR"
mv "$STAGE_NEXT" "$INSTALL_DIR"
chmod 755 "${INSTALL_DIR}/sigpilot"

ln -sfn "${INSTALL_DIR}/sigpilot" "${BIN_DIR}/sigpilot"

echo "==> Installed sigpilot:"
echo "    bundle:  ${INSTALL_DIR}"
echo "    symlink: ${BIN_DIR}/sigpilot -> ${INSTALL_DIR}/sigpilot"
"${BIN_DIR}/sigpilot" --version

if [ "$PLATFORM_OS" = "linux" ] && [ "$SKIP_UDEV" -eq 0 ]; then
  UDEV_DST="/etc/udev/rules.d/70-sigpilot-usb.rules"
  UDEV_SRC="${INSTALL_DIR}/resources/udev/70-sigpilot-usb.rules"
  if [ ! -f "$UDEV_SRC" ]; then
    "${BIN_DIR}/sigpilot" udev print > "${TMP_DIR}/70-sigpilot-usb.rules" 2>/dev/null || true
    if [ -s "${TMP_DIR}/70-sigpilot-usb.rules" ]; then
      UDEV_SRC="${TMP_DIR}/70-sigpilot-usb.rules"
    fi
  fi
  if [ -f "$UDEV_SRC" ]; then
    if [ "$(id -u)" -eq 0 ]; then
      echo "==> Installing Linux USB udev rules to ${UDEV_DST}..."
      install -D -m 0644 "$UDEV_SRC" "$UDEV_DST"
      if command -v udevadm >/dev/null 2>&1; then
        udevadm control --reload-rules >/dev/null 2>&1 || true
        udevadm trigger --subsystem-match=usb --action=change >/dev/null 2>&1 || true
      fi
    elif command -v sudo >/dev/null 2>&1 && (sudo -n true 2>/dev/null || [ -r /dev/tty ]); then
      echo "==> Installing Linux USB udev rules to ${UDEV_DST} (sudo)..."
      if sudo install -D -m 0644 "$UDEV_SRC" "$UDEV_DST" </dev/tty 2>/dev/null || sudo -n install -D -m 0644 "$UDEV_SRC" "$UDEV_DST" 2>/dev/null; then
        if command -v udevadm >/dev/null 2>&1; then
          sudo udevadm control --reload-rules >/dev/null 2>&1 || true
          sudo udevadm trigger --subsystem-match=usb --action=change >/dev/null 2>&1 || true
        fi
      else
        echo "Note: could not install USB udev rules automatically; run \`sudo ${BIN_DIR}/sigpilot udev install\`."
      fi
    else
      echo "Note: run \`sudo ${BIN_DIR}/sigpilot udev install\` to grant non-root USB access for PXLogic / Saleae / Kingst."
    fi
  fi
fi

if [ "$WITH_SKILL" -eq 1 ]; then
  echo "==> Installing embedded AI Agent skill..."
  "${BIN_DIR}/sigpilot" skill install
else
  echo "Tip: run \`sigpilot skill install\` to register the SigPilot CLI skill for Claude Code / Codex / Cursor."
fi

case ":${PATH}:" in
  *":${BIN_DIR}:"*) ;;
  *)
    echo "Note: add ${BIN_DIR} to your PATH (e.g. export PATH=\"${BIN_DIR}:\$PATH\")."
    ;;
esac
