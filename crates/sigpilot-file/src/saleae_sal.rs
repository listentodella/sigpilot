use std::{
    collections::BTreeMap,
    fs::File,
    io::{Read, Write},
    path::Path,
};

use chrono::Utc;
use serde_json::{json, Value};
use sigpilot_core::{CaptureMetadata, SparseCaptureData, SparseDigitalChannel};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

use crate::{
    export_channels, validate_archive_budget, validate_compressed_budget,
    validate_sparse_project_capture, FileError, Result, SaleaeSessionMetadata, SigcapFile,
};

const SALEAE_DIGITAL_MAGIC: &[u8; 8] = b"<SALEAE>";
const SALEAE_DIGITAL_HEADER_LEN: usize = 44;

/// Pure-Rust export of a SigPilot `SparseCaptureData` to Saleae Logic 2 `.sal` archive.
///
/// Produces a standard ZIP containing `meta.json` and one `digital-<ch>.bin`
/// (`<SALEAE>` version 0 digital transition stream) per enabled channel.
pub fn export_sal(
    path: impl AsRef<Path>,
    capture: &SparseCaptureData,
    session: &SaleaeSessionMetadata,
) -> Result<()> {
    validate_sparse_project_capture(capture)?;
    let metadata = &capture.metadata;
    let enabled = export_channels(metadata)?;
    if metadata.sample_rate_hz == 0 || metadata.sample_count == 0 {
        return Err(FileError::InvalidCapture);
    }

    let mut channels: Vec<&SparseDigitalChannel> = capture
        .channels
        .iter()
        .filter(|ch| enabled.contains(&ch.channel))
        .collect();
    channels.sort_by_key(|ch| ch.channel);

    let sample_rate_hz = metadata.sample_rate_hz;
    let duration_seconds = metadata.sample_count as f64 / sample_rate_hz as f64;
    let file = File::create(path)?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    let channel_entries: Vec<Value> = channels
        .iter()
        .map(|ch| {
            let label = metadata
                .labels
                .get(usize::from(ch.channel))
                .cloned()
                .unwrap_or_else(|| format!("D{}", ch.channel));
            json!({
                "type": "Digital",
                "index": ch.channel,
                "name": label,
            })
        })
        .collect();

    let name = if session.name.trim().is_empty() {
        metadata.source_device.clone()
    } else {
        session.name.clone()
    };

    let meta_json = json!({
        "version": 2,
        "data": {
            "name": name,
            "notes": session.notes,
            "captureSettings": {
                "bufferSizeMegabytes": 64,
                "captureMode": "Timer",
                "digitalSampleRate": sample_rate_hz,
                "enabledChannels": channel_entries,
            },
            "binData": channels.iter().map(|ch| {
                json!({
                    "type": "Digital",
                    "index": ch.channel,
                    "file": format!("digital-{}.bin", ch.channel),
                })
            }).collect::<Vec<_>>(),
            "analyzers": [],
            "dataTable": {
                "columns": []
            }
        }
    });

    zip.start_file("meta.json", options)?;
    zip.write_all(&serde_json::to_vec_pretty(&meta_json)?)?;

    for ch in channels {
        zip.start_file(format!("digital-{}.bin", ch.channel), options)?;
        let mut payload =
            Vec::with_capacity(SALEAE_DIGITAL_HEADER_LEN + ch.transitions.len() * 8);
        payload.extend_from_slice(SALEAE_DIGITAL_MAGIC);
        payload.extend_from_slice(&0i32.to_le_bytes()); // version = 0
        payload.extend_from_slice(&0i32.to_le_bytes()); // type = 0 (Digital)
        payload.extend_from_slice(&(if ch.initial_high { 1u32 } else { 0u32 }).to_le_bytes());
        payload.extend_from_slice(&0.0f64.to_le_bytes()); // begin_time
        payload.extend_from_slice(&duration_seconds.to_le_bytes()); // end_time
        payload.extend_from_slice(&(ch.transitions.len() as u64).to_le_bytes());
        for &sample in &ch.transitions {
            let t = sample as f64 / sample_rate_hz as f64;
            payload.extend_from_slice(&t.to_le_bytes());
        }
        zip.write_all(&payload)?;
    }

    zip.finish()?;
    Ok(())
}

struct ParsedSalChannel {
    channel: u8,
    initial_high: bool,
    begin_time: f64,
    end_time: f64,
    times: Vec<f64>,
}

/// Pure-Rust import of a Saleae Logic 2 `.sal` archive into SigPilot's unified `SigcapFile`.
pub fn open_sal(path: impl AsRef<Path>) -> Result<SigcapFile> {
    let path = path.as_ref();
    let file = File::open(path)?;
    let mut zip = ZipArchive::new(file)?;
    read_sal_archive(path, &mut zip)
}

