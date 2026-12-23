use std::{
    collections::{BTreeMap, HashMap},
    fs::File,
    io::{BufRead, BufReader, Read},
    path::Path,
};

use chrono::Utc;
use sigpilot_core::{CaptureMetadata, SparseCaptureData, SparseDigitalChannel};
use zip::ZipArchive;

use crate::{
    read_archive_entry, validate_archive_budget, validate_compressed_budget, FileError, Result,
    SaleaeSessionMetadata, SigcapFile,
};

const MAX_IMPORT_CHANNELS: usize = 64;
const DEFAULT_VCD_FALLBACK_RATE_HZ: u64 = 1_000_000;
const MAX_VCD_INFERRED_RATE_HZ: u64 = 1_000_000_000;

/// Open a PulseView / sigrok `.sr` ZIP capture directly into a sparse `SigcapFile`.
pub fn open_sr(path: impl AsRef<Path>) -> Result<SigcapFile> {
    let file = File::open(path)?;
    let mut zip = ZipArchive::new(file)?;
    read_sr_archive(&mut zip, None)
}

/// Bounded variant of [`open_sr`] enforcing compressed/uncompressed archive size limits.
pub fn open_sr_bounded(path: impl AsRef<Path>, max_bytes: u64) -> Result<SigcapFile> {
    let file = File::open(path)?;
    validate_compressed_budget(&file, max_bytes)?;
    let mut zip = ZipArchive::new(file)?;
    validate_archive_budget(&mut zip, max_bytes)?;
    read_sr_archive(&mut zip, Some(max_bytes))
}

#[derive(Debug)]
struct SrMetadata {
    capturefile: String,
    sample_rate_hz: u64,
    total_probes: usize,
    unitsize: usize,
    probes: BTreeMap<usize, String>,
}

fn parse_sr_metadata(text: &str) -> Result<SrMetadata> {
    let mut in_device = false;
    let mut found_device = false;
    let mut capturefile = "logic-1".to_string();
    let mut sample_rate_hz: Option<u64> = None;
    let mut total_probes: Option<usize> = None;
    let mut unitsize: Option<usize> = None;
    let mut probes: BTreeMap<usize, String> = BTreeMap::new();

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let section = line[1..line.len() - 1].trim().to_ascii_lowercase();
            if section.starts_with("device ") && !found_device {
                in_device = true;
                found_device = true;
            } else {
                in_device = false;
            }
            continue;
        }
        if !in_device {
            continue;
        }
        let Some((key_raw, val_raw)) = line.split_once('=') else {
            continue;
        };
        let key = key_raw.trim().to_ascii_lowercase();
        let val = val_raw.trim();
        match key.as_str() {
            "capturefile" if !val.is_empty() => capturefile = val.to_string(),
            "samplerate" => {
                sample_rate_hz = parse_sr_samplerate(val);
            }
            "total probes" => {
                total_probes = val.parse::<usize>().ok();
            }
            "unitsize" => {
                unitsize = val.parse::<usize>().ok();
            }
            _ if key.starts_with("probe") => {
                if let Ok(index_1based) = key["probe".len()..].trim().parse::<usize>() {
                    if index_1based >= 1 && index_1based <= MAX_IMPORT_CHANNELS {
                        probes.insert(index_1based - 1, val.to_string());
                    }
                }
            }
            _ => {}
        }
    }

    let max_probe_idx = probes.keys().copied().max().map(|i| i + 1).unwrap_or(0);
    let total_probes = total_probes
        .unwrap_or(max_probe_idx)
        .max(max_probe_idx)
        .min(MAX_IMPORT_CHANNELS);
    if total_probes == 0 {
        return Err(FileError::InvalidCapture);
    }

    let unitsize = unitsize.unwrap_or_else(|| {
        if total_probes <= 8 {
            1
        } else if total_probes <= 16 {
            2
        } else if total_probes <= 32 {
            4
        } else {
            8
        }
    });
    if !matches!(unitsize, 1 | 2 | 4 | 8) {
        return Err(FileError::InvalidCapture);
    }

    let sample_rate_hz = sample_rate_hz.filter(|&r| r > 0).unwrap_or(DEFAULT_VCD_FALLBACK_RATE_HZ);

    Ok(SrMetadata {
        capturefile,
        sample_rate_hz,
        total_probes,
        unitsize,
        probes,
    })
}

