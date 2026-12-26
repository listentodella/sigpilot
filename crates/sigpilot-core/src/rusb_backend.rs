use std::{
    collections::HashSet,
    env, fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, OnceLock,
    },
    time::{Duration, Instant},
};

use chrono::Utc;
use rusb::{Context, DeviceDescriptor, DeviceHandle, UsbContext};

use crate::{
    capture::{
        align_cross_sample_count, build_capture_register_script_for_channels,
        build_pxview_pwm0_register_script, capture_profile_from_settings,
        decode_cross_data_to_physical_channels, pxview_capture_transfer_size,
        pxview_cross_raw_byte_count, pxview_trigger_position, resolve_enabled_channels,
        sample_count_from_settings, supported_samplerates, unitsize_for_channel_count,
    },
    device::{DeviceDescriptor as DriverDescriptor, DeviceDriver, DriverIsolation},
    error::{CoreError, Result},
    models::{
        Bitstreams, CaptureData, CaptureMetadata, CaptureMode, CaptureProgress, CaptureSettings,
        CaptureTriggerMetadata, DeviceInfo, DeviceKind, DiagnosticEvent, DiagnosticLevel,
        ExternalTriggerMode, HardwareCaptureCapabilities, PwmConfiguration, PwmSettings,
    },
    protocol,
    pxview_profile::{
        pxlogic_capture_capabilities_from_profile, resolve_pxlogic_capture_plan,
        resolve_pxlogic_device_profile, PxUsbSpeed, PxlogicDeviceProfile,
        PXLOGIC_32_CHANNEL_HARDWARE_DEPTH_BITS,
    },
    transport::CaptureBackend,
};

const TRIGGER_STATUS_POLL_INTERVAL: Duration = Duration::from_millis(50);
const STREAM_DMA_PAGE_BYTES: u64 = 4096;
const STREAM_TARGET_READ_MS: u64 = 20;
const STREAM_MAX_PAGE_MS: u64 = 100;
const STREAM_READY_SAMPLES: u64 = 128;
const USB_ACCESS_RETRY_DELAYS: [Duration; 4] = [
    Duration::from_millis(50),
    Duration::from_millis(150),
    Duration::from_millis(300),
    Duration::from_millis(500),
];

static USB_CONTEXT: OnceLock<std::result::Result<Context, String>> = OnceLock::new();

#[derive(Debug, Default, Clone)]
pub struct RusbBackend;

type TraceSink<'a> = dyn FnMut(DiagnosticEvent) + 'a;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ControlStatus {
    sync_cur_sample: u64,
    trig_out_validset: u32,
    real_pos: u32,
}

#[derive(Debug, Default)]
struct TriggerStatusGate {
    baseline: Option<ControlStatus>,
    observed_clear: bool,
}

impl TriggerStatusGate {
    fn new(baseline: Option<ControlStatus>) -> Self {
        Self {
            baseline,
            observed_clear: baseline.is_none_or(|status| status.trig_out_validset == 0),
        }
    }

    fn accepts(&mut self, status: ControlStatus) -> bool {
        if status.trig_out_validset == 0 {
            self.observed_clear = true;
            return false;
        }
        self.observed_clear
            || self.baseline.is_some_and(|baseline| {
                baseline.trig_out_validset != status.trig_out_validset
                    || baseline.real_pos != status.real_pos
            })
    }
}

fn trigger_metadata_from_status(
    settings: &CaptureSettings,
    status: ControlStatus,
) -> Option<CaptureTriggerMetadata> {
    (settings.trigger_enabled && status.trig_out_validset != 0).then_some(CaptureTriggerMetadata {
        sample_index: u64::from(status.real_pos),
        channel: settings.trigger_channel,
        kind: Some(settings.trigger_kind),
        protocol: None,
    })
}

fn publish_trigger_status(
    settings: &CaptureSettings,
    status: ControlStatus,
    gate: &mut TriggerStatusGate,
    trigger: &mut Option<CaptureTriggerMetadata>,
    on_trigger: &mut dyn FnMut(&CaptureTriggerMetadata),
    sink: &mut TraceSink<'_>,
) {
    if trigger.is_some() {
        return;
    }
    if settings.trigger_enabled && !gate.accepts(status) {
        return;
    }
    let Some(metadata) = trigger_metadata_from_status(settings, status) else {
        return;
    };
    trace(
        sink,
        "trigger",
        format!(
            "hardware trigger hit on D{} ({:?}) at sample {}; status=0x{:08x}, sync_cur_sample={}",
            metadata.channel,
            metadata.kind,
            metadata.sample_index,
            status.trig_out_validset,
            status.sync_cur_sample
        ),
    );
    on_trigger(&metadata);
    *trigger = Some(metadata);
}

#[derive(Debug, Default)]
struct UsbIdentityProbe {
    manufacturer: Option<String>,
    product: Option<String>,
    serial_number: Option<String>,
    logic_mode: Option<u32>,
    profile: Option<&'static PxlogicDeviceProfile>,
    ready: bool,
    error: Option<String>,
}

fn trace(sink: &mut TraceSink<'_>, phase: impl Into<String>, message: impl Into<String>) {
    sink(DiagnosticEvent {
        phase: phase.into(),
        level: DiagnosticLevel::Info,
        message: message.into(),
    });
}

fn trace_warn(sink: &mut TraceSink<'_>, phase: impl Into<String>, message: impl Into<String>) {
    sink(DiagnosticEvent {
        phase: phase.into(),
        level: DiagnosticLevel::Warn,
        message: message.into(),
    });
}

fn trace_stream_budget(
    settings: &CaptureSettings,
    channel_count: u8,
    speed: rusb::Speed,
    sink: &mut TraceSink<'_>,
) {
    if !matches!(settings.mode, CaptureMode::Stream) {
        return;
    }

    let bytes_per_second = settings
        .sample_rate_hz
        .saturating_mul(u64::from(channel_count))
        / 8;
    let practical_limit = match speed {
        rusb::Speed::Super | rusb::Speed::SuperPlus => 320 * 1024 * 1024,
        rusb::Speed::High => 36 * 1024 * 1024,
        _ => 1 * 1024 * 1024,
    };
    trace(
        sink,
        "stream",
        format!(
            "estimated raw rate {:.1} MB/s",
            bytes_per_second as f64 / (1024.0 * 1024.0)
        ),
    );
    if bytes_per_second > practical_limit {
        trace_warn(
            sink,
            "stream",
            format!(
                "requested stream rate is above the practical {:?} USB budget; reduce rate or channels for sustained capture",
                speed
            ),
        );
    }
}

impl RusbBackend {
    pub fn load_bitstreams() -> Result<Option<Bitstreams>> {
        if let Some(bitstreams) = Self::load_bitstreams_from_env()? {
            return Ok(Some(bitstreams));
        }

        for dir in bitstream_search_dirs() {
            if let Some(bitstreams) = load_bitstreams_from_dir(&dir)? {
                return Ok(Some(bitstreams));
            }
        }

        Ok(None)
    }

    pub fn load_bitstreams_from_env() -> Result<Option<Bitstreams>> {
        let reset = crate::product_env("SIGPILOT_FPGA_RESET").map(PathBuf::from);
        let main = crate::product_env("SIGPILOT_FPGA_MAIN").map(PathBuf::from);
        match (reset, main) {
            (Some(reset), Some(main)) => Ok(Some(Bitstreams {
                reset: fs::read(reset)?,
                main: fs::read(main)?,
            })),
            _ => Ok(None),
        }
    }

    pub fn load_bitstreams_from_dir(dir: impl AsRef<Path>) -> Result<Option<Bitstreams>> {
        load_bitstreams_from_dir(dir.as_ref())
    }

    /// Loads the PXView-provided CH569 application firmware. Updating this
    /// firmware is intentionally a separate, explicit operation because the
    /// device disconnects and re-enumerates immediately after the reset.
    pub fn load_mcu_firmware() -> Result<Option<Vec<u8>>> {
        if let Some(path) = crate::product_env("SIGPILOT_MCU_FIRMWARE") {
            return Ok(Some(fs::read(path)?));
        }

        for dir in firmware_search_dirs() {
            let firmware = dir.join("SCI_LOGIC.bin");
            if firmware.is_file() {
                return Ok(Some(fs::read(firmware)?));
            }
        }
        Ok(None)
    }

    /// Programs the PXView CH569 MCU application firmware, then resets the
    /// device. Callers must rediscover the device before any further USB I/O.
    pub fn flash_mcu_firmware_with_trace(
        &self,
        device_id: &str,
        firmware: &[u8],
        sink: &mut TraceSink<'_>,
    ) -> Result<()> {
        const MCU_FIRMWARE_BLOCK_BYTES: usize = 48 * 1024;
        const MCU_FIRMWARE_COPIES: usize = 3;

        if firmware.is_empty() || firmware.len() > MCU_FIRMWARE_BLOCK_BYTES {
            return Err(CoreError::Decode(format!(
                "invalid SCI_LOGIC.bin size {}; expected 1..={MCU_FIRMWARE_BLOCK_BYTES} bytes",
                firmware.len()
            )));
        }

        trace(
            sink,
            "firmware",
            format!("opening {device_id} for MCU upgrade"),
        );
        let mut handle = self.open_device(device_id)?;
        Self::claim_pxlogic_interfaces(&mut handle)?;
        let previous = Self::read_register(&mut handle, protocol::REG_FIRMWARE_VERSION)?;
        trace(
            sink,
            "firmware",
            format!(
                "programming SCI_LOGIC.bin: current=0x{previous:08x}, target=0x{:08x}",
                protocol::EXPECTED_FIRMWARE_VERSION
            ),
        );

        // Exact PXView layout: a 48 KiB FF-padded image at offset 48 KiB,
        // duplicated three times before a single mode-0 EP 0x03 transfer.
        let mut block = vec![0xff; MCU_FIRMWARE_BLOCK_BYTES];
        block[..firmware.len()].copy_from_slice(firmware);
        let mut payload = Vec::with_capacity(MCU_FIRMWARE_BLOCK_BYTES * MCU_FIRMWARE_COPIES);
        for _ in 0..MCU_FIRMWARE_COPIES {
            payload.extend_from_slice(&block);
        }
        // PXView clears only the loader endpoint here. Clearing the capture
        // endpoints can perturb a newly attached SuperSpeed device before its
        // first FPGA configuration.
        if let Err(error) = handle.clear_halt(protocol::BULK_EP_DATA_OUT) {
            trace_warn(
                sink,
                "firmware",
                format!("clear_halt 0x03 before MCU upload failed: {error}"),
            );
        }
        let base_addr = MCU_FIRMWARE_BLOCK_BYTES as u32;
        let end_addr = base_addr + u32::try_from(payload.len()).expect("fixed MCU payload");
        trace(sink, "firmware", "programming MCU loader range");
        Self::write_register_with_trace(
            &mut handle,
            protocol::REG_WRITE_DATA_START,
            base_addr,
            sink,
        )?;
        Self::write_register_with_trace(&mut handle, protocol::REG_WRITE_DATA_END, end_addr, sink)?;
        Self::write_register_with_trace(&mut handle, protocol::REG_WRITE_DATA_MODE, 0, sink)?;
        trace(
            sink,
            "firmware",
            format!("writing {} MCU firmware bytes to EP 0x03", payload.len()),
        );
        bulk_write_exact(&mut handle, protocol::BULK_EP_DATA_OUT, &payload, 0)?;
        trace(sink, "firmware", "MCU image written; requesting USB reset");
        // The CH569 drops USB as soon as this register write reaches the
        // device. PXView does not require the ACK here either: successful
        // re-enumeration and a version read below are the authoritative proof.
        if let Err(error) = Self::write_register(&mut handle, protocol::REG_DEVICE_RESET, 0) {
            trace_warn(
                sink,
                "firmware",
                format!("USB disconnected while acknowledging MCU reset (expected): {error}"),
            );
        }
        let _ = handle.release_interface(1);
        let _ = handle.release_interface(0);
        trace(
            sink,
            "firmware",
            "MCU upgrade submitted; wait for device re-enumeration before preparing the FPGA",
        );
        Ok(())
    }

