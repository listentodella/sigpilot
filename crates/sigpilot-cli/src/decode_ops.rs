use std::{
    collections::BTreeMap,
    fs::File,
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};

use anyhow::{bail, Result};
use serde::Serialize;
use serde_json::Value;
use sigpilot_core::{
    hla_backend::{HlaDecodeSettings, HlaDecoder, HlaInputFrame, HlaValue, RationalTime},
    AnalyzerDecodeSettings, I2cDecodeSettings, SaleaeNativeDecoder, SparseCaptureData,
    SparseCaptureView, SparseDigitalChannelView, SpiDecodeSettings, UartDecodeSettings,
};
use sigpilot_file::open_any_capture;

use crate::hla_ops::resolve_hla;

#[derive(Debug, Clone)]
pub struct DecodeOptions {
    pub input: PathBuf,
    pub protocol: AnalyzerDecodeSettings,
    pub protocol_name: String,
    pub hla: Option<String>,
    pub hla_entry: Option<String>,
    pub hla_settings: BTreeMap<String, Value>,
    pub frames_out: Option<PathBuf>,
    pub frame_type_filter: Option<String>,
    pub offset: usize,
    pub limit: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct UnifiedFrame {
    pub index: usize,
    #[serde(rename = "type")]
    pub frame_type: String,
    pub start_sample: u64,
    pub end_sample: u64,
    pub start_s: f64,
    pub end_s: f64,
    pub data: BTreeMap<String, Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct BurstStats {
    pub cluster_count: usize,
    pub gap_threshold_ms: f64,
    pub mean_period_ms: Option<f64>,
    pub mean_freq_hz: Option<f64>,
    pub min_period_ms: Option<f64>,
    pub max_period_ms: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct TopPattern {
    pub pattern: String,
    pub count: usize,
}

#[derive(Debug, Serialize)]
pub struct DecodeSummary {
    pub input: PathBuf,
    pub protocol: String,
    pub sample_rate_hz: u64,
    pub sample_count: u64,
    pub duration_ms: f64,
    pub lla_frame_count: usize,
    pub lla_by_type: BTreeMap<String, usize>,
    pub hla_manifest: Option<PathBuf>,
    pub hla_entry_point: Option<String>,
    pub total_frames: usize,
    pub filtered_frames: usize,
    pub by_type: BTreeMap<String, usize>,
    pub error_count: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hints: Vec<String>,
    pub burst_stats: Option<BurstStats>,
    pub top_patterns: Vec<TopPattern>,
    pub frames_out: Option<PathBuf>,
    pub offset: usize,
    pub limit: usize,
    pub frames: Vec<UnifiedFrame>,
}

pub fn run_decode(opts: &DecodeOptions) -> Result<DecodeSummary> {
    let loaded = open_any_capture(&opts.input)?;
    let sparse = &loaded.capture;
    validate_protocol_channels(sparse, &opts.protocol)?;

    let view = sparse_as_view(sparse);
    let rate = sparse.metadata.sample_rate_hz.max(1) as f64;
    let duration_ms = sparse.metadata.sample_count as f64 * 1_000.0 / rate;

    let native = SaleaeNativeDecoder::from_env_cached()?;
    let lla_frames: Vec<HlaInputFrame> = native.raw_frames_sparse_view(&view, &opts.protocol)?;

    let mut lla_by_type = BTreeMap::new();
    for f in &lla_frames {
        *lla_by_type.entry(f.frame_type.clone()).or_insert(0) += 1;
    }

    let (hla_manifest, hla_entry_point, all_frames): (
        Option<PathBuf>,
        Option<String>,
        Vec<UnifiedFrame>,
    ) = if let Some(hla_spec) = opts.hla.as_deref() {
        let (manifest_path, entry_point) = resolve_hla(hla_spec, opts.hla_entry.as_deref())?;
        let hla_settings = HlaDecodeSettings {
            manifest_path: manifest_path.display().to_string(),
            entry_point: entry_point.clone(),
            settings: opts.hla_settings.clone(),
            upstream_id: "cli-lla".to_string(),
            upstream: Box::new(opts.protocol.clone()),
            time_origin: RationalTime::default(),
        };
        let hla = HlaDecoder::discover()?;
        let out_frames = hla.run_frames(&lla_frames, sparse.metadata.sample_rate_hz, &hla_settings)?;
        let unified = out_frames
            .into_iter()
            .enumerate()
            .map(|(index, f)| UnifiedFrame {
                index,
                frame_type: f.frame.frame_type,
                start_sample: f.frame.start_sample,
                end_sample: f.frame.end_sample,
                start_s: f.frame.start_sample as f64 / rate,
                end_s: f.frame.end_sample as f64 / rate,
                data: convert_hla_map(&f.frame.data),
                text: Some(f.text),
            })
            .collect();
        (Some(manifest_path), Some(entry_point), unified)
    } else {
        let unified = lla_frames
            .iter()
            .enumerate()
            .map(|(index, f)| {
                let data = convert_hla_map(&f.data);
                let text = format_lla_frame_text(&opts.protocol_name, &f.frame_type, &data);
                UnifiedFrame {
                    index,
                    frame_type: f.frame_type.clone(),
                    start_sample: f.start_sample,
                    end_sample: f.end_sample,
                    start_s: f.start_sample as f64 / rate,
                    end_s: f.end_sample as f64 / rate,
                    data,
                    text: Some(text),
                }
            })
            .collect();
        (None, None, unified)
    };

    // Write full JSONL output before applying display slice/limit.
    if let Some(out_path) = opts.frames_out.as_deref() {
        write_frames_jsonl(out_path, &all_frames)?;
    }

    let mut by_type = BTreeMap::new();
    let mut error_count = 0usize;
    let mut pattern_counts = BTreeMap::<String, usize>::new();
    for f in &all_frames {
        *by_type.entry(f.frame_type.clone()).or_insert(0) += 1;
        if is_error_frame(f) {
            error_count += 1;
        }
        let key = f
            .text
            .as_deref()
            .filter(|t| !t.trim().is_empty())
            .map(|t| truncate_pattern(t, 72))
            .unwrap_or_else(|| f.frame_type.clone());
        *pattern_counts.entry(key).or_insert(0) += 1;
    }

    let mut top_patterns: Vec<TopPattern> = pattern_counts
        .into_iter()
        .map(|(pattern, count)| TopPattern { pattern, count })
        .collect();
    top_patterns.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.pattern.cmp(&b.pattern)));
    top_patterns.truncate(12);

    let burst_stats = compute_burst_stats(&all_frames);
    let hints = build_decode_hints(sparse, &opts.protocol, &lla_frames, error_count);

    let filtered: Vec<&UnifiedFrame> = all_frames
        .iter()
        .filter(|f| {
            opts.frame_type_filter
                .as_deref()
                .is_none_or(|want| f.frame_type.eq_ignore_ascii_case(want))
        })
        .collect();
    let filtered_frames = filtered.len();
    let frames: Vec<UnifiedFrame> = filtered
        .into_iter()
        .skip(opts.offset)
        .take(opts.limit)
        .cloned()
        .collect();

    Ok(DecodeSummary {
        input: opts.input.clone(),
        protocol: opts.protocol_name.clone(),
        sample_rate_hz: sparse.metadata.sample_rate_hz,
        sample_count: sparse.metadata.sample_count,
        duration_ms,
        lla_frame_count: lla_frames.len(),
        lla_by_type,
        hla_manifest,
        hla_entry_point,
        total_frames: all_frames.len(),
        filtered_frames,
        by_type,
        error_count,
        hints,
        burst_stats,
        top_patterns,
        frames_out: opts.frames_out.clone(),
        offset: opts.offset,
        limit: opts.limit,
        frames,
    })
}

fn sparse_as_view(sparse: &SparseCaptureData) -> SparseCaptureView<'_> {
    SparseCaptureView {
        metadata: &sparse.metadata,
        channels: sparse
            .channels
            .iter()
            .map(|ch| SparseDigitalChannelView {
                channel: ch.channel,
                initial_high: ch.initial_high,
                transitions: &ch.transitions,
            })
            .collect(),
    }
}

