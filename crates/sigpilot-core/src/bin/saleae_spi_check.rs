//! Verify the direct-USB Saleae Logic Pro 16 capture path against a live SPI signal.
//!
//! Sweeps Logic Pro 16's three input voltage levels (`1.2V`, `1.8V`, `3.3V`),
//! reports per-channel activity across all 16 channels, and runs SigPilot's own
//! SPI decoder over the captured waveform.
//!
//! ```text
//! cargo run -p sigpilot-core --bin saleae_spi_check
//! ```
//!
//! Override with `SIGPILOT_SPI_RATE_HZ`, `SIGPILOT_SPI_MS`, `SIGPILOT_SPI_CHANNELS`,
//! `SIGPILOT_SPI_THRESHOLD`, or `SIGPILOT_SPI_STREAM=1`.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sigpilot_core::decode::{decode_spi, AnalyzerDecodeSettings, SpiDecodeSettings};
use sigpilot_core::decoder_backend::SaleaeNativeDecoder;
use sigpilot_core::device::DeviceDriver;
use sigpilot_core::hla_backend::{HlaDecodeSettings, HlaDecoder, RationalTime};
use sigpilot_core::models::{
    CaptureData, CaptureMode, CaptureSettings, CaptureTriggerKind, ExternalTriggerMode,
};
use sigpilot_core::saleae_logic_pro::{self, SaleaeLogicProDriver};

const CHANNELS: u8 = 16;
/// Logic Pro 16 supports three discrete digital threshold settings.
const THRESHOLDS: [f64; 3] = [1.2, 1.8, 3.3];

fn env_u64(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default)
}

fn env_f64(name: &str) -> Option<f64> {
    std::env::var(name).ok().and_then(|value| value.parse().ok())
}

fn settings_for(
    device_id: &str,
    rate: u64,
    duration_ms: u64,
    threshold: f64,
    enabled_channels: Vec<u8>,
    streaming: bool,
) -> CaptureSettings {
    CaptureSettings {
        device_id: device_id.to_string(),
        sample_rate_hz: rate,
        channel_count: CHANNELS,
        enabled_channels,
        duration_ms: if streaming { 0 } else { duration_ms },
        buffer_size_mb: 1024,
        decode_cross: false,
        threshold_volts: threshold,
        external_trigger_mode: ExternalTriggerMode::Close,
        mode: if streaming {
            CaptureMode::Stream
        } else {
            CaptureMode::Buffer
        },
        trigger_enabled: false,
        trigger_channel: 0,
        trigger_kind: CaptureTriggerKind::Rising,
        trigger_high_mask: 0,
        trigger_low_mask: 0,
        trigger_position_percent: 0,
        glitch_filter_enabled: false,
        clock_edge: false,
        trigger_out_enabled: false,
    }
}

fn run_capture(id: &str, settings: &CaptureSettings, stream_ms: u64) -> Option<CaptureData> {
    let verbose = std::env::var_os("SIGPILOT_SPI_VERBOSE").is_some();
    let mut diagnostics = |event: sigpilot_core::models::DiagnosticEvent| {
        if verbose {
            println!("    [{:?}:{}] {}", event.level, event.phase, event.message);
        }
    };
    let mut progress = |_update: sigpilot_core::models::CaptureProgress| {};
    let mut started = |_metadata: &sigpilot_core::models::CaptureMetadata| {};
    let mut on_samples = |_chunk: &[u8]| {};

    let cancel = Arc::new(AtomicBool::new(false));
    let timer = if matches!(settings.mode, CaptureMode::Stream) {
        let flag = cancel.clone();
        Some(std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(stream_ms.max(50)));
            flag.store(true, Ordering::Release);
        }))
    } else {
        None
    };

    let result = saleae_logic_pro::capture(
        id,
        settings,
        &cancel,
        &mut started,
        &mut on_samples,
        &mut diagnostics,
        &mut progress,
    );
    if let Some(handle) = timer {
        let _ = handle.join();
    }
    match result {
        Ok(capture) => Some(capture),
        Err(error) => {
            eprintln!("  capture failed: {error}");
            None
        }
    }
}