fn parse_sr_samplerate(raw: &str) -> Option<u64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(hz) = trimmed.parse::<u64>() {
        return Some(hz);
    }
    let mut parts = trimmed.split_whitespace();
    let num_part = parts.next()?;
    let unit_part = parts.next().unwrap_or("");
    let (num_str, unit_str) = if unit_part.is_empty() {
        let split_at = num_part
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(num_part.len());
        (&num_part[..split_at], &num_part[split_at..])
    } else {
        (num_part, unit_part)
    };
    let value: f64 = num_str.parse().ok()?;
    if !value.is_finite() || value <= 0.0 {
        return None;
    }
    let multiplier = match unit_str.trim().to_ascii_lowercase().as_str() {
        "" | "hz" => 1.0,
        "khz" => 1_000.0,
        "mhz" => 1_000_000.0,
        "ghz" => 1_000_000_000.0,
        _ => return None,
    };
    let hz = (value * multiplier).round();
    if !hz.is_finite() || hz < 1.0 || hz > u64::MAX as f64 {
        return None;
    }
    Some(hz as u64)
}

fn read_sr_archive(zip: &mut ZipArchive<File>, max_bytes: Option<u64>) -> Result<SigcapFile> {
    let metadata_bytes = read_archive_entry(zip, "metadata", 256 * 1024)?;
    let metadata_text = std::str::from_utf8(&metadata_bytes).map_err(|_| FileError::InvalidCapture)?;
    let sr_meta = parse_sr_metadata(metadata_text)?;

    let prefix_dash = format!("{}-", sr_meta.capturefile);
    let mut chunk_entries: Vec<(u64, String)> = Vec::new();
    let mut exact_entry: Option<String> = None;

    for idx in 0..zip.len() {
        let entry = zip.by_index(idx)?;
        let name = entry.name().to_string();
        if name == sr_meta.capturefile {
            exact_entry = Some(name);
        } else if let Some(suffix) = name.strip_prefix(&prefix_dash) {
            if let Ok(chunk_num) = suffix.parse::<u64>() {
                chunk_entries.push((chunk_num, name));
            }
        }
    }
    chunk_entries.sort_by_key(|(num, _)| *num);

    let ordered_entries: Vec<String> = if let Some(exact) = exact_entry {
        vec![exact]
    } else if !chunk_entries.is_empty() {
        chunk_entries.into_iter().map(|(_, name)| name).collect()
    } else {
        return Err(FileError::InvalidCapture);
    };

    let channel_count = sr_meta.total_probes as u8;
    let enabled_channels: Vec<u8> = if sr_meta.probes.is_empty() {
        (0..channel_count).collect()
    } else {
        sr_meta.probes.keys().map(|&idx| idx as u8).collect()
    };

    let mut labels: Vec<String> = (0..channel_count).map(|i| format!("D{i}")).collect();
    for (&idx, label) in &sr_meta.probes {
        if idx < labels.len() && !label.is_empty() {
            labels[idx] = label.clone();
        }
    }

    let enabled_count = enabled_channels.len();
    let mut initial_high = vec![false; enabled_count];
    let mut prev_high = vec![false; enabled_count];
    let mut transitions: Vec<Vec<u64>> = vec![Vec::new(); enabled_count];

    let unitsize = sr_meta.unitsize;
    let mut sample_index: u64 = 0;
    let mut total_read_bytes: u64 = 0;
    let mut buf = vec![0u8; 64 * 1024];
    let mut carry = Vec::with_capacity(unitsize);

    for entry_name in &ordered_entries {
        let mut entry = zip.by_name(entry_name)?;
        loop {
            let n = entry.read(&mut buf)?;
            if n == 0 {
                break;
            }
            total_read_bytes = total_read_bytes
                .checked_add(n as u64)
                .ok_or(FileError::ImportBudgetExceeded)?;
            if let Some(limit) = max_bytes {
                if total_read_bytes > limit {
                    return Err(FileError::ImportBudgetExceeded);
                }
            }

            let mut slice = &buf[..n];
            if !carry.is_empty() {
                let needed = unitsize - carry.len();
                let take = needed.min(slice.len());
                carry.extend_from_slice(&slice[..take]);
                slice = &slice[take..];
                if carry.len() == unitsize {
                    let word = decode_le_word(&carry, unitsize);
                    process_sr_word(
                        word,
                        sample_index,
                        &enabled_channels,
                        &mut initial_high,
                        &mut prev_high,
                        &mut transitions,
                    );
                    sample_index += 1;
                    carry.clear();
                }
            }

            let aligned_len = (slice.len() / unitsize) * unitsize;
            for chunk in slice[..aligned_len].chunks_exact(unitsize) {
                let word = decode_le_word(chunk, unitsize);
                process_sr_word(
                    word,
                    sample_index,
                    &enabled_channels,
                    &mut initial_high,
                    &mut prev_high,
                    &mut transitions,
                );
                sample_index += 1;
            }
            if aligned_len < slice.len() {
                carry.extend_from_slice(&slice[aligned_len..]);
            }
        }
    }

    if sample_index == 0 {
        return Err(FileError::InvalidCapture);
    }

    let sparse_channels: Vec<SparseDigitalChannel> = enabled_channels
        .iter()
        .enumerate()
        .map(|(i, &channel)| SparseDigitalChannel {
            channel,
            initial_high: initial_high[i],
            transitions: std::mem::take(&mut transitions[i]),
        })
        .collect();

    let stored_unitsize = match sr_meta.unitsize {
        1 => 1,
        2 => 2,
        4 => 4,
        _ => 4,
    };

    let metadata = CaptureMetadata {
        version: 1,
        captured_at: Utc::now(),
        source_device: "Sigrok (.sr)".to_string(),
        sample_rate_hz: sr_meta.sample_rate_hz,
        channel_count,
        enabled_channels,
        labels,
        sample_count: sample_index,
        unitsize: stored_unitsize,
        trigger: None,
    };

    Ok(SigcapFile {
        capture: SparseCaptureData {
            metadata,
            channels: sparse_channels,
        },
        session: SaleaeSessionMetadata::default(),
    })
}