    pub fn prepare_device_with_trace(
        &self,
        device_id: &str,
        bitstreams: Option<&Bitstreams>,
        sink: &mut TraceSink<'_>,
    ) -> Result<()> {
        let bitstreams = bitstreams.ok_or(CoreError::MissingBitstreams)?;
        let prepare_started_at = Instant::now();
        tracing::info!(
            target: "sigpilot::device",
            device_id,
            reset_bitstream_bytes = bitstreams.reset.len(),
            main_bitstream_bytes = bitstreams.main.len(),
            "preparing PXLogic device"
        );
        trace(sink, "prepare", format!("opening {device_id}"));
        let mut handle = self.open_device(device_id)?;
        trace(sink, "prepare", "claiming USB interfaces 0 and 1");
        Self::claim_pxlogic_interfaces(&mut handle)?;
        let firmware_version = Self::read_register(&mut handle, protocol::REG_FIRMWARE_VERSION)?;
        if firmware_version != protocol::EXPECTED_FIRMWARE_VERSION {
            // A version mismatch is why `prepare` can take seconds, so it is a
            // lifecycle transition rather than a curiosity.
            tracing::warn!(
                target: "sigpilot::device",
                device_id,
                found_firmware = format!("0x{firmware_version:08x}"),
                expected_firmware = format!("0x{:08x}", protocol::EXPECTED_FIRMWARE_VERSION),
                "MCU firmware version differs from PXView; reflashing before FPGA prepare"
            );
            trace_warn(
                sink,
                "firmware",
                format!(
                    "MCU firmware version 0x{firmware_version:08x} differs from PXView expected 0x{:08x}; upgrading before FPGA prepare",
                    protocol::EXPECTED_FIRMWARE_VERSION,
                ),
            );
            let _ = handle.release_interface(1);
            let _ = handle.release_interface(0);
            drop(handle);

            let firmware = Self::load_mcu_firmware()?.ok_or_else(|| {
                CoreError::Decode(
                    "MCU firmware is missing; expected resources/firmware/SCI_LOGIC.bin"
                        .to_string(),
                )
            })?;
            self.flash_mcu_firmware_with_trace(device_id, &firmware, sink)?;
            handle = self.wait_for_updated_device(device_id, sink)?;
        } else {
            trace(
                sink,
                "firmware",
                format!("MCU firmware version 0x{firmware_version:08x} matches PXView"),
            );
        }
        trace(
            sink,
            "prepare",
            format!(
                "bitstreams loaded: reset={} bytes, main={} bytes",
                bitstreams.reset.len(),
                bitstreams.main.len()
            ),
        );
        trace(sink, "prepare", "uploading reset bitstream");
        Self::upload_bitstream_with_trace(&mut handle, &bitstreams.reset, 4, "reset", sink)?;
        trace(sink, "prepare", "uploading main bitstream");
        Self::upload_bitstream_with_trace(&mut handle, &bitstreams.main, 4, "main", sink)?;
        trace(sink, "prepare", "FPGA upload complete, waiting 100 ms");
        std::thread::sleep(Duration::from_millis(100));
        tracing::info!(
            target: "sigpilot::device",
            device_id,
            // The version read *before* the reflash decision, so the branch is
            // what matters here and not a post-flash claim.
            firmware_before = format!("0x{firmware_version:08x}"),
            elapsed_ms = prepare_started_at.elapsed().as_secs_f64() * 1_000.0,
            "PXLogic device ready"
        );
        Ok(())
    }

    pub fn configure_pwm0_with_trace(
        &self,
        device_id: &str,
        settings: &PwmSettings,
        sink: &mut TraceSink<'_>,
    ) -> Result<PwmConfiguration> {
        let (configuration, script) = build_pxview_pwm0_register_script(settings)?;
        trace(sink, "pwm0", format!("opening {device_id}"));
        let mut handle = self.open_device(device_id)?;
        trace(sink, "pwm0", "claiming USB interfaces 0 and 1");
        Self::claim_pxlogic_interfaces(&mut handle)?;
        for write in script {
            Self::write_register_with_trace(&mut handle, write.addr, write.value, sink)?;
        }
        let _ = handle.release_interface(0);
        let _ = handle.release_interface(1);
        trace(
            sink,
            "pwm0",
            format!(
                "configured: enabled={}, requested={:.3} Hz at {:.3}%, effective={:.3} Hz at {:.3}%",
                configuration.enabled,
                configuration.requested_frequency_hz,
                configuration.requested_duty_percent,
                configuration.effective_frequency_hz,
                configuration.effective_duty_percent
            ),
        );
        Ok(configuration)
    }

    pub fn capture_with_trace(
        &self,
        settings: &CaptureSettings,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(CaptureProgress),
        sink: &mut TraceSink<'_>,
    ) -> Result<CaptureData> {
        self.capture_with_trace_streaming(
            settings,
            cancel,
            progress,
            sink,
            &mut |_| {},
            &mut |_| {},
            &mut |_, _| {},
            &mut |_| {},
        )
    }