/// Bounded variant of [`open_sal`] enforcing compressed/uncompressed archive size limits.
pub fn open_sal_bounded(path: impl AsRef<Path>, max_bytes: u64) -> Result<SigcapFile> {
    let path = path.as_ref();
    let file = File::open(path)?;
    validate_compressed_budget(&file, max_bytes)?;
    let mut zip = ZipArchive::new(file)?;
    validate_archive_budget(&mut zip, max_bytes)?;
    read_sal_archive(path, &mut zip)
}

fn read_sal_archive(path: &Path, zip: &mut ZipArchive<File>) -> Result<SigcapFile> {

    let meta_value: Value = {
        let mut entry = zip
            .by_name("meta.json")
            .map_err(|_| FileError::InvalidSaleae("missing meta.json in .sal archive".into()))?;
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf)?;
        serde_json::from_slice(&buf)?
    };

    let mut digital_entries: Vec<(u8, String)> = Vec::new();
    for i in 0..zip.len() {
        let entry = zip.by_index(i)?;
        let name = entry.name().to_string();
        if let Some(rest) = name.strip_prefix("digital-") {
            if let Some(num_str) = rest.strip_suffix(".bin") {
                if let Ok(ch) = num_str.parse::<u8>() {
                    if ch < 32 {
                        digital_entries.push((ch, name));
                    }
                }
            }
        }
    }
    digital_entries.sort_by_key(|(ch, _)| *ch);
    if digital_entries.is_empty() {
        return Err(FileError::InvalidSaleae(
            "no digital-<n>.bin streams found in .sal archive".into(),
        ));
    }

    let mut parsed_channels = Vec::with_capacity(digital_entries.len());
    for (ch, entry_name) in digital_entries {
        let mut entry = zip.by_name(&entry_name)?;
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes)?;
        parsed_channels.push(parse_sal_digital_bytes(&entry_name, ch, &bytes)?);
    }

    let min_begin = parsed_channels
        .iter()
        .map(|c| c.begin_time)
        .fold(f64::INFINITY, f64::min);
    let max_end = parsed_channels
        .iter()
        .map(|c| c.end_time)
        .fold(f64::NEG_INFINITY, f64::max);
    let duration_seconds = max_end - min_begin;
    if !duration_seconds.is_finite() || duration_seconds <= 0.0 {
        return Err(FileError::InvalidSaleae(
            ".sal capture duration is non-positive".into(),
        ));
    }

    let sample_rate_hz = extract_sal_sample_rate(&meta_value)
        .or_else(|| infer_sal_sample_rate(&parsed_channels))
        .ok_or_else(|| {
            FileError::InvalidSaleae("could not determine digitalSampleRate from .sal".into())
        })?;
    let sample_count = (duration_seconds * sample_rate_hz as f64).round().max(1.0) as u64;

    let mut sparse_channels = Vec::with_capacity(parsed_channels.len());
    for parsed in parsed_channels {
        let mut transitions = Vec::with_capacity(parsed.times.len());
        let mut initial_high = parsed.initial_high;
        for t in parsed.times {
            let rel = (t - min_begin).clamp(0.0, duration_seconds);
            let sample = (rel * sample_rate_hz as f64).round() as u64;
            if sample == 0 {
                // Transition right at t=0 flips the initial state instead of producing a 0-index edge.
                initial_high = !initial_high;
                continue;
            }
            if sample >= sample_count {
                continue;
            }
            if transitions.last().copied() == Some(sample) {
                // Two opposite edges rounded onto the same sample cancel out.
                transitions.pop();
            } else {
                transitions.push(sample);
            }
        }
        sparse_channels.push(SparseDigitalChannel {
            channel: parsed.channel,
            initial_high,
            transitions,
        });
    }

    let max_ch = sparse_channels
        .iter()
        .map(|c| c.channel)
        .max()
        .unwrap_or(0);
    let channel_count = max_ch + 1;
    let unitsize = match channel_count {
        1..=8 => 1,
        9..=16 => 2,
        17..=32 => 4,
        _ => return Err(FileError::InvalidCapture),
    };
    let label_map = extract_sal_labels(&meta_value);
    let labels = (0..channel_count)
        .map(|ch| {
            label_map
                .get(&ch)
                .cloned()
                .unwrap_or_else(|| format!("D{ch}"))
        })
        .collect::<Vec<_>>();
    let enabled_channels = sparse_channels.iter().map(|c| c.channel).collect();
    let source_name = meta_value
        .pointer("/data/name")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| {
            path.file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("import.sal")
                .to_string()
        });

    let metadata = CaptureMetadata {
        version: 1,
        source_device: format!("Saleae {source_name}"),
        sample_rate_hz,
        channel_count,
        enabled_channels,
        unitsize,
        sample_count,
        captured_at: Utc::now(),
        labels,
        trigger: None,
    };

    let session = SaleaeSessionMetadata {
        name: source_name,
        notes: meta_value
            .pointer("/data/notes")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        ..Default::default()
    };

    let capture = SparseCaptureData {
        metadata,
        channels: sparse_channels,
    };
    validate_sparse_project_capture(&capture)?;
    Ok(SigcapFile { capture, session })
}

