#!/usr/bin/env bash
set -euo pipefail

# Never auto-update or upgrade preinstalled runner formulae: Homebrew dropped
# macOS Intel (x86_64) bottles in September 2026, so upgrading preinstalled
# packages like cmake/pkgconf/glib triggers a ~45-minute source build of 12+
# formulae (including python@3.15, which clashes with runner symlinks).
export HOMEBREW_NO_AUTO_UPDATE=1
export HOMEBREW_NO_INSTALL_UPGRADE=1
export HOMEBREW_NO_INSTALLED_DEPENDENTS_CHECK=1

formula_installed() {
  local name="$1"
  if [[ -n "$(brew list --versions "$name" 2>/dev/null || true)" ]]; then
    return 0
  fi
  if [[ "$name" == "pkg-config" && -n "$(brew list --versions pkgconf 2>/dev/null || true)" ]]; then
    return 0
  fi
  return 1
}

# Both runtime production and client smoke tests need the same Homebrew ABI.
missing=()
for pkg in ${1+"$@"} glib jq; do
  if ! formula_installed "$pkg"; then
    missing+=("$pkg")
  fi
done
if (( ${#missing[@]} > 0 )); then
  brew install "${missing[@]}"
fi

# Prefer an already-installed Homebrew CPython so Intel runners never compile
# Python from source. Both build and packaging steps run this script on the
# same runner image so they select the exact same Homebrew Python ABI.
python_formula=""
for candidate in python@3.13 python@3.14 python@3.12; do
  if formula_installed "$candidate"; then
    candidate_root="$(brew --prefix "$candidate")"
    candidate_ver="${candidate#python@}"
    if [[ -x "$candidate_root/bin/python${candidate_ver}" ]]; then
      python_formula="$candidate"
      break
    fi
  fi
done

if [[ -z "$python_formula" ]]; then
  python_formula="python@3.13"
  if ! brew install "$python_formula"; then
    # Intel hosted images include python.org links in /usr/local/bin. Homebrew
    # installs the bottle successfully but exits nonzero when those links clash.
    # Verify the installed formula before repairing links on the ephemeral runner.
    python_root="$(brew --prefix "$python_formula")"
    "$python_root/bin/python${python_formula#python@}" --version
    if [[ "${GITHUB_ACTIONS:-false}" != "true" ]]; then
      printf 'Python is installed but brew install failed; inspect its links before retrying.\n' >&2
      exit 1
    fi
    brew link --overwrite "$python_formula"
  fi
fi

python_root="$(brew --prefix "$python_formula")"
python_ver="${python_formula#python@}"
python_bin="$python_root/bin/python${python_ver}"
"$python_bin" --version

if [[ -n "${GITHUB_ENV:-}" ]]; then
  {
    printf 'SIGPILOT_HOMEBREW_PYTHON_FORMULA=%s\n' "$python_formula"
    printf 'SIGPILOT_SIGROK_PYTHON_ROOT=%s\n' "$python_root"
    printf 'SIGPILOT_PYTHON_EXECUTABLE=%s\n' "$python_bin"
  } >> "$GITHUB_ENV"
fi
