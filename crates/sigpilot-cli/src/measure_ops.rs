use std::path::Path;

use anyhow::{bail, Result};
use serde::Serialize;
use sigpilot_analysis::{
    measure::{measure_range, RangeMeasurement},
    SampleRange,
};
use sigpilot_core::{DigitalChannelWindow, SparseCaptureData, SparseDigitalChannel};
use sigpilot_file::open_any_capture;

#[derive(Debug, Clone, Serialize)]
pub struct ChannelHealthSummary {
    pub channel: u8,
    pub label: String,
    pub initial_high: bool,
    pub transitions: usize,
    pub rising: usize,
    pub falling: usize,
    pub high_duty_percent: f64,
    pub avg_toggle_rate_hz: f64,
    pub first_edge_s: Option<f64>,
    pub last_edge_s: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct CaptureInfoSummary {
    pub path: String,
    pub source_device: String,
    pub session_name: String,
    pub notes: String,
    pub sample_rate_hz: u64,
    pub sample_count: u64,
    pub duration_ms: f64,
    pub channel_count: u8,
    pub enabled_channels: Vec<u8>,
    pub channels: Vec<ChannelHealthSummary>,
}

#[derive(Debug, Serialize)]
pub struct MeasureOutput {
    pub channel: u8,
    pub label: String,
    pub sample_rate_hz: u64,
    pub start_sample: u64,
    pub end_sample: u64,
    pub duration_s: f64,
    pub high_duty_percent: f64,
    pub rising_edges: u64,
    pub falling_edges: u64,
    pub complete_high_pulses: u64,
    pub complete_low_pulses: u64,
    pub min_pulse_s: Option<f64>,
    pub max_pulse_s: Option<f64>,
    pub active_period_avg_s: Option<f64>,
    pub active_freq_avg_hz: Option<f64>,
    pub median_period_s: Option<f64>,
    pub median_freq_hz: Option<f64>,
    pub exact: RangeMeasurement,
}

#[derive(Debug, Serialize)]
pub struct EdgeItem {
    pub index: usize,
    pub sample: u64,
    pub time_s: f64,
    pub delta_prev_s: Option<f64>,
    pub direction: &'static str,
}

#[derive(Debug, Serialize)]
pub struct EdgesOutput {
    pub channel: u8,
    pub label: String,
    pub sample_rate_hz: u64,
    pub start_sample: u64,
    pub end_sample: u64,
    pub total_matching_edges: usize,
    pub returned: usize,
    pub edges: Vec<EdgeItem>,
}

pub fn summarize_channels(capture: &SparseCaptureData) -> Vec<ChannelHealthSummary> {
    let rate = capture.metadata.sample_rate_hz.max(1) as f64;
    let total_samples = capture.metadata.sample_count;
    let duration_s = total_samples as f64 / rate;

    capture
        .channels
        .iter()
        .map(|ch| summarize_one_channel(ch, &capture.metadata.labels, rate, total_samples, duration_s))
        .collect()
}

fn summarize_one_channel(
    ch: &SparseDigitalChannel,
    labels: &[String],
    rate: f64,
    total_samples: u64,
    duration_s: f64,
) -> ChannelHealthSummary {
    let label = labels
        .get(usize::from(ch.channel))
        .cloned()
        .unwrap_or_else(|| format!("D{}", ch.channel));

    let mut high = ch.initial_high;
    let mut pos = 0u64;
    let mut high_samples = 0u64;
    let mut rising = 0usize;
    let mut falling = 0usize;

    for &edge in &ch.transitions {
        let clamped = edge.min(total_samples);
        if high {
            high_samples += clamped.saturating_sub(pos);
            falling += 1;
        } else {
            rising += 1;
        }
        high = !high;
        pos = clamped;
    }
    if high {
        high_samples += total_samples.saturating_sub(pos);
    }

    let high_duty_percent = if total_samples > 0 {
        high_samples as f64 * 100.0 / total_samples as f64
    } else {
        0.0
    };
    let avg_toggle_rate_hz = if duration_s > 0.0 {
        (ch.transitions.len() as f64 / 2.0) / duration_s
    } else {
        0.0
    };

    ChannelHealthSummary {
        channel: ch.channel,
        label,
        initial_high: ch.initial_high,
        transitions: ch.transitions.len(),
        rising,
        falling,
        high_duty_percent,
        avg_toggle_rate_hz,
        first_edge_s: ch.transitions.first().map(|&s| s as f64 / rate),
        last_edge_s: ch.transitions.last().map(|&s| s as f64 / rate),
    }
}

pub fn inspect_file(path: &Path) -> Result<CaptureInfoSummary> {
    let loaded = open_any_capture(path)?;
    let m = &loaded.capture.metadata;
    let duration_ms = if m.sample_rate_hz > 0 {
        m.sample_count as f64 * 1_000.0 / m.sample_rate_hz as f64
    } else {
        0.0
    };
    Ok(CaptureInfoSummary {
        path: path.display().to_string(),
        source_device: m.source_device.clone(),
        session_name: loaded.session.name,
        notes: loaded.session.notes,
        sample_rate_hz: m.sample_rate_hz,
        sample_count: m.sample_count,
        duration_ms,
        channel_count: m.channel_count,
        enabled_channels: m.enabled_channels.clone(),
        channels: summarize_channels(&loaded.capture),
    })
}

pub fn measure_channel(
    path: &Path,
    channel: u8,
    start_sample: Option<u64>,
    end_sample: Option<u64>,
) -> Result<MeasureOutput> {
    let loaded = open_any_capture(path)?;
    let capture = &loaded.capture;
    let ch = find_channel(capture, channel)?;
    let total = capture.metadata.sample_count;
    let rate = capture.metadata.sample_rate_hz.max(1);
    let start = start_sample.unwrap_or(0).min(total);
    let end = end_sample.unwrap_or(total).min(total);
    if start >= end {
        bail!("measurement range [{start}, {end}) is empty");
    }

    let window = build_window(ch, rate, total, start, end);
    let range = SampleRange::new(start, end, total)
        .map_err(|e| anyhow::anyhow!("invalid measurement range: {e}"))?;
    let exact = measure_range(&window, range)
        .map_err(|e| anyhow::anyhow!("measurement failed: {e}"))?;

    // Compute rising-to-rising period statistics (active frequency, median frequency).
    let mut rising_samples = Vec::new();
    let mut high = window.high_before_start;
    for &edge in &window.transitions {
        if !high {
            rising_samples.push(edge);
        }
        high = !high;
    }
    let mut periods_s: Vec<f64> = rising_samples
        .windows(2)
        .map(|w| (w[1] - w[0]) as f64 / rate as f64)
        .collect();
    let (active_period_avg_s, active_freq_avg_hz, median_period_s, median_freq_hz) =
        if !periods_s.is_empty() {
            let avg = periods_s.iter().sum::<f64>() / periods_s.len() as f64;
            periods_s.sort_by(|a, b| a.total_cmp(b));
            let med = periods_s[periods_s.len() / 2];
            (
                Some(avg),
                (avg > 0.0).then_some(1.0 / avg),
                Some(med),
                (med > 0.0).then_some(1.0 / med),
            )
        } else {
            (None, None, None, None)
        };

    let duration_s = (end - start) as f64 / rate as f64;
    let high_duty_percent = exact.high_samples.0 as f64 * 100.0 / (end - start) as f64;
    let label = capture
        .metadata
        .labels
        .get(usize::from(channel))
        .cloned()
        .unwrap_or_else(|| format!("D{channel}"));

    Ok(MeasureOutput {
        channel,
        label,
        sample_rate_hz: rate,
        start_sample: start,
        end_sample: end,
        duration_s,
        high_duty_percent,
        rising_edges: exact.rising_edges.0,
        falling_edges: exact.falling_edges.0,
        complete_high_pulses: exact.complete_high_pulses.0,
        complete_low_pulses: exact.complete_low_pulses.0,
        min_pulse_s: exact
            .minimum_complete_width_samples
            .map(|w| w.0 as f64 / rate as f64),
        max_pulse_s: exact
            .maximum_complete_width_samples
            .map(|w| w.0 as f64 / rate as f64),
        active_period_avg_s,
        active_freq_avg_hz,
        median_period_s,
        median_freq_hz,
        exact,
    })
}

pub fn query_edges(
    path: &Path,
    channel: u8,
    start_sample: Option<u64>,
    end_sample: Option<u64>,
    direction_filter: Option<&str>,
    limit: usize,
) -> Result<EdgesOutput> {
    let loaded = open_any_capture(path)?;
    let capture = &loaded.capture;
    let ch = find_channel(capture, channel)?;
    let total = capture.metadata.sample_count;
    let rate = capture.metadata.sample_rate_hz.max(1);
    let start = start_sample.unwrap_or(0).min(total);
    let end = end_sample.unwrap_or(total).min(total);
    if start >= end {
        bail!("edge range [{start}, {end}) is empty");
    }

    let filter = match direction_filter.map(|s| s.to_ascii_lowercase()).as_deref() {
        None | Some("both") | Some("any") => None,
        Some("rising") | Some("rise") | Some("r") => Some("rising"),
        Some("falling") | Some("fall") | Some("f") => Some("falling"),
        Some(other) => bail!("invalid edge direction '{other}'; expected rising, falling, or both"),
    };

    let window = build_window(ch, rate, total, start, end);
    let mut high = window.high_before_start;
    let mut matching = Vec::new();
    let mut prev_sample: Option<u64> = None;

    for &edge in &window.transitions {
        let dir = if high { "falling" } else { "rising" };
        high = !high;
        if filter.is_some_and(|want| want != dir) {
            continue;
        }
        let delta_prev_s = prev_sample.map(|p| (edge - p) as f64 / rate as f64);
        prev_sample = Some(edge);
        matching.push((edge, dir, delta_prev_s));
    }

    let total_matching_edges = matching.len();
    let edges: Vec<EdgeItem> = matching
        .into_iter()
        .take(limit)
        .enumerate()
        .map(|(idx, (sample, direction, delta_prev_s))| EdgeItem {
            index: idx,
            sample,
            time_s: sample as f64 / rate as f64,
            delta_prev_s,
            direction,
        })
        .collect();

    let label = capture
        .metadata
        .labels
        .get(usize::from(channel))
        .cloned()
        .unwrap_or_else(|| format!("D{channel}"));

    Ok(EdgesOutput {
        channel,
        label,
        sample_rate_hz: rate,
        start_sample: start,
        end_sample: end,
        total_matching_edges,
        returned: edges.len(),
        edges,
    })
}

fn find_channel<'a>(capture: &'a SparseCaptureData, channel: u8) -> Result<&'a SparseDigitalChannel> {
    capture
        .channels
        .iter()
        .find(|c| c.channel == channel)
        .ok_or_else(|| {
            let avail = capture
                .channels
                .iter()
                .map(|c| format!("D{}", c.channel))
                .collect::<Vec<_>>()
                .join(", ");
            anyhow::anyhow!("channel D{channel} not present in capture (available: {avail})")
        })
}

fn build_window(
    ch: &SparseDigitalChannel,
    sample_rate_hz: u64,
    total_samples: u64,
    start: u64,
    end: u64,
) -> DigitalChannelWindow {
    let before_idx = ch.transitions.partition_point(|&s| s < start);
    let end_idx = ch.transitions.partition_point(|&s| s < end);
    let high_before_start = ch.initial_high ^ ((before_idx % 2) == 1);
    let previous_transition = before_idx
        .checked_sub(1)
        .and_then(|i| ch.transitions.get(i).copied());
    let next_transition = ch.transitions.get(end_idx).copied();
    let transitions = ch.transitions[before_idx..end_idx].to_vec();

    DigitalChannelWindow {
        channel: ch.channel,
        sample_rate_hz,
        capture_sample_count: total_samples,
        start_sample: start,
        end_sample: end,
        requested_end_sample: end,
        high_before_start,
        previous_transition,
        next_transition,
        transitions,
        complete: true,
    }
}
