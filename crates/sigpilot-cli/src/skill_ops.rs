use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{anyhow, bail, Context, Result};
use serde::Serialize;

pub const SKILL_NAME: &str = "sigpilot-cli";
pub const EMBEDDED_SKILL_MD: &str = include_str!("../assets/SKILL.md");

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkillTarget {
    Auto,
    All,
    Claude,
    Codex,
    Cursor,
    Agents,
    CustomDir(PathBuf),
}

impl SkillTarget {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" => Self::Auto,
            "all" => Self::All,
            "claude" | "claude-code" => Self::Claude,
            "codex" => Self::Codex,
            "cursor" => Self::Cursor,
            "agents" => Self::Agents,
            _ => Self::CustomDir(PathBuf::from(raw.trim())),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SkillInstallEntry {
    pub agent: String,
    pub target_dir: PathBuf,
    pub skill_file: PathBuf,
    pub status: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SkillInstallReport {
    pub skill_name: String,
    pub cli_version: String,
    pub installed_count: usize,
    pub entries: Vec<SkillInstallEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SkillStatusEntry {
    pub agent: String,
    pub base_dir: PathBuf,
    pub base_exists: bool,
    pub skill_file: PathBuf,
    pub installed: bool,
    pub is_symlink: bool,
    pub matches_embedded: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SkillStatusReport {
    pub skill_name: String,
    pub cli_version: String,
    pub entries: Vec<SkillStatusEntry>,
}

fn home_dir() -> Result<PathBuf> {
    if let Some(home) = std::env::var_os("HOME") {
        if !home.is_empty() {
            return Ok(PathBuf::from(home));
        }
    }
    #[cfg(windows)]
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        if !profile.is_empty() {
            return Ok(PathBuf::from(profile));
        }
    }
    Err(anyhow!(
        "could not determine home directory (HOME/USERPROFILE is unset)"
    ))
}

fn known_agent_roots(home: &Path) -> Vec<(&'static str, PathBuf, PathBuf)> {
    vec![
        ("claude", home.join(".claude"), home.join(".claude/skills")),
        ("codex", home.join(".codex"), home.join(".codex/skills")),
        ("cursor", home.join(".cursor"), home.join(".cursor/skills")),
        ("agents", home.join(".agents"), home.join(".agents/skills")),
    ]
}

pub fn skill_status() -> Result<SkillStatusReport> {
    let home = home_dir()?;
    Ok(skill_status_with_home(&home))
}

fn skill_status_with_home(home: &Path) -> SkillStatusReport {
    let mut entries = Vec::new();
    for (agent, detect_dir, skills_root) in known_agent_roots(home) {
        let skill_dir = skills_root.join(SKILL_NAME);
        let skill_file = skill_dir.join("SKILL.md");
        let installed = skill_file.is_file();
        let is_symlink = is_symlink_path(&skill_dir)
            || is_symlink_path(&skill_file)
            || (installed && is_symlink_path(&skills_root));
        let matches_embedded = if installed {
            fs::read_to_string(&skill_file)
                .map(|c| c == EMBEDDED_SKILL_MD)
                .unwrap_or(false)
        } else {
            false
        };
        entries.push(SkillStatusEntry {
            agent: agent.to_string(),
            base_dir: skills_root,
            base_exists: detect_dir.exists(),
            skill_file,
            installed,
            is_symlink,
            matches_embedded,
        });
    }
    SkillStatusReport {
        skill_name: SKILL_NAME.to_string(),
        cli_version: env!("CARGO_PKG_VERSION").to_string(),
        entries,
    }
}

pub fn install_skill(targets: &[SkillTarget], force: bool) -> Result<SkillInstallReport> {
    let home = home_dir()?;
    install_skill_with_home(&home, targets, force)
}

fn install_skill_with_home(
    home: &Path,
    targets: &[SkillTarget],
    force: bool,
) -> Result<SkillInstallReport> {
    let effective_targets = if targets.is_empty() {
        vec![SkillTarget::Auto]
    } else {
        targets.to_vec()
    };

    let known = known_agent_roots(home);
    let mut resolved: Vec<(String, PathBuf)> = Vec::new();

    for target in effective_targets {
        match target {
            SkillTarget::Auto => {
                let mut matched_any = false;
                for (agent, detect_dir, skills_root) in &known {
                    if detect_dir.exists() {
                        push_unique_target(&mut resolved, (*agent).to_string(), skills_root.clone());
                        matched_any = true;
                    }
                }
                if !matched_any {
                    // Default universal skill location when no agent config directory exists yet.
                    push_unique_target(
                        &mut resolved,
                        "agents".to_string(),
                        home.join(".agents/skills"),
                    );
                }
            }
            SkillTarget::All => {
                for (agent, _, skills_root) in &known {
                    push_unique_target(&mut resolved, (*agent).to_string(), skills_root.clone());
                }
            }
            SkillTarget::Claude => {
                push_unique_target(
                    &mut resolved,
                    "claude".to_string(),
                    home.join(".claude/skills"),
                );
            }
            SkillTarget::Codex => {
                push_unique_target(
                    &mut resolved,
                    "codex".to_string(),
                    home.join(".codex/skills"),
                );
            }
            SkillTarget::Cursor => {
                push_unique_target(
                    &mut resolved,
                    "cursor".to_string(),
                    home.join(".cursor/skills"),
                );
            }
            SkillTarget::Agents => {
                push_unique_target(
                    &mut resolved,
                    "agents".to_string(),
                    home.join(".agents/skills"),
                );
            }
            SkillTarget::CustomDir(dir) => {
                if dir.as_os_str().is_empty() {
                    bail!("custom --target path cannot be empty");
                }
                push_unique_target(&mut resolved, "custom".to_string(), dir);
            }
        }
    }

    let mut entries = Vec::with_capacity(resolved.len());
    let mut installed_count = 0usize;

    for (agent, skills_root) in resolved {
        let skill_dir = skills_root.join(SKILL_NAME);
        let skill_file = skill_dir.join("SKILL.md");

        let symlink_managed = is_symlink_path(&skill_dir)
            || is_symlink_path(&skill_file)
            || (skill_file.is_file() && is_symlink_path(&skills_root));

        if !force && symlink_managed {
            entries.push(SkillInstallEntry {
                agent,
                target_dir: skill_dir,
                skill_file,
                status: "skipped_symlink".to_string(),
                note: Some(
                    "existing symlink-managed skill preserved (pass --force to overwrite)"
                        .to_string(),
                ),
            });
            continue;
        }

        if force && is_symlink_path(&skill_dir) {
            fs::remove_file(&skill_dir)
                .with_context(|| format!("failed to remove symlink {}", skill_dir.display()))?;
        }

        fs::create_dir_all(&skill_dir)
            .with_context(|| format!("failed to create {}", skill_dir.display()))?;

        if force && is_symlink_path(&skill_file) {
            fs::remove_file(&skill_file)
                .with_context(|| format!("failed to remove symlink {}", skill_file.display()))?;
        }

        let existed = skill_file.is_file();
        let unchanged = existed
            && fs::read_to_string(&skill_file)
                .map(|existing| existing == EMBEDDED_SKILL_MD)
                .unwrap_or(false);

        if unchanged {
            entries.push(SkillInstallEntry {
                agent,
                target_dir: skill_dir,
                skill_file,
                status: "up_to_date".to_string(),
                note: None,
            });
            installed_count += 1;
            continue;
        }

        fs::write(&skill_file, EMBEDDED_SKILL_MD)
            .with_context(|| format!("failed to write {}", skill_file.display()))?;

        entries.push(SkillInstallEntry {
            agent,
            target_dir: skill_dir,
            skill_file,
            status: if existed { "updated" } else { "installed" }.to_string(),
            note: None,
        });
        installed_count += 1;
    }

    Ok(SkillInstallReport {
        skill_name: SKILL_NAME.to_string(),
        cli_version: env!("CARGO_PKG_VERSION").to_string(),
        installed_count,
        entries,
    })
}

fn push_unique_target(list: &mut Vec<(String, PathBuf)>, agent: String, path: PathBuf) {
    if !list.iter().any(|(_, p)| p == &path) {
        list.push((agent, path));
    }
}

fn is_symlink_path(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_home(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "sigpilot_skill_test_{tag}_{}_{}",
            std::process::id(),
            nanos
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn embedded_skill_has_valid_frontmatter() {
        assert!(EMBEDDED_SKILL_MD.starts_with("---\nname: sigpilot-cli\n"));
        assert!(EMBEDDED_SKILL_MD.contains("sigpilot capture"));
        assert!(EMBEDDED_SKILL_MD.contains("sigpilot decode"));
    }

    #[test]
    fn auto_install_detects_existing_agent_dirs_and_falls_back_to_agents() {
        let empty_home = temp_home("empty");
        let report = install_skill_with_home(&empty_home, &[SkillTarget::Auto], false).unwrap();
        assert_eq!(report.entries.len(), 1);
        assert_eq!(report.entries[0].agent, "agents");
        assert_eq!(report.entries[0].status, "installed");
        assert!(empty_home.join(".agents/skills/sigpilot-cli/SKILL.md").is_file());

        // Re-running reports up_to_date
        let report2 = install_skill_with_home(&empty_home, &[SkillTarget::Auto], false).unwrap();
        assert_eq!(report2.entries[0].status, "up_to_date");

        // Home with .claude and .codex installs to both
        let multi_home = temp_home("multi");
        fs::create_dir_all(multi_home.join(".claude")).unwrap();
        fs::create_dir_all(multi_home.join(".codex")).unwrap();
        let report3 = install_skill_with_home(&multi_home, &[SkillTarget::Auto], false).unwrap();
        assert_eq!(report3.entries.len(), 2);
        assert!(multi_home.join(".claude/skills/sigpilot-cli/SKILL.md").is_file());
        assert!(multi_home.join(".codex/skills/sigpilot-cli/SKILL.md").is_file());

        let status = skill_status_with_home(&multi_home);
        let claude = status.entries.iter().find(|e| e.agent == "claude").unwrap();
        assert!(claude.installed && claude.matches_embedded && !claude.is_symlink);

        let _ = fs::remove_dir_all(&empty_home);
        let _ = fs::remove_dir_all(&multi_home);
    }

    #[cfg(unix)]
    #[test]
    fn preserves_existing_symlink_unless_force_is_set() {
        use std::os::unix::fs::symlink;

        let home = temp_home("symlink");
        let shared = home.join("shared-skill");
        fs::create_dir_all(&shared).unwrap();
        fs::write(shared.join("SKILL.md"), "custom-shared-content").unwrap();

        let claude_skills = home.join(".claude/skills");
        fs::create_dir_all(&claude_skills).unwrap();
        symlink(&shared, claude_skills.join(SKILL_NAME)).unwrap();

        let report = install_skill_with_home(&home, &[SkillTarget::Claude], false).unwrap();
        assert_eq!(report.entries[0].status, "skipped_symlink");
        assert_eq!(
            fs::read_to_string(shared.join("SKILL.md")).unwrap(),
            "custom-shared-content"
        );

        let status = skill_status_with_home(&home);
        let claude = status.entries.iter().find(|e| e.agent == "claude").unwrap();
        assert!(claude.installed && claude.is_symlink);

        let forced = install_skill_with_home(&home, &[SkillTarget::Claude], true).unwrap();
        assert_eq!(forced.entries[0].status, "installed");
        assert!(!is_symlink_path(&claude_skills.join(SKILL_NAME)));
        assert_eq!(
            fs::read_to_string(claude_skills.join(SKILL_NAME).join("SKILL.md")).unwrap(),
            EMBEDDED_SKILL_MD
        );

        // Also verify symlinked parent skills root (~/.codex/skills -> shared_root)
        let shared_root = home.join("shared-root");
        fs::create_dir_all(shared_root.join(SKILL_NAME)).unwrap();
        fs::write(
            shared_root.join(SKILL_NAME).join("SKILL.md"),
            "shared-parent-skill",
        )
        .unwrap();
        fs::create_dir_all(home.join(".codex")).unwrap();
        symlink(&shared_root, home.join(".codex/skills")).unwrap();

        let parent_report = install_skill_with_home(&home, &[SkillTarget::Codex], false).unwrap();
        assert_eq!(parent_report.entries[0].status, "skipped_symlink");
        assert_eq!(
            fs::read_to_string(shared_root.join(SKILL_NAME).join("SKILL.md")).unwrap(),
            "shared-parent-skill"
        );

        let _ = fs::remove_dir_all(&home);
    }
}
