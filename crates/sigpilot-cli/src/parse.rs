use std::collections::BTreeMap;

use anyhow::{anyhow, bail, Result};
use serde_json::Value;

/// Parse a sample rate string like `50M`, `25MHz`, `500k`, `1000000`, `1.5M`.
pub fn parse_rate_hz(raw: &str) -> Result<u64> {
    let s = raw.trim().replace('_', "");
    if s.is_empty() {
        bail!("sample rate cannot be empty");
    }
    let lower = s.to_ascii_lowercase();
    let (num_part, mult): (&str, f64) = if let Some(v) = lower.strip_suffix("ghz") {
        (v, 1_000_000_000.0)
    } else if let Some(v) = lower.strip_suffix('g') {
        (v, 1_000_000_000.0)
    } else if let Some(v) = lower.strip_suffix("mhz") {
        (v, 1_000_000.0)
    } else if let Some(v) = lower.strip_suffix('m') {
        (v, 1_000_000.0)
    } else if let Some(v) = lower.strip_suffix("khz") {
        (v, 1_000.0)
    } else if let Some(v) = lower.strip_suffix('k') {
        (v, 1_000.0)
    } else if let Some(v) = lower.strip_suffix("hz") {
        (v, 1.0)
    } else {
        (lower.as_str(), 1.0)
    };
    let val: f64 = num_part
        .trim()
        .parse()
        .map_err(|_| anyhow!("invalid sample rate '{raw}' (examples: 50M, 25MHz, 500k, 1000000)"))?;
    if !val.is_finite() || val <= 0.0 {
        bail!("sample rate must be positive, got '{raw}'");
    }
    Ok((val * mult).round() as u64)
}

/// Parse a duration string like `500ms`, `2s`, `1.5s`, `250us`, or bare integer milliseconds.
pub fn parse_duration_ms(raw: &str) -> Result<u64> {
    let s = raw.trim().replace('_', "");
    if s.is_empty() {
        bail!("duration cannot be empty");
    }
    let lower = s.to_ascii_lowercase();
    let (num_part, mult_ms): (&str, f64) = if let Some(v) = lower.strip_suffix("ms") {
        (v, 1.0)
    } else if let Some(v) = lower.strip_suffix("us") {
        (v, 0.001)
    } else if let Some(v) = lower.strip_suffix('s') {
        (v, 1_000.0)
    } else {
        (lower.as_str(), 1.0)
    };
    let val: f64 = num_part
        .trim()
        .parse()
        .map_err(|_| anyhow!("invalid duration '{raw}' (examples: 500ms, 2s, 100)"))?;
    if !val.is_finite() || val <= 0.0 {
        bail!("duration must be positive, got '{raw}'");
    }
    let ms = (val * mult_ms).ceil() as u64;
    Ok(ms.max(1))
}

/// Parse a voltage string like `3.3`, `3.3V`, `1.8v`.
pub fn parse_volts(raw: &str) -> Result<f64> {
    let s = raw.trim();
    let stripped = s
        .strip_suffix('V')
        .or_else(|| s.strip_suffix('v'))
        .unwrap_or(s)
        .trim();
    let v: f64 = stripped
        .parse()
        .map_err(|_| anyhow!("invalid voltage '{raw}' (examples: 3.3, 1.8V)"))?;
    if !v.is_finite() || v < 0.0 {
        bail!("voltage must be non-negative, got '{raw}'");
    }
    Ok(v)
}

/// Parse a single channel identifier like `0`, `D3`, `d15`.
pub fn parse_channel(raw: &str) -> Result<u8> {
    let s = raw.trim();
    let stripped = s
        .strip_prefix('D')
        .or_else(|| s.strip_prefix('d'))
        .unwrap_or(s);
    let ch: u8 = stripped
        .parse()
        .map_err(|_| anyhow!("invalid channel '{raw}' (examples: 0, D3)"))?;
    if ch >= 32 {
        bail!("channel {ch} out of range (0..31)");
    }
    Ok(ch)
}

/// Parse a channel specification:
/// - `0-3` / `D0-D3` -> `[0, 1, 2, 3]`
/// - `0,1,2,3` / `D0,D2,D5` -> `[0, 1, 2, 3]`
/// - `0-3,8-11` -> `[0, 1, 2, 3, 8, 9, 10, 11]`
/// - single channel `0` or `D0` -> `[0]`
pub fn parse_channels(raw: &str) -> Result<Vec<u8>> {
    let mut channels = Vec::new();
    for part in raw.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        if let Some((a, b)) = part.split_once('-') {
            let start = parse_channel(a)?;
            let end = parse_channel(b)?;
            if start > end {
                bail!("invalid channel range '{part}': start > end");
            }
            for ch in start..=end {
                if !channels.contains(&ch) {
                    channels.push(ch);
                }
            }
        } else {
            let ch = parse_channel(part)?;
            if !channels.contains(&ch) {
                channels.push(ch);
            }
        }
    }
    if channels.is_empty() {
        bail!("channel list cannot be empty");
    }
    channels.sort_unstable();
    Ok(channels)
}

