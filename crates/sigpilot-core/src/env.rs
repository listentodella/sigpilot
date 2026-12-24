//! Product-level environment variable access with legacy-name fallback.
//!
//! The product was renamed from `PXLogic Studio` to `SigPilot`, so product-level
//! environment variables moved from the `PXLOGIC_*` namespace to `SIGPILOT_*`.
//!
//! To avoid breaking existing setups, [`product_env`] prefers the new name and
//! falls back to the legacy name, logging a deprecation warning once per lookup.
//! The fallback can be removed in a future release.
//!
//! Note that this module only covers **product-level configuration**. Hardware
//! constants such as `PXLOGIC_WCH_VID` describe the PXLogic device itself and
//! intentionally keep their prefix — see `docs/rename-plan.md`.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

/// Prefix for the current product-level environment variables.
pub const ENV_PREFIX: &str = "SIGPILOT_";

/// Legacy prefix retained for backward compatibility.
pub const LEGACY_ENV_PREFIX: &str = "PXLOGIC_";

/// Read a product-level environment variable by its **full** current name.
///
/// `name` must be the complete new name, for example `"SIGPILOT_BITSTREAM_DIR"`.
/// If it is unset, the legacy `PXLOGIC_*` spelling is tried as a fallback and a
/// deprecation warning is emitted.
///
/// Returns `None` when neither name is set, or when `name` does not carry the
/// [`ENV_PREFIX`] prefix (in which case no fallback is attempted).
pub fn product_env(name: &str) -> Option<OsString> {
    if let Some(value) = std::env::var_os(name) {
        return Some(value);
    }

    let legacy = name.replacen(ENV_PREFIX, LEGACY_ENV_PREFIX, 1);
    if legacy == name {
        return None;
    }

    let value = std::env::var_os(&legacy)?;
    tracing::warn!(target: "sigpilot::main", "{legacy} is deprecated; please use {name} instead");
    Some(value)
}

/// Convenience wrapper around [`product_env`] for UTF-8 values.
///
/// Returns `None` when the variable is unset or not valid UTF-8.
pub fn product_env_string(name: &str) -> Option<String> {
    product_env(name).and_then(|value| value.into_string().ok())
}

/// Ordered list of per-user SigPilot data directories where standalone CLI and
/// desktop installations keep firmware, FPGA bitstreams, native decoder
/// sidecars, and installed HLAs.
///
/// Search order:
/// 1. `SIGPILOT_HOME`
/// 2. `$XDG_DATA_HOME/sigpilot`
/// 3. `$HOME/.local/share/sigpilot` (Unix) / `%LOCALAPPDATA%\sigpilot` (Windows)
pub fn user_data_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = product_env("SIGPILOT_HOME") {
        if !home.is_empty() {
            dirs.push(PathBuf::from(home));
        }
    }
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        if !xdg.is_empty() {
            dirs.push(PathBuf::from(xdg).join("sigpilot"));
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        if !home.is_empty() {
            dirs.push(PathBuf::from(&home).join(".local/share/sigpilot"));
            #[cfg(target_os = "macos")]
            dirs.push(PathBuf::from(&home).join("Library/Application Support/sigpilot"));
        }
    }
    #[cfg(windows)]
    if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
        if !local_app_data.is_empty() {
            dirs.push(PathBuf::from(local_app_data).join("sigpilot"));
        }
    }
    let mut deduped = Vec::new();
    for dir in dirs {
        if !deduped.contains(&dir) {
            deduped.push(dir);
        }
    }
    deduped
}

/// Primary writable per-user SigPilot data directory (e.g. `~/.local/share/sigpilot`).
pub fn primary_user_data_dir() -> Option<PathBuf> {
    user_data_dirs().into_iter().next()
}

/// Returns `true` when the running binary resides inside the compile-time Cargo workspace
/// (e.g. `cargo run`, `cargo test`, `tauri dev`), and `false` for installed/packaged
/// executables such as `~/.local/bin/sigpilot`.
pub fn is_running_from_workspace() -> bool {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let Some(workspace_root) = manifest_dir.parent().and_then(|p| p.parent()) else {
        return false;
    };
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let workspace_canon = std::fs::canonicalize(workspace_root).unwrap_or_else(|_| workspace_root.to_path_buf());
    let exe_canon = std::fs::canonicalize(&exe).unwrap_or(exe);
    exe_canon.starts_with(&workspace_canon)
}