    pub fn capture_with_trace_streaming(
        &self,
        settings: &CaptureSettings,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(CaptureProgress),
        sink: &mut TraceSink<'_>,
        started: &mut dyn FnMut(&CaptureMetadata),
        on_samples: &mut dyn FnMut(&[u8]),
        on_cross_lanes: &mut dyn FnMut(&[u8], &[u8]),
        on_trigger: &mut dyn FnMut(&CaptureTriggerMetadata),
    ) -> Result<CaptureData> {
        trace(sink, "capture", format!("opening {}", settings.device_id));
        let capture_started_at = Instant::now();
        let mut handle = self.open_device(&settings.device_id)?;
        let speed = handle.device().speed();
        let superspeed = matches!(speed, rusb::Speed::Super | rusb::Speed::SuperPlus);
        let desc = handle.device().device_descriptor()?;
        trace(sink, "capture", format!("USB link speed: {speed:?}"));
        trace(sink, "capture", "claiming USB interfaces 0 and 1");
        Self::claim_pxlogic_interfaces(&mut handle)?;

        let mut effective_settings = settings.clone();
        let mut hardware_depth_bits = PXLOGIC_32_CHANNEL_HARDWARE_DEPTH_BITS;
        if let Some(profile) = Self::resolve_profile_for_capture(
            &mut handle,
            desc.vendor_id(),
            desc.product_id(),
            speed,
            sink,
        ) {
            hardware_depth_bits = profile.hardware_depth_bits;
            let plan = resolve_pxlogic_capture_plan(
                profile,
                settings.mode,
                settings.channel_count,
                settings.sample_rate_hz,
            )?;
            tracing::debug!(
                target: "sigpilot::device",
                device_id = settings.device_id.as_str(),
                profile_model = profile.model,
                profile_vendor = profile.vendor,
                usb_speed = format!("{:?}", profile.usb_speed),
                logic_mode = profile.logic_mode,
                hardware_depth_bits,
                channel_mode = plan.channel_mode.id.pxview_name(),
                "resolved a PXView device profile for this capture"
            );
            trace(
                sink,
                "profile",
                format!(
                    "selected {} / {} for {:?}: {}",
                    plan.profile.model,
                    plan.profile.vendor,
                    settings.mode,
                    plan.channel_mode.description
                ),
            );
            if plan.channel_count != settings.channel_count {
                // The two cappings below are the whole point of the profile
                // table, and a capture that comes back short looks identical to
                // a driver bug unless the log says which number was reduced.
                tracing::warn!(
                    target: "sigpilot::device",
                    device_id = settings.device_id.as_str(),
                    profile_model = plan.profile.model,
                    requested_channels = settings.channel_count,
                    granted_channels = plan.channel_count,
                    "profile capped the requested channel count"
                );
                trace_warn(
                    sink,
                    "profile",
                    format!(
                        "capping requested channels {} -> {} for {}",
                        settings.channel_count, plan.channel_count, plan.profile.model
                    ),
                );
            }
            if plan.sample_rate_hz != settings.sample_rate_hz {
                tracing::warn!(
                    target: "sigpilot::device",
                    device_id = settings.device_id.as_str(),
                    channel_mode = plan.channel_mode.id.pxview_name(),
                    requested_sample_rate_hz = settings.sample_rate_hz,
                    granted_sample_rate_hz = plan.sample_rate_hz,
                    "profile capped the requested sample rate"
                );
                trace_warn(
                    sink,
                    "profile",
                    format!(
                        "capping requested samplerate {} Hz -> {} Hz for {}",
                        settings.sample_rate_hz, plan.sample_rate_hz, plan.channel_mode.description
                    ),
                );
            }
            effective_settings.channel_count = plan.channel_count;
            effective_settings.sample_rate_hz = plan.sample_rate_hz;
        } else {
            // No profile means the capture runs on generic defaults. Worth a
            // warning: the UI still offered the user rates and channel counts
            // that came from somewhere, and this is where they stopped applying.
            tracing::warn!(
                target: "sigpilot::device",
                device_id = settings.device_id.as_str(),
                vid = format!("{:04x}", desc.vendor_id()),
                pid = format!("{:04x}", desc.product_id()),
                speed = format!("{:?}", speed),
                requested_channels = settings.channel_count,
                "no PXView profile matched; falling back to generic defaults"
            );
            effective_settings.channel_count = Self::resolve_capture_channel_count(
                &mut handle,
                &settings.device_id,
                settings.channel_count,
                sink,
            );
        }

        let channel_count = effective_settings.channel_count;
        let enabled_channels =
            resolve_enabled_channels(channel_count, &effective_settings.enabled_channels)?;
        effective_settings.enabled_channels = enabled_channels.clone();
        let enabled_channel_count = u8::try_from(enabled_channels.len())
            .map_err(|_| CoreError::InvalidChannelCount(channel_count))?;
        let unitsize = unitsize_for_channel_count(channel_count)?;
        let requested_sample_count = sample_count_from_settings(&effective_settings, unitsize)?;
        let sample_count = align_cross_sample_count(requested_sample_count)?;
        let factor = stream_decimation(&effective_settings, enabled_channel_count);
        let wire_settings = CaptureSettings {
            sample_rate_hz: effective_settings.sample_rate_hz * factor as u64,
            ..effective_settings.clone()
        };
        let target_raw_bytes = pxview_cross_raw_byte_count(sample_count, enabled_channel_count)?
            .checked_mul(factor as u64)
            .ok_or(CoreError::InvalidCaptureDuration)?;
        let target_decoded_bytes = sample_count
            .checked_mul(u64::from(unitsize))
            .ok_or(CoreError::InvalidCaptureDuration)?;
        let target_decoded_len =
            usize::try_from(target_decoded_bytes).map_err(|_| CoreError::InvalidCaptureDuration)?;
        let captured_at = Utc::now();
        let stream_metadata = CaptureMetadata {
            version: 1,
            source_device: settings.device_id.clone(),
            sample_rate_hz: effective_settings.sample_rate_hz,
            channel_count,
            enabled_channels: enabled_channels.clone(),
            unitsize,
            sample_count: 0,
            captured_at,
            labels: (0..channel_count)
                .map(|index| format!("D{index}"))
                .collect(),
            trigger: None,
        };
        let transfer_size = capture_transfer_size(&wire_settings, enabled_channel_count, superspeed)?;
        // Logged after the transfer size is resolved so the one line that opens
        // the capture carries every number a maintainer needs to explain a short
        // one: rate, geometry, sample count, and the read size itself.
        tracing::info!(
            target: "sigpilot::capture",
            device_id = settings.device_id.as_str(),
            mode = format!("{:?}", effective_settings.mode),
            sample_rate_hz = effective_settings.sample_rate_hz,
            wire_rate_hz = wire_settings.sample_rate_hz,
            factor,
            channels = channel_count,
            enabled_channels = enabled_channels.len(),
            sample_count,
            target_raw_bytes,
            target_decoded_bytes,
            transfer_size,
            superspeed,
            "PXLogic capture started"
        );
        started(&stream_metadata);
        trace(
            sink,
            "capture",
            format!(
                "settings: {} Hz, physical_span={} channels, enabled={:?} ({} lanes), {} samples, {} raw bytes, {} decoded bytes, transfer={} bytes, mode={:?}, decode_cross={}, threshold={:.2} V, trigger={}, trigger_channel=D{}, trigger_kind={:?}, glitch_filter={}",
                effective_settings.sample_rate_hz,
                channel_count,
                enabled_channels,
                enabled_channel_count,
                sample_count,
                target_raw_bytes,
                target_decoded_bytes,
                transfer_size,
                effective_settings.mode,
                effective_settings.decode_cross,
                effective_settings.threshold_volts,
                effective_settings.trigger_enabled,
                effective_settings.trigger_channel,
                effective_settings.trigger_kind,
                effective_settings.glitch_filter_enabled
            ),
        );
        if factor > 1 {
            trace(
                sink,
                "stream",
                format!(
                    "low-rate stream: {} Hz on device, keeping every {factor} samples for {} Hz output",
                    wire_settings.sample_rate_hz, effective_settings.sample_rate_hz
                ),
            );
        }
        trace_stream_budget(&wire_settings, enabled_channel_count, speed, sink);
        let mut capture_profile =
            capture_profile_from_settings(&effective_settings, channel_count)?;
        capture_profile.trigger_pos = pxview_trigger_position(
            &effective_settings,
            sample_count,
            enabled_channel_count,
            hardware_depth_bits,
        )?;
        trace(
            sink,
            "trigger",
            format!(
                "requested position={}%, programmed pre-trigger samples={}",
                effective_settings.trigger_position_percent, capture_profile.trigger_pos
            ),
        );
        let mut script = build_capture_register_script_for_channels(
            transfer_size as u32,
            target_raw_bytes,
            channel_count,
            &enabled_channels,
            wire_settings.sample_rate_hz,
            capture_profile,
        )?;

        trace(sink, "registers", "reset block pointer");
        Self::write_register(&mut handle, protocol::REG_BLOCK_START, 0)?;
        // PXView clears only the active stream receive endpoints immediately
        // before programming capture registers. Clearing the register or FPGA
        // loader endpoints makes this U3 device reject the next control write.
        trace(sink, "capture", "clearing PXView stream receive endpoints");
        let _ = handle.clear_halt(protocol::BULK_EP_DATA_IN);
        let _ = handle.clear_halt(0x04);
        let _ = handle.clear_halt(0x84);
        trace(
            sink,
            "registers",
            format!("writing {} capture registers", script.len()),
        );
        let start_write = script.pop().ok_or_else(|| {
            CoreError::Decode("capture register script is missing the start command".to_string())
        })?;
        if start_write.addr != protocol::REG_STREAM_START
            || start_write.value != protocol::STREAM_START_FLAGS
        {
            return Err(CoreError::Decode(
                "capture register script does not end with the start command".to_string(),
            ));
        }
        for write in script {
            Self::write_register_with_trace(&mut handle, write.addr, write.value, sink)?;
        }
        let trigger_status_baseline = effective_settings
            .trigger_enabled
            .then(|| Self::trace_control_status(&mut handle, sink, "armed before start", true))
            .flatten();
        let mut trigger_gate = TriggerStatusGate::new(trigger_status_baseline);
        Self::write_register_with_trace(&mut handle, start_write.addr, start_write.value, sink)?;
        let mut hardware_trigger = None;
        let initial_status = Self::trace_control_status(&mut handle, sink, "after start", true);
        if let Some(status) = initial_status {
            publish_trigger_status(
                &effective_settings,
                status,
                &mut trigger_gate,
                &mut hardware_trigger,
                on_trigger,
                sink,
            );
        }
        if free_running_stream(&effective_settings)
            && initial_status.is_none_or(|status| status.trig_out_validset == 0)
        {
            let wait = Duration::from_micros(
                (STREAM_READY_SAMPLES * 1_000_000)
                    .div_ceil(wire_settings.sample_rate_hz.max(1))
                    .clamp(1_000, 64_000),
            );
            sleep_with_capture_cancellation(wait, &cancel, &mut handle)?;
            Self::trace_control_status(&mut handle, sink, "stream ready", true);
        }
        let data_endpoint = if matches!(effective_settings.mode, CaptureMode::Buffer) {
            if effective_settings.trigger_enabled {
                trace(
                    sink,
                    "trigger",
                    "waiting for the hardware trigger before requesting DDR data",
                );
                let mut last_wait_trace = Instant::now();
                while hardware_trigger.is_none() {
                    if cancel.load(Ordering::Acquire) {
                        let _ = Self::write_register(
                            &mut handle,
                            protocol::REG_STREAM_START,
                            protocol::STREAM_STOP_FLAGS,
                        );
                        return Err(CoreError::Cancelled);
                    }
                    if let Some(status) =
                        Self::trace_control_status(&mut handle, sink, "waiting for trigger", false)
                    {
                        publish_trigger_status(
                            &effective_settings,
                            status,
                            &mut trigger_gate,
                            &mut hardware_trigger,
                            on_trigger,
                            sink,
                        );
                    }
                    if hardware_trigger.is_none() {
                        if last_wait_trace.elapsed() >= Duration::from_secs(1) {
                            last_wait_trace = Instant::now();
                            trace(sink, "trigger", "trigger condition has not been met");
                        }
                        std::thread::sleep(TRIGGER_STATUS_POLL_INTERVAL);
                    }
                }

                let post_trigger_samples =
                    sample_count.saturating_sub(u64::from(capture_profile.trigger_pos));
                let settle = buffer_samples_settle_duration(
                    post_trigger_samples,
                    effective_settings.sample_rate_hz,
                );
                trace(
                    sink,
                    "trigger",
                    format!(
                        "trigger received; waiting {:.3} s for {} post-trigger samples",
                        settle.as_secs_f64(),
                        post_trigger_samples
                    ),
                );
                sleep_with_capture_cancellation(settle, &cancel, &mut handle)?;
            } else {
                let settle =
                    buffer_samples_settle_duration(sample_count, effective_settings.sample_rate_hz);
                trace(
                    sink,
                    "buffer",
                    format!("waiting {} ms before DDR read request", settle.as_millis()),
                );
                sleep_with_capture_cancellation(settle, &cancel, &mut handle)?;
            }
            let request_bytes = target_raw_bytes
                .checked_add(transfer_size as u64)
                .ok_or_else(|| CoreError::Decode("buffer read byte count overflow".to_string()))?;
            trace(
                sink,
                "buffer",
                format!(
                    "requesting DDR read: base=0x{:x}, bytes={request_bytes}, endpoint=0x{:02x}",
                    protocol::DATA_READ_BASE_ADDR,
                    protocol::BULK_EP_BUFFER_DATA_IN
                ),
            );
            Self::request_ddr_read(
                &mut handle,
                protocol::DATA_READ_BASE_ADDR,
                request_bytes,
                protocol::DATA_MODE_FPGA_DDR,
            )?;
            protocol::BULK_EP_BUFFER_DATA_IN
        } else {
            protocol::BULK_EP_DATA_IN
        };

        let initial_capacity = target_decoded_len
            .min(8 * 1024 * 1024)
            .saturating_add(transfer_size);
        // PXView tags every PXLogic logic payload as LA_CROSS_DATA. Each stripe contains
        // one 64-sample word per enabled channel, including the 1/2/4/8-channel modes.
        let decode_cross = effective_settings.decode_cross;
        let mut raw = Vec::with_capacity(if decode_cross { 0 } else { initial_capacity });
        let mut decoded_samples = Vec::with_capacity(initial_capacity.min(target_decoded_len));
        let mut published_raw_len = 0usize;
        let mut cross = CrossStream {
            factor,
            pending: Vec::with_capacity(if decode_cross {
                usize::from(enabled_channel_count) * 8 * factor + transfer_size
            } else {
                0
            }),
        };
        let mut bytes_read = 0u64;
        let mut buffer = vec![0u8; transfer_size];
        let read_poll_timeout = capture_read_poll_timeout();
        let stall_timeout =
            capture_stall_timeout(&wire_settings, enabled_channel_count, transfer_size);
        let mut idle_poll_count = 0u32;
        let mut last_data_at = Instant::now();
        let mut last_bulk_trace = Instant::now()
            .checked_sub(Duration::from_secs(1))
            .unwrap_or_else(Instant::now);
        let mut last_trigger_status_poll = Instant::now();
        let mut cancelled = false;
        trace(
            sink,
            "bulk",
            format!(
                "starting data IN reads on endpoint 0x{data_endpoint:02x}; cancel poll={} ms, stall timeout={}",
                read_poll_timeout.as_millis(),
                stall_timeout
                    .map(|timeout| format!("{:.1} s", timeout.as_secs_f64()))
                    .unwrap_or_else(|| "disabled while waiting for trigger".to_string())
            ),
        );
        while bytes_read < target_raw_bytes {
            if cancel.load(Ordering::Acquire) {
                cancelled = true;
                break;
            }
            match handle.read_bulk(data_endpoint, &mut buffer, read_poll_timeout) {
                Ok(read) => {
                    if read == 0 {
                        idle_poll_count = idle_poll_count.saturating_add(1);
                    } else {
                        let accepted = (read as u64).min(target_raw_bytes - bytes_read) as usize;
                        bytes_read += accepted as u64;
                        if decode_cross {
                            cross.publish(
                                &buffer[..accepted],
                                channel_count,
                                &enabled_channels,
                                &mut decoded_samples,
                                on_samples,
                                on_cross_lanes,
                            )?;
                        } else {
                            raw.extend_from_slice(&buffer[..accepted]);
                            publish_aligned_stream_samples(
                                &raw,
                                unitsize,
                                &mut published_raw_len,
                                on_samples,
                            )?;
                        }
                        idle_poll_count = 0;
                        last_data_at = Instant::now();
                        if last_bulk_trace.elapsed() >= Duration::from_millis(500)
                            || bytes_read >= target_raw_bytes
                        {
                            last_bulk_trace = Instant::now();
                            trace(
                                sink,
                                "bulk",
                                format!(
                                    "read {read} bytes, total {}/{}",
                                    bytes_read, target_raw_bytes
                                ),
                            );
                        }
                        let samples_read = if decode_cross {
                            decoded_samples.len() as u64 / u64::from(unitsize)
                        } else {
                            bytes_read.saturating_mul(8) / u64::from(enabled_channel_count)
                        };
                        progress(CaptureProgress {
                            bytes_read,
                            bytes_expected: target_raw_bytes,
                            samples_read: samples_read.min(sample_count),
                            // Report the bytes actually held, not the Vec's
                            // allocated capacity. Capacity grows by doubling, so
                            // it overshoots the data (up to ~2x) and made the
                            // memory readout climb in 32/64/128/256/512/1024 MB
                            // steps that never lined up with the configured
                            // limit. `len` is the number the limit is about.
                            sample_memory_bytes: if decode_cross {
                                decoded_samples.len() as u64
                            } else {
                                raw.len() as u64
                            },
                        });
                    }
                }
                Err(rusb::Error::Timeout) => {
                    idle_poll_count = idle_poll_count.saturating_add(1);
                }
                Err(error) => {
                    let _ = Self::write_register(
                        &mut handle,
                        protocol::REG_STREAM_START,
                        protocol::STREAM_STOP_FLAGS,
                    );
                    return Err(CoreError::from(error));
                }
            }
            if idle_poll_count == 0
                && hardware_trigger.is_none()
                && effective_settings.trigger_enabled
                && last_trigger_status_poll.elapsed() >= TRIGGER_STATUS_POLL_INTERVAL
            {
                last_trigger_status_poll = Instant::now();
                if let Some(status) =
                    Self::trace_control_status(&mut handle, sink, "while streaming", false)
                {
                    publish_trigger_status(
                        &effective_settings,
                        status,
                        &mut trigger_gate,
                        &mut hardware_trigger,
                        on_trigger,
                        sink,
                    );
                }
            }
            if idle_poll_count > 0 {
                if cancel.load(Ordering::Acquire) {
                    cancelled = true;
                    break;
                }
                let idle = last_data_at.elapsed();
                if stall_timeout.is_some_and(|timeout| idle >= timeout) {
                    let _ = Self::write_register(
                        &mut handle,
                        protocol::REG_STREAM_START,
                        protocol::STREAM_STOP_FLAGS,
                    );
                    // A stall is the failure users actually report, and the two
                    // numbers that explain it are how far it got and how long it
                    // had been quiet.
                    tracing::error!(
                        target: "sigpilot::transport",
                        device_id = settings.device_id.as_str(),
                        endpoint = format!("0x{data_endpoint:02x}"),
                        bytes_read,
                        target_raw_bytes,
                        sample_rate_hz = effective_settings.sample_rate_hz,
                        idle_ms = idle.as_secs_f64() * 1_000.0,
                        idle_polls = idle_poll_count,
                        "bulk endpoint stopped producing data; ending the capture"
                    );
                    return Err(CoreError::Usb(format!(
                        "bulk endpoint 0x{data_endpoint:02x} produced no data for {:.1} s",
                        idle.as_secs_f64()
                    )));
                }
                if idle_poll_count == 1 || idle_poll_count % 20 == 0 {
                    trace(
                        sink,
                        "bulk",
                        format!(
                            "waiting for endpoint 0x{data_endpoint:02x}: {:.1} s without data",
                            idle.as_secs_f64()
                        ),
                    );
                }
                let should_log_status = idle_poll_count == 1 || idle_poll_count % 20 == 0;
                if hardware_trigger.is_none() && effective_settings.trigger_enabled {
                    last_trigger_status_poll = Instant::now();
                    if let Some(status) = Self::trace_control_status(
                        &mut handle,
                        sink,
                        format!("waiting {:.1} s", idle.as_secs_f64()),
                        should_log_status,
                    ) {
                        publish_trigger_status(
                            &effective_settings,
                            status,
                            &mut trigger_gate,
                            &mut hardware_trigger,
                            on_trigger,
                            sink,
                        );
                    }
                } else if idle_poll_count % 20 == 0
                    || (bytes_read == 0
                        && idle_poll_count == 1
                        && free_running_stream(&effective_settings))
                {
                    Self::trace_control_status(
                        &mut handle,
                        sink,
                        format!("waiting {:.1} s", idle.as_secs_f64()),
                        true,
                    );
                }
            }
        }
        if hardware_trigger.is_none() && effective_settings.trigger_enabled {
            if let Some(status) = Self::trace_control_status(&mut handle, sink, "before stop", true)
            {
                publish_trigger_status(
                    &effective_settings,
                    status,
                    &mut trigger_gate,
                    &mut hardware_trigger,
                    on_trigger,
                    sink,
                );
            }
        }

        trace(sink, "capture", "stopping capture registers");
        let _ = Self::write_register(
            &mut handle,
            protocol::REG_STREAM_START,
            protocol::STREAM_STOP_FLAGS,
        );
        if cancelled && (bytes_read == 0 || (decode_cross && decoded_samples.is_empty())) {
            tracing::info!(
                target: "sigpilot::capture",
                device_id = settings.device_id.as_str(),
                elapsed_ms = capture_started_at.elapsed().as_secs_f64() * 1_000.0,
                "PXLogic capture cancelled before any complete samples arrived"
            );
            return Err(CoreError::Cancelled);
        }
        let samples = if decode_cross {
            trace(
                sink,
                "decode",
                format!(
                    "decoded {} raw bytes incrementally ({} byte tail discarded)",
                    bytes_read,
                    cross.pending.len()
                ),
            );
            decoded_samples
        } else {
            raw.truncate(raw.len() / usize::from(unitsize) * usize::from(unitsize));
            raw
        };
        trace(
            sink,
            "capture",
            format!("capture complete: {} bytes", samples.len()),
        );

        let captured_sample_count = if decode_cross {
            samples.len() as u64 / u64::from(unitsize)
        } else {
            bytes_read
                .saturating_mul(8)
                .checked_div(u64::from(enabled_channel_count))
                .unwrap_or(0)
                .min(sample_count)
        };

        // One line for the outcome, with the requested count beside the achieved
        // one. A capture that returned fewer samples than were asked for is the
        // report, and this is the only place both numbers exist at once.
        tracing::info!(
            target: "sigpilot::capture",
            device_id = settings.device_id.as_str(),
            outcome = if cancelled { "cancelled" } else { "completed" },
            samples = captured_sample_count,
            requested_samples = sample_count,
            bytes_read,
            target_raw_bytes,
            returned_bytes = samples.len(),
            decode_cross,
            triggered = hardware_trigger.is_some(),
            elapsed_ms = capture_started_at.elapsed().as_secs_f64() * 1_000.0,
            "PXLogic capture finished"
        );
        if captured_sample_count < sample_count && !cancelled {
            tracing::warn!(
                target: "sigpilot::capture",
                device_id = settings.device_id.as_str(),
                samples = captured_sample_count,
                requested_samples = sample_count,
                bytes_read,
                target_raw_bytes,
                "capture returned fewer samples than requested"
            );
        }

        Ok(CaptureData {
            metadata: CaptureMetadata {
                version: 1,
                source_device: settings.device_id.clone(),
                sample_rate_hz: effective_settings.sample_rate_hz,
                channel_count,
                enabled_channels,
                unitsize,
                sample_count: captured_sample_count,
                captured_at,
                labels: (0..channel_count)
                    .map(|index| format!("D{index}"))
                    .collect(),
                trigger: hardware_trigger,
            },
            samples,
        })
    }

