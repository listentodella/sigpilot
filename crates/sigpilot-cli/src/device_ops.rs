use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};

use anyhow::{anyhow, bail, Result};
use serde::Serialize;
use sigpilot_core::{
    build_pxview_pwm0_register_script, capture_profile_from_settings, kingst_la2016,
    saleae_logic_pro, CaptureData, CaptureMode, CaptureProgress, CaptureSettings,
    CaptureTriggerKind, CaptureTriggerMetadata, DeviceInfo, DeviceKind, DeviceRegistry,
    DiagnosticEvent, FakeBackend, HardwareCaptureCapabilities, PwmConfiguration, PwmSettings,
    RusbBackend, SparseCaptureData,
};
use sigpilot_file::{
    capture_to_sparse, export_sal, export_sr_sparse, export_vcd_sparse, save_pxcap, save_sigcap,
    SaleaeSessionMetadata,
};

use crate::{
    convert_ops::OutputFormat,
    measure_ops::{summarize_channels, ChannelHealthSummary},
    parse::{format_hz, parse_channel},
};

#[derive(Debug, Clone, Serialize)]
pub struct DeviceEntry {
    pub driver_id: String,
    pub vendor: Option<String>,
    pub device: DeviceInfo,
    pub capabilities: Option<HardwareCaptureCapabilities>,
    pub capabilities_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerOption {
    pub channel: u8,
    pub kind: CaptureTriggerKind,
    pub high_mask: u32,
    pub low_mask: u32,
    pub position_percent: u8,
}

/// Parse a CLI hardware trigger specification such as:
/// - `0:rising` / `D0:falling` / `2:high` / `3:low`
/// - `0:rising,1:high,2:low` (one edge or primary level + optional level guards)
pub fn parse_trigger_spec(raw: &str, position_percent: u8) -> Result<TriggerOption> {
    if position_percent > 100 {
        bail!("trigger position must be between 0 and 100%, got {position_percent}%");
    }
    let mut primary_edge: Option<(u8, CaptureTriggerKind)> = None;
    let mut first_level: Option<(u8, CaptureTriggerKind)> = None;
    let mut high_mask = 0u32;
    let mut low_mask = 0u32;

    for token in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let (ch_str, cond_str) = token.split_once(':').ok_or_else(|| {
            anyhow!(
                "invalid trigger term '{token}'; expected <CH>:<rising|falling|high|low> (e.g. 0:rising or D0:falling,D1:high)"
            )
        })?;
        let ch = parse_channel(ch_str)?;
        if ch >= 32 {
            bail!("trigger channel D{ch} exceeds 32-channel limit");
        }
        let bit = 1u32 << ch;
        let kind = match cond_str.trim().to_ascii_lowercase().as_str() {
            "r" | "rise" | "rising" => CaptureTriggerKind::Rising,
            "f" | "fall" | "falling" => CaptureTriggerKind::Falling,
            "1" | "h" | "high" | "one" => CaptureTriggerKind::High,
            "0" | "l" | "low" | "zero" => CaptureTriggerKind::Low,
            other => bail!("invalid trigger condition '{other}'; expected rising, falling, high, or low"),
        };
        match kind {
            CaptureTriggerKind::Rising | CaptureTriggerKind::Falling => {
                if primary_edge.is_some() {
                    bail!("hardware triggers support at most one edge condition");
                }
                if (high_mask | low_mask) & bit != 0 {
                    bail!("channel D{ch} cannot combine edge and level trigger conditions");
                }
                primary_edge = Some((ch, kind));
            }
            CaptureTriggerKind::High => {
                if primary_edge.is_some_and(|(edge_ch, _)| edge_ch == ch) {
                    bail!("channel D{ch} cannot combine edge and level trigger conditions");
                }
                if low_mask & bit != 0 {
                    bail!("channel D{ch} cannot be required both high and low");
                }
                high_mask |= bit;
                if first_level.is_none() {
                    first_level = Some((ch, kind));
                }
            }
            CaptureTriggerKind::Low => {
                if primary_edge.is_some_and(|(edge_ch, _)| edge_ch == ch) {
                    bail!("channel D{ch} cannot combine edge and level trigger conditions");
                }
                if high_mask & bit != 0 {
                    bail!("channel D{ch} cannot be required both high and low");
                }
                low_mask |= bit;
                if first_level.is_none() {
                    first_level = Some((ch, kind));
                }
            }
        }
    }

    let (channel, kind) = primary_edge
        .or(first_level)
        .ok_or_else(|| anyhow!("empty trigger specification; expected e.g. 0:rising"))?;
    // Remove primary level channel from guard masks so high_mask/low_mask carry only secondary guards
    let primary_bit = 1u32 << channel;
    if matches!(kind, CaptureTriggerKind::High) {
        high_mask &= !primary_bit;
    } else if matches!(kind, CaptureTriggerKind::Low) {
        low_mask &= !primary_bit;
    }

