use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{bail, Context, Result};
use serde::Serialize;

pub const UDEV_RULES_FILENAME: &str = "70-sigpilot-usb.rules";
pub const UDEV_RULES_SYSTEM_DIR: &str = "/etc/udev/rules.d";
pub const EMBEDDED_UDEV_RULES: &str =
    include_str!("../../../packaging/linux/70-sigpilot-usb.rules");

#[derive(Debug, Clone, Serialize)]
pub struct UdevInstallReport {
    pub path: PathBuf,
    pub rules_written: bool,
    pub reloaded: bool,
    pub triggered: bool,
    pub notes: Vec<String>,
}

pub fn default_udev_rules_path() -> PathBuf {
    PathBuf::from(UDEV_RULES_SYSTEM_DIR).join(UDEV_RULES_FILENAME)
}

pub fn install_udev_rules(target_path: Option<&Path>, skip_reload: bool) -> Result<UdevInstallReport> {
    if !cfg!(target_os = "linux") && target_path.is_none() {
        bail!("Linux udev rules are only used on Linux hosts (use `sigpilot udev print` to inspect the rules)");
    }

    let path = target_path
        .map(Path::to_path_buf)
        .unwrap_or_else(default_udev_rules_path);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).with_context(|| {
            format!(
                "failed to create udev rules directory {} (try running with sudo)",
                parent.display()
            )
        })?;
    }
    fs::write(&path, EMBEDDED_UDEV_RULES).with_context(|| {
        format!(
            "failed to write {} (run `sudo sigpilot udev install` to grant USB permissions)",
            path.display()
        )
    })?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o644));
    }

    let mut reloaded = false;
    let mut triggered = false;
    let mut notes = Vec::new();

    if !skip_reload && cfg!(target_os = "linux") {
        match Command::new("udevadm")
            .args(["control", "--reload-rules"])
            .status()
        {
            Ok(status) if status.success() => reloaded = true,
            Ok(status) => notes.push(format!(
                "`udevadm control --reload-rules` exited with status {status}; run it with sudo"
            )),
            Err(err) => notes.push(format!("could not execute `udevadm`: {err}")),
        }
        match Command::new("udevadm")
            .args(["trigger", "--subsystem-match=usb", "--action=change"])
            .status()
        {
            Ok(status) if status.success() => triggered = true,
            Ok(status) => notes.push(format!(
                "`udevadm trigger` exited with status {status}; unplug and replug your analyzer if access is still denied"
            )),
            Err(_) => {}
        }
    }

    Ok(UdevInstallReport {
        path,
        rules_written: true,
        reloaded,
        triggered,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_udev_rules_cover_pxlogic_saleae_and_kingst() {
        assert!(EMBEDDED_UDEV_RULES.contains(r#"ATTR{idVendor}=="16c0""#));
        assert!(EMBEDDED_UDEV_RULES.contains(r#"ATTR{idProduct}=="05dc""#));
        assert!(EMBEDDED_UDEV_RULES.contains(r#"ATTR{idVendor}=="1a86""#));
        assert!(EMBEDDED_UDEV_RULES.contains(r#"ATTR{idVendor}=="21a9""#));
        assert!(EMBEDDED_UDEV_RULES.contains(r#"ATTR{idVendor}=="77a1""#));
        assert!(EMBEDDED_UDEV_RULES.contains(r#"TAG+="uaccess""#));
    }

    #[test]
    fn install_udev_rules_writes_to_custom_path_without_reload() {
        let dir = std::env::temp_dir().join(format!(
            "sigpilot-udev-test-{}",
            std::process::id()
        ));
        let dst = dir.join(UDEV_RULES_FILENAME);
        let report = install_udev_rules(Some(&dst), true).unwrap();
        assert!(report.rules_written);
        assert!(!report.reloaded);
        assert_eq!(fs::read_to_string(&dst).unwrap(), EMBEDDED_UDEV_RULES);
        let _ = fs::remove_dir_all(&dir);
    }
}