    fn context() -> Result<Context> {
        match USB_CONTEXT.get_or_init(|| Context::new().map_err(|error| error.to_string())) {
            Ok(context) => Ok(context.clone()),
            Err(error) => Err(CoreError::Usb(format!(
                "failed to initialize the shared libusb context: {error}"
            ))),
        }
    }

    fn open_with_retry(device: &rusb::Device<Context>) -> Result<DeviceHandle<Context>> {
        for delay in USB_ACCESS_RETRY_DELAYS {
            match device.open() {
                Ok(handle) => return Ok(handle),
                Err(error) if is_transient_usb_access_error(error) => {
                    std::thread::sleep(delay);
                }
                Err(error) => {
                    return Err(CoreError::Usb(format!(
                        "failed to open the PXLogic WinUSB device: {error}"
                    )));
                }
            }
        }

        device.open().map_err(|error| {
            let mut message =
                format!("failed to open the PXLogic USB device after retrying: {error}");
            if error == rusb::Error::Access && cfg!(target_os = "linux") {
                message.push_str(
                    "; run `sudo sigpilot udev install` (or install packaging/linux/70-sigpilot-usb.rules into /etc/udev/rules.d/)",
                );
            }
            CoreError::Usb(message)
        })
    }

    fn open_device(&self, device_id: &str) -> Result<DeviceHandle<Context>> {
        let context = Self::context()?;
        let mut fallback_supported = false;
        for device in context.devices()?.iter() {
            let desc = device.device_descriptor()?;
            if !protocol::is_supported_pxlogic_id(desc.vendor_id(), desc.product_id()) {
                continue;
            }
            fallback_supported = true;
            let candidate_id = usb_device_id(
                desc.vendor_id(),
                desc.product_id(),
                device.bus_number(),
                device.address(),
            );
            if candidate_id == device_id {
                return Self::open_with_retry(&device);
            }
        }

        if fallback_supported {
            for device in context.devices()?.iter() {
                let desc = device.device_descriptor()?;
                if protocol::is_supported_pxlogic_id(desc.vendor_id(), desc.product_id()) {
                    return Self::open_with_retry(&device);
                }
            }
        }

        Err(CoreError::UnsupportedDevice)
    }

    fn claim_pxlogic_interfaces(handle: &mut DeviceHandle<Context>) -> Result<()> {
        for delay in USB_ACCESS_RETRY_DELAYS {
            match claim_pxlogic_interfaces_once(handle) {
                Ok(()) => return Ok(()),
                Err((_, error)) if is_transient_usb_access_error(error) => {
                    std::thread::sleep(delay);
                }
                Err((interface, error)) => {
                    return Err(CoreError::Usb(format!(
                        "failed to claim PXLogic USB interface {interface}: {error}"
                    )));
                }
            }
        }

        claim_pxlogic_interfaces_once(handle).map_err(|(interface, error)| {
            CoreError::Usb(format!(
                "failed to claim PXLogic USB interface {interface} after retrying: {error}"
            ))
        })
    }

    fn write_register(handle: &mut DeviceHandle<Context>, addr: u32, value: u32) -> Result<()> {
        let packet = protocol::encode_register_write(addr, value);
        bulk_write_exact(
            handle,
            protocol::BULK_EP_REG_OUT,
            &packet,
            protocol::DEFAULT_REGISTER_TIMEOUT_MS,
        )?;
        let mut ack = [0u8; 16];
        bulk_read_exact(
            handle,
            protocol::BULK_EP_REG_IN,
            &mut ack,
            protocol::DEFAULT_REGISTER_TIMEOUT_MS,
        )?;
        protocol::validate_register_ack(&ack)
    }

    fn read_register(handle: &mut DeviceHandle<Context>, addr: u32) -> Result<u32> {
        let packet = protocol::encode_register_read(addr);
        bulk_write_exact(
            handle,
            protocol::BULK_EP_REG_OUT,
            &packet,
            protocol::DEFAULT_REGISTER_TIMEOUT_MS,
        )?;
        let mut response = [0u8; 16];
        bulk_read_exact(
            handle,
            protocol::BULK_EP_REG_IN,
            &mut response,
            protocol::DEFAULT_REGISTER_TIMEOUT_MS,
        )?;
        Ok(protocol::decode_register_value(&response))
    }

