use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use anyhow::{anyhow, bail, Context, Result};
use serde::Serialize;
use serde_json::Value;
use sigpilot_core::{primary_user_data_dir, user_data_dirs};

#[derive(Debug, Clone, Serialize)]
pub struct InstalledHla {
    pub name: String,
    pub extension_name: String,
    pub version: Option<String>,
    pub manifest_path: PathBuf,
    pub entries: Vec<HlaEntryInfo>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HlaEntryInfo {
    pub title: String,
    pub entry_point: String,
    pub kind: String,
}

pub fn hla_store_dirs() -> Vec<PathBuf> {
    user_data_dirs()
        .into_iter()
        .map(|dir| dir.join("hlas"))
        .collect()
}

pub fn primary_hla_store_dir() -> Result<PathBuf> {
    primary_user_data_dir()
        .map(|dir| dir.join("hlas"))
        .ok_or_else(|| anyhow!("cannot determine user data directory; set SIGPILOT_HOME or HOME"))
}

pub fn list_installed_hlas() -> Result<Vec<InstalledHla>> {
    let mut found = BTreeMap::<String, InstalledHla>::new();
    for store in hla_store_dirs() {
        let Ok(entries) = fs::read_dir(&store) else {
            continue;
        };
        for entry in entries.flatten() {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            let manifest = dir.join("extension.json");
            if !manifest.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if found.contains_key(&name) {
                continue;
            }
            if let Ok(info) = inspect_manifest(&name, &manifest) {
                found.insert(name, info);
            }
        }
    }
    Ok(found.into_values().collect())
}

pub fn inspect_manifest(alias: &str, manifest_path: &Path) -> Result<InstalledHla> {
    let text = fs::read_to_string(manifest_path)
        .with_context(|| format!("failed to read {}", manifest_path.display()))?;
    let val: Value = serde_json::from_str(&text)
        .with_context(|| format!("invalid JSON in {}", manifest_path.display()))?;

    let extension_name = val
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or(alias)
        .to_string();
    let version = val
        .get("version")
        .and_then(Value::as_str)
        .map(ToString::to_string);

    let mut entries = Vec::new();
    if let Some(map) = val.get("extensions").and_then(Value::as_object) {
        for (title, item) in map {
            let kind = item
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if let Some(ep) = item.get("entryPoint").and_then(Value::as_str) {
                entries.push(HlaEntryInfo {
                    title: title.clone(),
                    entry_point: ep.to_string(),
                    kind,
                });
            }
        }
    }
    Ok(InstalledHla {
        name: alias.to_string(),
        extension_name,
        version,
        manifest_path: manifest_path.to_path_buf(),
        entries,
    })
}

/// Resolve `--hla <name-or-path>` and optional `--hla-entry <entry>` into `(manifest_path, entry_point)`.
pub fn resolve_hla(spec: &str, entry_override: Option<&str>) -> Result<(PathBuf, String)> {
    let direct = PathBuf::from(spec);
    let manifest_path = if direct.is_file() {
        direct
    } else if direct.is_dir() && direct.join("extension.json").is_file() {
        direct.join("extension.json")
    } else {
        let installed = list_installed_hlas()?;
        let needle = spec.to_ascii_lowercase();
        let matched = installed.into_iter().find(|h| {
            h.name.eq_ignore_ascii_case(spec)
                || h.extension_name.to_ascii_lowercase() == needle
                || h.entries.iter().any(|e| {
                    e.title.eq_ignore_ascii_case(spec)
                        || e.entry_point.eq_ignore_ascii_case(spec)
                        || e.entry_point
                            .rsplit('.')
                            .next()
                            .is_some_and(|cls| cls.eq_ignore_ascii_case(spec))
                })
        });
        match matched {
            Some(h) => h.manifest_path,
            None => bail!(
                "HLA '{spec}' not found as a path or installed HLA; run `sigpilot hla list` or \
                 `sigpilot hla install <dir> --name <alias>`"
            ),
        }
    };

    let info = inspect_manifest(spec, &manifest_path)?;
    let hla_entries: Vec<&HlaEntryInfo> = info
        .entries
        .iter()
        .filter(|e| e.kind.is_empty() || e.kind.eq_ignore_ascii_case("HighLevelAnalyzer"))
        .collect();

    if let Some(req) = entry_override {
        if let Some(hit) = hla_entries.iter().find(|e| {
            e.entry_point == req
                || e.title.eq_ignore_ascii_case(req)
                || e.entry_point
                    .rsplit('.')
                    .next()
                    .is_some_and(|cls| cls.eq_ignore_ascii_case(req))
        }) {
            return Ok((manifest_path, hit.entry_point.clone()));
        }
        // Allow explicit Module.Class even if not declared verbatim in extensions map.
        return Ok((manifest_path, req.to_string()));
    }

    if hla_entries.len() == 1 {
        return Ok((manifest_path, hla_entries[0].entry_point.clone()));
    }
    if hla_entries.is_empty() {
        bail!(
            "no HighLevelAnalyzer entries declared in {}",
            manifest_path.display()
        );
    }

    // If user passed an alias matching a specific entry class/title inside a multi-HLA extension, pick it.
    let needle = spec.to_ascii_lowercase();
    if let Some(hit) = hla_entries.iter().find(|e| {
        e.title.to_ascii_lowercase().contains(&needle)
            || e.entry_point.to_ascii_lowercase().contains(&needle)
    }) {
        return Ok((manifest_path, hit.entry_point.clone()));
    }

    let choices = hla_entries
        .iter()
        .map(|e| format!("{} ({})", e.entry_point, e.title))
        .collect::<Vec<_>>()
        .join(", ");
    bail!(
        "extension '{}' exposes multiple HLAs; specify --hla-entry with one of: {choices}",
        info.extension_name
    )
}

pub fn install_hla(source: &Path, name_override: Option<&str>) -> Result<InstalledHla> {
    let source_dir = if source.is_file() && source.file_name().is_some_and(|n| n == "extension.json")
    {
        source
            .parent()
            .ok_or_else(|| anyhow!("invalid extension.json path"))?
    } else if source.is_dir() {
        source
    } else {
        bail!(
            "'{}' must be an HLA extension directory or extension.json file",
            source.display()
        );
    };
    let manifest_src = source_dir.join("extension.json");
    if !manifest_src.is_file() {
        bail!(
            "missing extension.json in '{}'",
            source_dir.display()
        );
    }
    let inspected = inspect_manifest("temp", &manifest_src)?;
    if inspected.entries.is_empty() {
        bail!("no entries declared in {}", manifest_src.display());
    }

    let alias = match name_override {
        Some(n) => sanitize_alias(n)?,
        None => {
            let fallback = source_dir
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&inspected.extension_name);
            sanitize_alias(fallback)?
        }
    };

