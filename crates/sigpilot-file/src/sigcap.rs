use std::{
    cmp::Reverse,
    collections::BinaryHeap,
    fs::File,
    io::{BufWriter, Read, Write},
    path::Path,
};

use serde::{Deserialize, Serialize};
use sigpilot_core::{
    capture::read_sample_word, resolve_enabled_channels, CaptureData, CaptureMetadata,
    SparseCaptureData, SparseDigitalChannel,
};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

use crate::{
    export_channels, open_pxcap, open_pxl, open_sal, open_sr, open_vcd, read_archive_entry,
    render_sr_metadata_for_channels, sr_vcd_import::looks_like_vcd, validate_archive_budget,
    validate_compressed_budget, validate_project_file_name, validate_sparse_project_capture,
    vcd_identifier, FileError, PxlogicProjectCapture, Result, SaleaeSessionMetadata,
};

pub const SIGCAP_FORMAT_V1: &str = "sigpilot.capture.v1";

#[derive(Debug, Clone)]
pub struct SigcapFile {
    pub capture: SparseCaptureData,
    pub session: SaleaeSessionMetadata,
}

#[derive(Debug, Serialize, Deserialize)]
struct SigcapManifest {
    format: String,
    #[serde(default)]
    session: SaleaeSessionMetadata,
    capture: SigcapCaptureManifest,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "storage", rename_all = "snake_case")]
enum SigcapCaptureManifest {
    Sparse {
        metadata: CaptureMetadata,
        channels: Vec<SigcapSparseChannel>,
    },
    Packed {
        metadata: CaptureMetadata,
        samples_file: String,
    },
}

#[derive(Debug, Serialize, Deserialize)]
struct SigcapSparseChannel {
    channel: u8,
    initial_high: bool,
    transitions_file: String,
}

/// Losslessly convert packed interleaved samples into per-channel sparse edge transitions.
pub fn capture_to_sparse(capture: &CaptureData) -> Result<SparseCaptureData> {
    let mut metadata = capture.metadata.clone();
    let enabled = resolve_enabled_channels(metadata.channel_count, &metadata.enabled_channels)
        .map_err(|_| FileError::InvalidCapture)?;
    metadata.enabled_channels = enabled.clone();

    if metadata.sample_count == 0 {
        let channels = enabled
            .into_iter()
            .map(|channel| SparseDigitalChannel {
                channel,
                initial_high: false,
                transitions: Vec::new(),
            })
            .collect();
        return Ok(SparseCaptureData { metadata, channels });
    }

    let initial_word = read_sample_word(&capture.samples, metadata.unitsize, 0)
        .ok_or(FileError::InvalidCapture)?;
    let mut channels: Vec<SparseDigitalChannel> = enabled
        .iter()
        .map(|&channel| SparseDigitalChannel {
            channel,
            initial_high: (initial_word & (1u32 << channel)) != 0,
            transitions: Vec::new(),
        })
        .collect();

    let mut previous_word = initial_word;
    let unitsize = usize::from(metadata.unitsize);
    let sample_count = metadata.sample_count;
    let expected_bytes = usize::try_from(
        sample_count
            .checked_mul(u64::from(metadata.unitsize))
            .ok_or(FileError::InvalidCapture)?,
    )
    .map_err(|_| FileError::InvalidCapture)?;
    if capture.samples.len() < expected_bytes {
        return Err(FileError::InvalidCapture);
    }

    match unitsize {
        1 => {
            for sample in 1..sample_count {
                let word = u32::from(capture.samples[sample as usize]);
                let changed = previous_word ^ word;
                if changed != 0 {
                    for ch in &mut channels {
                        if (changed & (1u32 << ch.channel)) != 0 {
                            ch.transitions.push(sample);
                        }
                    }
                    previous_word = word;
                }
            }
        }
        2 => {
            let chunks = capture.samples[..expected_bytes].chunks_exact(2);
            for (idx, chunk) in chunks.enumerate().skip(1) {
                let word = u32::from(u16::from_le_bytes([chunk[0], chunk[1]]));
                let changed = previous_word ^ word;
                if changed != 0 {
                    let sample = idx as u64;
                    for ch in &mut channels {
                        if (changed & (1u32 << ch.channel)) != 0 {
                            ch.transitions.push(sample);
                        }
                    }
                    previous_word = word;
                }
            }
        }
        4 => {
            let chunks = capture.samples[..expected_bytes].chunks_exact(4);
            for (idx, chunk) in chunks.enumerate().skip(1) {
                let word = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                let changed = previous_word ^ word;
                if changed != 0 {
                    let sample = idx as u64;
                    for ch in &mut channels {
                        if (changed & (1u32 << ch.channel)) != 0 {
                            ch.transitions.push(sample);
                        }
                    }
                    previous_word = word;
                }
            }
        }
        _ => return Err(FileError::InvalidCapture),
    }

    Ok(SparseCaptureData { metadata, channels })
}