    fn read_control_status(
        handle: &mut DeviceHandle<Context>,
        timeout: Duration,
    ) -> Result<ControlStatus> {
        let mut response = [0u8; 16];
        let read = handle.read_control(
            rusb::request_type(
                rusb::Direction::In,
                rusb::RequestType::Vendor,
                rusb::Recipient::Device,
            ),
            protocol::CMD_CTL_READ,
            0,
            0,
            &mut response,
            timeout,
        )?;
        if read != response.len() {
            return Err(CoreError::Usb(format!(
                "control status length mismatch: {read}/{}",
                response.len()
            )));
        }

        Ok(ControlStatus {
            sync_cur_sample: u64::from_le_bytes(
                response[0..8].try_into().expect("fixed control field"),
            ),
            trig_out_validset: u32::from_le_bytes(
                response[8..12].try_into().expect("fixed control field"),
            ),
            real_pos: u32::from_le_bytes(response[12..16].try_into().expect("fixed control field")),
        })
    }

    fn trace_control_status(
        handle: &mut DeviceHandle<Context>,
        sink: &mut TraceSink<'_>,
        label: impl Into<String>,
        log_success: bool,
    ) -> Option<ControlStatus> {
        let label = label.into();
        match Self::read_control_status(handle, Duration::from_millis(100)) {
            Ok(status) => {
                if log_success || status.trig_out_validset != 0 {
                    trace(
                        sink,
                        "status",
                        format!(
                            "{label}: sync_cur_sample={}, trig_out_validset=0x{:08x}, real_pos={}",
                            status.sync_cur_sample, status.trig_out_validset, status.real_pos
                        ),
                    );
                }
                Some(status)
            }
            Err(error) => {
                if log_success {
                    trace_warn(
                        sink,
                        "status",
                        format!("{label}: failed to read control status: {error}"),
                    );
                }
                None
            }
        }
    }

    fn wait_for_updated_device(
        &self,
        device_id: &str,
        sink: &mut TraceSink<'_>,
    ) -> Result<DeviceHandle<Context>> {
        const REENUMERATION_ATTEMPTS: usize = 30;
        const REENUMERATION_DELAY: Duration = Duration::from_millis(250);
        trace(
            sink,
            "firmware",
            "waiting for the PXLogic MCU to re-enumerate",
        );
        let mut last_error = None;
        for attempt in 1..=REENUMERATION_ATTEMPTS {
            std::thread::sleep(REENUMERATION_DELAY);
            match self.open_device(device_id).and_then(|mut handle| {
                Self::claim_pxlogic_interfaces(&mut handle)?;
                let version = Self::read_register(&mut handle, protocol::REG_FIRMWARE_VERSION)?;
                if version == protocol::EXPECTED_FIRMWARE_VERSION {
                    Ok(handle)
                } else {
                    let _ = handle.release_interface(1);
                    let _ = handle.release_interface(0);
                    Err(CoreError::Decode(format!(
                        "MCU re-enumerated with firmware 0x{version:08x}, expected 0x{:08x}",
                        protocol::EXPECTED_FIRMWARE_VERSION
                    )))
                }
            }) {
                Ok(handle) => {
                    trace(
                        sink,
                        "firmware",
                        format!("MCU re-enumerated after {attempt} check(s) with PXView firmware"),
                    );
                    return Ok(handle);
                }
                Err(error) => last_error = Some(error),
            }
        }
        Err(last_error.unwrap_or_else(|| {
            CoreError::Decode("PXLogic MCU did not re-enumerate after firmware upgrade".to_string())
        }))
    }

    fn clear_pxlogic_endpoints(handle: &mut DeviceHandle<Context>, sink: &mut TraceSink<'_>) {
        for endpoint in [
            protocol::BULK_EP_REG_OUT,
            protocol::BULK_EP_REG_IN,
            0x02,
            protocol::BULK_EP_DATA_IN,
            protocol::BULK_EP_DATA_OUT,
            protocol::BULK_EP_BUFFER_DATA_IN,
            0x04,
            0x84,
        ] {
            if let Err(error) = handle.clear_halt(endpoint) {
                trace_warn(
                    sink,
                    "prepare",
                    format!("clear_halt 0x{endpoint:02x} failed: {error}"),
                );
            }
        }
    }

    fn write_register_with_trace(
        handle: &mut DeviceHandle<Context>,
        addr: u32,
        value: u32,
        sink: &mut TraceSink<'_>,
    ) -> Result<()> {
        trace(
            sink,
            "registers",
            format!("write addr=0x{addr:08x} value=0x{value:08x}"),
        );
        match Self::write_register(handle, addr, value) {
            Ok(()) => Ok(()),
            Err(first_error) => {
                trace_warn(
                    sink,
                    "registers",
                    format!(
                        "write addr=0x{addr:08x} failed once: {first_error}; clearing endpoints and retrying"
                    ),
                );
                Self::clear_pxlogic_endpoints(handle, sink);
                std::thread::sleep(Duration::from_millis(20));
                Self::write_register(handle, addr, value)
            }
        }
    }

    fn resolve_profile_for_capture(
        handle: &mut DeviceHandle<Context>,
        vid: u16,
        pid: u16,
        speed: rusb::Speed,
        sink: &mut TraceSink<'_>,
    ) -> Option<&'static PxlogicDeviceProfile> {
        let Some(px_speed) = px_usb_speed_from_rusb(speed) else {
            trace_warn(
                sink,
                "profile",
                format!("unsupported USB speed for PXView profile matching: {speed:?}"),
            );
            return None;
        };
        let logic_mode = match Self::read_register(handle, protocol::REG_LOGIC_MODE) {
            Ok(logic_mode) => {
                trace(
                    sink,
                    "profile",
                    format!("REG_LOGIC_MODE=0x{logic_mode:08x}"),
                );
                Some(logic_mode)
            }
            Err(error) => {
                trace_warn(
                    sink,
                    "profile",
                    format!("failed to read REG_LOGIC_MODE, using VID/PID/speed fallback: {error}"),
                );
                None
            }
        };
        let profile = resolve_pxlogic_device_profile(vid, pid, px_speed, logic_mode);
        if let Some(profile) = profile {
            trace(
                sink,
                "profile",
                format!(
                    "matched PXView profile: {} {} ({vid:04x}:{pid:04x}, {:?}, logic_mode={})",
                    profile.vendor, profile.model, profile.usb_speed, profile.logic_mode
                ),
            );
        }
        profile
    }

    fn probe_usb_identity(
        device: &rusb::Device<Context>,
        desc: &DeviceDescriptor,
    ) -> UsbIdentityProbe {
        let px_speed = px_usb_speed_from_rusb(device.speed());
        let fallback_profile = px_speed.and_then(|speed| {
            resolve_pxlogic_device_profile(desc.vendor_id(), desc.product_id(), speed, None)
        });
        let mut probe = UsbIdentityProbe {
            profile: fallback_profile,
            ready: true,
            ..UsbIdentityProbe::default()
        };

        let mut handle = match Self::open_with_retry(device) {
            Ok(handle) => handle,
            Err(error) => {
                probe.ready = false;
                probe.error = Some(format!(
                    "failed to open device for PX identity probe: {error}"
                ));
                return probe;
            }
        };

        probe.manufacturer = handle.read_manufacturer_string_ascii(desc).ok();
        probe.product = handle.read_product_string_ascii(desc).ok();
        probe.serial_number = handle.read_serial_number_string_ascii(desc).ok();

        if let Some(manufacturer) = probe.manufacturer.as_deref() {
            if !manufacturer.starts_with("PX") {
                probe.ready = false;
                probe.error = Some(format!(
                    "manufacturer string \"{manufacturer}\" does not match PXView PX* identity"
                ));
                return probe;
            }
        }

        match Self::claim_pxlogic_interfaces(&mut handle) {
            Ok(()) => {
                probe.logic_mode = Self::read_register(&mut handle, protocol::REG_LOGIC_MODE).ok();
                let _ = handle.release_interface(0);
                let _ = handle.release_interface(1);
                if let Some(speed) = px_speed {
                    probe.profile = resolve_pxlogic_device_profile(
                        desc.vendor_id(),
                        desc.product_id(),
                        speed,
                        probe.logic_mode,
                    )
                    .or(fallback_profile);
                }
                if probe.logic_mode.is_none() {
                    probe.error = Some("failed to read PXLogic REG_LOGIC_MODE".to_string());
                }
            }
            Err(error) => {
                probe.ready = false;
                probe.error = Some(format!("failed to claim PXLogic interfaces: {error}"));
            }
        }

        probe
    }

    fn resolve_capture_channel_count(
        handle: &mut DeviceHandle<Context>,
        device_id: &str,
        requested: u8,
        sink: &mut TraceSink<'_>,
    ) -> u8 {
        let max_channels = if device_id.contains(":1a86:5237:") {
            Some(32)
        } else if device_id.contains(":16c0:05dc:") {
            match Self::read_register(handle, protocol::REG_LOGIC_MODE) {
                Ok(logic_mode) => {
                    let channels = if logic_mode == 0 { 32 } else { 16 };
                    trace(
                        sink,
                        "probe",
                        format!(
                            "legacy REG_LOGIC_MODE=0x{logic_mode:08x}, max_channels={channels}"
                        ),
                    );
                    Some(channels)
                }
                Err(error) => {
                    trace_warn(
                        sink,
                        "probe",
                        format!("failed to read REG_LOGIC_MODE, using requested channels: {error}"),
                    );
                    None
                }
            }
        } else {
            None
        };

        match max_channels {
            Some(max_channels) if requested > max_channels => {
                trace_warn(
                    sink,
                    "probe",
                    format!("capping requested channels {requested} -> device max {max_channels}"),
                );
                max_channels
            }
            Some(max_channels) => {
                trace(
                    sink,
                    "probe",
                    format!(
                        "using requested channels {requested} within device max {max_channels}"
                    ),
                );
                requested
            }
            None => requested,
        }
    }

    fn request_ddr_read(
        handle: &mut DeviceHandle<Context>,
        base_addr: u32,
        length: u64,
        mode: u32,
    ) -> Result<()> {
        const PAGE_SIZE: u64 = 4096;
        let aligned_length = length
            .div_ceil(PAGE_SIZE)
            .checked_mul(PAGE_SIZE)
            .ok_or_else(|| CoreError::Decode("DDR read length overflow".to_string()))?;
        let end_addr = u64::from(base_addr)
            .checked_add(aligned_length)
            .ok_or_else(|| CoreError::Decode("DDR read end address overflow".to_string()))?;
        let end_addr = u32::try_from(end_addr)
            .map_err(|_| CoreError::Decode("DDR read end address is too large".to_string()))?;

        Self::write_register(handle, protocol::REG_READ_DATA_START, base_addr)?;
        Self::write_register(handle, protocol::REG_READ_DATA_END, end_addr)?;
        Self::write_register(handle, protocol::REG_READ_DATA_MODE, mode)?;
        let _ = handle.clear_halt(protocol::BULK_EP_BUFFER_DATA_IN);
        Ok(())
    }

    fn upload_bitstream_with_trace(
        handle: &mut DeviceHandle<Context>,
        data: &[u8],
        mode: u32,
        label: &str,
        sink: &mut TraceSink<'_>,
    ) -> Result<()> {
        match Self::upload_bitstream(handle, data, mode) {
            Ok(()) => Ok(()),
            Err(first_error) => {
                trace_warn(
                    sink,
                    "prepare",
                    format!(
                        "{label} bitstream upload failed once: {first_error}; clearing endpoints and retrying"
                    ),
                );
                Self::clear_pxlogic_endpoints(handle, sink);
                std::thread::sleep(Duration::from_millis(20));
                Self::upload_bitstream(handle, data, mode)
            }
        }
    }

    fn upload_bitstream(handle: &mut DeviceHandle<Context>, data: &[u8], mode: u32) -> Result<()> {
        // PXView programs the loader range, then submits one page-aligned EP 0x03
        // transfer. Splitting this payload into independent transfers can make a
        // SuperSpeed PXLogic loader abort during its reset-bitstream phase.
        let _ = handle.clear_halt(protocol::BULK_EP_DATA_OUT);
        Self::upload_data(handle, 0, mode, data, protocol::FPGA_UPLOAD_TIMEOUT_MS)
    }

    fn upload_data(
        handle: &mut DeviceHandle<Context>,
        base_addr: u32,
        mode: u32,
        data: &[u8],
        timeout_ms: u64,
    ) -> Result<()> {
        const PAGE_SIZE: usize = 4096;
        let aligned_len = data.len().div_ceil(PAGE_SIZE) * PAGE_SIZE;
        let end_addr = base_addr
            .checked_add(u32::try_from(aligned_len).map_err(|_| {
                CoreError::Decode("PXLogic loader payload is too large".to_string())
            })?)
            .ok_or_else(|| CoreError::Decode("PXLogic loader range overflows".to_string()))?;
        let mut payload = Vec::with_capacity(aligned_len);
        payload.extend_from_slice(data);
        payload.resize(aligned_len, 0);
        Self::write_register(handle, protocol::REG_WRITE_DATA_START, base_addr).map_err(
            |error| {
                CoreError::Decode(format!(
                    "PXLogic loader start-address write failed: {error}"
                ))
            },
        )?;
        Self::write_register(handle, protocol::REG_WRITE_DATA_END, end_addr).map_err(|error| {
            CoreError::Decode(format!("PXLogic loader end-address write failed: {error}"))
        })?;
        Self::write_register(handle, protocol::REG_WRITE_DATA_MODE, mode).map_err(|error| {
            CoreError::Decode(format!("PXLogic loader mode write failed: {error}"))
        })?;
        bulk_write_exact(handle, protocol::BULK_EP_DATA_OUT, &payload, timeout_ms).map_err(
            |error| {
                CoreError::Decode(format!(
                    "PXLogic loader EP 0x{:02x} write failed: {error}",
                    protocol::BULK_EP_DATA_OUT
                ))
            },
        )
    }
}