    let store_dir = primary_hla_store_dir()?;
    let target_dir = store_dir.join(&alias);
    fs::create_dir_all(&store_dir)?;
    if target_dir.exists() {
        fs::remove_dir_all(&target_dir)?;
    }
    copy_dir_recursive(source_dir, &target_dir)?;
    inspect_manifest(&alias, &target_dir.join("extension.json"))
}

pub fn remove_hla(alias: &str) -> Result<PathBuf> {
    let alias = sanitize_alias(alias)?;
    let target_dir = primary_hla_store_dir()?.join(&alias);
    if !target_dir.exists() {
        bail!("installed HLA '{alias}' not found at {}", target_dir.display());
    }
    fs::remove_dir_all(&target_dir)?;
    Ok(target_dir)
}

fn sanitize_alias(raw: &str) -> Result<String> {
    let clean = raw.trim();
    if clean.is_empty()
        || clean.contains('/')
        || clean.contains('\\')
        || clean.contains("..")
    {
        bail!("invalid HLA alias '{raw}'");
    }
    Ok(clean.to_string())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str == "__pycache__" || name_str == ".git" {
            continue;
        }
        let from = entry.path();
        let to = dst.join(&name);
        if from.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else if from.is_file() {
            fs::copy(&from, &to)?;
        }
    }
    Ok(())
}