/// Save a unified `.sigcap` archive using lossless sparse per-channel transitions.
pub fn save_sigcap(
    path: impl AsRef<Path>,
    capture: &SparseCaptureData,
    session: &SaleaeSessionMetadata,
) -> Result<()> {
    validate_sparse_project_capture(capture)?;
    let file = File::create(path)?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    let mut channels = capture.channels.iter().collect::<Vec<_>>();
    channels.sort_by_key(|ch| ch.channel);

    let manifest_channels = channels
        .iter()
        .map(|ch| SigcapSparseChannel {
            channel: ch.channel,
            initial_high: ch.initial_high,
            transitions_file: format!("capture/transitions-{}.u64", ch.channel),
        })
        .collect::<Vec<_>>();

    let mut metadata = capture.metadata.clone();
    metadata.enabled_channels = channels.iter().map(|ch| ch.channel).collect();

    let manifest = SigcapManifest {
        format: SIGCAP_FORMAT_V1.to_string(),
        session: session.clone(),
        capture: SigcapCaptureManifest::Sparse {
            metadata,
            channels: manifest_channels,
        },
    };

    zip.start_file("manifest.json", options)?;
    zip.write_all(&serde_json::to_vec_pretty(&manifest)?)?;
    for ch in channels {
        zip.start_file(format!("capture/transitions-{}.u64", ch.channel), options)?;
        let mut bytes = Vec::with_capacity(ch.transitions.len() * 8);
        for &sample in &ch.transitions {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        zip.write_all(&bytes)?;
    }
    zip.finish()?;
    Ok(())
}

/// Convenience helper: convert packed `CaptureData` to lossless sparse and write `.sigcap`.
pub fn save_sigcap_from_packed(
    path: impl AsRef<Path>,
    capture: &CaptureData,
    session: &SaleaeSessionMetadata,
) -> Result<()> {
    let sparse = capture_to_sparse(capture)?;
    save_sigcap(path, &sparse, session)
}

pub fn open_sigcap(path: impl AsRef<Path>) -> Result<SigcapFile> {
    let file = File::open(path)?;
    let mut zip = ZipArchive::new(file)?;
    read_sigcap_archive(&mut zip)
}

pub fn open_sigcap_bounded(path: impl AsRef<Path>, max_bytes: u64) -> Result<SigcapFile> {
    let file = File::open(path)?;
    validate_compressed_budget(&file, max_bytes)?;
    let mut zip = ZipArchive::new(file)?;
    validate_archive_budget(&mut zip, max_bytes)?;
    read_sigcap_archive(&mut zip)
}

fn read_sigcap_archive(zip: &mut ZipArchive<File>) -> Result<SigcapFile> {
    let manifest_bytes = read_archive_entry(zip, "manifest.json", 4 * 1024 * 1024)?;
    let manifest: SigcapManifest = serde_json::from_slice(&manifest_bytes)?;
    if manifest.format != SIGCAP_FORMAT_V1 {
        return Err(FileError::InvalidCapture);
    }

    let capture = match manifest.capture {
        SigcapCaptureManifest::Sparse {
            mut metadata,
            channels,
        } => {
            metadata.enabled_channels =
                resolve_enabled_channels(metadata.channel_count, &metadata.enabled_channels)
                    .map_err(|_| FileError::InvalidCapture)?;
            let mut loaded_channels = Vec::with_capacity(channels.len());
            for entry in channels {
                validate_project_file_name(&entry.transitions_file)?;
                let transitions = read_u64_transitions_entry(zip, &entry.transitions_file)?;
                loaded_channels.push(SparseDigitalChannel {
                    channel: entry.channel,
                    initial_high: entry.initial_high,
                    transitions,
                });
            }
            let sparse = SparseCaptureData {
                metadata,
                channels: loaded_channels,
            };
            validate_sparse_project_capture(&sparse)?;
            sparse
        }
        SigcapCaptureManifest::Packed {
            mut metadata,
            samples_file,
        } => {
            validate_project_file_name(&samples_file)?;
            metadata.enabled_channels =
                resolve_enabled_channels(metadata.channel_count, &metadata.enabled_channels)
                    .map_err(|_| FileError::InvalidCapture)?;
            let samples = read_archive_entry(zip, &samples_file, u64::MAX - 1)?;
            capture_to_sparse(&CaptureData { metadata, samples })?
        }
    };

    Ok(SigcapFile {
        capture,
        session: manifest.session,
    })
}

fn read_u64_transitions_entry(zip: &mut ZipArchive<File>, name: &str) -> Result<Vec<u64>> {
    let mut entry = zip.by_name(name)?;
    let mut bytes = Vec::new();
    entry.read_to_end(&mut bytes)?;
    if bytes.len() % 8 != 0 {
        return Err(FileError::InvalidCapture);
    }
    Ok(bytes
        .chunks_exact(8)
        .map(|chunk| u64::from_le_bytes(chunk.try_into().expect("u64 chunk")))
        .collect())
}

/// Auto-detect and open `.sigcap`, `.sal`, `.sr`, `.vcd`, `.pxl`, or `.pxcap` into a unified `SigcapFile`.
pub fn open_any_capture(path: impl AsRef<Path>) -> Result<SigcapFile> {
    let path = path.as_ref();
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase());

    match ext.as_deref() {
        Some("sigcap") => return open_sigcap(path),
        Some("sal") => return open_sal(path),
        Some("sr") => return open_sr(path),
        Some("vcd") => return open_vcd(path),
        Some("pxl") => return open_pxl_as_sigcap(path),
        Some("pxcap") => return open_pxcap_as_sigcap(path),
        _ => {}
    }

    // Fallback: inspect ZIP entries (or plain-text VCD header) regardless of filename extension.
    if looks_like_vcd(path) {
        return open_vcd(path);
    }
    let file = File::open(path)?;
    let mut zip = ZipArchive::new(file)?;
    let has_manifest = zip.by_name("manifest.json").is_ok();
    if has_manifest {
        return read_sigcap_archive(&mut zip);
    }
    if zip.by_name("project.json").is_ok() {
        drop(zip);
        return open_pxl_as_sigcap(path);
    }
    if zip.by_name("metadata.json").is_ok() && zip.by_name("samples.bin").is_ok() {
        drop(zip);
        return open_pxcap_as_sigcap(path);
    }
    if zip.by_name("meta.json").is_ok() {
        drop(zip);
        return open_sal(path);
    }
    if zip.by_name("metadata").is_ok() {
        drop(zip);
        return open_sr(path);
    }
    Err(FileError::InvalidCapture)
}