fn publish_aligned_stream_samples(
    raw: &[u8],
    unitsize: u8,
    published_raw_len: &mut usize,
    on_samples: &mut dyn FnMut(&[u8]),
) -> Result<()> {
    let unit_size = usize::from(unitsize);
    let aligned_end = raw.len() / unit_size * unit_size;
    if aligned_end > *published_raw_len {
        on_samples(&raw[*published_raw_len..aligned_end]);
        *published_raw_len = aligned_end;
    }
    Ok(())
}

struct CrossStream {
    factor: usize,
    pending: Vec<u8>,
}

impl CrossStream {
    fn publish(
        &mut self,
        input: &[u8],
        output_channel_count: u8,
        enabled_channels: &[u8],
        decoded_samples: &mut Vec<u8>,
        on_samples: &mut dyn FnMut(&[u8]),
        on_cross_lanes: &mut dyn FnMut(&[u8], &[u8]),
    ) -> Result<()> {
        let stripe_bytes = enabled_channels.len() * 8;
        self.pending.extend_from_slice(input);
        let group_bytes = stripe_bytes * self.factor;
        let aligned_end = self.pending.len() / group_bytes * group_bytes;
        if aligned_end == 0 {
            return Ok(());
        }

        if self.factor > 1 {
            decimate_cross_stripes(&mut self.pending[..aligned_end], stripe_bytes, self.factor);
        }
        let aligned = &self.pending[..aligned_end / self.factor];
        on_cross_lanes(enabled_channels, aligned);
        let decoded = decode_cross_data_to_physical_channels(
            output_channel_count,
            enabled_channels,
            aligned,
            false,
        )?;
        on_samples(&decoded);
        decoded_samples.extend_from_slice(&decoded);
        self.pending.drain(..aligned_end);
        Ok(())
    }
}

fn decimate_cross_stripes(data: &mut [u8], stripe_bytes: usize, factor: usize) {
    for offset in (0..data.len()).step_by(stripe_bytes * factor) {
        for lane in (0..stripe_bytes).step_by(8) {
            let mut word = 0u64;
            for output_bit in 0..64 {
                let source = output_bit * factor;
                let index = offset + (source / 64) * stripe_bytes + lane + (source % 64) / 8;
                let bit = (data[index] >> (source % 8)) & 1;
                word |= u64::from(bit) << output_bit;
            }
            let dest = offset / factor + lane;
            data[dest..dest + 8].copy_from_slice(&word.to_le_bytes());
        }
    }
}

fn buffer_samples_settle_duration(sample_count: u64, sample_rate_hz: u64) -> Duration {
    let sample_us = if sample_rate_hz == 0 {
        0
    } else {
        sample_count.saturating_mul(1_000_000) / sample_rate_hz
    };
    Duration::from_micros(10_000u64.saturating_add(sample_us))
}

fn sleep_with_capture_cancellation(
    duration: Duration,
    cancel: &AtomicBool,
    handle: &mut DeviceHandle<Context>,
) -> Result<()> {
    let deadline = Instant::now().checked_add(duration);
    loop {
        if cancel.load(Ordering::Acquire) {
            let _ = RusbBackend::write_register(
                handle,
                protocol::REG_STREAM_START,
                protocol::STREAM_STOP_FLAGS,
            );
            return Err(CoreError::Cancelled);
        }
        let Some(remaining) =
            deadline.and_then(|deadline| deadline.checked_duration_since(Instant::now()))
        else {
            return Ok(());
        };
        std::thread::sleep(remaining.min(TRIGGER_STATUS_POLL_INTERVAL));
    }
}

fn capture_read_poll_timeout() -> Duration {
    Duration::from_millis(250)
}

fn free_running_stream(settings: &CaptureSettings) -> bool {
    settings.mode == CaptureMode::Stream
        && settings.decode_cross
        && !settings.trigger_enabled
        && !settings.trigger_out_enabled
        && settings.external_trigger_mode == ExternalTriggerMode::Close
}

fn stream_decimation(settings: &CaptureSettings, channels: u8) -> usize {
    let rate = settings.sample_rate_hz;
    if !free_running_stream(settings) || !supported_samplerates().contains(&rate) {
        return 1;
    }
    let min_bit_rate = (STREAM_DMA_PAGE_BYTES * 8 * 1_000).div_ceil(STREAM_MAX_PAGE_MS);
    supported_samplerates()
        .iter()
        .copied()
        .find(|wire_rate| wire_rate % rate == 0 && wire_rate * u64::from(channels) >= min_bit_rate)
        .map_or(1, |wire_rate| (wire_rate / rate) as usize)
}

fn capture_transfer_size(
    settings: &CaptureSettings,
    channels: u8,
    superspeed: bool,
) -> Result<usize> {
    let rate = settings.sample_rate_hz;
    let size = pxview_capture_transfer_size(rate, channels, superspeed)?;
    if !free_running_stream(settings) {
        return Ok(size);
    }
    let target = rate
        .saturating_mul(u64::from(channels))
        .saturating_mul(STREAM_TARGET_READ_MS)
        .div_ceil(8 * 1_000);
    Ok(target
        .clamp(1, size as u64)
        .next_multiple_of(STREAM_DMA_PAGE_BYTES) as usize)
}

fn capture_stall_timeout(
    settings: &CaptureSettings,
    channel_count: u8,
    transfer_size: usize,
) -> Option<Duration> {
    if settings.trigger_enabled {
        return None;
    }
    if matches!(settings.mode, CaptureMode::Buffer) {
        return Some(Duration::from_secs(10));
    }

    let raw_bits_per_second = settings
        .sample_rate_hz
        .saturating_mul(u64::from(channel_count))
        .max(1);
    let transfer_bits = (transfer_size as u64).saturating_mul(8);
    let expected_fill_ms = transfer_bits
        .saturating_mul(1_000)
        .div_ceil(raw_bits_per_second);
    let timeout_ms = expected_fill_ms
        .saturating_mul(2)
        .saturating_add(5_000)
        .clamp(5_000, 60_000);
    Some(Duration::from_millis(timeout_ms))
}

fn px_usb_speed_from_rusb(speed: rusb::Speed) -> Option<PxUsbSpeed> {
    match speed {
        rusb::Speed::High => Some(PxUsbSpeed::High),
        rusb::Speed::Super | rusb::Speed::SuperPlus => Some(PxUsbSpeed::Super),
        _ => None,
    }
}

/// Case-insensitive prefix test that is safe on multi-byte boundaries.
fn starts_with_ignore_case(text: &str, prefix: &str) -> bool {
    text.get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

/// Human-readable device name.
///
/// Prefers what the device itself reports over what our profile table guesses:
/// the firmware's own string descriptors are what the OS and tools such as
/// `cyme` show, so the UI should agree with them instead of inventing a second
/// name for the same hardware. The profile table is only a fallback, for devices
/// whose string descriptors cannot be read (permission denied, no `iProduct`).
///
/// The manufacturer is only prepended when the product string does not already
/// carry it. PXLogic firmware bakes the vendor into the product string
/// (`iProduct` = "PX USB3.0 Logic 32"), so an unconditional
/// `"{manufacturer} {product}"` renders "PX PX USB3.0 Logic 32".
///
/// VID/PID/bus/address used to be appended here. They are debug detail rather
/// than a device name and made every row unreadable; they remain available on
/// `DeviceInfo` for the UI to surface in a tooltip.
fn device_label(identity: &UsbIdentityProbe, vid: u16, pid: u16) -> String {
    let trimmed = |value: Option<&str>| {
        value
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_string)
    };

    if let Some(product) = trimmed(identity.product.as_deref()) {
        return match trimmed(identity.manufacturer.as_deref()) {
            Some(manufacturer) if !starts_with_ignore_case(&product, &manufacturer) => {
                format!("{manufacturer} {product}")
            }
            _ => product,
        };
    }

    if let Some(profile) = identity.profile {
        return format!("{} {}", profile.vendor, profile.model);
    }

    format!("PXLogic USB {vid:04x}:{pid:04x}")
}

fn usb_speed_label(speed: rusb::Speed) -> &'static str {
    match speed {
        rusb::Speed::Unknown => "unknown",
        rusb::Speed::Low => "low",
        rusb::Speed::Full => "full",
        rusb::Speed::High => "high",
        rusb::Speed::Super => "super",
        rusb::Speed::SuperPlus => "super-plus",
        _ => "unknown",
    }
}

fn is_transient_usb_access_error(error: rusb::Error) -> bool {
    matches!(error, rusb::Error::Access | rusb::Error::Busy)
}

fn claim_pxlogic_interfaces_once(
    handle: &mut DeviceHandle<Context>,
) -> std::result::Result<(), (u8, rusb::Error)> {
    handle.claim_interface(0).map_err(|error| (0, error))?;
    if let Err(error) = handle.claim_interface(1) {
        let _ = handle.release_interface(0);
        return Err((1, error));
    }
    Ok(())
}