/// Ancestor directories of both the invoked executable path and its symlink-resolved
/// canonical path, plus standard packaged sibling resource prefixes (e.g. Linux `.deb`
/// `/usr/lib/SigPilot` when invoked from `/usr/bin/sigpilot`).
///
/// This allows a symlink such as `~/.local/bin/sigpilot -> .../SigPilot.app/Contents/MacOS/sigpilot`
/// or `~/.local/bin/sigpilot -> ~/.local/share/sigpilot/cli/sigpilot` to locate sibling
/// `resources/{firmware,bitstreams,native}` without duplicating them.
pub fn current_exe_ancestors(max_depth: usize) -> Vec<PathBuf> {
    let Ok(exe) = std::env::current_exe() else {
        return Vec::new();
    };
    let canonical = std::fs::canonicalize(&exe).ok();
    exe_ancestors_for_paths(&exe, canonical.as_deref(), max_depth)
}

fn exe_ancestors_for_paths(raw: &Path, canonical: Option<&Path>, max_depth: usize) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    // Prefer canonical target ancestors first so symlinks into a bundle find that bundle's resources first.
    if let Some(canon) = canonical {
        for ancestor in canon.ancestors().skip(1).take(max_depth) {
            dirs.push(ancestor.to_path_buf());
            if ancestor.ends_with("bin") {
                if let Some(prefix) = ancestor.parent() {
                    dirs.push(prefix.join("lib/SigPilot"));
                    dirs.push(prefix.join("lib/sigpilot"));
                    dirs.push(prefix.join("share/sigpilot"));
                }
            }
        }
    }
    for ancestor in raw.ancestors().skip(1).take(max_depth) {
        dirs.push(ancestor.to_path_buf());
    }
    let mut deduped = Vec::new();
    for dir in dirs {
        if !deduped.contains(&dir) {
            deduped.push(dir);
        }
    }
    deduped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exe_ancestors_prefers_canonical_bundle_and_adds_fhs_prefixes() {
        let raw = Path::new("/home/user/.local/bin/sigpilot");
        let canon = Path::new("/opt/sigpilot/bin/sigpilot");
        let ancestors = exe_ancestors_for_paths(raw, Some(canon), 4);
        assert_eq!(ancestors[0], PathBuf::from("/opt/sigpilot/bin"));
        assert!(ancestors.contains(&PathBuf::from("/opt/sigpilot/lib/SigPilot")));
        assert!(ancestors.contains(&PathBuf::from("/opt/sigpilot/share/sigpilot")));
        assert!(ancestors.contains(&PathBuf::from("/home/user/.local/bin")));
    }

    #[test]
    fn prefers_the_new_name_when_both_are_set() {
        std::env::set_var("SIGPILOT_TEST_ENV_PREFERENCE", "new");
        std::env::set_var("PXLOGIC_TEST_ENV_PREFERENCE", "legacy");
        assert_eq!(
            product_env_string("SIGPILOT_TEST_ENV_PREFERENCE").as_deref(),
            Some("new")
        );
        std::env::remove_var("SIGPILOT_TEST_ENV_PREFERENCE");
        std::env::remove_var("PXLOGIC_TEST_ENV_PREFERENCE");
    }

    #[test]
    fn falls_back_to_the_legacy_name() {
        std::env::remove_var("SIGPILOT_TEST_ENV_FALLBACK");
        std::env::set_var("PXLOGIC_TEST_ENV_FALLBACK", "legacy");
        assert_eq!(
            product_env_string("SIGPILOT_TEST_ENV_FALLBACK").as_deref(),
            Some("legacy")
        );
        std::env::remove_var("PXLOGIC_TEST_ENV_FALLBACK");
    }

    #[test]
    fn returns_none_when_neither_name_is_set() {
        std::env::remove_var("SIGPILOT_TEST_ENV_ABSENT");
        std::env::remove_var("PXLOGIC_TEST_ENV_ABSENT");
        assert!(product_env("SIGPILOT_TEST_ENV_ABSENT").is_none());
    }

    #[test]
    fn does_not_fall_back_for_unprefixed_names() {
        std::env::set_var("PXLOGIC_TEST_ENV_UNPREFIXED", "legacy");
        assert!(product_env("SOME_OTHER_NAME").is_none());
        std::env::remove_var("PXLOGIC_TEST_ENV_UNPREFIXED");
    }
}