#[inline]
fn decode_le_word(bytes: &[u8], unitsize: usize) -> u64 {
    match unitsize {
        1 => u64::from(bytes[0]),
        2 => u64::from(u16::from_le_bytes([bytes[0], bytes[1]])),
        4 => u64::from(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
        8 => u64::from_le_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]),
        _ => 0,
    }
}

#[inline]
fn process_sr_word(
    word: u64,
    sample_index: u64,
    enabled_channels: &[u8],
    initial_high: &mut [bool],
    prev_high: &mut [bool],
    transitions: &mut [Vec<u64>],
) {
    if sample_index == 0 {
        for (i, &ch) in enabled_channels.iter().enumerate() {
            let high = ((word >> ch) & 1) != 0;
            initial_high[i] = high;
            prev_high[i] = high;
        }
        return;
    }
    for (i, &ch) in enabled_channels.iter().enumerate() {
        let high = ((word >> ch) & 1) != 0;
        if high != prev_high[i] {
            transitions[i].push(sample_index);
            prev_high[i] = high;
        }
    }
}

/// Open an IEEE-1364 digital `.vcd` (Value Change Dump) capture directly into a sparse `SigcapFile`.
pub fn open_vcd(path: impl AsRef<Path>) -> Result<SigcapFile> {
    let file = File::open(path)?;
    read_vcd_reader(BufReader::new(file), None)
}

/// Bounded variant of [`open_vcd`] enforcing input file size limits before parsing.
pub fn open_vcd_bounded(path: impl AsRef<Path>, max_bytes: u64) -> Result<SigcapFile> {
    let file = File::open(path)?;
    if file.metadata()?.len() > max_bytes {
        return Err(FileError::ImportBudgetExceeded);
    }
    read_vcd_reader(BufReader::new(file), Some(max_bytes))
}

/// Quick header check used by `open_any_capture` for extension-less `.vcd` files.
pub(crate) fn looks_like_vcd(path: &Path) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut probe = [0u8; 4096];
    let Ok(n) = file.read(&mut probe) else {
        return false;
    };
    let Ok(text) = std::str::from_utf8(&probe[..n]) else {
        return false;
    };
    text.contains("$enddefinitions")
        || text.contains("$timescale")
        || (text.contains("$var") && text.contains("$end"))
}