fn main() {
    let rate = env_u64("SIGPILOT_SPI_RATE_HZ", 10_000_000);
    let duration_ms = env_u64("SIGPILOT_SPI_MS", 500);
    let probe_ms = env_u64("SIGPILOT_SPI_PROBE_MS", 200);
    let streaming = std::env::var_os("SIGPILOT_SPI_STREAM").is_some();
    let enabled_channels: Vec<u8> = match env_u64("SIGPILOT_SPI_CHANNELS", 16) {
        0 => (0..CHANNELS).collect(),
        count => (0..count.min(u64::from(CHANNELS)) as u8).collect(),
    };

    let driver = SaleaeLogicProDriver::new();
    let devices = match driver.list_devices() {
        Ok(devices) => devices,
        Err(error) => {
            eprintln!("list_devices failed: {error}");
            std::process::exit(1);
        }
    };
    let Some(device) = devices.first() else {
        eprintln!("no Saleae Logic Pro 16 found on USB");
        std::process::exit(1);
    };

    if let Err(error) = driver.prepare(&device.id, &mut |event| {
        println!("  [{:?}:{}] {}", event.level, event.phase, event.message);
    }) {
        eprintln!("prepare failed: {error}");
        std::process::exit(1);
    }

    let id = driver
        .list_devices()
        .ok()
        .and_then(|list| list.into_iter().next())
        .map(|d| d.id)
        .unwrap_or_else(|| device.id.clone());

    println!("=== Saleae Logic Pro 16 SPI signal verification ===");
    println!("device:   {}  ({})", id, device.label);
    println!(
        "capture:  {} MHz x {} ms ({} ch, {})",
        rate as f64 / 1_000_000.0,
        duration_ms,
        enabled_channels.len(),
        if streaming { "Stream" } else { "Buffer" }
    );
    println!();

    let chosen_threshold = if let Some(forced) = env_f64("SIGPILOT_SPI_THRESHOLD") {
        println!("using forced threshold {forced} V");
        forced
    } else {
        println!("--- threshold sweep ({probe_ms} ms probe each) ---");
        let mut best: Option<(f64, u64, usize)> = None;
        for threshold in THRESHOLDS {
            let probe = settings_for(
                &id,
                rate,
                probe_ms,
                threshold,
                enabled_channels.clone(),
                false,
            );
            let Some(capture) = run_capture(&id, &probe, probe_ms) else {
                continue;
            };
            let (edges, active_ch) = summarize_edges(&capture);
            println!(
                "  threshold {threshold:>4.1} V -> {edges:>8} edges across {active_ch:>2} active ch ({} samples)",
                capture.metadata.sample_count
            );
            if best.is_none_or(|(_, best_edges, best_ch)| {
                (active_ch, edges) > (best_ch, best_edges)
            }) {
                best = Some((threshold, edges, active_ch));
            }
        }
        println!();
        match best {
            Some((threshold, edges, active_ch)) if edges > 0 => {
                println!(
                    "using threshold {threshold:.1} V ({edges} edges across {active_ch} active channel(s))"
                );
                println!();
                threshold
            }
            _ => {
                println!("no edges in short sweep; falling back to 1.8 V for full capture");
                println!();
                1.8
            }
        }
    };

    let settings = settings_for(
        &id,
        rate,
        duration_ms,
        chosen_threshold,
        enabled_channels.clone(),
        streaming,
    );
    let started = Instant::now();
    let Some(capture) = run_capture(&id, &settings, duration_ms) else {
        std::process::exit(1);
    };
    println!(
        "captured {} samples in {:.2?} ({} bytes, unitsize {}, {} Hz)",
        capture.metadata.sample_count,
        started.elapsed(),
        capture.samples.len(),
        capture.metadata.unitsize,
        capture.metadata.sample_rate_hz
    );
    println!();

    let active_channels = report_channels(&capture);
    report_first_transitions(&capture, &active_channels);
    report_spi_mode_summary(&capture, &active_channels);
    if let Ok(manifest_path) = std::env::var("SIGPILOT_HLA_MANIFEST") {
        run_hla_decode(&capture, &manifest_path);
    } else {
        decode(&capture, &active_channels);
    }
}