    Ok(TriggerOption {
        channel,
        kind,
        high_mask,
        low_mask,
        position_percent,
    })
}

#[derive(Debug, Clone)]
pub struct CaptureOptions {
    pub device: Option<String>,
    pub allow_demo: bool,
    pub sample_rate_hz: Option<u64>,
    pub duration_ms: u64,
    pub channels: Option<Vec<u8>>,
    pub mode: RequestedMode,
    pub threshold_volts: Option<f64>,
    pub buffer_size_mb: u64,
    pub trigger: Option<TriggerOption>,
    pub labels: BTreeMap<u8, String>,
    pub name: Option<String>,
    pub notes: Option<String>,
    pub out_path: PathBuf,
    pub verbose: bool,
}

#[derive(Debug, Clone)]
pub struct PwmOptions {
    pub device: Option<String>,
    pub allow_demo: bool,
    pub channel: u8,
    pub enabled: bool,
    pub frequency_hz: f64,
    pub duty_percent: f64,
    pub verbose: bool,
}

#[derive(Debug, Serialize)]
pub struct PwmResultSummary {
    pub device_id: String,
    pub driver_id: String,
    pub label: String,
    pub channel: u8,
    pub configuration: PwmConfiguration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestedMode {
    Auto,
    Buffer,
    Stream,
}

impl RequestedMode {
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "buffer" => Ok(Self::Buffer),
            "stream" => Ok(Self::Stream),
            other => bail!("invalid mode '{other}'; expected auto, buffer, or stream"),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct CaptureSummary {
    pub device_id: String,
    pub driver_id: String,
    pub source_device: String,
    pub mode: String,
    pub sample_rate_hz: u64,
    pub duration_ms: f64,
    pub sample_count: u64,
    pub enabled_channels: Vec<u8>,
    pub threshold_volts: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trigger: Option<CaptureTriggerMetadata>,
    pub elapsed_ms: u64,
    pub out_path: PathBuf,
    pub out_bytes: u64,
    pub channels: Vec<ChannelHealthSummary>,
    pub warnings: Vec<String>,
}

pub fn list_all_devices(registry: &DeviceRegistry) -> Vec<DeviceEntry> {
    let mut entries = Vec::new();
    for driver in registry.drivers() {
        let desc = driver.descriptor();
        let Ok(devices) = driver.list_devices() else {
            continue;
        };
        for device in devices {
            let (capabilities, capabilities_error) = match driver.capabilities(&device.id) {
                Ok(c) => (Some(c), None),
                Err(e) => (None, Some(e.to_string())),
            };
            entries.push(DeviceEntry {
                driver_id: desc.driver_id.clone(),
                vendor: desc.vendor.clone(),
                device,
                capabilities,
                capabilities_error,
            });
        }
    }
    entries
}

/// Resolve a multi-brand/multi-model device selector against `DeviceRegistry`.
///
/// Selection rules:
/// - Explicit selector matches exact `device_id`, driver/vendor alias (`saleae`,
///   `kingst`, `pxlogic`, `demo`), or case-insensitive substring of label/model/serial.
/// - When omitted: picks the single attached physical USB device. If multiple physical
///   analyzers are connected, lists all candidates and asks for `--device`. Never falls
///   back to Demo silently unless `--allow-demo` is specified.
pub fn resolve_device(
    registry: &DeviceRegistry,
    selector: Option<&str>,
    allow_demo: bool,
) -> Result<DeviceEntry> {
    let entries = list_all_devices(registry);

    if let Some(raw) = selector.map(str::trim).filter(|s| !s.is_empty()) {
        let needle = raw.to_ascii_lowercase();

        // 1. Exact device_id match.
        if let Some(hit) = entries.iter().find(|e| e.device.id == raw) {
            return Ok(hit.clone());
        }

        // 2. Driver/vendor/alias match.
        let alias_matches: Vec<&DeviceEntry> = entries
            .iter()
            .filter(|e| {
                let drv = e.driver_id.to_ascii_lowercase();
                let vendor = e.vendor.as_deref().unwrap_or("").to_ascii_lowercase();
                let model = e
                    .device
                    .profile_model
                    .as_deref()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let label = e.device.label.to_ascii_lowercase();
                let serial = e
                    .device
                    .serial_number
                    .as_deref()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let id_lower = e.device.id.to_ascii_lowercase();

                if needle == "demo" || needle == "fake" {
                    return e.device.kind == DeviceKind::Fake;
                }
                drv == needle
                    || drv.contains(&needle)
                    || vendor.contains(&needle)
                    || model.contains(&needle)
                    || label.contains(&needle)
                    || (!serial.is_empty() && serial.contains(&needle))
                    || id_lower.contains(&needle)
            })
            .collect();

        return match alias_matches.len() {
            1 => Ok(alias_matches[0].clone()),
            0 => {
                let available = format_device_choices(&entries);
                bail!("no device matched '--device {raw}'. Available devices:\n{available}")
            }
            _ => {
                let choices = format_device_choices_refs(&alias_matches);
                bail!(
                    "multiple devices matched '--device {raw}'; specify an exact device ID:\n{choices}"
                )
            }
        };
    }

    let physical: Vec<&DeviceEntry> = entries
        .iter()
        .filter(|e| e.device.kind == DeviceKind::Usb)
        .collect();
    match physical.len() {
        1 => Ok(physical[0].clone()),
        n if n > 1 => {
            let choices = format_device_choices_refs(&physical);
            bail!(
                "multiple physical logic analyzers detected ({n}); specify --device <id|vendor>:\n{choices}"
            )
        }
        _ => {
            if allow_demo {
                entries
                    .into_iter()
                    .find(|e| e.device.kind == DeviceKind::Fake)
                    .ok_or_else(|| anyhow!("demo device unavailable"))
            } else {
                bail!(
                    "no physical USB logic analyzer detected (run `sigpilot devices` to inspect, \
                     or pass `--device demo` for synthetic signals)"
                )
            }
        }
    }
}

fn format_device_choices(entries: &[DeviceEntry]) -> String {
    let refs: Vec<&DeviceEntry> = entries.iter().collect();
    format_device_choices_refs(&refs)
}

fn format_device_choices_refs(entries: &[&DeviceEntry]) -> String {
    entries
        .iter()
        .map(|e| {
            format!(
                "  - {} [{}] ({})",
                e.device.id, e.driver_id, e.device.label
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Validate requested capture parameters against the attached model's real
/// `HardwareCaptureCapabilities` and produce a normalized `CaptureSettings`.
pub fn build_capture_settings(
    entry: &DeviceEntry,
    opts: &CaptureOptions,
) -> Result<(CaptureSettings, Vec<String>)> {
    let caps = entry.capabilities.as_ref().ok_or_else(|| {
        anyhow!(
            "cannot query capabilities for {} ({})",
            entry.device.id,
            entry
                .capabilities_error
                .as_deref()
                .unwrap_or("unknown error")
        )
    })?;

    let mut warnings = Vec::new();
    let max_channels = caps.max_channels.max(1);

    let enabled_channels = match &opts.channels {
        Some(chs) => {
            for &ch in chs {
                if ch >= max_channels {
                    bail!(
                        "channel D{ch} exceeds {} max channel count ({max_channels}, valid 0..{})",
                        entry.device.label,
                        max_channels - 1
                    );
                }
            }
            chs.clone()
        }
        None => (0..caps.default_channel_count.min(max_channels)).collect(),
    };
    let channel_count = enabled_channels
        .iter()
        .copied()
        .max()
        .map(|m| m + 1)
        .unwrap_or(caps.default_channel_count)
        .min(max_channels);

    let sample_rate_hz = opts.sample_rate_hz.unwrap_or(caps.default_sample_rate_hz);

    // Negotiate CaptureMode against the device's declared channel_modes.
    let mode = negotiate_mode(caps, opts.mode, sample_rate_hz, enabled_channels.len() as u8)?;

    // Validate sample rate against either the matching channel mode or global sample_rates.
    let mode_rates: Vec<u64> = caps
        .channel_modes
        .iter()
        .filter(|m| m.stream == (mode == CaptureMode::Stream) && m.channels >= enabled_channels.len() as u8)
        .flat_map(|m| m.sample_rates.iter().copied())
        .collect();
    let allowed_rates = if !mode_rates.is_empty() {
        &mode_rates
    } else {
        &caps.sample_rates
    };
    if !allowed_rates.is_empty() && !allowed_rates.contains(&sample_rate_hz) {
        let mut sorted = allowed_rates.clone();
        sorted.sort_unstable();
        sorted.dedup();
        let list = sorted
            .iter()
            .map(|&r| format_hz(r))
            .collect::<Vec<_>>()
            .join(", ");
        bail!(
            "sample rate {} is not supported by {} in {:?} mode with {} channel(s).\nSupported rates: {}",
            format_hz(sample_rate_hz),
            entry.device.label,
            mode,
            enabled_channels.len(),
            list
        );
    }

    // Validate / select logic voltage threshold.
    let threshold_volts = negotiate_threshold(caps, opts.threshold_volts, &mut warnings)?;

    let mut settings = CaptureSettings::default();
    settings.device_id = entry.device.id.clone();
    settings.sample_rate_hz = sample_rate_hz;
    settings.channel_count = channel_count;
    settings.enabled_channels = enabled_channels;
    settings.duration_ms = opts.duration_ms;
    settings.buffer_size_mb = opts.buffer_size_mb;
    settings.threshold_volts = threshold_volts;
    settings.mode = mode;

    if let Some(trig) = &opts.trigger {
        if entry.device.kind == DeviceKind::Fake || saleae_logic_pro::owns(&entry.device.id) {
            bail!(
                "hardware triggering is supported on PXLogic and Kingst devices, not {}",
                entry.device.label
            );
        }
        settings.trigger_enabled = true;
        settings.trigger_channel = trig.channel;
        settings.trigger_kind = trig.kind;
        settings.trigger_high_mask = trig.high_mask;
        settings.trigger_low_mask = trig.low_mask;
        settings.trigger_position_percent = trig.position_percent;

        if kingst_la2016::owns(&entry.device.id) {
            let has_sdram = caps.channel_modes.iter().any(|m| !m.stream);
            kingst_la2016::build_trigger_config(
                &settings.enabled_channels,
                caps.max_channels,
                u8::from(has_sdram),
                &settings,
            )
            .map_err(|e| anyhow!("{e}"))?;
        } else {
            capture_profile_from_settings(&settings, channel_count).map_err(|e| anyhow!("{e}"))?;
        }
    }

    Ok((settings, warnings))
}

fn negotiate_mode(
    caps: &HardwareCaptureCapabilities,
    requested: RequestedMode,
    rate_hz: u64,
    num_channels: u8,
) -> Result<CaptureMode> {
    let supports_buffer = caps.channel_modes.is_empty()
        || caps.channel_modes.iter().any(|m| !m.stream);
    let supports_stream = caps.channel_modes.is_empty()
        || caps.channel_modes.iter().any(|m| m.stream);

    match requested {
        RequestedMode::Buffer => {
            if !supports_buffer {
                bail!("device {} does not support Buffer mode", caps.device_id);
            }
            Ok(CaptureMode::Buffer)
        }
        RequestedMode::Stream => {
            if !supports_stream {
                bail!("device {} does not support Stream mode", caps.device_id);
            }
            Ok(CaptureMode::Stream)
        }
        RequestedMode::Auto => {
            // Prefer Buffer mode when a buffer channel_mode directly supports the requested rate+channels
            // (fixed-duration deterministic captures), otherwise fall back to Stream.
            let buffer_fits = caps.channel_modes.iter().any(|m| {
                !m.stream
                    && m.channels >= num_channels
                    && (m.sample_rates.is_empty() || m.sample_rates.contains(&rate_hz))
            });
            if buffer_fits {
                return Ok(CaptureMode::Buffer);
            }
            let stream_fits = caps.channel_modes.iter().any(|m| {
                m.stream
                    && m.channels >= num_channels
                    && (m.sample_rates.is_empty() || m.sample_rates.contains(&rate_hz))
            });
            if stream_fits {
                return Ok(CaptureMode::Stream);
            }
            if supports_buffer {
                Ok(CaptureMode::Buffer)
            } else {
                Ok(CaptureMode::Stream)
            }
        }
    }
}

fn negotiate_threshold(
    caps: &HardwareCaptureCapabilities,
    requested: Option<f64>,
    warnings: &mut Vec<String>,
) -> Result<f64> {
    if caps.threshold_volts.is_empty() {
        // Continuous DAC threshold or fixed-threshold device.
        return Ok(requested.unwrap_or(1.8));
    }

    match requested {
        None => {
            // Prefer 1.8V if listed, else 3.3V, else first entry.
            if let Some(&v) = caps
                .threshold_volts
                .iter()
                .find(|&&v| (v - 1.8).abs() < 0.05)
            {
                Ok(v)
            } else if let Some(&v) = caps
                .threshold_volts
                .iter()
                .find(|&&v| (v - 3.3).abs() < 0.05)
            {
                Ok(v)
            } else {
                Ok(caps.threshold_volts[0])
            }
        }
        Some(v) => {
            // Devices with discrete thresholds (e.g. Saleae 1.2/1.8/3.3V): match exact or snap closely.
            if let Some(&exact) = caps
                .threshold_volts
                .iter()
                .find(|&&t| (t - v).abs() < 0.05)
            {
                return Ok(exact);
            }
            // If device exposes <= 6 discrete steps, snap to nearest with a clear warning.
            if caps.threshold_volts.len() <= 6 {
                let nearest = caps
                    .threshold_volts
                    .iter()
                    .copied()
                    .min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs()))
                    .unwrap_or(v);
                let supported = caps
                    .threshold_volts
                    .iter()
                    .map(|t| format!("{t:.2}V"))
                    .collect::<Vec<_>>()
                    .join(", ");
                warnings.push(format!(
                    "threshold {v:.2}V snapped to nearest supported discrete level {nearest:.2}V (supported: {supported})"
                ));
                Ok(nearest)
            } else {
                Ok(v)
            }
        }
    }
}

pub fn execute_pwm(registry: &DeviceRegistry, opts: &PwmOptions) -> Result<PwmResultSummary> {
    let entry = resolve_device(registry, opts.device.as_deref(), opts.allow_demo)?;
    let settings = PwmSettings {
        enabled: opts.enabled,
        frequency_hz: opts.frequency_hz,
        duty_percent: opts.duty_percent,
    };
    let verbose = opts.verbose;
    let mut on_diag = |ev: DiagnosticEvent| {
        if verbose {
            eprintln!("[{}: {:?}] {}", ev.phase, ev.level, ev.message);
        }
    };

    let configuration = if entry.device.kind == DeviceKind::Fake {
        if opts.channel != 0 {
            bail!("Demo device only supports PWM channel 0");
        }
        build_pxview_pwm0_register_script(&settings)?.0
    } else if saleae_logic_pro::owns(&entry.device.id) {
        bail!("PWM output is not supported on Saleae Logic Pro devices");
    } else if kingst_la2016::owns(&entry.device.id) {
        kingst_la2016::configure_pwm_channel(&entry.device.id, opts.channel, &settings, &mut on_diag)?
    } else {
        if opts.channel != 0 {
            bail!("PXLogic devices only support PWM channel 0 (PWM0)");
        }
        let backend = RusbBackend::default();
        let bitstreams = RusbBackend::load_bitstreams()?;
        backend.prepare_device_with_trace(&entry.device.id, bitstreams.as_ref(), &mut on_diag)?;
        backend.configure_pwm0_with_trace(&entry.device.id, &settings, &mut on_diag)?
    };

    Ok(PwmResultSummary {
        device_id: entry.device.id,
        driver_id: entry.driver_id,
        label: entry.device.label,
        channel: opts.channel,
        configuration,
    })
}

static CLI_CAPTURE_CANCEL: AtomicBool = AtomicBool::new(false);

#[cfg(unix)]
struct SigintCancelGuard {
    prev: libc::sighandler_t,
}

#[cfg(unix)]
extern "C" fn handle_capture_sigint(_sig: libc::c_int) {
    CLI_CAPTURE_CANCEL.store(true, Ordering::Release);
}

#[cfg(unix)]
impl SigintCancelGuard {
    fn install() -> Self {
        CLI_CAPTURE_CANCEL.store(false, Ordering::Release);
        let prev = unsafe {
            libc::signal(
                libc::SIGINT,
                handle_capture_sigint as *const () as libc::sighandler_t,
            )
        };
        Self { prev }
    }
}

#[cfg(unix)]
impl Drop for SigintCancelGuard {
    fn drop(&mut self) {
        unsafe {
            libc::signal(libc::SIGINT, self.prev);
        }
    }
}

pub fn execute_capture(registry: &DeviceRegistry, opts: &CaptureOptions) -> Result<CaptureSummary> {
    let entry = resolve_device(registry, opts.device.as_deref(), opts.allow_demo)?;
    let (settings, mut warnings) = build_capture_settings(&entry, opts)?;
    #[cfg(unix)]
    let _sigint_guard = SigintCancelGuard::install();
    #[cfg(not(unix))]
    CLI_CAPTURE_CANCEL.store(false, Ordering::Release);
    let cancel = &CLI_CAPTURE_CANCEL;
    let verbose = opts.verbose;

    let mut on_diag = |ev: DiagnosticEvent| {
        if verbose {
            eprintln!("[{}: {:?}] {}", ev.phase, ev.level, ev.message);
        }
    };

    // In CLI Stream mode, hardware backends run open-ended until `cancel` is set.
    // Enforce `duration_ms` and `buffer_size_mb` deterministically via the progress
    // callback so `sigpilot capture --mode stream -t 200ms` stops cleanly on time.
    let stream_target_samples = if matches!(settings.mode, CaptureMode::Stream) && settings.duration_ms > 0 {
        settings
            .sample_rate_hz
            .saturating_mul(settings.duration_ms)
            / 1_000
    } else {
        0
    };
    let stream_buffer_bytes = settings.buffer_size_mb.saturating_mul(1024 * 1024);

    let started_at = Instant::now();
    let mut capture: CaptureData = if entry.device.kind == DeviceKind::Fake {
        let mut progress = |_| {};
        let mut started = |_: &_| {};
        let mut samples = |_: &[u8]| {};
        FakeBackend::default().capture_streaming_with_analyzers(
            &settings,
            &[],
            &cancel,
            &mut progress,
            &mut started,
            &mut samples,
        )?
    } else if saleae_logic_pro::owns(&entry.device.id) {
        let mut started = |_: &_| {};
        let mut samples = |_: &[u8]| {};
        let mut progress = |p: CaptureProgress| {
            if (stream_target_samples > 0 && p.samples_read >= stream_target_samples)
                || (stream_buffer_bytes > 0 && p.sample_memory_bytes >= stream_buffer_bytes)
            {
                cancel.store(true, Ordering::Release);
            }
        };
        saleae_logic_pro::capture(
            &entry.device.id,
            &settings,
            &cancel,
            &mut started,
            &mut samples,
            &mut on_diag,
            &mut progress,
        )?
    } else if kingst_la2016::owns(&entry.device.id) {
        let mut started = |_: &_| {};
        let mut samples = |_: &[u8]| {};
        let mut triggered = |_: &CaptureTriggerMetadata| {};
        let mut progress = |p: CaptureProgress| {
            if (stream_target_samples > 0 && p.samples_read >= stream_target_samples)
                || (stream_buffer_bytes > 0 && p.sample_memory_bytes >= stream_buffer_bytes)
            {
                cancel.store(true, Ordering::Release);
            }
        };
        kingst_la2016::capture_with_trigger(
            &entry.device.id,
            &settings,
            &cancel,
            &mut started,
            &mut samples,
            &mut triggered,
            &mut on_diag,
            &mut progress,
        )?
    } else {
        // PXLogic (and default rusb USB backend)
        let backend = RusbBackend::default();
        let bitstreams = RusbBackend::load_bitstreams()?;
        backend.prepare_device_with_trace(&entry.device.id, bitstreams.as_ref(), &mut on_diag)?;
        let mut progress = |p: CaptureProgress| {
            if (stream_target_samples > 0 && p.samples_read >= stream_target_samples)
                || (stream_buffer_bytes > 0 && p.sample_memory_bytes >= stream_buffer_bytes)
            {
                cancel.store(true, Ordering::Release);
            }
        };
        let mut started = |_: &_| {};
        let mut samples = |_: &[u8]| {};
        let mut cross_lanes = |_: &[u8], _: &[u8]| {};
        let mut triggered = |_: &_| {};
        backend.capture_with_trace_streaming(
            &settings,
            &cancel,
            &mut progress,
            &mut on_diag,
            &mut started,
            &mut samples,
            &mut cross_lanes,
            &mut triggered,
        )?
    };
    let elapsed_ms = started_at.elapsed().as_millis() as u64;

    // Trim CLI stream captures to the exact requested sample count.
    if stream_target_samples > 0 && capture.metadata.sample_count > stream_target_samples {
        let unit = usize::from(capture.metadata.unitsize.max(1));
        let keep_bytes = (stream_target_samples as usize).saturating_mul(unit);
        if capture.samples.len() > keep_bytes {
            capture.samples.truncate(keep_bytes);
            capture.metadata.sample_count = stream_target_samples;
        }
    }

    // Apply user channel labels onto capture metadata.
    let needed_labels = usize::from(capture.metadata.channel_count);
    while capture.metadata.labels.len() < needed_labels {
        let idx = capture.metadata.labels.len();
        capture.metadata.labels.push(format!("D{idx}"));
    }
    for (&ch, name) in &opts.labels {
        let idx = usize::from(ch);
        if idx < capture.metadata.labels.len() {
            capture.metadata.labels[idx] = name.clone();
        }
    }

    let sparse: SparseCaptureData = capture_to_sparse(&capture)?;
    let session = SaleaeSessionMetadata {
        name: opts
            .name
            .clone()
            .unwrap_or_else(|| capture.metadata.source_device.clone()),
        notes: opts.notes.clone().unwrap_or_default(),
        ..Default::default()
    };

    if let Some(parent) = opts.out_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }

    write_capture_output(&opts.out_path, &capture, &sparse, &session)?;
    let out_bytes = std::fs::metadata(&opts.out_path)?.len();
    let channels = summarize_channels(&sparse);
    for ch in &channels {
        if ch.transitions == 0 {
            warnings.push(format!(
                "D{} ({}) stayed constant {} (0 transitions)",
                ch.channel,
                ch.label,
                if ch.initial_high { "HIGH" } else { "LOW" }
            ));
        }
    }

    let duration_ms = if sparse.metadata.sample_rate_hz > 0 {
        sparse.metadata.sample_count as f64 * 1_000.0 / sparse.metadata.sample_rate_hz as f64
    } else {
        0.0
    };

    Ok(CaptureSummary {
        device_id: entry.device.id,
        driver_id: entry.driver_id,
        source_device: sparse.metadata.source_device,
        mode: format!("{:?}", settings.mode).to_ascii_lowercase(),
        sample_rate_hz: sparse.metadata.sample_rate_hz,
        duration_ms,
        sample_count: sparse.metadata.sample_count,
        enabled_channels: sparse.metadata.enabled_channels,
        threshold_volts: settings.threshold_volts,
        trigger: sparse.metadata.trigger,
        elapsed_ms,
        out_path: opts.out_path.clone(),
        out_bytes,
        channels,
        warnings,
    })
}

fn write_capture_output(
    out_path: &Path,
    packed: &CaptureData,
    sparse: &SparseCaptureData,
    session: &SaleaeSessionMetadata,
) -> Result<()> {
    let ext = out_path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase());
    match ext.as_deref() {
        Some("pxcap") => save_pxcap(out_path, packed)?,
        Some(other) => match OutputFormat::parse(other) {
            Ok(OutputFormat::Sal) => export_sal(out_path, sparse, session)?,
            Ok(OutputFormat::Vcd) => export_vcd_sparse(out_path, sparse)?,
            Ok(OutputFormat::Sr) => export_sr_sparse(out_path, sparse)?,
            Ok(OutputFormat::Sigcap) | Err(_) => save_sigcap(out_path, sparse, session)?,
        },
        None => save_sigcap(out_path, sparse, session)?,
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sigpilot_core::HardwareChannelModeInfo;

    fn sample_entry(thresholds: Vec<f64>, rates: Vec<u64>) -> DeviceEntry {
        DeviceEntry {
            driver_id: "saleae".to_string(),
            vendor: Some("Saleae".to_string()),
            device: DeviceInfo {
                id: "usb-saleae:21a9:1006:1:1".to_string(),
                kind: DeviceKind::Usb,
                vid: 0x21a9,
                pid: 0x1006,
                bus: Some(1),
                address: Some(1),
                label: "Saleae Logic Pro 16".to_string(),
                ready: true,
                manufacturer: None,
                product: None,
                serial_number: Some("abc123".to_string()),
                usb_speed: Some("High".to_string()),
                logic_mode: None,
                profile_model: Some("Logic Pro 16".to_string()),
                probe_error: None,
            },
            capabilities: Some(HardwareCaptureCapabilities {
                device_id: "usb-saleae:21a9:1006:1:1".to_string(),
                profile_vendor: Some("Saleae".to_string()),
                profile_model: Some("Logic Pro 16".to_string()),
                usb_speed: Some("High".to_string()),
                logic_mode: None,
                max_channels: 16,
                max_analog_channels: 0,
                analog_sample_rates: Vec::new(),
                default_channel_count: 8,
                default_sample_rate_hz: rates[0],
                sample_rates: rates.clone(),
                threshold_volts: thresholds,
                channel_modes: vec![HardwareChannelModeInfo {
                    id: "buffer-16".to_string(),
                    stream: false,
                    channels: 16,
                    default_sample_rate_hz: rates[0],
                    default_sample_limit: 10_000_000,
                    min_sample_rate_hz: *rates.first().unwrap(),
                    max_sample_rate_hz: *rates.last().unwrap(),
                    sample_rates: rates,
                    description: "16ch buffer".to_string(),
                }],
            }),
            capabilities_error: None,
        }
    }

    fn base_opts() -> CaptureOptions {
        CaptureOptions {
            device: None,
            allow_demo: false,
            sample_rate_hz: Some(50_000_000),
            duration_ms: 100,
            channels: Some(vec![0, 1, 2, 3]),
            mode: RequestedMode::Auto,
            threshold_volts: Some(3.3),
            buffer_size_mb: 64,
            trigger: None,
            labels: BTreeMap::new(),
            name: None,
            notes: None,
            out_path: PathBuf::from("/tmp/test.sigcap"),
            verbose: false,
        }
    }

    #[test]
    fn parses_compound_hardware_trigger_specs() {
        let parsed = parse_trigger_spec("D0:rising,1:high,D2:low", 25).unwrap();
        assert_eq!(parsed.channel, 0);
        assert_eq!(parsed.kind, CaptureTriggerKind::Rising);
        assert_eq!(parsed.high_mask, 1 << 1);
        assert_eq!(parsed.low_mask, 1 << 2);
        assert_eq!(parsed.position_percent, 25);

        let level_only = parse_trigger_spec("2:low,3:high", 50).unwrap();
        assert_eq!(level_only.channel, 2);
        assert_eq!(level_only.kind, CaptureTriggerKind::Low);
        assert_eq!(level_only.high_mask, 1 << 3);
        assert_eq!(level_only.low_mask, 0);

        // Two edges rejected
        assert!(parse_trigger_spec("0:rising,1:falling", 50).is_err());
        // Edge + level on same channel rejected
        assert!(parse_trigger_spec("0:rising,0:high", 50).is_err());
        // High + low on same channel rejected
        assert!(parse_trigger_spec("1:high,1:low", 50).is_err());
    }

    #[test]
    fn kingst_la2016_cli_negotiates_buffer_trigger_stream_and_continuous_threshold() {
        let caps = kingst_la2016::capabilities_for_model(
            "usb-kingst:77a1:01a2:1:4",
            kingst_la2016::la2016_model(),
            None,
        );
        let entry = DeviceEntry {
            driver_id: "kingst-la2016".to_string(),
            vendor: Some("Qingdao Kingst".to_string()),
            device: DeviceInfo {
                id: "usb-kingst:77a1:01a2:1:4".to_string(),
                kind: DeviceKind::Usb,
                vid: kingst_la2016::KINGST_VID,
                pid: kingst_la2016::KINGST_PID,
                bus: Some(1),
                address: Some(4),
                label: "Kingst LA2016".to_string(),
                ready: true,
                manufacturer: Some("Qingdao Kingst".to_string()),
                product: Some("LA2016".to_string()),
                serial_number: None,
                usb_speed: Some("high".to_string()),
                logic_mode: None,
                profile_model: Some("LA2016".to_string()),
                probe_error: None,
            },
            capabilities: Some(caps),
            capabilities_error: None,
        };

        let mut opts = base_opts();
        opts.sample_rate_hz = Some(200_000_000);
        opts.threshold_volts = Some(1.65);
        opts.trigger = Some(parse_trigger_spec("0:rising,1:high", 20).unwrap());
        let (settings, warnings) = build_capture_settings(&entry, &opts).unwrap();
        assert_eq!(settings.mode, CaptureMode::Buffer);
        assert_eq!(settings.sample_rate_hz, 200_000_000);
        assert!((settings.threshold_volts - 1.65).abs() < 1e-6);
        assert!(warnings.is_empty());
        assert!(settings.trigger_enabled);
        assert_eq!(settings.trigger_channel, 0);
        assert_eq!(settings.trigger_kind, CaptureTriggerKind::Rising);
        assert_eq!(settings.trigger_high_mask, 1 << 1);
        assert_eq!(settings.trigger_position_percent, 20);

        // Stream mode rejects hardware triggers on Kingst
        let mut stream_trig = opts.clone();
        stream_trig.mode = RequestedMode::Stream;
        stream_trig.sample_rate_hz = Some(20_000_000);
        assert!(build_capture_settings(&entry, &stream_trig).is_err());

        // Stream mode without trigger succeeds within USB2 bandwidth bracket
        stream_trig.trigger = None;
        let (stream_settings, _) = build_capture_settings(&entry, &stream_trig).unwrap();
        assert_eq!(stream_settings.mode, CaptureMode::Stream);
        assert_eq!(stream_settings.sample_rate_hz, 20_000_000);
    }

    #[test]
    fn capability_negotiation_validates_rate_channels_and_snaps_discrete_threshold() {
        let entry = sample_entry(vec![1.2, 1.8, 3.3], vec![10_000_000, 25_000_000, 50_000_000]);

        let (settings, warnings) = build_capture_settings(&entry, &base_opts()).unwrap();
        assert_eq!(settings.sample_rate_hz, 50_000_000);
        assert_eq!(settings.threshold_volts, 3.3);
        assert_eq!(settings.mode, CaptureMode::Buffer);
        assert!(warnings.is_empty());

        // Non-exact discrete threshold snaps cleanly with a warning.
        let mut opts = base_opts();
        opts.threshold_volts = Some(2.5);
        let (settings, warnings) = build_capture_settings(&entry, &opts).unwrap();
        assert_eq!(settings.threshold_volts, 1.8);
        assert_eq!(warnings.len(), 1);

        // Unsupported sample rate errors with supported rate list.
        let mut bad_rate = base_opts();
        bad_rate.sample_rate_hz = Some(12_345_678);
        let err = build_capture_settings(&entry, &bad_rate).unwrap_err().to_string();
        assert!(err.contains("50 MHz"));

        // Out-of-range channel errors clearly.
        let mut bad_ch = base_opts();
        bad_ch.channels = Some(vec![0, 16]);
        assert!(build_capture_settings(&entry, &bad_ch).is_err());
    }
}