fn parse_sal_digital_bytes(name: &str, channel: u8, bytes: &[u8]) -> Result<ParsedSalChannel> {
    if bytes.len() < SALEAE_DIGITAL_HEADER_LEN {
        return Err(FileError::InvalidSaleae(format!(
            "{name} is truncated ({} bytes)",
            bytes.len()
        )));
    }
    if &bytes[..8] != SALEAE_DIGITAL_MAGIC {
        return Err(FileError::InvalidSaleae(format!(
            "{name} missing <SALEAE> magic header"
        )));
    }
    let version = i32::from_le_bytes(bytes[8..12].try_into().expect("4B"));
    let stream_type = i32::from_le_bytes(bytes[12..16].try_into().expect("4B"));
    if version != 0 || stream_type != 0 {
        return Err(FileError::InvalidSaleae(format!(
            "{name} unsupported digital stream version={version} type={stream_type}"
        )));
    }
    let initial_high = u32::from_le_bytes(bytes[16..20].try_into().expect("4B")) != 0;
    let begin_time = f64::from_le_bytes(bytes[20..28].try_into().expect("8B"));
    let end_time = f64::from_le_bytes(bytes[28..36].try_into().expect("8B"));
    let num_transitions = u64::from_le_bytes(bytes[36..44].try_into().expect("8B"));

    if !begin_time.is_finite() || !end_time.is_finite() || end_time < begin_time {
        return Err(FileError::InvalidSaleae(format!(
            "{name} has invalid begin/end timestamps"
        )));
    }
    let expected_len = SALEAE_DIGITAL_HEADER_LEN
        .checked_add(
            usize::try_from(num_transitions)
                .ok()
                .and_then(|n| n.checked_mul(8))
                .ok_or_else(|| FileError::InvalidSaleae(format!("{name} transition count overflow")))?,
        )
        .ok_or_else(|| FileError::InvalidSaleae(format!("{name} payload size overflow")))?;
    if bytes.len() != expected_len {
        return Err(FileError::InvalidSaleae(format!(
            "{name} length {} does not match header transition count {num_transitions}",
            bytes.len()
        )));
    }

    let mut times = Vec::with_capacity(num_transitions as usize);
    for chunk in bytes[SALEAE_DIGITAL_HEADER_LEN..].chunks_exact(8) {
        let t = f64::from_le_bytes(chunk.try_into().expect("8B"));
        if !t.is_finite() {
            return Err(FileError::InvalidSaleae(format!(
                "{name} contains non-finite transition timestamp"
            )));
        }
        times.push(t);
    }

    Ok(ParsedSalChannel {
        channel,
        initial_high,
        begin_time,
        end_time,
        times,
    })
}

fn extract_sal_sample_rate(meta: &Value) -> Option<u64> {
    let pointers = [
        "/data/captureSettings/digitalSampleRate",
        "/data/captureSettings/sampleRate/digital",
        "/data/digitalSampleRate",
        "/data/captureSettings/sampleRate",
    ];
    for ptr in pointers {
        if let Some(val) = meta.pointer(ptr) {
            if let Some(rate) = val.as_u64().filter(|&r| r > 0) {
                return Some(rate);
            }
            if let Some(rate) = val.as_f64().filter(|r| r.is_finite() && *r > 0.0) {
                return Some(rate.round() as u64);
            }
        }
    }
    None
}

fn infer_sal_sample_rate(channels: &[ParsedSalChannel]) -> Option<u64> {
    let mut min_dt = f64::INFINITY;
    for ch in channels {
        for pair in ch.times.windows(2) {
            let dt = pair[1] - pair[0];
            if dt > 1e-12 && dt < min_dt {
                min_dt = dt;
            }
        }
    }
    if min_dt.is_finite() && min_dt > 0.0 {
        Some((1.0 / min_dt).round().max(1.0) as u64)
    } else {
        Some(1_000_000)
    }
}

fn extract_sal_labels(meta: &Value) -> BTreeMap<u8, String> {
    let mut labels = BTreeMap::new();
    let arrays = [
        meta.pointer("/data/captureSettings/enabledChannels"),
        meta.pointer("/data/renderViewState/channels"),
        meta.pointer("/data/channels"),
    ];
    for arr in arrays.into_iter().flatten().filter_map(Value::as_array) {
        for item in arr {
            let is_digital = item
                .get("type")
                .and_then(Value::as_str)
                .map(|t| t.eq_ignore_ascii_case("digital"))
                .unwrap_or(true);
            if !is_digital {
                continue;
            }
            let idx = item
                .get("index")
                .or_else(|| item.get("channel"))
                .and_then(Value::as_u64)
                .and_then(|v| u8::try_from(v).ok());
            let name = item
                .get("name")
                .or_else(|| item.get("label"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            if let (Some(idx), Some(name)) = (idx, name) {
                labels.entry(idx).or_insert_with(|| name.to_string());
            }
        }
    }
    labels
}