fn run_hla_decode(capture: &CaptureData, manifest_path: &str) {
    let entry_point = std::env::var("SIGPILOT_HLA_ENTRY")
        .unwrap_or_else(|_| "HighLevelAnalyzer.Qmi8660Hla".to_string());
    let clk = env_u64("SIGPILOT_SPI_CLK", 0) as u8;
    let mosi = env_u64("SIGPILOT_SPI_MOSI", 1) as u8;
    let miso = env_u64("SIGPILOT_SPI_MISO", 2) as u8;
    let cs = env_u64("SIGPILOT_SPI_CS", 3) as u8;
    let cpol = env_u64("SIGPILOT_SPI_CPOL", 0) != 0;
    let cpha = env_u64("SIGPILOT_SPI_CPHA", 0) != 0;

    let spi_settings = SpiDecodeSettings {
        mosi_channel: Some(mosi),
        miso_channel: Some(miso),
        clock_channel: clk,
        enable_channel: Some(cs),
        enable_active_low: true,
        clock_polarity: cpol,
        clock_phase: cpha,
        bits_per_transfer: 8,
        msb_first: true,
    };
    let upstream = AnalyzerDecodeSettings::Spi(spi_settings);

    let mut hla_params = BTreeMap::new();
    for (env_key, setting_key, default_val) in [
        ("SIGPILOT_HLA_ACCEL_FS", "accel_full_scale", "16 g"),
        ("SIGPILOT_HLA_ACCEL_UNIT", "accel_unit", "g"),
        ("SIGPILOT_HLA_GYRO_FS", "gyro_full_scale", "4096 dps"),
        ("SIGPILOT_HLA_GYRO_UNIT", "gyro_unit", "dps"),
        ("SIGPILOT_HLA_FIFO_LAYOUT", "fifo_layout", "Gyro XYZ + Accel XYZ"),
    ] {
        let val = std::env::var(env_key).unwrap_or_else(|_| default_val.to_string());
        hla_params.insert(setting_key.to_string(), serde_json::Value::String(val));
    }

    let hla_settings = HlaDecodeSettings {
        manifest_path: manifest_path.to_string(),
        entry_point: entry_point.clone(),
        settings: hla_params.clone(),
        upstream_id: "spi".to_string(),
        upstream: Box::new(upstream.clone()),
        time_origin: RationalTime::default(),
    };

    println!("--- HLA protocol decode ({entry_point}) ---");
    println!("  manifest: {manifest_path}");
    println!(
        "  SPI LLA:  clk=D{clk} mosi=D{mosi} miso=D{miso} cs=D{cs} (active-low) CPOL={} CPHA={}",
        u8::from(cpol),
        u8::from(cpha)
    );
    println!("  HLA opts: {}", serde_json::to_string(&hla_params).unwrap_or_default());

    let t0 = Instant::now();
    let native = match SaleaeNativeDecoder::from_env_cached() {
        Ok(d) => d,
        Err(err) => {
            eprintln!("  SaleaeNativeDecoder::from_env_cached failed: {err}");
            return;
        }
    };
    let raw_frames = match native.raw_frames(capture, &upstream) {
        Ok(frames) => frames,
        Err(err) => {
            eprintln!("  Saleae SPI LLA raw_frames failed: {err}");
            return;
        }
    };
    let mut raw_counts: BTreeMap<String, usize> = BTreeMap::new();
    for f in &raw_frames {
        *raw_counts.entry(f.frame_type.clone()).or_default() += 1;
    }
    println!(
        "  SPI LLA raw FrameV2 ({:.2?}): total={} {:?}",
        t0.elapsed(),
        raw_frames.len(),
        raw_counts
    );

    let t1 = Instant::now();
    let hla = match HlaDecoder::discover() {
        Ok(h) => h,
        Err(err) => {
            eprintln!("  HlaDecoder::discover failed: {err}");
            return;
        }
    };
    let decoded = match hla.run_frames(&raw_frames, capture.metadata.sample_rate_hz, &hla_settings) {
        Ok(frames) => frames,
        Err(err) => {
            eprintln!("  HlaDecoder::run_frames failed: {err}");
            return;
        }
    };
    let mut type_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut reg_counts: BTreeMap<String, usize> = BTreeMap::new();
    for out in &decoded {
        *type_counts.entry(out.frame.frame_type.clone()).or_default() += 1;
        if let Some(sigpilot_core::hla_backend::HlaValue::Text(reg)) = out.frame.data.get("Register")
        {
            *reg_counts.entry(reg.clone()).or_default() += 1;
        }
    }
    println!(
        "  HLA decoded ({:.2?}): total={} by_type={:?}",
        t1.elapsed(),
        decoded.len(),
        type_counts
    );
    println!("  by_register: {reg_counts:?}");
    println!();

    let rate = capture.metadata.sample_rate_hz as f64;
    let limit = env_u64("SIGPILOT_HLA_PRINT_LIMIT", 25) as usize;
    println!("  Decoded QMI8660 frames (showing first {}/{}):", limit.min(decoded.len()), decoded.len());
    for (idx, out) in decoded.iter().take(limit).enumerate() {
        let t_start_ms = out.frame.start_sample as f64 * 1e3 / rate;
        let dur_us = (out.frame.end_sample.saturating_sub(out.frame.start_sample)) as f64 * 1e6 / rate;
        println!(
            "    #{idx:<3} t={t_start_ms:>8.3} ms ({dur_us:>6.2} us) [{}] {}",
            out.frame.frame_type, out.text
        );
    }

    if let Ok(out_path) = std::env::var("SIGPILOT_HLA_OUT") {
        let payload = serde_json::json!({
            "sample_rate_hz": capture.metadata.sample_rate_hz,
            "sample_count": capture.metadata.sample_count,
            "manifest_path": manifest_path,
            "entry_point": entry_point,
            "hla_settings": hla_params,
            "raw_frame_counts": raw_counts,
            "result_counts": type_counts,
            "register_counts": reg_counts,
            "frames": decoded,
        });
        match std::fs::write(&out_path, serde_json::to_string_pretty(&payload).unwrap()) {
            Ok(()) => println!("\n  saved HLA decode JSON to {out_path}"),
            Err(err) => eprintln!("\n  failed to save HLA JSON to {out_path}: {err}"),
        }
    }
}