/// Parse comma-separated channel labels like `0=SCLK,1=MOSI,D2=MISO,3=CS`.
pub fn parse_labels(raw: &str, out: &mut BTreeMap<u8, String>) -> Result<()> {
    for part in raw.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (ch_str, name) = part
            .split_once('=')
            .ok_or_else(|| anyhow!("invalid label '{part}'; expected CH=NAME (e.g. 0=SCLK)"))?;
        let ch = parse_channel(ch_str)?;
        let trimmed = name.trim();
        if trimmed.is_empty() {
            bail!("empty label name for channel {ch}");
        }
        out.insert(ch, trimmed.to_string());
    }
    Ok(())
}

/// Parse a time or sample position (`1000` samples, `12.5ms`, `500us`, `1.2s`, `100ns`).
pub fn parse_sample_or_time(raw: &str, sample_rate_hz: u64) -> Result<u64> {
    let s = raw.trim().replace('_', "");
    let lower = s.to_ascii_lowercase();
    let seconds = if let Some(v) = lower.strip_suffix("ns") {
        v.trim().parse::<f64>().ok().map(|x| x * 1e-9)
    } else if let Some(v) = lower.strip_suffix("us") {
        v.trim().parse::<f64>().ok().map(|x| x * 1e-6)
    } else if let Some(v) = lower.strip_suffix("ms") {
        v.trim().parse::<f64>().ok().map(|x| x * 1e-3)
    } else if let Some(v) = lower.strip_suffix('s') {
        v.trim().parse::<f64>().ok()
    } else {
        let idx: u64 = lower
            .parse()
            .map_err(|_| anyhow!("invalid sample/time '{raw}' (examples: 1000, 10ms, 500us)"))?;
        return Ok(idx);
    };
    let secs = seconds.ok_or_else(|| anyhow!("invalid time value '{raw}'"))?;
    if !secs.is_finite() || secs < 0.0 {
        bail!("time must be non-negative, got '{raw}'");
    }
    Ok((secs * sample_rate_hz as f64).round() as u64)
}

/// Parse `key=value` setting for HLA extensions, inferring bool/int/float/string JSON types.
pub fn parse_kv_setting(raw: &str) -> Result<(String, Value)> {
    let (key, val_str) = raw
        .split_once('=')
        .ok_or_else(|| anyhow!("invalid setting '{raw}'; expected KEY=VALUE"))?;
    let key = key.trim();
    if key.is_empty() {
        bail!("setting key cannot be empty");
    }
    let trimmed = val_str.trim();
    let val = if trimmed.eq_ignore_ascii_case("true") {
        Value::Bool(true)
    } else if trimmed.eq_ignore_ascii_case("false") {
        Value::Bool(false)
    } else if let Ok(i) = trimmed.parse::<i64>() {
        Value::from(i)
    } else if let Ok(f) = trimmed.parse::<f64>() {
        if f.is_finite() {
            Value::from(f)
        } else {
            Value::String(trimmed.to_string())
        }
    } else {
        Value::String(trimmed.to_string())
    };
    Ok((key.to_string(), val))
}

pub fn format_hz(hz: u64) -> String {
    if hz >= 1_000_000_000 && hz % 1_000_000 == 0 {
        format!("{:.3} GHz", hz as f64 / 1e9)
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
            + " GHz"
    } else if hz >= 1_000_000 {
        let m = hz as f64 / 1e6;
        if (m - m.round()).abs() < 1e-6 {
            format!("{} MHz", m.round() as u64)
        } else {
            format!("{m:.3} MHz")
        }
    } else if hz >= 1_000 {
        let k = hz as f64 / 1e3;
        if (k - k.round()).abs() < 1e-6 {
            format!("{} kHz", k.round() as u64)
        } else {
            format!("{k:.3} kHz")
        }
    } else {
        format!("{hz} Hz")
    }
}

pub fn format_duration_s(seconds: f64) -> String {
    if seconds >= 1.0 {
        format!("{seconds:.3} s")
    } else if seconds >= 1e-3 {
        format!("{:.3} ms", seconds * 1e3)
    } else if seconds >= 1e-6 {
        format!("{:.3} us", seconds * 1e6)
    } else {
        format!("{:.1} ns", seconds * 1e9)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rates_durations_channels_and_labels() {
        assert_eq!(parse_rate_hz("50M").unwrap(), 50_000_000);
        assert_eq!(parse_rate_hz("25MHz").unwrap(), 25_000_000);
        assert_eq!(parse_rate_hz("500k").unwrap(), 500_000);
        assert_eq!(parse_rate_hz("1000000").unwrap(), 1_000_000);

        assert_eq!(parse_duration_ms("500ms").unwrap(), 500);
        assert_eq!(parse_duration_ms("2s").unwrap(), 2_000);
        assert_eq!(parse_duration_ms("1.5s").unwrap(), 1_500);

        assert_eq!(parse_channels("0-3").unwrap(), vec![0, 1, 2, 3]);
        assert_eq!(parse_channels("D0,D2,D5-D6").unwrap(), vec![0, 2, 5, 6]);

        let mut labels = BTreeMap::new();
        parse_labels("0=SCLK,D1=MOSI,2=MISO,3=CS", &mut labels).unwrap();
        assert_eq!(labels.get(&0).map(String::as_str), Some("SCLK"));
        assert_eq!(labels.get(&1).map(String::as_str), Some("MOSI"));
        assert_eq!(labels.get(&3).map(String::as_str), Some("CS"));

        assert_eq!(parse_sample_or_time("10ms", 50_000_000).unwrap(), 500_000);
        assert_eq!(parse_sample_or_time("1234", 50_000_000).unwrap(), 1234);
    }
}