impl CaptureBackend for RusbBackend {
    fn list_devices(&self) -> Result<Vec<DeviceInfo>> {
        let context = Self::context()?;
        let mut devices = Vec::new();
        for device in context.devices()?.iter() {
            let desc = device.device_descriptor()?;
            let vid = desc.vendor_id();
            let pid = desc.product_id();
            if !protocol::is_supported_pxlogic_id(vid, pid) {
                continue;
            }
            let bus = device.bus_number();
            let address = device.address();
            let speed = device.speed();
            let identity = Self::probe_usb_identity(&device, &desc);
            let label = device_label(&identity, vid, pid);
            let profile_model = identity.profile.map(|profile| profile.model.to_string());
            devices.push(DeviceInfo {
                id: usb_device_id(vid, pid, bus, address),
                kind: DeviceKind::Usb,
                vid,
                pid,
                bus: Some(bus),
                address: Some(address),
                label,
                ready: identity.ready,
                manufacturer: identity.manufacturer,
                product: identity.product,
                serial_number: identity.serial_number,
                usb_speed: Some(usb_speed_label(speed).to_string()),
                logic_mode: identity.logic_mode,
                profile_model,
                probe_error: identity.error,
            });
        }
        Ok(devices)
    }

    fn prepare_device(&self, device_id: &str, bitstreams: Option<&Bitstreams>) -> Result<()> {
        let mut sink = |_event: DiagnosticEvent| {};
        self.prepare_device_with_trace(device_id, bitstreams, &mut sink)
    }

    fn capture(
        &self,
        settings: &CaptureSettings,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(CaptureProgress),
    ) -> Result<CaptureData> {
        let mut sink = |_event: DiagnosticEvent| {};
        self.capture_with_trace(settings, cancel, progress, &mut sink)
    }

    fn capture_streaming(
        &self,
        settings: &CaptureSettings,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(CaptureProgress),
        started: &mut dyn FnMut(&CaptureMetadata),
        samples: &mut dyn FnMut(&[u8]),
    ) -> Result<CaptureData> {
        let mut sink = |_event: DiagnosticEvent| {};
        self.capture_with_trace_streaming(
            settings,
            cancel,
            progress,
            &mut sink,
            started,
            samples,
            &mut |_, _| {},
            &mut |_| {},
        )
    }
}

fn usb_device_id(vid: u16, pid: u16, bus: u8, address: u8) -> String {
    format!("usb:{vid:04x}:{pid:04x}:{bus}:{address}")
}

fn load_bitstreams_from_dir(dir: &Path) -> Result<Option<Bitstreams>> {
    let reset = dir.join("hspi_ddr_RST.bin");
    let main = dir.join("hspi_ddr.bin");
    if !reset.is_file() || !main.is_file() {
        return Ok(None);
    }

    Ok(Some(Bitstreams {
        reset: fs::read(reset)?,
        main: fs::read(main)?,
    }))
}

fn bitstream_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    if let Some(dir) = crate::product_env("SIGPILOT_BITSTREAM_DIR") {
        dirs.push(PathBuf::from(dir));
    }

    if !crate::is_running_from_workspace() {
        for data_dir in crate::user_data_dirs() {
            dirs.push(data_dir.join("bitstreams"));
            push_relative_resource_dirs(&mut dirs, &data_dir);
        }
    }

    if let Ok(cwd) = env::current_dir() {
        push_relative_resource_dirs(&mut dirs, &cwd);
    }

    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    push_relative_resource_dirs(&mut dirs, &manifest_dir);
    if let Some(workspace_root) = manifest_dir.parent().and_then(Path::parent) {
        push_relative_resource_dirs(&mut dirs, workspace_root);
    }

    for ancestor in crate::current_exe_ancestors(8) {
        push_relative_resource_dirs(&mut dirs, &ancestor);
    }

    for data_dir in crate::user_data_dirs() {
        dirs.push(data_dir.join("bitstreams"));
        push_relative_resource_dirs(&mut dirs, &data_dir);
    }

    dedup_paths(dirs)
}

fn firmware_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if !crate::is_running_from_workspace() {
        for data_dir in crate::user_data_dirs() {
            dirs.push(data_dir.join("firmware"));
            push_relative_firmware_dirs(&mut dirs, &data_dir);
        }
    }
    if let Ok(cwd) = env::current_dir() {
        push_relative_firmware_dirs(&mut dirs, &cwd);
    }
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    push_relative_firmware_dirs(&mut dirs, &manifest_dir);
    if let Some(workspace_root) = manifest_dir.parent().and_then(Path::parent) {
        push_relative_firmware_dirs(&mut dirs, workspace_root);
    }
    for ancestor in crate::current_exe_ancestors(8) {
        push_relative_firmware_dirs(&mut dirs, &ancestor);
    }
    for data_dir in crate::user_data_dirs() {
        dirs.push(data_dir.join("firmware"));
        push_relative_firmware_dirs(&mut dirs, &data_dir);
    }
    dedup_paths(dirs)
}

fn push_relative_resource_dirs(dirs: &mut Vec<PathBuf>, base: &Path) {
    dirs.push(base.join("resources").join("bitstreams"));
    dirs.push(base.join("src-tauri").join("resources").join("bitstreams"));
    dirs.push(base.join("Resources").join("resources").join("bitstreams"));
}

fn push_relative_firmware_dirs(dirs: &mut Vec<PathBuf>, base: &Path) {
    dirs.push(base.join("resources").join("firmware"));
    dirs.push(base.join("src-tauri").join("resources").join("firmware"));
    dirs.push(base.join("Resources").join("resources").join("firmware"));
}

fn dedup_paths(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut deduped = Vec::new();
    for path in paths {
        if !deduped.iter().any(|existing| existing == &path) {
            deduped.push(path);
        }
    }
    deduped
}

fn bulk_write_exact(
    handle: &mut DeviceHandle<Context>,
    endpoint: u8,
    mut data: &[u8],
    timeout_ms: u64,
) -> Result<()> {
    while !data.is_empty() {
        let written = handle.write_bulk(endpoint, data, Duration::from_millis(timeout_ms))?;
        data = &data[written..];
    }
    Ok(())
}

fn bulk_read_exact(
    handle: &mut DeviceHandle<Context>,
    endpoint: u8,
    data: &mut [u8],
    timeout_ms: u64,
) -> Result<()> {
    let mut offset = 0;
    while offset < data.len() {
        let read = handle.read_bulk(
            endpoint,
            &mut data[offset..],
            Duration::from_millis(timeout_ms),
        )?;
        offset += read;
    }
    Ok(())
}

/// [`DeviceDriver`] adapter for PXLogic USB hardware.
///
/// Owns the FPGA prepare cache that previously lived in the Tauri command layer,
/// so "is this device already prepared?" is answered by the driver that actually
/// prepared it. That cache is process-wide and keyed by device id, which is what
/// lets `prepare` be called before every capture without re-flashing the FPGA.
pub struct PxlogicDriver {
    descriptor: DriverDescriptor,
    prepared: Mutex<HashSet<String>>,
    prepare_lock: Mutex<()>,
}

impl PxlogicDriver {
    /// Stable driver identifier.
    pub const DRIVER_ID: &'static str = "pxlogic";
    /// Device-id scheme owned by this driver (`usb:<vid>:<pid>:<bus>:<addr>`).
    ///
    /// The PXLogic driver owns the whole `usb` scheme because it is currently the
    /// only USB driver. A second USB driver will need a vendor-scoped scheme.
    pub const ID_SCHEME: &'static str = "usb";

    pub fn new() -> Self {
        Self {
            descriptor: DriverDescriptor {
                driver_id: Self::DRIVER_ID.to_string(),
                display_name: "PXLogic".to_string(),
                protocol_version: DriverDescriptor::PROTOCOL_VERSION,
                vendor: Some("PX_Tool".to_string()),
                isolation: DriverIsolation::InProcess,
                id_schemes: vec![Self::ID_SCHEME.to_string()],
            },
            prepared: Mutex::new(HashSet::new()),
            prepare_lock: Mutex::new(()),
        }
    }

    /// Drop the cached "already prepared" state for one device.
    ///
    /// Call this after a USB error or a device unplug, so the next `prepare`
    /// re-flashes the FPGA instead of trusting a stale cache entry.
    pub fn forget_prepared(&self, device_id: &str) {
        if let Ok(mut prepared) = self.prepared.lock() {
            prepared.remove(device_id);
        }
    }
}

impl Default for PxlogicDriver {
    fn default() -> Self {
        Self::new()
    }
}

/// Map a USB device's reported speed onto the profile table's notion of speed.
fn px_usb_speed_from_device_info(device: &DeviceInfo) -> Option<PxUsbSpeed> {
    match device.usb_speed.as_deref() {
        Some("high") => Some(PxUsbSpeed::High),
        Some("super" | "super-plus") => Some(PxUsbSpeed::Super),
        _ => None,
    }
}

impl DeviceDriver for PxlogicDriver {
    fn descriptor(&self) -> &DriverDescriptor {
        &self.descriptor
    }

    fn list_devices(&self) -> Result<Vec<DeviceInfo>> {
        RusbBackend::default().list_devices()
    }

    fn capabilities(&self, device_id: &str) -> Result<HardwareCaptureCapabilities> {
        let devices = self.list_devices()?;
        let device = devices
            .iter()
            .find(|device| device.id == device_id)
            .ok_or(CoreError::UnsupportedDevice)?;
        let speed = px_usb_speed_from_device_info(device).ok_or_else(|| {
            CoreError::Decode(format!(
                "device {device_id} does not report a PXView-supported USB speed"
            ))
        })?;
        let profile =
            resolve_pxlogic_device_profile(device.vid, device.pid, speed, device.logic_mode)
                .ok_or_else(|| {
                    CoreError::Decode(format!("no PXView profile matched device {device_id}"))
                })?;
        Ok(pxlogic_capture_capabilities_from_profile(
            device.id.clone(),
            profile,
        ))
    }

    fn prepare(&self, device_id: &str, sink: &mut dyn FnMut(DiagnosticEvent)) -> Result<()> {
        // Serialise prepares: two concurrent captures on the same FPGA would
        // interleave register writes.
        let _guard = self
            .prepare_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if self
            .prepared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .contains(device_id)
        {
            trace(
                sink,
                "prepare",
                format!("FPGA already prepared for {device_id}; reusing process cache"),
            );
            return Ok(());
        }

        trace(sink, "prepare", format!("preparing FPGA for {device_id}"));
        let backend = RusbBackend::default();
        let bitstreams = RusbBackend::load_bitstreams()?;
        backend.prepare_device_with_trace(device_id, bitstreams.as_ref(), sink)?;
        self.prepared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(device_id.to_string());
        trace(sink, "prepare", "FPGA configuration complete");
        Ok(())
    }