fn report_spi_mode_summary(capture: &CaptureData, active_channels: &[u8]) {
    if active_channels.len() < 4 {
        return;
    }
    // Heuristic physical wiring: fastest toggling channel = SCLK; highest high% = CS (active low);
    // remaining two = MOSI / MISO (the one toggling first after CS falls is MOSI).
    let total = capture.metadata.sample_count as usize;
    let rate = capture.metadata.sample_rate_hz as f64;
    let mut ranked: Vec<(u8, u64)> = active_channels
        .iter()
        .map(|&ch| (ch, count_transitions(capture, ch)))
        .collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1));
    let clk = ranked[0].0;

    // Measure SCLK period from consecutive rising edges within the same burst (< 5 us apart).
    let clk_mask = 1u16 << clk;
    let mut prev_rise: Option<usize> = None;
    let mut periods = Vec::new();
    for i in 1..total {
        let p = word(capture, i - 1) & clk_mask;
        let c = word(capture, i) & clk_mask;
        if p == 0 && c != 0 {
            if let Some(pr) = prev_rise {
                let dt = i - pr;
                if dt > 0 && (dt as f64 / rate) < 5e-6 {
                    periods.push(dt);
                }
            }
            prev_rise = Some(i);
        }
    }
    if !periods.is_empty() {
        let avg_samples = periods.iter().sum::<usize>() as f64 / periods.len() as f64;
        let freq_mhz = (rate / avg_samples) / 1e6;
        println!(
            "--- measured SCLK (D{clk}) ---\n  avg period = {:.2} samples ({:.3} us) -> ~{:.2} MHz ({} clock cycles)\n",
            avg_samples,
            avg_samples * 1e6 / rate,
            freq_mhz,
            periods.len()
        );
    }

    // Check D0=SCLK, D1=MOSI, D2=MISO, D3=CS (when D0..D3 are active) across Mode 0..3
    if [0u8, 1, 2, 3].iter().all(|c| active_channels.contains(c)) {
        println!("--- SPI transactions (clk=D0 mosi=D1 miso=D2 cs=D3) ---");
        for (mode, (cpol, cpha)) in [(0, (false, false)), (1, (false, true)), (2, (true, false)), (3, (true, true))] {
            let settings = SpiDecodeSettings {
                mosi_channel: Some(1),
                miso_channel: Some(2),
                clock_channel: 0,
                enable_channel: Some(3),
                enable_active_low: true,
                clock_polarity: cpol,
                clock_phase: cpha,
                bits_per_transfer: 8,
                msb_first: true,
            };
            if let Ok(frames) = decode_spi(capture, &settings) {
                let sample: Vec<String> = frames
                    .iter()
                    .take(16)
                    .map(|f| f.label.replace("MOSI ", "M:").replace(" / MISO ", "/S:"))
                    .collect();
                println!("  Mode {mode} (CPOL={} CPHA={}): {} bytes -> {}", u8::from(cpol), u8::from(cpha), frames.len(), sample.join("  "));
            }
        }
        // Group Mode 0 frames by CS-low transactions (first 6 transactions)
        let mode0 = SpiDecodeSettings {
            mosi_channel: Some(1),
            miso_channel: Some(2),
            clock_channel: 0,
            enable_channel: Some(3),
            enable_active_low: true,
            clock_polarity: false,
            clock_phase: false,
            bits_per_transfer: 8,
            msb_first: true,
        };
        if let Ok(frames) = decode_spi(capture, &mode0) {
            // Find CS-low windows
            let cs_mask = 1u16 << 3;
            let mut txns = Vec::new();
            let mut cs_start: Option<usize> = None;
            for i in 0..total {
                let low = (word(capture, i) & cs_mask) == 0;
                if low && cs_start.is_none() {
                    cs_start = Some(i);
                } else if !low {
                    if let Some(s) = cs_start.take() {
                        txns.push((s as u64, i as u64));
                    }
                }
            }
            println!("\n  Mode 0 grouped by CS-low transactions (total {} txns, showing first 10):", txns.len());
            for (idx, &(s, e)) in txns.iter().take(10).enumerate() {
                let tf: Vec<_> = frames
                    .iter()
                    .filter(|f| f.start_sample >= s && f.end_sample <= e)
                    .collect();
                let mosi_hex: Vec<String> = tf
                    .iter()
                    .map(|f| format!("{:02X}", f.value))
                    .collect();
                let miso_hex: Vec<String> = tf
                    .iter()
                    .map(|f| {
                        f.label
                            .split("MISO 0x")
                            .nth(1)
                            .unwrap_or("??")
                            .to_string()
                    })
                    .collect();
                println!(
                    "    txn #{idx:<2} t={:>8.2}..{:>8.2} us ({:>5.2} us, {:>2}B): MOSI=[{}]  MISO=[{}]",
                    s as f64 * 1e6 / rate,
                    e as f64 * 1e6 / rate,
                    (e - s) as f64 * 1e6 / rate,
                    tf.len(),
                    mosi_hex.join(" "),
                    miso_hex.join(" ")
                );
            }
        }
        println!();
    }
}