fn validate_protocol_channels(
    sparse: &SparseCaptureData,
    protocol: &AnalyzerDecodeSettings,
) -> Result<()> {
    let present: Vec<u8> = sparse.channels.iter().map(|c| c.channel).collect();
    let check = |name: &str, ch: u8| -> Result<()> {
        if !present.contains(&ch) {
            let avail = present
                .iter()
                .map(|c| format!("D{c}"))
                .collect::<Vec<_>>()
                .join(", ");
            bail!("{name} channel D{ch} is not present in capture (available: {avail})");
        }
        Ok(())
    };
    match protocol {
        AnalyzerDecodeSettings::Spi(SpiDecodeSettings {
            clock_channel,
            mosi_channel,
            miso_channel,
            enable_channel,
            ..
        }) => {
            check("SPI SCLK", *clock_channel)?;
            if let Some(ch) = mosi_channel {
                check("SPI MOSI", *ch)?;
            }
            if let Some(ch) = miso_channel {
                check("SPI MISO", *ch)?;
            }
            if let Some(ch) = enable_channel {
                check("SPI CS", *ch)?;
            }
        }
        AnalyzerDecodeSettings::I2c(I2cDecodeSettings {
            sda_channel,
            scl_channel,
        }) => {
            check("I2C SDA", *sda_channel)?;
            check("I2C SCL", *scl_channel)?;
        }
        AnalyzerDecodeSettings::Uart(UartDecodeSettings { channel, .. }) => {
            check("UART RX", *channel)?;
        }
        AnalyzerDecodeSettings::Native(native) => {
            for (role, ch) in &native.channels {
                if let Some(ch) = ch {
                    check(&format!("{} {role}", native.protocol_name), *ch)?;
                }
            }
        }
        AnalyzerDecodeSettings::Hla(_) => {}
    }
    Ok(())
}

