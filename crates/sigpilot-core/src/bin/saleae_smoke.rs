//! Exercise the direct-USB Saleae Logic Pro 16 driver against real hardware.
//!
//! ```text
//! cargo run -p sigpilot-core --bin saleae_smoke
//! ```
//!
//! Reads extracted FX3 and FPGA resources from `.app-data/saleae/logic-2.4.51/firmware`
//! (or `SIGPILOT_SALEAE_FIRMWARE_DIR`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sigpilot_core::device::{DeviceDriver, DeviceRegistry};
use sigpilot_core::models::{CaptureMode, CaptureSettings};
use sigpilot_core::saleae_logic_pro::{self, firmware_dir, SaleaeLogicProDriver};

fn main() {
    let driver = SaleaeLogicProDriver::new();

    println!("=== Saleae Logic Pro 16 direct-USB smoke test ===");
    println!(
        "firmware dir: {}",
        firmware_dir()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "(not found — run tools/saleae/extract_resources.py)".to_string())
    );
    println!();

    // 1. Enumeration.
    let started = Instant::now();
    let devices = match driver.list_devices() {
        Ok(devices) => devices,
        Err(error) => {
            eprintln!("list_devices failed: {error}");
            std::process::exit(1);
        }
    };
    println!(
        "--- enumeration ({:.0?}) --- {} device(s)",
        started.elapsed(),
        devices.len()
    );
    for device in &devices {
        println!("  id       {}", device.id);
        println!("  label    {}", device.label);
        println!("  vid:pid  {:04x}:{:04x}", device.vid, device.pid);
        println!("  speed    {:?}", device.usb_speed);
    }
    let Some(first) = devices.first() else {
        println!("no Saleae Logic Pro 16 found on USB.");
        return;
    };

    // 2. Registry routing & capabilities.
    let registry = DeviceRegistry::with_builtin_drivers();
    let routed = registry
        .driver_for(&first.id)
        .map(|d| d.descriptor().driver_id.as_str());
    println!("\n--- registry & capabilities ---");
    println!("  routed driver: {routed:?}");
    match registry.capabilities(&first.id) {
        Ok(caps) => {
            println!("  model:         {:?} {:?}", caps.profile_vendor, caps.profile_model);
            println!("  usb_speed:     {:?}", caps.usb_speed);
            println!("  max_channels:  {}", caps.max_channels);
            println!("  default_rate:  {} Hz", caps.default_sample_rate_hz);
            println!("  thresholds:    {:?}", caps.threshold_volts);
            println!("  channel_modes: {}", caps.channel_modes.len());
        }
        Err(error) => {
            eprintln!("capabilities failed: {error}");
            std::process::exit(1);
        }
    }

    // 3. Prepare (FX3 upload if needed + EEPROM revision + FPGA configuration).
    println!("\n--- prepare ---");
    let started = Instant::now();
    if let Err(error) = driver.prepare(&first.id, &mut |event| {
        println!("  [{:?}:{}] {}", event.level, event.phase, event.message);
    }) {
        eprintln!("prepare failed after {:.2?}: {error}", started.elapsed());
        std::process::exit(1);
    }
    println!("prepare succeeded in {:.2?}", started.elapsed());

    // Re-enumerate in case FX3 re-enumerated at a new USB address.
    let active_id = driver
        .list_devices()
        .ok()
        .and_then(|list| list.into_iter().next())
        .map(|d| d.id)
        .unwrap_or_else(|| first.id.clone());
    println!("active device id: {active_id}");

    // 4. Single-shot (Buffer mode) digital capture: 10 MHz, 100 ms, 16 channels.
    println!("\n--- buffer capture (10 MHz, 100 ms, 16 ch) ---");
    let buffer_settings = CaptureSettings {
        device_id: active_id.clone(),
        sample_rate_hz: 10_000_000,
        duration_ms: 100,
        channel_count: 16,
        enabled_channels: (0..16).collect(),
        threshold_volts: 3.3,
        mode: CaptureMode::Buffer,
        ..Default::default()
    };
    let cancel = AtomicBool::new(false);
    let mut streamed_bytes = 0usize;
    let started = Instant::now();
    let capture = match saleae_logic_pro::capture(
        &active_id,
        &buffer_settings,
        &cancel,
        &mut |meta| {
            println!(
                "  started: {} Hz, {} ch, unitsize={}",
                meta.sample_rate_hz,
                meta.enabled_channels.len(),
                meta.unitsize
            );
        },
        &mut |chunk| {
            streamed_bytes += chunk.len();
        },
        &mut |event| {
            println!("  [{:?}:{}] {}", event.level, event.phase, event.message);
        },
        &mut |_progress| {},
    ) {
        Ok(capture) => capture,
        Err(error) => {
            eprintln!("buffer capture failed: {error}");
            std::process::exit(1);
        }
    };
    println!(
        "  captured {} samples ({} bytes, streamed {} bytes) in {:.2?}",
        capture.metadata.sample_count,
        capture.samples.len(),
        streamed_bytes,
        started.elapsed()
    );
    summarize_channels(&capture.samples);

    // 5. Stream mode digital capture: 25 MHz, 4 channels, cancelled after 200 ms.
    println!("\n--- stream capture (25 MHz, D0..D3, 200 ms cancel) ---");
    let stream_settings = CaptureSettings {
        device_id: active_id.clone(),
        sample_rate_hz: 25_000_000,
        duration_ms: 0,
        channel_count: 16,
        enabled_channels: vec![0, 1, 2, 3],
        threshold_volts: 3.3,
        mode: CaptureMode::Stream,
        ..Default::default()
    };
    let stream_cancel = Arc::new(AtomicBool::new(false));
    let cancel_thread = {
        let flag = stream_cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            flag.store(true, Ordering::Release);
        })
    };
    let started = Instant::now();
    let stream_cap = match saleae_logic_pro::capture(
        &active_id,
        &stream_settings,
        &stream_cancel,
        &mut |_| {},
        &mut |_| {},
        &mut |event| {
            println!("  [{:?}:{}] {}", event.level, event.phase, event.message);
        },
        &mut |_| {},
    ) {
        Ok(capture) => capture,
        Err(error) => {
            eprintln!("stream capture failed: {error}");
            std::process::exit(1);
        }
    };
    let _ = cancel_thread.join();
    println!(
        "  streamed {} samples ({} bytes) in {:.2?}",
        stream_cap.metadata.sample_count,
        stream_cap.samples.len(),
        started.elapsed()
    );
    summarize_channels(&stream_cap.samples);
}

fn summarize_channels(samples: &[u8]) {
    let mut high = [0u64; 16];
    let mut edges = [0u64; 16];
    let mut prev: Option<u16> = None;
    let total = (samples.len() / 2) as u64;
    for pair in samples.chunks_exact(2) {
        let word = u16::from_le_bytes([pair[0], pair[1]]);
        for ch in 0..16 {
            if (word >> ch) & 1 != 0 {
                high[ch] += 1;
            }
        }
        if let Some(p) = prev {
            let diff = p ^ word;
            if diff != 0 {
                for ch in 0..16 {
                    if (diff >> ch) & 1 != 0 {
                        edges[ch] += 1;
                    }
                }
            }
        }
        prev = Some(word);
    }
    if total == 0 {
        println!("  (no samples)");
        return;
    }
    for ch in 0..16 {
        if high[ch] > 0 || edges[ch] > 0 {
            println!(
                "  D{ch:<2}: high={}/{} ({:.1}%), edges={}",
                high[ch],
                total,
                (high[ch] as f64) * 100.0 / (total as f64),
                edges[ch]
            );
        }
    }
}