struct VcdVar {
    label: String,
    initial_high: bool,
    current_high: bool,
    has_initial: bool,
    /// `(timestamp_ticks, new_high)` pairs for timestamps > 0 (or after initial state).
    events: Vec<(u128, bool)>,
}

fn read_vcd_reader<R: BufRead>(mut reader: R, max_bytes: Option<u64>) -> Result<SigcapFile> {
    let mut header_tokens: Vec<String> = Vec::new();
    let mut bytes_read: u64 = 0;
    let mut line = String::new();
    let mut found_enddefinitions = false;

    // Phase 1: read header up to `$enddefinitions ... $end`.
    while !found_enddefinitions {
        line.clear();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            break;
        }
        bytes_read = bytes_read
            .checked_add(n as u64)
            .ok_or(FileError::ImportBudgetExceeded)?;
        if let Some(limit) = max_bytes {
            if bytes_read > limit {
                return Err(FileError::ImportBudgetExceeded);
            }
        }
        for tok in line.split_whitespace() {
            header_tokens.push(tok.to_string());
            if header_tokens.len() >= 2
                && header_tokens[header_tokens.len() - 2] == "$enddefinitions"
                && tok == "$end"
            {
                found_enddefinitions = true;
                break;
            }
        }
    }

    if !found_enddefinitions {
        return Err(FileError::InvalidCapture);
    }

    let mut timescale_fs: u128 = 1_000_000; // default 1 ns = 1_000_000 fs
    let mut vars: Vec<VcdVar> = Vec::new();
    let mut id_to_var_indices: HashMap<String, Vec<usize>> = HashMap::new();

    let mut idx = 0usize;
    while idx < header_tokens.len() {
        match header_tokens[idx].as_str() {
            "$timescale" => {
                idx += 1;
                let mut parts = Vec::new();
                while idx < header_tokens.len() && header_tokens[idx] != "$end" {
                    parts.push(header_tokens[idx].as_str());
                    idx += 1;
                }
                if let Some(fs) = parse_vcd_timescale_fs(&parts.join(" ")) {
                    timescale_fs = fs;
                }
            }
            "$var" => {
                // $var <type> <size> <id> <reference> [bit-select] $end
                idx += 1;
                let mut parts = Vec::new();
                while idx < header_tokens.len() && header_tokens[idx] != "$end" {
                    parts.push(header_tokens[idx].as_str());
                    idx += 1;
                }
                if parts.len() >= 4 {
                    let width: usize = parts[1].parse().unwrap_or(0);
                    let id = parts[2].to_string();
                    let label = parts[3].to_string();
                    if width == 1 && vars.len() < MAX_IMPORT_CHANNELS {
                        let var_index = vars.len();
                        vars.push(VcdVar {
                            label,
                            initial_high: false,
                            current_high: false,
                            has_initial: false,
                            events: Vec::new(),
                        });
                        id_to_var_indices.entry(id).or_default().push(var_index);
                    }
                }
            }
            _ => {}
        }
        idx += 1;
    }

    if vars.is_empty() {
        return Err(FileError::InvalidCapture);
    }

    // Phase 2: stream value change body.
    let mut current_time: u128 = 0;
    let mut max_time: u128 = 0;
    let mut seen_timestamp = false;
    let mut in_comment = false;

    loop {
        line.clear();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            break;
        }
        bytes_read = bytes_read
            .checked_add(n as u64)
            .ok_or(FileError::ImportBudgetExceeded)?;
        if let Some(limit) = max_bytes {
            if bytes_read > limit {
                return Err(FileError::ImportBudgetExceeded);
            }
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let mut iter = trimmed.split_whitespace();
        while let Some(tok) = iter.next() {
            if in_comment {
                if tok == "$end" {
                    in_comment = false;
                }
                continue;
            }
            if tok == "$comment" {
                in_comment = true;
                continue;
            }
            if tok.starts_with('$') {
                // $dumpvars, $dumpon, $dumpoff, $dumpall, $end
                continue;
            }
            if let Some(ts_str) = tok.strip_prefix('#') {
                if let Ok(ts) = ts_str.parse::<u128>() {
                    current_time = ts;
                    seen_timestamp = true;
                    if ts > max_time {
                        max_time = ts;
                    }
                }
                continue;
            }
            let first = tok.as_bytes()[0];
            if matches!(first, b'b' | b'B' | b'r' | b'R') {
                // Multi-bit vector or real value: consume following identifier token too.
                let _ = iter.next();
                continue;
            }
            if matches!(first, b'0' | b'1' | b'x' | b'X' | b'z' | b'Z' | b'h' | b'H' | b'l' | b'L') {
                let high = matches!(first, b'1' | b'h' | b'H');
                let id = &tok[1..];
                if let Some(indices) = id_to_var_indices.get(id) {
                    for &var_idx in indices {
                        let var = &mut vars[var_idx];
                        if !seen_timestamp || current_time == 0 {
                            var.initial_high = high;
                            var.current_high = high;
                            var.has_initial = true;
                        } else if !var.has_initial {
                            var.has_initial = true;
                            if high != var.current_high {
                                var.events.push((current_time, high));
                                var.current_high = high;
                            }
                        } else if high != var.current_high {
                            // If multiple updates occur at the same timestamp, coalesce cleanly.
                            if let Some(last) = var.events.last_mut() {
                                if last.0 == current_time {
                                    last.1 = high;
                                    var.current_high = high;
                                    continue;
                                }
                            }
                            var.events.push((current_time, high));
                            var.current_high = high;
                        }
                    }
                }
            }
        }
    }

    // Remove redundant no-op coalesced events if any.
    for var in &mut vars {
        let mut state = var.initial_high;
        var.events.retain(|&(_, high)| {
            if high == state {
                false
            } else {
                state = high;
                true
            }
        });
    }

    // Infer minimal clean sample rate (Hz) from timescale + GCD of event timestamps.
    let mut tick_gcd: u128 = 0;
    for var in &vars {
        for &(ts, _) in &var.events {
            if ts > 0 {
                tick_gcd = gcd_u128(tick_gcd, ts);
            }
        }
    }
    if max_time > 0 && tick_gcd > 0 {
        tick_gcd = gcd_u128(tick_gcd, max_time);
    }

    const FS_PER_SECOND: u128 = 1_000_000_000_000_000;
    let sample_rate_hz: u64 = if tick_gcd > 0 {
        let step_fs = tick_gcd.saturating_mul(timescale_fs).max(1);
        let ideal_hz = FS_PER_SECOND / step_fs;
        if ideal_hz == 0 {
            1
        } else {
            (ideal_hz.min(u128::from(MAX_VCD_INFERRED_RATE_HZ))) as u64
        }
    } else if max_time > 0 {
        // No transitions, only duration: pick a rate so duration is faithfully represented.
        let total_fs = max_time.saturating_mul(timescale_fs).max(1);
        let rate_for_1k = (1_000u128.saturating_mul(FS_PER_SECOND) / total_fs)
            .clamp(1, u128::from(DEFAULT_VCD_FALLBACK_RATE_HZ));
        rate_for_1k as u64
    } else {
        DEFAULT_VCD_FALLBACK_RATE_HZ
    };

    let ticks_to_sample = |ticks: u128| -> u64 {
        let time_fs = ticks.saturating_mul(timescale_fs);
        // Round to nearest sample index on sample_rate_hz grid: (time_fs * rate + FS/2) / FS
        let numer = time_fs
            .saturating_mul(u128::from(sample_rate_hz))
            .saturating_add(FS_PER_SECOND / 2);
        (numer / FS_PER_SECOND).min(u128::from(u64::MAX - 2)) as u64
    };

    let mut max_sample_index: u64 = ticks_to_sample(max_time);
    let mut sparse_channels: Vec<SparseDigitalChannel> = Vec::with_capacity(vars.len());

    for (ch_idx, var) in vars.iter().enumerate() {
        let mut transitions = Vec::with_capacity(var.events.len());
        let mut state = var.initial_high;
        for &(ts, target_high) in &var.events {
            let mut sample = ticks_to_sample(ts);
            if sample == 0 {
                // Quantized to sample 0: fold into initial state if no prior transition.
                if transitions.is_empty() {
                    state = target_high;
                    continue;
                }
                sample = 1;
            }
            if let Some(&prev) = transitions.last() {
                if sample <= prev {
                    sample = prev.saturating_add(1);
                }
            }
            if target_high != state {
                transitions.push(sample);
                state = target_high;
                if sample > max_sample_index {
                    max_sample_index = sample;
                }
            }
        }
        let initial_high = if transitions.is_empty() {
            state
        } else {
            // Recompute exact initial_high from final state and transition parity.
            if transitions.len() % 2 == 0 {
                state
            } else {
                !state
            }
        };
        sparse_channels.push(SparseDigitalChannel {
            channel: ch_idx as u8,
            initial_high,
            transitions,
        });
    }

    let sample_count = max_sample_index.saturating_add(1).max(2);
    let channel_count = sparse_channels.len() as u8;
    let enabled_channels: Vec<u8> = (0..channel_count).collect();
    let labels: Vec<String> = vars.into_iter().map(|v| v.label).collect();
    let unitsize = if channel_count <= 8 {
        1
    } else if channel_count <= 16 {
        2
    } else {
        4
    };

    let metadata = CaptureMetadata {
        version: 1,
        captured_at: Utc::now(),
        source_device: "VCD (.vcd)".to_string(),
        sample_rate_hz,
        channel_count,
        enabled_channels,
        labels,
        sample_count,
        unitsize,
        trigger: None,
    };

    Ok(SigcapFile {
        capture: SparseCaptureData {
            metadata,
            channels: sparse_channels,
        },
        session: SaleaeSessionMetadata::default(),
    })
}