fn report_first_transitions(capture: &CaptureData, active_channels: &[u8]) {
    let total = capture.metadata.sample_count as usize;
    if total < 2 || active_channels.is_empty() {
        return;
    }
    let rate = capture.metadata.sample_rate_hz as f64;
    let mut mask = 0u16;
    for &ch in active_channels {
        mask |= 1u16 << ch;
    }
    println!("--- first 40 transitions (mask=0x{mask:04x}) ---");
    let mut prev = word(capture, 0) & mask;
    let mut last_idx = 0usize;
    let mut shown = 0usize;
    println!("  t=      0.00 us (idx=0): val=0x{prev:04x}");
    for index in 1..total {
        let cur = word(capture, index) & mask;
        if cur != prev {
            let dt_us = (index - last_idx) as f64 * 1e6 / rate;
            let t_us = index as f64 * 1e6 / rate;
            println!(
                "  t={t_us:>10.2} us (dt={dt_us:>9.2} us, idx={index}): 0x{prev:04x} -> 0x{cur:04x} (xor=0x{:04x})",
                prev ^ cur
            );
            prev = cur;
            last_idx = index;
            shown += 1;
            if shown >= 40 {
                break;
            }
        }
    }
    println!();
}

fn word(capture: &CaptureData, index: usize) -> u16 {
    let base = index * 2;
    u16::from_le_bytes([capture.samples[base], capture.samples[base + 1]])
}