fn convert_hla_map(map: &BTreeMap<String, HlaValue>) -> BTreeMap<String, Value> {
    map.iter()
        .map(|(k, v)| (k.clone(), hla_value_to_json(v)))
        .collect()
}

fn hla_value_to_json(v: &HlaValue) -> Value {
    match v {
        HlaValue::Text(s) => Value::String(s.clone()),
        HlaValue::Signed(i) => Value::from(*i),
        HlaValue::Unsigned(u) => Value::from(*u),
        HlaValue::Float(f) => Value::from(*f),
        HlaValue::Boolean(b) => Value::Bool(*b),
        HlaValue::Bytes(bytes) => {
            let hex = bytes
                .iter()
                .map(|b| format!("{b:02X}"))
                .collect::<Vec<_>>()
                .join(" ");
            Value::String(format!("0x{hex}"))
        }
        HlaValue::Null(()) => Value::Null,
        HlaValue::List(items) => Value::Array(items.iter().map(hla_value_to_json).collect()),
        HlaValue::Map(m) => Value::Object(
            m.iter()
                .map(|(k, val)| (k.clone(), hla_value_to_json(val)))
                .collect(),
        ),
    }
}

fn format_lla_frame_text(
    protocol: &str,
    frame_type: &str,
    data: &BTreeMap<String, Value>,
) -> String {
    if data.is_empty() {
        return format!("{protocol}:{frame_type}");
    }
    let fields = data
        .iter()
        .map(|(k, v)| match v {
            Value::String(s) => format!("{k}={s}"),
            other => format!("{k}={other}"),
        })
        .collect::<Vec<_>>()
        .join(" ");
    format!("{frame_type} {fields}")
}

fn is_error_frame(frame: &UnifiedFrame) -> bool {
    let ft = frame.frame_type.to_ascii_lowercase();
    ft.contains("error")
        || ft.contains("nack")
        || ft == "target_reset"
        || frame.data.contains_key("error")
        || frame
            .data
            .get("parity_ok")
            .and_then(Value::as_bool)
            .is_some_and(|ok| !ok)
        || frame
            .data
            .get("ack")
            .and_then(Value::as_bool)
            .is_some_and(|ack| !ack)
}

fn truncate_pattern(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let head: String = s.chars().take(max_chars.saturating_sub(3)).collect();
        format!("{head}...")
    }
}

fn compute_burst_stats(frames: &[UnifiedFrame]) -> Option<BurstStats> {
    if frames.len() < 3 {
        return None;
    }
    let mut gaps_ms: Vec<f64> = frames
        .windows(2)
        .map(|w| ((w[1].start_s - w[0].end_s).max(0.0)) * 1_000.0)
        .collect();
    gaps_ms.sort_by(|a, b| a.total_cmp(b));
    let median_gap = gaps_ms[gaps_ms.len() / 2];
    let max_gap = *gaps_ms.last()?;
    // Detect burst periodicity when inter-burst gaps clearly exceed intra-burst gaps.
    let threshold_ms = (median_gap * 5.0).max(0.5);
    if max_gap <= threshold_ms {
        return None;
    }

    let mut cluster_starts = vec![frames[0].start_s];
    for w in frames.windows(2) {
        let gap_ms = (w[1].start_s - w[0].end_s).max(0.0) * 1_000.0;
        if gap_ms > threshold_ms {
            cluster_starts.push(w[1].start_s);
        }
    }
    if cluster_starts.len() < 2 {
        return None;
    }
    let periods_ms: Vec<f64> = cluster_starts
        .windows(2)
        .map(|w| (w[1] - w[0]) * 1_000.0)
        .collect();
    let mean = periods_ms.iter().sum::<f64>() / periods_ms.len() as f64;
    let min = periods_ms.iter().copied().fold(f64::INFINITY, f64::min);
    let max = periods_ms.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    Some(BurstStats {
        cluster_count: cluster_starts.len(),
        gap_threshold_ms: threshold_ms,
        mean_period_ms: Some(mean),
        mean_freq_hz: (mean > 0.0).then_some(1_000.0 / mean),
        min_period_ms: Some(min),
        max_period_ms: Some(max),
    })
}