fn parse_vcd_timescale_fs(raw: &str) -> Option<u128> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let split_at = trimmed
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(trimmed.len());
    let num: u128 = trimmed[..split_at].trim().parse().ok()?;
    let unit = trimmed[split_at..].trim().to_ascii_lowercase();
    let unit_fs: u128 = match unit.as_str() {
        "fs" => 1,
        "ps" => 1_000,
        "ns" => 1_000_000,
        "us" => 1_000_000_000,
        "ms" => 1_000_000_000_000,
        "s" => 1_000_000_000_000_000,
        _ => return None,
    };
    num.checked_mul(unit_fs).filter(|&v| v > 0)
}

fn gcd_u128(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{export_sr_sparse, export_vcd_sparse, open_any_capture};
    use std::io::Write;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

    static TEST_SEQ: AtomicU64 = AtomicU64::new(1);

    fn temp_test_path(filename: &str) -> PathBuf {
        let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("sigpilot-sr-vcd-{}-{seq}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(filename)
    }

    fn sample_sparse_capture() -> SparseCaptureData {
        SparseCaptureData {
            metadata: CaptureMetadata {
                version: 1,
                captured_at: Utc::now(),
                source_device: "Test Analyzer".to_string(),
                sample_rate_hz: 10_000_000,
                channel_count: 4,
                enabled_channels: vec![0, 2],
                labels: vec![
                    "SCLK".to_string(),
                    "D1".to_string(),
                    "MOSI".to_string(),
                    "D3".to_string(),
                ],
                sample_count: 100,
                unitsize: 1,
                trigger: None,
            },
            channels: vec![
                SparseDigitalChannel {
                    channel: 0,
                    initial_high: false,
                    transitions: vec![10, 20, 30, 40, 50],
                },
                SparseDigitalChannel {
                    channel: 2,
                    initial_high: true,
                    transitions: vec![15, 35, 70],
                },
            ],
        }
    }

    #[test]
    fn roundtrip_sr_sparse_preserves_channels_labels_and_transitions() {
        let path = temp_test_path("roundtrip.sr");
        let original = sample_sparse_capture();
        export_sr_sparse(&path, &original).unwrap();

        let reopened = open_any_capture(&path).unwrap();
        assert_eq!(reopened.capture.metadata.sample_rate_hz, 10_000_000);
        assert_eq!(reopened.capture.metadata.sample_count, 100);
        assert_eq!(reopened.capture.metadata.enabled_channels, vec![0, 2]);
        assert_eq!(reopened.capture.metadata.labels[0], "SCLK");
        assert_eq!(reopened.capture.metadata.labels[2], "MOSI");
        assert_eq!(reopened.capture.channels.len(), 2);
        assert_eq!(reopened.capture.channels[0].initial_high, false);
        assert_eq!(reopened.capture.channels[0].transitions, vec![10, 20, 30, 40, 50]);
        assert_eq!(reopened.capture.channels[1].channel, 2);
        assert_eq!(reopened.capture.channels[1].initial_high, true);
        assert_eq!(reopened.capture.channels[1].transitions, vec![15, 35, 70]);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn open_sr_handles_chunked_logic_files_and_human_samplerate() {
        let path = temp_test_path("chunked.sr");
        let file = File::create(&path).unwrap();
        let mut zip = ZipWriter::new(file);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file("version", opts).unwrap();
        zip.write_all(b"2").unwrap();
        zip.start_file("metadata", opts).unwrap();
        zip.write_all(
            b"[global]\nsigrok version=0.5.2\n\n[device 1]\ncapturefile=logic-1\ntotal probes=2\nsamplerate=25 MHz\nunitsize=1\nprobe1=SDA\nprobe2=SCL\n",
        )
        .unwrap();
        zip.start_file("logic-1-1", opts).unwrap();
        zip.write_all(&[0b00, 0b01, 0b11]).unwrap();
        zip.start_file("logic-1-2", opts).unwrap();
        zip.write_all(&[0b10, 0b00]).unwrap();
        zip.finish().unwrap();

        let opened = open_sr(&path).unwrap();
        assert_eq!(opened.capture.metadata.sample_rate_hz, 25_000_000);
        assert_eq!(opened.capture.metadata.sample_count, 5);
        assert_eq!(opened.capture.metadata.labels, vec!["SDA", "SCL"]);
        assert_eq!(opened.capture.channels[0].transitions, vec![1, 3]);
        assert_eq!(opened.capture.channels[1].transitions, vec![2, 4]);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn roundtrip_vcd_sparse_preserves_edges_and_labels() {
        let path = temp_test_path("roundtrip.vcd");
        let original = sample_sparse_capture();
        export_vcd_sparse(&path, &original).unwrap();

        let reopened = open_any_capture(&path).unwrap();
        assert_eq!(reopened.capture.metadata.labels, vec!["SCLK", "MOSI"]);
        assert_eq!(reopened.capture.channels.len(), 2);
        // Check that transition timestamps in seconds match identically.
        let orig_times_0: Vec<f64> = original.channels[0]
            .transitions
            .iter()
            .map(|&s| s as f64 / original.metadata.sample_rate_hz as f64)
            .collect();
        let new_times_0: Vec<f64> = reopened.capture.channels[0]
            .transitions
            .iter()
            .map(|&s| s as f64 / reopened.capture.metadata.sample_rate_hz as f64)
            .collect();
        assert_eq!(orig_times_0.len(), new_times_0.len());
        for (a, b) in orig_times_0.iter().zip(new_times_0.iter()) {
            assert!((a - b).abs() < 1e-12, "mismatch {a} vs {b}");
        }
        assert_eq!(reopened.capture.channels[0].initial_high, false);
        assert_eq!(reopened.capture.channels[1].initial_high, true);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn open_vcd_parses_dumpvars_and_skips_multibit_vectors() {
        let path = temp_test_path("external.vcd");
        std::fs::write(
            &path,
            "$timescale 100 ns $end\n\
             $scope module top $end\n\
             $var wire 1 ! clk $end\n\
             $var wire 8 \" bus $end\n\
             $var wire 1 # cs_n $end\n\
             $upscope $end\n\
             $enddefinitions $end\n\
             $dumpvars\n\
             0!\n\
             b00000000 \"\n\
             1#\n\
             $end\n\
             #5\n\
             1!\n\
             0#\n\
             #10\n\
             0!\n\
             #20\n\
             1#\n",
        )
        .unwrap();

        let opened = open_vcd(&path).unwrap();
        assert_eq!(opened.capture.metadata.labels, vec!["clk", "cs_n"]);
        assert_eq!(opened.capture.metadata.sample_rate_hz, 2_000_000);
        assert_eq!(opened.capture.channels[0].initial_high, false);
        assert_eq!(opened.capture.channels[0].transitions, vec![1, 2]);
        assert_eq!(opened.capture.channels[1].initial_high, true);
        assert_eq!(opened.capture.channels[1].transitions, vec![1, 4]);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