fn open_pxcap_as_sigcap(path: &Path) -> Result<SigcapFile> {
    let packed = open_pxcap(path)?;
    let sparse = capture_to_sparse(&packed)?;
    let session = SaleaeSessionMetadata::default();
    Ok(SigcapFile {
        capture: sparse,
        session,
    })
}

fn open_pxl_as_sigcap(path: &Path) -> Result<SigcapFile> {
    let project = open_pxl(path)?;
    let capture = match project.capture {
        PxlogicProjectCapture::Sparse(sparse) => sparse,
        PxlogicProjectCapture::Packed(packed) => capture_to_sparse(&packed)?,
    };
    Ok(SigcapFile {
        capture,
        session: project.session,
    })
}

/// Stream a `SparseCaptureData` directly to IEEE-1364 `.vcd` without expanding packed samples.
pub fn export_vcd_sparse(path: impl AsRef<Path>, capture: &SparseCaptureData) -> Result<()> {
    validate_sparse_project_capture(capture)?;
    let metadata = &capture.metadata;
    let enabled_channels = export_channels(metadata)?;
    let mut writer = BufWriter::new(File::create(path)?);

    writeln!(writer, "$date")?;
    writeln!(writer, "  {}", metadata.captured_at)?;
    writeln!(writer, "$end")?;
    writeln!(writer, "$version SigPilot 0.1 $end")?;
    writeln!(writer, "$timescale 1 ps $end")?;
    writeln!(writer, "$scope module logic $end")?;
    for &channel in &enabled_channels {
        let id = vcd_identifier(channel);
        let label = metadata
            .labels
            .get(channel as usize)
            .cloned()
            .unwrap_or_else(|| format!("D{channel}"))
            .replace(char::is_whitespace, "_");
        writeln!(writer, "$var wire 1 {id} {label} $end")?;
    }
    writeln!(writer, "$upscope $end")?;
    writeln!(writer, "$enddefinitions $end")?;
    writeln!(writer, "#0")?;

    let mut channels: Vec<&SparseDigitalChannel> = capture
        .channels
        .iter()
        .filter(|ch| enabled_channels.contains(&ch.channel))
        .collect();
    channels.sort_by_key(|ch| ch.channel);

    let mut states = vec![false; channels.len()];
    let mut next_idx = vec![0usize; channels.len()];
    let mut heap: BinaryHeap<Reverse<(u64, usize)>> = BinaryHeap::new();

    for (i, ch) in channels.iter().enumerate() {
        states[i] = ch.initial_high;
        let bit = if ch.initial_high { '1' } else { '0' };
        writeln!(writer, "{bit}{}", vcd_identifier(ch.channel))?;
        if let Some(&first_sample) = ch.transitions.first() {
            heap.push(Reverse((first_sample, i)));
        }
    }

    let rate = u128::from(metadata.sample_rate_hz.max(1));
    let mut last_timestamp_ps: Option<u128> = Some(0);
    while let Some(Reverse((sample, _))) = heap.peek().copied() {
        let timestamp_ps = (u128::from(sample) * 1_000_000_000_000u128) / rate;
        if last_timestamp_ps != Some(timestamp_ps) {
            writeln!(writer, "#{timestamp_ps}")?;
            last_timestamp_ps = Some(timestamp_ps);
        }
        while let Some(Reverse((s, i))) = heap.peek().copied() {
            if s != sample {
                break;
            }
            heap.pop();
            states[i] = !states[i];
            let bit = if states[i] { '1' } else { '0' };
            writeln!(writer, "{bit}{}", vcd_identifier(channels[i].channel))?;
            next_idx[i] += 1;
            if let Some(&next_sample) = channels[i].transitions.get(next_idx[i]) {
                heap.push(Reverse((next_sample, i)));
            }
        }
    }

    let end_ps = (u128::from(metadata.sample_count) * 1_000_000_000_000u128) / rate;
    if last_timestamp_ps.is_none_or(|ts| end_ps > ts) {
        writeln!(writer, "#{end_ps}")?;
    }
    writer.flush()?;
    Ok(())
}