fn build_decode_hints(
    sparse: &SparseCaptureData,
    protocol: &AnalyzerDecodeSettings,
    lla_frames: &[HlaInputFrame],
    error_count: usize,
) -> Vec<String> {
    if error_count == 0 {
        return Vec::new();
    }
    let AnalyzerDecodeSettings::Native(native) = protocol else {
        return Vec::new();
    };
    if !native.decoder_id.eq_ignore_ascii_case("i3c") {
        return Vec::new();
    }
    let has_glitch_symptom = lla_frames.iter().any(|frame| {
        if frame.frame_type.eq_ignore_ascii_case("error") {
            return true;
        }
        matches!(frame.data.get("parity_ok"), Some(HlaValue::Boolean(false)))
    });
    if !has_glitch_symptom {
        return Vec::new();
    }
    let current_scl_ns = native_option_u64(&native.options, "scl_glitch_filter_ns").unwrap_or(0);
    let current_sda_ns = native_option_u64(&native.options, "sda_glitch_filter_ns").unwrap_or(0);
    let scl_ch = native
        .channels
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("SCL"))
        .and_then(|(_, v)| *v);
    let sda_ch = native
        .channels
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("SDA"))
        .and_then(|(_, v)| *v);
    let rate = sparse.metadata.sample_rate_hz.max(1) as f64;
    let scl_min_ns = scl_ch.and_then(|ch| min_pulse_ns(sparse, ch, rate));
    let sda_min_ns = sda_ch.and_then(|ch| min_pulse_ns(sparse, ch, rate));

    let suggested_scl_ns = suggested_glitch_filter_ns(current_scl_ns, scl_min_ns);
    let suggested_sda_ns = suggested_glitch_filter_ns(current_sda_ns, sda_min_ns);

    let mut hints = Vec::new();
    if let Some(min_ns) = scl_min_ns.filter(|&ns| ns <= 30.0) {
        if current_scl_ns == 0 || (current_scl_ns as f64) <= min_ns {
            hints.push(format!(
                "I3C decode reported {error_count} error(s) and narrow pulses down to {min_ns:.1} ns were detected on SCL (possible probing ringing / bus glitch). Try `--scl-glitch-ns {suggested_scl_ns}` (current: {current_scl_ns} ns) to filter narrow clock glitches in software."
            ));
        }
    } else if current_scl_ns == 0 {
        hints.push(format!(
            "I3C decode reported {error_count} error(s) (incomplete SDR byte or parity mismatch). If SCL/SDA has narrow ringing glitches, try `--scl-glitch-ns {suggested_scl_ns}` (and optionally `--sda-glitch-ns {suggested_sda_ns}`)."
        ));
    }
    if let Some(min_ns) = sda_min_ns.filter(|&ns| ns <= 30.0) {
        if current_sda_ns == 0 || (current_sda_ns as f64) <= min_ns {
            hints.push(format!(
                "Narrow pulses down to {min_ns:.1} ns were also detected on SDA; if errors persist after filtering SCL, try `--sda-glitch-ns {suggested_sda_ns}` (current: {current_sda_ns} ns)."
            ));
        }
    }
    hints
}

fn native_option_u64(
    options: &BTreeMap<String, sigpilot_core::NativeOptionValue>,
    key: &str,
) -> Option<u64> {
    match options.get(key)? {
        sigpilot_core::NativeOptionValue::Integer(v) if *v >= 0 => Some(*v as u64),
        sigpilot_core::NativeOptionValue::Float(v) if *v >= 0.0 => Some(*v as u64),
        _ => None,
    }
}

fn min_pulse_ns(sparse: &SparseCaptureData, channel: u8, sample_rate_hz: f64) -> Option<f64> {
    let ch = sparse.channels.iter().find(|c| c.channel == channel)?;
    let mut min_delta = u64::MAX;
    for pair in ch.transitions.windows(2) {
        let delta = pair[1].saturating_sub(pair[0]);
        if delta > 0 && delta < min_delta {
            min_delta = delta;
        }
    }
    if min_delta == u64::MAX {
        return None;
    }
    Some(min_delta as f64 * 1e9 / sample_rate_hz)
}

fn suggested_glitch_filter_ns(current_ns: u64, min_pulse_ns: Option<f64>) -> u64 {
    let base = match min_pulse_ns {
        Some(ns) if ns <= 5.0 => 10,
        Some(ns) if ns <= 12.0 => 20,
        Some(ns) if ns <= 25.0 => 30,
        _ => 10,
    };
    if current_ns >= base {
        (current_ns.saturating_add(10)).min(100)
    } else {
        base
    }
}

fn write_frames_jsonl(path: &Path, frames: &[UnifiedFrame]) -> Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    let mut writer = BufWriter::new(File::create(path)?);
    for frame in frames {
        serde_json::to_writer(&mut writer, frame)?;
        writer.write_all(b"\n")?;
    }
    writer.flush()?;
    Ok(())
}