    fn invalidate(&self, device_id: &str) {
        self.forget_prepared(device_id);
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn device_label_prefers_the_device_strings_over_the_profile_table() {
        // 0x16c0/0x05dc is the legacy PXLogic pair the profile table knows as
        // "PX_Tool / PX-Logic U3 channel 32". The device reports something better,
        // and that is what the OS and `cyme` show, so it must win.
        let identity = UsbIdentityProbe {
            manufacturer: Some("PX".to_string()),
            product: Some("USB3.0 Logic 32".to_string()),
            ..UsbIdentityProbe::default()
        };
        assert_eq!(
            device_label(
                &identity,
                protocol::PXLOGIC_LEGACY_VID,
                protocol::PXLOGIC_LEGACY_PID
            ),
            "PX USB3.0 Logic 32"
        );
    }

    #[test]
    fn device_label_does_not_repeat_a_vendor_already_in_the_product_string() {
        // PXLogic firmware sets iProduct to "PX USB3.0 Logic 32", so prepending
        // the manufacturer would render "PX PX USB3.0 Logic 32".
        let identity = UsbIdentityProbe {
            manufacturer: Some("PX".to_string()),
            product: Some("PX USB3.0 Logic 32".to_string()),
            ..UsbIdentityProbe::default()
        };
        assert_eq!(
            device_label(
                &identity,
                protocol::PXLOGIC_LEGACY_VID,
                protocol::PXLOGIC_LEGACY_PID
            ),
            "PX USB3.0 Logic 32"
        );
    }

    #[test]
    fn device_label_still_prepends_a_vendor_that_is_missing_from_the_product() {
        let identity = UsbIdentityProbe {
            manufacturer: Some("Acme".to_string()),
            product: Some("LA-1000".to_string()),
            ..UsbIdentityProbe::default()
        };
        assert_eq!(
            device_label(&identity, 0x1234, 0x5678),
            "Acme LA-1000"
        );
    }

    #[test]
    fn device_label_falls_back_from_product_to_profile_to_ids() {
        let (vid, pid) = (protocol::PXLOGIC_LEGACY_VID, protocol::PXLOGIC_LEGACY_PID);

        let product_only = UsbIdentityProbe {
            product: Some("USB3.0 Logic 32".to_string()),
            ..UsbIdentityProbe::default()
        };
        assert_eq!(device_label(&product_only, vid, pid), "USB3.0 Logic 32");

        // Blank strings must not produce a label made of spaces.
        let blank = UsbIdentityProbe {
            manufacturer: Some("   ".to_string()),
            product: Some(String::new()),
            ..UsbIdentityProbe::default()
        };
        assert_eq!(
            device_label(&blank, vid, pid),
            format!("PXLogic USB {vid:04x}:{pid:04x}")
        );
    }

    #[test]
    fn retries_only_transient_windows_usb_access_errors() {
        assert!(is_transient_usb_access_error(rusb::Error::Access));
        assert!(is_transient_usb_access_error(rusb::Error::Busy));
        assert!(!is_transient_usb_access_error(rusb::Error::NoDevice));
        assert!(!is_transient_usb_access_error(rusb::Error::Timeout));
    }

    #[test]
    fn maps_pxview_control_status_to_trigger_metadata() {
        let status = ControlStatus {
            sync_cur_sample: 12_000,
            trig_out_validset: 1,
            real_pos: 8_192,
        };
        let disabled = CaptureSettings::default();
        assert_eq!(trigger_metadata_from_status(&disabled, status), None);

        let enabled = CaptureSettings {
            trigger_enabled: true,
            trigger_channel: 7,
            trigger_kind: crate::CaptureTriggerKind::Falling,
            ..CaptureSettings::default()
        };
        assert_eq!(
            trigger_metadata_from_status(&enabled, status),
            Some(CaptureTriggerMetadata {
                sample_index: 8_192,
                channel: 7,
                kind: Some(crate::CaptureTriggerKind::Falling),
                protocol: None,
            })
        );
    }

    #[test]
    fn trigger_gate_rejects_a_stale_status_until_this_capture_changes_state() {
        let stale = ControlStatus {
            sync_cur_sample: 12_000,
            trig_out_validset: 1,
            real_pos: 8_192,
        };
        let mut gate = TriggerStatusGate::new(Some(stale));
        assert!(!gate.accepts(stale));
        assert!(!gate.accepts(ControlStatus {
            sync_cur_sample: stale.sync_cur_sample + 128,
            ..stale
        }));
        assert!(!gate.accepts(ControlStatus {
            trig_out_validset: 0,
            ..stale
        }));
        assert!(gate.accepts(stale));

        let mut changed_gate = TriggerStatusGate::new(Some(stale));
        assert!(changed_gate.accepts(ControlStatus {
            real_pos: 8_256,
            ..stale
        }));

        let mut missing_baseline_gate = TriggerStatusGate::new(None);
        assert!(missing_baseline_gate.accepts(stale));
    }

    #[test]
    fn loads_bitstreams_from_directory() {
        let dir = env::temp_dir().join(format!("sigpilot-bitstreams-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("hspi_ddr_RST.bin"), [1, 2, 3]).unwrap();
        fs::write(dir.join("hspi_ddr.bin"), [4, 5, 6]).unwrap();

        let bitstreams = RusbBackend::load_bitstreams_from_dir(&dir)
            .unwrap()
            .expect("bitstreams");
        assert_eq!(bitstreams.reset, vec![1, 2, 3]);
        assert_eq!(bitstreams.main, vec![4, 5, 6]);

        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn bitstream_search_dirs_include_macos_app_resource_layout() {
        let contents_dir = PathBuf::from("/Applications/PXLogic Studio.app/Contents");
        let mut dirs = Vec::new();
        push_relative_resource_dirs(&mut dirs, &contents_dir);

        assert!(dirs.contains(
            &contents_dir
                .join("Resources")
                .join("resources")
                .join("bitstreams")
        ));
    }

    #[test]
    fn fragmented_cross_stream_keeps_only_the_incomplete_stripe() {
        for channel_count in [1u8, 2, 4, 8, 16, 32] {
            let enabled_channels = (0..channel_count).collect::<Vec<_>>();
            let stripe_bytes = usize::from(channel_count) * 8;
            let raw = (0..stripe_bytes * 3)
                .map(|index| (index.wrapping_mul(17) & 0xff) as u8)
                .collect::<Vec<_>>();
            let expected = decode_cross_data_to_physical_channels(
                channel_count,
                &enabled_channels,
                &raw,
                false,
            )
            .unwrap();
            let mut cross = CrossStream {
                factor: 1,
                pending: Vec::new(),
            };
            let mut decoded = Vec::new();
            let mut published = Vec::new();
            let mut packed = Vec::new();
            let mut sink = |chunk: &[u8]| published.extend_from_slice(chunk);
            let mut packed_sink = |_: &[u8], chunk: &[u8]| packed.extend_from_slice(chunk);

            for chunk in raw.chunks(73) {
                cross
                    .publish(
                        chunk,
                        channel_count,
                        &enabled_channels,
                        &mut decoded,
                        &mut sink,
                        &mut packed_sink,
                    )
                    .unwrap();
                assert!(cross.pending.len() < stripe_bytes);
            }

            assert!(cross.pending.is_empty());
            assert_eq!(decoded, expected);
            assert_eq!(published, expected);
            assert_eq!(packed, raw);
        }
    }

    #[test]
    fn decimation_preserves_sparse_lanes_and_phase_across_usb_reads() {
        let channels = [0, 11, 31];
        for factor in [3, 5, 10, 200] {
            let group = channels.len() * 8 * factor;
            let end = group * 5;
            let raw = (0..end + group - 1)
                .map(|index| (index.wrapping_mul(137) ^ (index >> 5)) as u8)
                .collect::<Vec<_>>();
            let full =
                decode_cross_data_to_physical_channels(32, &channels, &raw[..end], false).unwrap();
            let expected: Vec<u8> = full
                .chunks_exact(4)
                .step_by(factor)
                .flatten()
                .copied()
                .collect();
            for fragment in [73, 4096, raw.len()] {
                let mut cross = CrossStream {
                    factor,
                    pending: Vec::new(),
                };
                let mut decoded = Vec::new();
                let mut published = Vec::new();
                let mut packed = Vec::new();
                for chunk in raw.chunks(fragment) {
                    cross
                        .publish(
                            chunk,
                            32,
                            &channels,
                            &mut decoded,
                            &mut |samples| published.extend_from_slice(samples),
                            &mut |lanes, data| {
                                assert_eq!(lanes, channels);
                                packed.extend_from_slice(data);
                            },
                        )
                        .unwrap();
                    assert!(cross.pending.len() < group);
                }
                assert_eq!(cross.pending, raw[end..]);
                assert_eq!(decoded, expected);
                assert_eq!(published, expected);
                assert_eq!(
                    decode_cross_data_to_physical_channels(32, &channels, &packed, false).unwrap(),
                    expected
                );
            }
        }
    }

    #[test]
    fn low_rate_stream_uses_supported_multiples_and_bounded_reads() {
        for &rate in supported_samplerates() {
            for channels in 1..=32 {
                let mut settings = CaptureSettings {
                    sample_rate_hz: rate,
                    channel_count: channels,
                    ..CaptureSettings::default()
                };
                let factor = stream_decimation(&settings, channels);
                settings.sample_rate_hz *= factor as u64;
                assert!(supported_samplerates().contains(&settings.sample_rate_hz));
                if rate >= 400_000 {
                    assert_eq!(factor, 1);
                }
                let size = capture_transfer_size(&settings, channels, false).unwrap();
                let old_size = pxview_capture_transfer_size(rate, channels, false).unwrap();
                assert!((4096..=old_size).contains(&size));
                assert_eq!(size % 4096, 0);
                let bits_per_second = settings.sample_rate_hz * u64::from(channels);
                assert!(size as u64 * 8 * 1_000 <= bits_per_second * STREAM_MAX_PAGE_MS);
            }
        }
        let slow = CaptureSettings {
            sample_rate_hz: 2_000,
            ..CaptureSettings::default()
        };
        assert_eq!(stream_decimation(&slow, 1), 200);
        assert_eq!(stream_decimation(&slow, 32), 10);
    }

    #[test]
    fn timing_sensitive_and_raw_captures_keep_the_native_rate_and_transfer() {
        let slow = CaptureSettings {
            sample_rate_hz: 2_000,
            ..CaptureSettings::default()
        };
        for settings in [
            CaptureSettings {
                trigger_enabled: true,
                ..slow.clone()
            },
            CaptureSettings {
                trigger_out_enabled: true,
                ..slow.clone()
            },
            CaptureSettings {
                external_trigger_mode: ExternalTriggerMode::Rising,
                ..slow.clone()
            },
            CaptureSettings {
                mode: CaptureMode::Buffer,
                ..slow.clone()
            },
            CaptureSettings {
                decode_cross: false,
                ..slow
            },
        ] {
            assert_eq!(stream_decimation(&settings, 32), 1);
            assert_eq!(
                capture_transfer_size(&settings, 32, false).unwrap(),
                128 * 1024
            );
        }
    }

    #[test]
    fn low_rate_raw_stream_waits_for_a_full_pxview_transfer() {
        let settings = CaptureSettings {
            sample_rate_hz: 2_000,
            channel_count: 32,
            mode: CaptureMode::Stream,
            decode_cross: false,
            ..CaptureSettings::default()
        };
        let transfer_size = capture_transfer_size(&settings, 32, false).unwrap();
        assert_eq!(transfer_size, 128 * 1024);
        let timeout = capture_stall_timeout(&settings, 32, transfer_size).unwrap();
        assert!(timeout >= Duration::from_secs(37));
        assert!(timeout <= Duration::from_secs(38));
    }

    #[test]
    fn triggered_capture_has_no_idle_stall_deadline() {
        let settings = CaptureSettings {
            trigger_enabled: true,
            ..CaptureSettings::default()
        };
        assert_eq!(capture_stall_timeout(&settings, 16, 256 * 1024), None);
    }

    #[test]
    fn buffer_settle_time_tracks_the_requested_sample_window() {
        assert_eq!(
            buffer_samples_settle_duration(100_000_000, 10_000_000),
            Duration::from_millis(10_010)
        );
        assert_eq!(
            buffer_samples_settle_duration(50_000_000, 100_000_000),
            Duration::from_millis(510)
        );
    }
}