fn summarize_edges(capture: &CaptureData) -> (u64, usize) {
    let total = capture.metadata.sample_count as usize;
    if total < 2 {
        return (0, 0);
    }
    let mut edges = 0u64;
    let mut ever_changed = 0u16;
    let mut previous = word(capture, 0);
    for index in 1..total {
        let current = word(capture, index);
        let diff = current ^ previous;
        if diff != 0 {
            edges += u64::from(diff.count_ones());
            ever_changed |= diff;
        }
        previous = current;
    }
    (edges, ever_changed.count_ones() as usize)
}

fn report_channels(capture: &CaptureData) -> Vec<u8> {
    let total = capture.metadata.sample_count as usize;
    let mut transitions = [0u64; 16];
    let mut high = [0u64; 16];
    let mut first_change = [usize::MAX; 16];

    if total > 0 {
        let mut previous = word(capture, 0);
        for channel in 0..16 {
            if previous & (1 << channel) != 0 {
                high[channel] += 1;
            }
        }
        for index in 1..total {
            let current = word(capture, index);
            let changed = current ^ previous;
            if changed != 0 {
                for channel in 0..16 {
                    if changed & (1 << channel) != 0 {
                        transitions[channel] += 1;
                        if first_change[channel] == usize::MAX {
                            first_change[channel] = index;
                        }
                    }
                }
            }
            for channel in 0..16 {
                if current & (1 << channel) != 0 {
                    high[channel] += 1;
                }
            }
            previous = current;
        }
    }

    println!("--- per-channel activity ---");
    println!("  ch  transitions   high%   first change");
    let mut active = Vec::new();
    for channel in 0..16 {
        let duty = if total > 0 {
            high[channel] as f64 * 100.0 / total as f64
        } else {
            0.0
        };
        let first = if first_change[channel] == usize::MAX {
            "-".to_string()
        } else {
            first_change[channel].to_string()
        };
        if transitions[channel] > 0 || high[channel] > 0 {
            active.push(channel as u8);
        }
        println!(
            "  D{channel:<2} {:>11}  {duty:>5.1}%   {first}",
            transitions[channel]
        );
    }
    println!();
    active
}