/// Stream a `SparseCaptureData` directly to sigrok/PulseView `.sr` in bounded chunks.
pub fn export_sr_sparse(path: impl AsRef<Path>, capture: &SparseCaptureData) -> Result<()> {
    validate_sparse_project_capture(capture)?;
    let metadata = &capture.metadata;
    let enabled_channels = export_channels(metadata)?;
    let unitsize = usize::from(metadata.unitsize);
    if !matches!(unitsize, 1 | 2 | 4) {
        return Err(FileError::InvalidCapture);
    }

    let file = File::create(path)?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    zip.start_file("version", options)?;
    zip.write_all(b"2")?;
    zip.start_file("metadata", options)?;
    zip.write_all(render_sr_metadata_for_channels(metadata, &enabled_channels).as_bytes())?;
    zip.start_file("logic-1", options)?;

    let mut channels: Vec<&SparseDigitalChannel> = capture
        .channels
        .iter()
        .filter(|ch| enabled_channels.contains(&ch.channel))
        .collect();
    channels.sort_by_key(|ch| ch.channel);

    let mut word: u32 = 0;
    let mut next_idx = vec![0usize; channels.len()];
    let mut heap: BinaryHeap<Reverse<(u64, usize)>> = BinaryHeap::new();
    for (i, ch) in channels.iter().enumerate() {
        if ch.initial_high {
            word |= 1u32 << ch.channel;
        }
        if let Some(&first_sample) = ch.transitions.first() {
            heap.push(Reverse((first_sample, i)));
        }
    }

    const CHUNK_SAMPLES: usize = 65_536;
    let mut buf = Vec::with_capacity(CHUNK_SAMPLES * unitsize);
    let mut cursor: u64 = 0;
    let total = metadata.sample_count;

    let flush_run = |zip: &mut ZipWriter<File>, buf: &mut Vec<u8>, w: u32, mut count: u64| -> Result<()> {
        let word_bytes = w.to_le_bytes();
        while count > 0 {
            let space_samples = (CHUNK_SAMPLES * unitsize - buf.len()) / unitsize;
            let n = (count as usize).min(space_samples.max(1));
            for _ in 0..n {
                buf.extend_from_slice(&word_bytes[..unitsize]);
            }
            count -= n as u64;
            if buf.len() >= CHUNK_SAMPLES * unitsize {
                zip.write_all(buf)?;
                buf.clear();
            }
        }
        Ok(())
    };

    while let Some(Reverse((sample, _))) = heap.peek().copied() {
        let clamped = sample.min(total);
        if clamped > cursor {
            flush_run(&mut zip, &mut buf, word, clamped - cursor)?;
            cursor = clamped;
        }
        while let Some(Reverse((s, i))) = heap.peek().copied() {
            if s != sample {
                break;
            }
            heap.pop();
            word ^= 1u32 << channels[i].channel;
            next_idx[i] += 1;
            if let Some(&next_sample) = channels[i].transitions.get(next_idx[i]) {
                heap.push(Reverse((next_sample, i)));
            }
        }
        if cursor >= total {
            break;
        }
    }
    if total > cursor {
        flush_run(&mut zip, &mut buf, word, total - cursor)?;
    }
    if !buf.is_empty() {
        zip.write_all(&buf)?;
    }
    zip.finish()?;
    Ok(())
}
