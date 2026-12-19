use std::path::{Path, PathBuf};

use anyhow::{bail, Result};
use serde::Serialize;
use sigpilot_file::{
    export_sal, export_sr_sparse, export_vcd_sparse, open_any_capture, save_sigcap,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum OutputFormat {
    Sigcap,
    Sal,
    Vcd,
    Sr,
}

impl OutputFormat {
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "sigcap" => Ok(Self::Sigcap),
            "sal" | "saleae" => Ok(Self::Sal),
            "vcd" => Ok(Self::Vcd),
            "sr" | "sigrok" => Ok(Self::Sr),
            other => bail!("unsupported format '{other}'; expected one of: sigcap, sal, vcd, sr"),
        }
    }

    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        Self::parse(&ext).ok()
    }
}

#[derive(Debug, Serialize)]
pub struct ConvertResult {
    pub input: PathBuf,
    pub output: PathBuf,
    pub format: OutputFormat,
    pub sample_rate_hz: u64,
    pub sample_count: u64,
    pub channels: Vec<u8>,
    pub total_transitions: usize,
    pub output_bytes: u64,
}

pub fn convert_capture(
    input: &Path,
    output: &Path,
    format_override: Option<OutputFormat>,
) -> Result<ConvertResult> {
    let format = match format_override {
        Some(f) => f,
        None => OutputFormat::from_path(output).ok_or_else(|| {
            anyhow::anyhow!(
                "cannot infer output format from '{}'; specify --to sigcap|sal|vcd|sr",
                output.display()
            )
        })?,
    };

    let loaded = open_any_capture(input)?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }

    match format {
        OutputFormat::Sigcap => save_sigcap(output, &loaded.capture, &loaded.session)?,
        OutputFormat::Sal => export_sal(output, &loaded.capture, &loaded.session)?,
        OutputFormat::Vcd => export_vcd_sparse(output, &loaded.capture)?,
        OutputFormat::Sr => export_sr_sparse(output, &loaded.capture)?,
    }

    let output_bytes = std::fs::metadata(output)?.len();
    let total_transitions = loaded
        .capture
        .channels
        .iter()
        .map(|c| c.transitions.len())
        .sum();
    Ok(ConvertResult {
        input: input.to_path_buf(),
        output: output.to_path_buf(),
        format,
        sample_rate_hz: loaded.capture.metadata.sample_rate_hz,
        sample_count: loaded.capture.metadata.sample_count,
        channels: loaded.capture.metadata.enabled_channels.clone(),
        total_transitions,
        output_bytes,
    })
}