fn decode(capture: &CaptureData, active_channels: &[u8]) {
    println!("--- SPI decode ---");
    let candidates: Vec<u8> = if active_channels.len() >= 3 && active_channels.len() <= 6 {
        active_channels.to_vec()
    } else if active_channels.len() > 6 {
        let mut ranked: Vec<(u8, u64)> = active_channels
            .iter()
            .map(|&ch| (ch, count_transitions(capture, ch)))
            .collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1));
        ranked.into_iter().take(4).map(|(ch, _)| ch).collect()
    } else {
        vec![0, 1, 2, 3]
    };

    let mut edges: Vec<(u8, u64)> = candidates
        .iter()
        .map(|&ch| (ch, count_transitions(capture, ch)))
        .collect();
    edges.sort_by(|a, b| b.1.cmp(&a.1));
    println!(
        "  candidate edges: {}",
        edges
            .iter()
            .map(|(channel, count)| format!("D{channel}={count}"))
            .collect::<Vec<_>>()
            .join("  ")
    );

    if candidates.len() < 3 {
        println!("  verdict: fewer than 3 candidate channels.");
        return;
    }

    // Try 4-wire assignments if >= 4 candidates, and also 3-wire (no CS) if 3.
    let mut best: Option<((usize, usize), String, Vec<String>)> = None;
    for &clock in &candidates {
        let others: Vec<u8> = candidates.iter().copied().filter(|&c| c != clock).collect();
        if others.len() >= 3 {
            for (idx, &enable) in others.iter().enumerate() {
                let data_lines: Vec<u8> = others
                    .iter()
                    .enumerate()
                    .filter(|&(i, _)| i != idx)
                    .map(|(_, &c)| c)
                    .collect();
                for &mosi in &data_lines {
                    for &miso in &data_lines {
                        if mosi == miso {
                            continue;
                        }
                        for (polarity, phase) in
                            [(false, false), (false, true), (true, false), (true, true)]
                        {
                            let settings = SpiDecodeSettings {
                                mosi_channel: Some(mosi),
                                miso_channel: Some(miso),
                                clock_channel: clock,
                                enable_channel: Some(enable),
                                enable_active_low: true,
                                clock_polarity: polarity,
                                clock_phase: phase,
                                bits_per_transfer: 8,
                                msb_first: true,
                            };
                            let Ok(frames) = decode_spi(capture, &settings) else {
                                continue;
                            };
                            if frames.is_empty() {
                                continue;
                            }
                            let non_zero = frames
                                .iter()
                                .filter(|f| {
                                    let mosi_ok = f.value != 0 && f.value != 0xFF;
                                    let miso_ok = f
                                        .label
                                        .split("MISO 0x")
                                        .nth(1)
                                        .and_then(|hex| u8::from_str_radix(hex.trim(), 16).ok())
                                        .is_some_and(|v| v != 0 && v != 0xFF);
                                    mosi_ok || miso_ok
                                })
                                .count();
                            let score = (frames.len(), non_zero);
                            if best.as_ref().is_none_or(|(b, _, _)| score > *b) {
                                let preview: Vec<String> = frames
                                    .iter()
                                    .take(24)
                                    .map(|f| format!("{}:{:02x}", f.label, f.value))
                                    .collect();
                                let summary = format!(
                                    "clk=D{clock} mosi=D{mosi} miso=D{miso} cs=D{enable} \
                                     cpol={} cpha={} -> {} frames, {} non-trivial",
                                    u8::from(polarity),
                                    u8::from(phase),
                                    frames.len(),
                                    non_zero
                                );
                                best = Some((score, summary, preview));
                            }
                        }
                    }
                }
            }
        }
    }

    println!();
    match best {
        Some(((total, non_zero), summary, preview)) => {
            println!("  best: {summary}");
            println!("        first frames: {}", preview.join(" "));
            if non_zero > 0 {
                println!(
                    "  verdict: SPI decoded {total} frames ({non_zero} non-trivial bytes) — end-to-end capture verified!"
                );
            } else {
                println!(
                    "  verdict: {total} frames decoded (all 0x00/0xFF); check wiring/threshold/activity."
                );
            }
        }
        None => {
            println!("  verdict: no SPI frames decoded from any assignment.");
        }
    }
}

fn count_transitions(capture: &CaptureData, channel: u8) -> u64 {
    let total = capture.metadata.sample_count as usize;
    if total < 2 {
        return 0;
    }
    let mask = 1u16 << channel;
    let mut count = 0u64;
    let mut previous = word(capture, 0) & mask;
    for index in 1..total {
        let current = word(capture, index) & mask;
        if current != previous {
            count += 1;
        }
        previous = current;
    }
    count
}
