//! Kingst LA series logic analyzer driver (USB).
//!
//! Covers the LA2016 (16 channel, 200 MHz) and its siblings which share the
//! same USB identity and protocol: LA1016, LA1010, LA5016, LA5032. The model is
//! not known from the USB descriptor — several models share `77a1:01a2` — so it
//! is read out of the EEPROM after the MCU firmware is running.
//!
//! # Why this device needs more than a descriptor read
//!
//! The board is a Cypress FX2LP (volatile program memory) plus an Altera FPGA.
//! Neither is programmed at power-on:
//!
//! 1. The device enumerates as `77a1:01a2` with a vendor-specific interface
//!    whose alternate setting 0 has **no endpoints**, and `bcdDevice` reads
//!    0.0.0. That is the unprogrammed FX2 state. Note that in this state
//!    `iManufacturer`, `iProduct` and `iSerialNumber` are all 0 — the device
//!    has no string descriptors at all, so enumeration must **not** filter on
//!    them or the very state that needs programming becomes invisible.
//! 2. The host uploads the MCU firmware over EP0 using the standard Cypress
//!    `ezusb` protocol. The device then re-enumerates with its endpoints live.
//! 3. The host reads the EEPROM magic byte to learn which model this is.
//! 4. The host uploads the matching FPGA bitstream to EP2 and enables the FPGA.
//!
//! Only after step 4 can the device capture. Steps 2-4 are what
//! [`DeviceDriver::prepare`] does here, which is exactly the "put the device
//! into a capturable state, idempotently, possibly before every capture"
//! contract that trait documents.
//!
//! # Firmware files are not bundled
//!
//! The FX2 firmware and the FPGA bitstream are vendor blobs extracted from
//! KingstVIS; they cannot be redistributed. This driver therefore *loads* them
//! from a directory the user supplies, the same way sigrok does:
//!
//! - `SIGPILOT_KINGST_FIRMWARE_DIR`, or
//! - `~/.local/share/sigrok-firmware`, `/usr/local/share/sigrok-firmware`,
//!   `/opt/homebrew/share/sigrok-firmware`.
//!
//! Expected file names, straight from the vendor bundle:
//!
//! - `kingst-la-01a2.fw` — MCU firmware, named after the USB PID
//! - `kingst-la2016-fpga.bitstream`, `kingst-la2016a1-fpga.bitstream`, … —
//!   one per board revision, selected by the EEPROM magic
//!
//! # Status
//!
//! Enumeration, identification, MCU firmware upload, FPGA bitstream bring-up,
//! SDRAM buffer capture, continuous streaming capture, FPGA hardware triggering
//! (Buffer mode with pre-trigger ratio), threshold DAC control, and user PWM
//! output (PWM1/PWM2) are implemented.
//!
//! Protocol reference: libsigrok's `kingst-la2016` driver (GPL-3.0-or-later).
//! This is an independent reimplementation against the same wire protocol.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU8, Ordering};
use std::time::{Duration, Instant};

use rusb::UsbContext;

use crate::{
    bulk_in_pool::{self, BulkInPool},
    capture::{pxview_capture_transfer_size, resolve_enabled_channels},
    device::{DeviceDescriptor, DeviceDriver, DriverIsolation},
    error::{CoreError, Result},
    models::{
        CaptureData, CaptureMetadata, CaptureMode, CaptureProgress, CaptureSettings,
        CaptureTriggerKind, CaptureTriggerMetadata, DeviceInfo, DeviceKind, DiagnosticEvent,
        DiagnosticLevel, HardwareCaptureCapabilities, HardwareChannelModeInfo, PwmConfiguration,
        PwmSettings,
    },
};

/// Progress line for [`DeviceDriver::prepare`].
fn info(message: String) -> DiagnosticEvent {
    DiagnosticEvent {
        phase: "kingst-prepare".to_string(),
        level: DiagnosticLevel::Info,
        message,
    }
}

pub const KINGST_VID: u16 = 0x77a1;
pub const KINGST_PID: u16 = 0x01a2;

/// The device-id scheme this driver owns.
///
/// The PXLogic driver owns the bare `usb` scheme because it was the first USB
/// driver. [`crate::device`] requires schemes to be disjoint, and documents
/// that a second USB driver must be vendor-scoped, so this driver takes
/// `usb-kingst`.
pub const ID_SCHEME: &str = "usb-kingst";

const USB_CONFIGURATION: u8 = 1;
/// The single vendor-specific interface. Claiming it is what makes the bulk
/// endpoints usable; the FX2 firmware selects the alternate setting with
/// endpoints itself, so we never set one.
const USB_INTERFACE: u8 = 0;

/// FPGA bitstream bulk endpoint (host → device).
const EP_FPGA_BITSTREAM: u8 = 0x02;
/// The device expects the bitstream padded up to a multiple of this.
const EP2_PADDING: usize = 4096;
/// MCU firmware upload chunk size.
const FW_CHUNK: usize = 4096;

/// USB vendor control requests handled by the FX2 MCU.
const CMD_FPGA_ENABLE: u8 = 0x10;
const CMD_FPGA_SPI: u8 = 0x20;
const CMD_BULK_RESET: u8 = 0x38;
const CMD_FPGA_INIT: u8 = 0x50;
/// Start the bulk download from EP6.
const CMD_BULK_START: u8 = 0x30;
const CMD_EEPROM: u8 = 0xa2;
/// Cypress `ezusb` firmware upload request.
const CMD_FX2_FIRMWARE: u8 = 0xa0;
/// FX2 CPU control/status register. Writing 1 holds the 8051 in reset.
const FX2_CPUCS: u16 = 0xe600;

/// FPGA registers, reached through [`CMD_FPGA_SPI`] with the address in `wValue`.
const REG_RUN: u16 = 0x00;
const REG_PWM_EN: u16 = 0x02;

const EEPROM_MAGIC_OFFSET: u16 = 0x08;
const EEPROM_DATE_OFFSET: u16 = 0x20;

const DEFAULT_TIMEOUT: Duration = Duration::from_millis(200);
/// The FPGA takes a while to come back after a bitstream upload.
const FPGA_SETTLE: Duration = Duration::from_millis(30);
const FPGA_ENABLE_SETTLE: Duration = Duration::from_millis(40);
/// How long to wait for the FX2 to re-enumerate after a firmware upload.
const RENUM_TIMEOUT: Duration = Duration::from_secs(3);
/// The device must disappear first, or we may mistake the old incarnation for
/// the newly programmed one.
const RENUM_GONE_DELAY: Duration = Duration::from_millis(1800);
const RENUM_POLL: Duration = Duration::from_millis(200);

/// Threshold presets the hardware supports (continuous DAC range 0.40V..4.00V).
pub const THRESHOLD_VOLTS: &[f64] = &[0.6, 0.8, 0.9, 1.0, 1.2, 1.5, 1.8, 2.5, 3.3];
/// Hardware sample depth, in samples, for the models we know.
const MEMORY_SAMPLES: u64 = 128 * 1024 * 1024 * 8 / 16;

/// Process-local shadow of `REG_PWM_EN` (bit 0 = PWM1, bit 1 = PWM2) so configuring
/// one PWM channel preserves the enabled state of the other channel.
static PWM_ENABLE_MASK: AtomicU8 = AtomicU8::new(0);
/// Last programmed threshold voltage in millivolts (`i32::MIN` = unknown / needs settle).
/// The LA2016's 100 kHz PWM threshold DAC feeds an analog RC low-pass filter that needs
/// ~50 ms to settle after a voltage step before the very next short capture samples it.
static LAST_THRESHOLD_MV: AtomicI32 = AtomicI32::new(i32::MIN);
const THRESHOLD_SETTLE: Duration = Duration::from_millis(50);

/// One supported board revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KingstModel {
    /// EEPROM magic byte.
    pub magic: u8,
    /// Secondary magic byte; `0` means "don't care".
    pub magic2: u8,
    /// Marketing name, shown in the UI.
    pub name: &'static str,
    /// FPGA bitstream file stem; the file is `kingst-<stem>-fpga.bitstream`.
    pub fpga_stem: &'static str,
    /// Maximum samplerate in Hz.
    pub samplerate: u64,
    /// Channel count.
    pub channels: u8,
    /// SDRAM capacity in Gbit.
    pub memory_bits: u8,
    /// Base clock in Hz used to derive the clock divider (`0` means `samplerate`).
    pub baseclock: u64,
}

/// Provisional model profile used when reporting capabilities for a cold-plugged
/// (unprogrammed FX2) Kingst analyzer before MCU firmware upload reveals EEPROM identity.
const PROVISIONAL_COLDPLUG_MODEL: KingstModel = KingstModel {
    magic: 0x02,
    magic2: 0x00,
    name: "LA2016",
    fpga_stem: "la2016",
    samplerate: 200_000_000,
    channels: 16,
    memory_bits: 1,
    baseclock: 0,
};

/// Ported from libsigrok's `models[]`. Several entries can match one device;
/// the first whose `magic2` matches (or is zero) wins.
const MODELS: &[KingstModel] = &[
    KingstModel { magic: 0x02, magic2: 0x01, name: "LA2016", fpga_stem: "la2016a1", samplerate: 200_000_000, channels: 16, memory_bits: 1, baseclock: 0 },
    KingstModel { magic: 0x02, magic2: 0x00, name: "LA2016", fpga_stem: "la2016", samplerate: 200_000_000, channels: 16, memory_bits: 1, baseclock: 0 },
    KingstModel { magic: 0x03, magic2: 0x01, name: "LA1016", fpga_stem: "la1016a1", samplerate: 100_000_000, channels: 16, memory_bits: 1, baseclock: 0 },
    KingstModel { magic: 0x03, magic2: 0x00, name: "LA1016", fpga_stem: "la1016", samplerate: 100_000_000, channels: 16, memory_bits: 1, baseclock: 0 },
    KingstModel { magic: 0x04, magic2: 0x00, name: "LA1010", fpga_stem: "la1010a0", samplerate: 100_000_000, channels: 16, memory_bits: 0, baseclock: 800_000_000 },
    KingstModel { magic: 0x05, magic2: 0x00, name: "LA5016", fpga_stem: "la5016a1", samplerate: 500_000_000, channels: 16, memory_bits: 2, baseclock: 800_000_000 },
    KingstModel { magic: 0x06, magic2: 0x00, name: "LA5032", fpga_stem: "la5032a0", samplerate: 500_000_000, channels: 32, memory_bits: 4, baseclock: 800_000_000 },
    KingstModel { magic: 0x07, magic2: 0x00, name: "LA1010", fpga_stem: "la1010a1", samplerate: 100_000_000, channels: 16, memory_bits: 0, baseclock: 800_000_000 },
    KingstModel { magic: 0x08, magic2: 0x00, name: "LA2016", fpga_stem: "la2016a1", samplerate: 200_000_000, channels: 16, memory_bits: 1, baseclock: 0 },
    KingstModel { magic: 0x09, magic2: 0x00, name: "LA1016", fpga_stem: "la1016a1", samplerate: 100_000_000, channels: 16, memory_bits: 1, baseclock: 0 },
    KingstModel { magic: 0x0a, magic2: 0x00, name: "LA1010", fpga_stem: "la1010a2", samplerate: 100_000_000, channels: 16, memory_bits: 0, baseclock: 800_000_000 },
    KingstModel { magic: 0x0b, magic2: 0x10, name: "LA2016", fpga_stem: "la2016a2", samplerate: 200_000_000, channels: 16, memory_bits: 1, baseclock: 0 },
    KingstModel { magic: 0x0c, magic2: 0x10, name: "LA5016", fpga_stem: "la5016a2", samplerate: 500_000_000, channels: 16, memory_bits: 2, baseclock: 800_000_000 },
    KingstModel { magic: 0x0c, magic2: 0x00, name: "LA5016", fpga_stem: "la5016a2", samplerate: 500_000_000, channels: 16, memory_bits: 2, baseclock: 800_000_000 },
    KingstModel { magic: 0x41, magic2: 0x00, name: "LA5016", fpga_stem: "la5016a1", samplerate: 500_000_000, channels: 16, memory_bits: 2, baseclock: 800_000_000 },
];

impl KingstModel {
    fn bitstream_file(&self) -> String {
        format!("kingst-{}-fpga.bitstream", self.fpga_stem)
    }

    pub fn baseclock_hz(&self) -> u64 {
        if self.baseclock == 0 {
            self.samplerate
        } else {
            self.baseclock
        }
    }

    pub fn memory_bytes(&self) -> u64 {
        u64::from(self.memory_bits)
            .saturating_mul(1024 * 1024 * 1024)
            / 8
    }
}

/// Offline LA2016 model descriptor (used by offline trigger compilation).
pub fn la2016_model() -> &'static KingstModel {
    &PROVISIONAL_COLDPLUG_MODEL
}

/// What an EEPROM read told us about the attached board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KingstIdentity {
    pub magic: u8,
    pub magic2: u8,
    /// Manufacturing date as `YYYY-MM`, when the EEPROM checksum passes.
    pub manufactured: Option<String>,
    /// Index into [`MODELS`].
    model_index: usize,
}

impl KingstIdentity {
    pub fn model(&self) -> &KingstModel {
        &MODELS[self.model_index]
    }
}

// ---------------------------------------------------------------------------
// Firmware discovery
// ---------------------------------------------------------------------------

/// Where the vendor firmware files live.
///
/// Search order:
/// 1. `SIGPILOT_KINGST_FIRMWARE_DIR` — lets a user point at their own extraction.
/// 2. `resources/firmware/kingst/` next to the running binary, the crate, the
///    workspace root, or inside a macOS app bundle — the same layout search the
///    PXLogic firmware uses, so a packaged build finds it without configuration.
/// 3. The system `sigrok-firmware` directories, for users who already extracted
///    the files for sigrok.
pub fn firmware_dir() -> Option<PathBuf> {
    if let Some(dir) = crate::product_env_string("SIGPILOT_KINGST_FIRMWARE_DIR") {
        let path = PathBuf::from(dir);
        if path.is_dir() {
            return Some(path);
        }
    }

    if let Some(dir) = bundled_firmware_dirs().into_iter().find(|path| path.is_dir()) {
        return Some(dir);
    }

    let mut system = Vec::new();
    if let Some(home) = std::env::var_os("HOME") {
        system.push(PathBuf::from(home).join(".local/share/sigrok-firmware"));
    }
    system.push(PathBuf::from("/usr/local/share/sigrok-firmware"));
    system.push(PathBuf::from("/opt/homebrew/share/sigrok-firmware"));
    system.push(PathBuf::from("/usr/share/sigrok-firmware"));
    system.into_iter().find(|path| path.is_dir())
}

/// Mirrors `push_relative_firmware_dirs` in `rusb_backend`, one level deeper
/// because the Kingst files sit in their own `kingst/` subdirectory.
fn bundled_firmware_dirs() -> Vec<PathBuf> {
    let mut bases = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        bases.push(cwd);
    }
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    if let Some(workspace_root) = manifest_dir.parent().and_then(Path::parent) {
        bases.push(workspace_root.to_path_buf());
    }
    bases.push(manifest_dir);
    bases.extend(crate::current_exe_ancestors(8));

    let mut dirs = Vec::new();
    if !crate::is_running_from_workspace() {
        for data_dir in crate::user_data_dirs() {
            dirs.push(data_dir.join("firmware/kingst"));
        }
    }
    for base in bases {
        dirs.push(base.join("resources/firmware/kingst"));
        dirs.push(base.join("src-tauri/resources/firmware/kingst"));
        // Packaged macOS app: <App>.app/Contents/MacOS/<exe> → Contents/Resources/…
        dirs.push(base.join("Resources/resources/firmware/kingst"));
    }
    for data_dir in crate::user_data_dirs() {
        dirs.push(data_dir.join("firmware/kingst"));
    }
    dirs.dedup();
    dirs
}

fn read_firmware(dir: &Path, name: &str) -> Result<Vec<u8>> {
    let path = dir.join(name);
    std::fs::read(&path).map_err(|error| {
        CoreError::Usb(format!(
            "Kingst firmware '{}' is missing or unreadable: {error}. Extract it from KingstVIS \
             (sigrok-futil's sigrok-fwextract-kingst-la2016) and point \
             SIGPILOT_KINGST_FIRMWARE_DIR at the directory.",
            path.display()
        ))
    })
}

// ---------------------------------------------------------------------------
// Low-level USB
// ---------------------------------------------------------------------------

fn ctrl_in(handle: &rusb::DeviceHandle<rusb::Context>, request: u8, value: u16, buf: &mut [u8]) -> Result<()> {
    let written = handle.read_control(
        rusb::request_type(rusb::Direction::In, rusb::RequestType::Vendor, rusb::Recipient::Device),
        request,
        value,
        0,
        buf,
        DEFAULT_TIMEOUT,
    )?;
    if written != buf.len() {
        return Err(CoreError::Usb(format!(
            "Kingst control IN request {request:#04x} value {value:#06x} returned {written} of {} bytes",
            buf.len()
        )));
    }
    Ok(())
}

fn ctrl_out(handle: &rusb::DeviceHandle<rusb::Context>, request: u8, value: u16, data: &[u8]) -> Result<()> {
    ctrl_out_indexed(handle, request, value, 0, data)
}

/// Control OUT with an explicit `wIndex`.
///
/// Almost every vendor request passes zero here. The trigger configuration is
/// the one exception: the reference sends `16`, and sending zero instead leaves
/// the device sampling nothing at all.
fn ctrl_out_indexed(
    handle: &rusb::DeviceHandle<rusb::Context>,
    request: u8,
    value: u16,
    index: u16,
    data: &[u8],
) -> Result<()> {
    let written = handle.write_control(
        rusb::request_type(rusb::Direction::Out, rusb::RequestType::Vendor, rusb::Recipient::Device),
        request,
        value,
        index,
        data,
        DEFAULT_TIMEOUT,
    )?;
    if written != data.len() {
        return Err(CoreError::Usb(format!(
            "Kingst control OUT request {request:#04x} value {value:#06x} index {index:#06x} \
             wrote {written} of {} bytes",
            data.len()
        )));
    }
    Ok(())
}

fn device_id_for(vid: u16, pid: u16, bus: u8, address: u8) -> String {
    format!("{ID_SCHEME}:{vid:04x}:{pid:04x}:{bus}:{address}")
}

fn is_kingst(vid: u16, pid: u16) -> bool {
    vid == KINGST_VID && pid == KINGST_PID
}

/// Whether the FX2 is already running its firmware.
///
/// The unprogrammed FX2 exposes alternate setting 0 of the vendor interface
/// with no endpoints at all; once the firmware is up, the endpoints appear.
/// The reference driver instead probes the device by talking to it, which is
/// the more direct test — see [`read_identity`], which is what we actually use.
fn has_endpoints(device: &rusb::Device<rusb::Context>) -> bool {
    let Ok(config) = device.active_config_descriptor() else {
        return false;
    };
    config.interfaces().any(|interface| {
        interface
            .descriptors()
            .any(|alt| alt.setting_number() == 0 && alt.num_endpoints() > 0)
    })
}

// ---------------------------------------------------------------------------
// Firmware upload
// ---------------------------------------------------------------------------

/// Upload the FX2 MCU firmware using the Cypress `ezusb` protocol.
///
/// Sequence, matching libsigrok's `ezusb_upload_firmware`:
/// 1. select configuration 1,
/// 2. write 1 to CPUCS to hold the 8051 in reset,
/// 3. write the firmware image in 4 KiB chunks, with the offset in `wValue`,
/// 4. write 0 to CPUCS to release the 8051.
///
/// After step 4 the device re-enumerates, so the caller must re-open it.
fn upload_mcu_firmware(handle: &rusb::DeviceHandle<rusb::Context>, firmware: &[u8]) -> Result<()> {
    if firmware.len() > 1 << 16 {
        // `wValue` carries the offset and is only 16 bit wide.
        return Err(CoreError::Usb(
            "Kingst MCU firmware exceeds the 64 KiB addressable by the ezusb protocol".into(),
        ));
    }

    // macOS needs no kernel driver detach: libusb's Darwin backend reports a
    // kernel driver as active but always fails to detach it.
    let _ = handle.set_active_configuration(USB_CONFIGURATION);

    ctrl_out(handle, CMD_FX2_FIRMWARE, FX2_CPUCS, &[1])?;

    for (index, chunk) in firmware.chunks(FW_CHUNK).enumerate() {
        let offset = (index * FW_CHUNK) as u16;
        ctrl_out(handle, CMD_FX2_FIRMWARE, offset, chunk)?;
    }

    ctrl_out(handle, CMD_FX2_FIRMWARE, FX2_CPUCS, &[0])?;
    Ok(())
}

/// Wait for the device to come back after a firmware upload.
fn wait_for_reenumeration() -> Result<rusb::Device<rusb::Context>> {
    let deadline = Instant::now() + RENUM_TIMEOUT;
    let gone_deadline = Instant::now() + RENUM_GONE_DELAY;
    let mut seen_gone = false;

    while Instant::now() < deadline {
        std::thread::sleep(RENUM_POLL);
        let context = rusb::Context::new()?;
        let found = context.devices()?.iter().find(|device| {
            device
                .device_descriptor()
                .map(|desc| is_kingst(desc.vendor_id(), desc.product_id()) && has_endpoints(device))
                .unwrap_or(false)
        });

        match found {
            Some(device) => {
                // Before the gone-delay has elapsed we may still be looking at
                // the pre-firmware incarnation, so only accept a device that
                // actually has endpoints.
                if has_endpoints(&device) {
                    return Ok(device);
                }
            }
            None => seen_gone = true,
        }

        if !seen_gone && Instant::now() > gone_deadline {
            // The device never disappeared, but it may have re-enumerated in
            // place. Keep polling until the deadline.
            continue;
        }
    }

    Err(CoreError::Usb(
        "Kingst device did not re-enumerate after the MCU firmware upload".into(),
    ))
}

// ---------------------------------------------------------------------------
// Identification
// ---------------------------------------------------------------------------

/// Extract `(magic, magic2)` from the eight EEPROM identification bytes.
///
/// The values are stored twice, each with a one's-complement neighbour. The
/// first copy that passes the complement check wins; a copy that only has its
/// two-byte check intact still yields a magic, with `magic2` unknown (`0`).
fn parse_identity_bytes(buf: &[u8; 8]) -> Option<(u8, u8)> {
    if buf[0] ^ buf[1] == 0xff && buf[2] ^ buf[3] == 0xff {
        Some((buf[0], buf[2]))
    } else if buf[4] ^ buf[5] == 0xff && buf[6] ^ buf[7] == 0xff {
        Some((buf[4], buf[6]))
    } else if buf[0] ^ buf[1] == 0xff {
        Some((buf[0], 0))
    } else if buf[4] ^ buf[5] == 0xff {
        Some((buf[4], 0))
    } else {
        None
    }
}

/// Index into [`MODELS`] for an identified magic pair.
///
/// A model whose `magic2` is `0` accepts any secondary value, which is how the
/// reference table expresses "this magic alone is unambiguous".
fn lookup_model(magic: u8, magic2: u8) -> Option<usize> {
    MODELS
        .iter()
        .position(|model| model.magic == magic && (model.magic2 == 0 || model.magic2 == magic2))
}

/// Read and validate the EEPROM identification bytes.
pub fn read_identity(handle: &rusb::DeviceHandle<rusb::Context>) -> Result<KingstIdentity> {
    let mut buf = [0u8; 8];
    ctrl_in(handle, CMD_EEPROM, EEPROM_MAGIC_OFFSET, &mut buf)?;

    let (magic, magic2) = parse_identity_bytes(&buf).ok_or_else(|| {
        CoreError::Usb(format!(
            "Kingst EEPROM identification bytes are inconsistent: {buf:02x?}"
        ))
    })?;

    let model_index = lookup_model(magic, magic2).ok_or_else(|| {
        CoreError::Usb(format!(
            "Kingst device reports unknown model magic {magic:#04x}/{magic2:#04x}; \
             known magics: {}",
            MODELS
                .iter()
                .map(|model| format!("{:#04x}", model.magic))
                .collect::<Vec<_>>()
                .join(", ")
        ))
    })?;

    // The manufacturing date is a nicety, not a requirement.
    let mut date = [0u8; 4];
    let manufactured = match ctrl_in(handle, CMD_EEPROM, EEPROM_DATE_OFFSET, &mut date) {
        Ok(()) if date[1] ^ date[3] == 0xff && date[0] ^ date[2] == 0xff => {
            Some(format!("20{:02x}-{:02x}", date[0], date[1]))
        }
        _ => None,
    };

    Ok(KingstIdentity {
        magic,
        magic2,
        manufactured,
        model_index,
    })
}

// ---------------------------------------------------------------------------
// FPGA bring-up
// ---------------------------------------------------------------------------

fn read_fpga_register(handle: &rusb::DeviceHandle<rusb::Context>, register: u16, buf: &mut [u8]) -> Result<()> {
    ctrl_in(handle, CMD_FPGA_SPI, register, buf)
}

/// Whether the FPGA already runs a bitstream.
///
/// The hardware cannot be asked for a version, so this is a plausibility check
/// on two registers, biased to "no" when in doubt: another upload costs ~600 ms,
/// which is cheaper than misreading a register as a working bitstream.
///
/// Unlike libsigrok's startup check, this allows user PWM channels (bits 0..=1
/// of `REG_PWM_EN`) to remain enabled so capturing while PWM1/PWM2 runs does not
/// trigger a redundant bitstream reload that wipes the active PWM output.
fn fpga_is_ready(handle: &rusb::DeviceHandle<rusb::Context>) -> bool {
    let mut init = [0u8; 1];
    if ctrl_in(handle, CMD_FPGA_INIT, 0, &mut init).is_err() || init[0] != 0 {
        return false;
    }

    let mut run = [0u8; 2];
    if read_fpga_register(handle, REG_RUN, &mut run).is_err() {
        return false;
    }
    let run_state = u16::from_le_bytes(run);
    if run_state != 0 && (run_state & 0x3) != 0x1 {
        return false;
    }
    if run_state != 0 && (run_state & !0xf) != 0x85e0 {
        return false;
    }

    let mut pwm = [0u8; 1];
    if read_fpga_register(handle, REG_PWM_EN, &mut pwm).is_err() {
        return false;
    }
    // Only bits 0 and 1 are valid user PWM channel enable flags; reject floating
    // / unprogrammed garbage (e.g. 0xff) while permitting active PWM1/PWM2.
    (pwm[0] & !0x03) == 0
}

/// Upload the FPGA bitstream over EP2.
///
/// The device is told the size first, then the image arrives in 4 KiB bulk
/// transfers, zero padded to a 4 KiB boundary.
fn upload_fpga_bitstream(handle: &rusb::DeviceHandle<rusb::Context>, bitstream: &[u8]) -> Result<()> {
    let size = bitstream.len() as u32;
    ctrl_out(handle, CMD_FPGA_INIT, 0, &size.to_le_bytes())?;

    let padded = size as usize;
    let zero_pad_to = padded.div_ceil(EP2_PADDING) * EP2_PADDING;

    let mut block = vec![0u8; EP2_PADDING];
    let mut position = 0usize;
    while position < zero_pad_to {
        let take = (zero_pad_to - position).min(EP2_PADDING);
        block[..take].fill(0);
        if position < bitstream.len() {
            let end = (position + take).min(bitstream.len());
            let copy = end - position;
            block[..copy].copy_from_slice(&bitstream[position..end]);
        }

        let written = handle.write_bulk(EP_FPGA_BITSTREAM, &block[..take], DEFAULT_TIMEOUT)?;
        if written != take {
            return Err(CoreError::Usb(format!(
                "short write for the Kingst FPGA bitstream at offset {position}: {written} of {take} bytes"
            )));
        }
        position += take;
    }

    Ok(())
}

/// Complete the FPGA bring-up after a bitstream upload.
fn enable_fpga(handle: &rusb::DeviceHandle<rusb::Context>) -> Result<()> {
    let mut response = [0u8; 1];
    ctrl_in(handle, CMD_FPGA_INIT, 0, &mut response)?;
    if response[0] != 0 {
        return Err(CoreError::Usb(format!(
            "unexpected Kingst FPGA upload response {:#04x}, expected 0",
            response[0]
        )));
    }
    std::thread::sleep(FPGA_SETTLE);

    ctrl_out(handle, CMD_FPGA_ENABLE, 0x01, &[])?;
    std::thread::sleep(FPGA_ENABLE_SETTLE);
    Ok(())
}

// ---------------------------------------------------------------------------
// Capture
// ---------------------------------------------------------------------------

/// Acquisition mode register: capture into the device's SDRAM.
const CAPTMODE_TO_RAM: u8 = 0x00;
/// Acquisition mode register: stream to the host without using SDRAM.
const CAPTMODE_STREAM: u8 = 0x01;
/// Run-mode value that starts a capture.
const RUNMODE_RUN: u8 = 0x03;
/// Run-mode value that halts a capture.
const RUNMODE_HALT: u8 = 0x00;
/// `REG_RUN` bit set while the device is idle.
const RUNSTATE_IDLE_BIT: u16 = 1 << 0;
/// `REG_RUN` bit set once the hardware trigger has fired.
const RUNSTATE_TRGD_BIT: u16 = 1 << 2;
/// `REG_RUN` bit set during waiting-for-trigger / post-trigger sampling.
const RUNSTATE_POST_BIT: u16 = 1 << 3;

const REG_CAPT_MODE: u16 = 0x03;
/// Live input levels.
const REG_PIN_STATE: u16 = 0x04;
const REG_BULK: u16 = 0x08;
pub const REG_SAMPLING: u16 = 0x10;
pub const REG_TRIGGER: u16 = 0x20;
const REG_THRESHOLD: u16 = 0x68;
/// User PWM1 configuration register (8 bytes: u32le period, u32le duty).
pub const REG_PWM1: u16 = 0x70;
/// User PWM2 configuration register (8 bytes: u32le period, u32le duty).
pub const REG_PWM2: u16 = 0x78;

/// Base clock for Kingst LA2016 / LA1016 user PWM generators (200 MHz).
pub const PWM_CLOCK_HZ: f64 = 200_000_000.0;
/// Maximum user PWM output frequency (20 MHz).
pub const PWM_MAX_FREQUENCY_HZ: f64 = 20_000_000.0;

/// Bulk IN endpoint carrying captured samples.
const EP_CAPTURE_DATA: u8 = 0x86;

/// Largest sample count the hardware accepts.
const MAX_SAMPLES: u64 = 10_000_000_000;
/// Threshold used when the caller does not pick one.
const DEFAULT_THRESHOLD_VOLTS: f64 = 3.3;
/// Bulk read size. The reference uses 512 KiB with an 8-deep transfer pool;
/// a single synchronous reader is enough here.
const BULK_CHUNK: usize = 512 * 1024;
const STREAM_PACKET_BYTES: usize = 512;
const STREAM_TARGET_READ_MS: u64 = 20;
const STREAM_QUEUE_TARGET: Duration = Duration::from_millis(250);
const STREAM_QUEUE_DEPTH_MAX: usize = 24;
pub const STREAM_STALLED_PHASE: &str = "kingst-stream-stalled";

/// How long one service call may wait for data before returning, so the caller
/// can notice a cancellation promptly.
const SERVICE_SLICE: Duration = Duration::from_millis(100);
/// How long to wait for the device to finish sampling before giving up.
const CAPTURE_TIMEOUT: Duration = Duration::from_secs(30);
const CAPTURE_POLL: Duration = Duration::from_millis(20);
/// Timeout for one bulk read. Long enough for a full 512 KiB chunk.
const BULK_TIMEOUT: Duration = Duration::from_millis(500);

/// Byte-level layout of one transfer in device memory.
///
/// 16-channel models pack 5 packets of `u16 pins + u8 repeat` plus one
/// sequence byte into 16 bytes; 32-channel models pack 6 packets of
/// `u32 pins + u8 repeat` plus two sequence bytes into 32 bytes. The
/// sequence bytes are not checked — the reference ignores them too, calling
/// the numbering "weak".
struct TransferLayout {
    transfer_size: usize,
    sequence_size: usize,
    unit_size: usize,
    packets_per_chunk: usize,
}

impl TransferLayout {
    fn for_model(model: &KingstModel) -> Self {
        let (transfer_size, sequence_size, unit_size) = if model.channels > 16 {
            (32usize, 2usize, 4usize)
        } else {
            (16usize, 1usize, 2usize)
        };
        let packets_per_chunk = (transfer_size - sequence_size) / (unit_size + 1);
        Self {
            transfer_size,
            sequence_size,
            unit_size,
            packets_per_chunk,
        }
    }
}

/// What `REG_SAMPLING` reports back after a capture.
///
/// The register is write-only in the configuration direction and read-only in
/// the status direction, with completely different meanings — a vendor quirk
/// the reference documents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CaptureInfo {
    /// Number of compressed packets written, i.e. `packets_per_chunk` per
    /// transfer times the number of transfers.
    n_rep_packets: u32,
    /// Number of compressed RLE packets captured before the trigger event.
    n_rep_packets_before_trigger: u32,
    /// Write cursor in device memory.
    write_pos: u32,
}

/// Encoded `REG_TRIGGER` register image (4 × `u32le`, written with `wIndex = 16`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KingstTriggerConfig {
    /// Bitmask of enabled logic channels (must be non-zero).
    pub channels: u32,
    /// Bitmask of channels participating in the trigger condition.
    pub enabled: u32,
    /// Bitmask of level-triggered channels (`1` = level, `0` = edge).
    pub level: u32,
    /// Polarity per triggering channel: `1` = High (for level) or Falling (for edge);
    /// `0` = Low (for level) or Rising (for edge).
    pub high_or_falling: u32,
}

impl KingstTriggerConfig {
    pub fn trigger_involved(&self) -> bool {
        self.enabled != 0
    }

    pub fn to_le_bytes(&self) -> [u8; 16] {
        let mut buf = [0u8; 16];
        buf[0..4].copy_from_slice(&self.channels.to_le_bytes());
        buf[4..8].copy_from_slice(&self.enabled.to_le_bytes());
        buf[8..12].copy_from_slice(&self.level.to_le_bytes());
        buf[12..16].copy_from_slice(&self.high_or_falling.to_le_bytes());
        buf
    }
}

/// Encoded `REG_SAMPLING` register image (16 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KingstSamplingConfig {
    pub limit_samples: u64,
    pub pre_trigger_samples: u64,
    pub pre_trigger_memory: u64,
    pub divider: u16,
    pub effective_rate_hz: u64,
}

impl KingstSamplingConfig {
    pub fn to_le_bytes(&self) -> [u8; 16] {
        let mut buf = [0u8; 16];
        buf[0..5].copy_from_slice(&self.limit_samples.to_le_bytes()[..5]); // u40le
        buf[5..10].copy_from_slice(&self.pre_trigger_samples.to_le_bytes()[..5]); // u40le
        buf[10..13].copy_from_slice(&(self.pre_trigger_memory >> 8).to_le_bytes()[..3]); // u24le
        buf[13..15].copy_from_slice(&self.divider.to_le_bytes()); // u16le
        buf[15] = 0; // unknown, always zero
        buf
    }
}

/// Validate and compute Kingst user PWM register values (`REG_PWM1` / `REG_PWM2`).
pub fn build_pwm_config(settings: &PwmSettings) -> Result<(PwmConfiguration, [u8; 8])> {
    if !settings.frequency_hz.is_finite()
        || !(1.0..=PWM_MAX_FREQUENCY_HZ).contains(&settings.frequency_hz)
    {
        return Err(CoreError::Decode(format!(
            "Kingst PWM frequency must be between 1 and {} Hz",
            PWM_MAX_FREQUENCY_HZ as u64
        )));
    }
    if !settings.duty_percent.is_finite() || !(0.0..=100.0).contains(&settings.duty_percent) {
        return Err(CoreError::Decode(
            "Kingst PWM duty must be between 0 and 100%".to_string(),
        ));
    }

    let period = (PWM_CLOCK_HZ / settings.frequency_hz) as u32;
    if period == 0 {
        return Err(CoreError::Decode(
            "Kingst PWM frequency produces a zero clock period".to_string(),
        ));
    }
    let duty = ((f64::from(period) * settings.duty_percent / 100.0) + 0.5) as u32;
    let duty = duty.min(period);

    let config = PwmConfiguration {
        enabled: settings.enabled,
        requested_frequency_hz: settings.frequency_hz,
        requested_duty_percent: settings.duty_percent,
        effective_frequency_hz: PWM_CLOCK_HZ / f64::from(period),
        effective_duty_percent: f64::from(duty) * 100.0 / f64::from(period),
        period_ticks: period,
        high_ticks: duty,
    };
    let mut payload = [0u8; 8];
    payload[0..4].copy_from_slice(&period.to_le_bytes());
    payload[4..8].copy_from_slice(&duty.to_le_bytes());
    Ok((config, payload))
}

/// Configure Kingst user PWM1 (channel 0), matching desktop/remote `configure_pwm`.
pub fn configure_pwm(
    device_id: &str,
    settings: &PwmSettings,
    diagnostics: &mut dyn FnMut(DiagnosticEvent),
) -> Result<PwmConfiguration> {
    configure_pwm_channel(device_id, 0, settings, diagnostics)
}

/// Configure a specific Kingst user PWM output (`channel = 0` for PWM1, `1` for PWM2).
pub fn configure_pwm_channel(
    device_id: &str,
    channel: u8,
    settings: &PwmSettings,
    diagnostics: &mut dyn FnMut(DiagnosticEvent),
) -> Result<PwmConfiguration> {
    let reg_base = match channel {
        0 => REG_PWM1,
        1 => REG_PWM2,
        other => {
            return Err(CoreError::Decode(format!(
                "Kingst supports PWM channels 0 (PWM1) and 1 (PWM2), got {other}"
            )));
        }
    };
    let (config, payload) = build_pwm_config(settings)?;

    let driver = KingstLa2016Driver::new();
    driver.bring_up(device_id, diagnostics)?;
    let resolved_id = driver.resolve_device_id(device_id)?;
    let handle = driver.open_device(&resolved_id)?;

    // Read current enable mask if available, falling back to our shadow state,
    // so modifying PWM1 preserves PWM2 and vice versa.
    let mut current_mask = PWM_ENABLE_MASK.load(Ordering::Acquire) & 0x03;
    let mut hw_mask = [0u8; 1];
    if read_fpga_register(&handle, REG_PWM_EN, &mut hw_mask).is_ok() && (hw_mask[0] & !0x03) == 0 {
        current_mask = hw_mask[0] & 0x03;
    }
    let ch_bit = 1u8 << channel;

    // Disable the target channel before updating its period/duty registers.
    let disabled_mask = current_mask & !ch_bit;
    ctrl_out(&handle, CMD_FPGA_SPI, REG_PWM_EN, &[disabled_mask])?;

    let final_mask = if settings.enabled {
        ctrl_out(&handle, CMD_FPGA_SPI, reg_base, &payload)?;
        let enabled_mask = current_mask | ch_bit;
        ctrl_out(&handle, CMD_FPGA_SPI, REG_PWM_EN, &[enabled_mask])?;
        enabled_mask
    } else {
        disabled_mask
    };
    PWM_ENABLE_MASK.store(final_mask, Ordering::Release);

    diagnostics(DiagnosticEvent {
        phase: "kingst-pwm".to_string(),
        level: DiagnosticLevel::Info,
        message: if config.enabled {
            format!(
                "PWM{} enabled: {:.2} Hz, {:.2}% duty (period={}, high={})",
                channel + 1,
                config.effective_frequency_hz,
                config.effective_duty_percent,
                config.period_ticks,
                config.high_ticks
            )
        } else {
            format!("PWM{} disabled", channel + 1)
        },
    });
    Ok(config)
}

/// Program the input threshold DAC.
///
/// Two internal 100 kHz PWM channels feed a bias DAC; the duty values are the
/// vendor's own piecewise-linear fit, transcribed from the reference implementation.
fn set_threshold_voltage(handle: &rusb::DeviceHandle<rusb::Context>, voltage: f64) -> Result<()> {
    let voltage = voltage.clamp(-4.0, 4.0);

    let (duty_r79, mut duty_r56) = if voltage >= 2.9 {
        (0x0000u16, (302.0 * voltage - 363.0) as i64)
    } else if voltage > -0.4 {
        (0x00f2u16, (302.0 * voltage + 121.0) as i64)
    } else {
        (0x02d7u16, (302.0 * voltage + 1090.0) as i64)
    };
    duty_r56 = duty_r56.clamp(10, 1100);
    let duty_r56 = duty_r56 as u16;

    let mut buf = [0u8; 4];
    buf[..2].copy_from_slice(&duty_r56.to_le_bytes());
    buf[2..].copy_from_slice(&duty_r79.to_le_bytes());
    ctrl_out(handle, CMD_FPGA_SPI, REG_THRESHOLD, &buf)?;

    let mv = (voltage * 1000.0).round() as i32;
    if LAST_THRESHOLD_MV.swap(mv, Ordering::AcqRel) != mv {
        std::thread::sleep(THRESHOLD_SETTLE);
    }
    Ok(())
}

/// Build the 16-byte `REG_SAMPLING` configuration including pre-trigger budget.
pub fn build_sampling_config(
    model: &KingstModel,
    sample_rate_hz: u64,
    sample_count: u64,
    trigger_involved: bool,
    trigger_position_percent: u8,
) -> Result<KingstSamplingConfig> {
    if sample_rate_hz == 0 || sample_rate_hz > model.samplerate {
        return Err(CoreError::InvalidSamplerate(sample_rate_hz));
    }
    if trigger_position_percent > 100 {
        return Err(CoreError::Decode(format!(
            "trigger position must be between 0 and 100%, got {trigger_position_percent}%"
        )));
    }

    let baseclock = model.baseclock_hz();
    let min_rate = baseclock / 65536;
    if sample_rate_hz < min_rate {
        return Err(CoreError::InvalidSamplerate(sample_rate_hz));
    }
    let divider_u64 = baseclock / sample_rate_hz;
    let divider = u16::try_from(divider_u64).map_err(|_| CoreError::InvalidSamplerate(sample_rate_hz))?;
    if divider == 0 {
        return Err(CoreError::InvalidSamplerate(sample_rate_hz));
    }
    // The hardware divides the base clock, so the achieved rate is quantised.
    // On 500 MHz models (baseclock 800 MHz, divider 1), hardware caps at 500 MHz.
    let effective_rate_hz = (baseclock / u64::from(divider)).min(model.samplerate);

    let limit_samples = match sample_count {
        0 => MAX_SAMPLES,
        count => count.min(MAX_SAMPLES),
    };

    let (pre_trigger_samples, pre_trigger_memory) = if model.memory_bits == 0 || !trigger_involved {
        (0u64, 0x100u64)
    } else {
        let ratio = u64::from(trigger_position_percent);
        let samples = limit_samples.saturating_mul(ratio) / 100;
        let memory = (model.memory_bytes().saturating_mul(ratio) / 100).max(0x100);
        (samples, memory)
    };

    Ok(KingstSamplingConfig {
        limit_samples,
        pre_trigger_samples,
        pre_trigger_memory,
        divider,
        effective_rate_hz,
    })
}

/// Write the 16-byte acquisition configuration to `REG_SAMPLING`.
fn configure_sampling(
    handle: &rusb::DeviceHandle<rusb::Context>,
    config: &KingstSamplingConfig,
) -> Result<()> {
    let buf = config.to_le_bytes();
    ctrl_out(handle, CMD_FPGA_SPI, REG_SAMPLING, &buf)
}

/// Mask of the channels a capture will record.
///
/// This ends up in the first word of the trigger configuration, which is what
/// actually tells the device which channels to sample. Getting it wrong is not
/// a subtle failure: a zero mask makes the device capture nothing, and every
/// sample reads back as zero at every threshold.
fn enabled_channel_mask(enabled: &[u8]) -> u32 {
    enabled
        .iter()
        .fold(0u32, |mask, channel| mask | (1u32 << channel))
}

/// Validate and encode `CaptureSettings` into Kingst's 4-word `REG_TRIGGER` payload.
///
/// Supports one edge-triggered channel (`Rising` / `Falling`) OR one primary level
/// channel (`High` / `Low`) combined with arbitrary additional level guard channels
/// (`trigger_high_mask` / `trigger_low_mask`) in SDRAM Buffer mode.
pub fn build_trigger_config(
    enabled_channels: &[u8],
    max_channels: u8,
    memory_bits: u8,
    settings: &CaptureSettings,
) -> Result<KingstTriggerConfig> {
    if enabled_channels.is_empty() {
        return Err(CoreError::InvalidChannelCount(0));
    }
    if enabled_channels.iter().any(|&ch| ch >= max_channels) {
        return Err(CoreError::InvalidChannelCount(max_channels));
    }
    let channels = enabled_channel_mask(enabled_channels);
    if !settings.trigger_enabled {
        return Ok(KingstTriggerConfig {
            channels,
            enabled: 0,
            level: 0,
            high_or_falling: 0,
        });
    }

    if memory_bits == 0 {
        return Err(CoreError::Decode(
            "this Kingst model has no SDRAM and does not support hardware triggering".to_string(),
        ));
    }
    if !matches!(settings.mode, CaptureMode::Buffer) {
        return Err(CoreError::Decode(
            "Kingst hardware triggering requires Buffer mode (on-device SDRAM)".to_string(),
        ));
    }
    if settings.trigger_position_percent > 100 {
        return Err(CoreError::Decode(format!(
            "trigger position must be between 0 and 100%, got {}%",
            settings.trigger_position_percent
        )));
    }
    if !enabled_channels.contains(&settings.trigger_channel) {
        return Err(CoreError::Decode(format!(
            "trigger channel D{} is not enabled",
            settings.trigger_channel
        )));
    }
    let trigger_bit = 1u32
        .checked_shl(u32::from(settings.trigger_channel))
        .ok_or_else(|| CoreError::Decode("trigger channel mask overflow".to_string()))?;

    let mut high_mask = settings.trigger_high_mask;
    let mut low_mask = settings.trigger_low_mask;
    if (high_mask | low_mask) & !channels != 0 {
        return Err(CoreError::Decode(
            "trigger conditions include a disabled channel".to_string(),
        ));
    }
    if high_mask & low_mask != 0 {
        return Err(CoreError::Decode(
            "trigger level conditions require the same channel high and low".to_string(),
        ));
    }

    match settings.trigger_kind {
        CaptureTriggerKind::High => {
            if low_mask & trigger_bit != 0 {
                return Err(CoreError::Decode(
                    "trigger level conditions require the same channel high and low".to_string(),
                ));
            }
            high_mask |= trigger_bit;
        }
        CaptureTriggerKind::Low => {
            if high_mask & trigger_bit != 0 {
                return Err(CoreError::Decode(
                    "trigger level conditions require the same channel high and low".to_string(),
                ));
            }
            low_mask |= trigger_bit;
        }
        CaptureTriggerKind::Rising | CaptureTriggerKind::Falling => {
            if (high_mask | low_mask) & trigger_bit != 0 {
                return Err(CoreError::Decode(format!(
                    "trigger channel D{} cannot combine edge and level conditions",
                    settings.trigger_channel
                )));
            }
        }
    }

    let level_mask = high_mask | low_mask;
    let mut enabled = level_mask;
    let mut level = level_mask;
    let mut high_or_falling = high_mask;

    match settings.trigger_kind {
        CaptureTriggerKind::Rising => {
            enabled |= trigger_bit;
            level &= !trigger_bit;
            high_or_falling &= !trigger_bit;
        }
        CaptureTriggerKind::Falling => {
            enabled |= trigger_bit;
            level &= !trigger_bit;
            high_or_falling |= trigger_bit;
        }
        CaptureTriggerKind::High | CaptureTriggerKind::Low => {}
    }

    Ok(KingstTriggerConfig {
        channels,
        enabled,
        level,
        high_or_falling,
    })
}

/// Write the trigger configuration, which also carries the enabled channels.
///
/// Four `u32le` values. The first is the mask of enabled logic channels, and the
/// device captures nothing at all when it is zero. The remaining three describe
/// the hardware trigger condition (triggering channels, level-vs-edge mask, and
/// high/falling polarity mask).
///
/// The reference passes a literal `16` as the request index here and zero
/// everywhere else.
fn configure_trigger(
    handle: &rusb::DeviceHandle<rusb::Context>,
    config: &KingstTriggerConfig,
) -> Result<()> {
    if config.channels == 0 {
        return Err(CoreError::InvalidChannelCount(0));
    }
    let buf = config.to_le_bytes();
    ctrl_out_indexed(handle, CMD_FPGA_SPI, REG_TRIGGER, 16, &buf)
}

fn set_run_mode(handle: &rusb::DeviceHandle<rusb::Context>, mode: u8) -> Result<()> {
    ctrl_out(handle, CMD_FPGA_SPI, REG_RUN, &[mode])
}

fn run_state(handle: &rusb::DeviceHandle<rusb::Context>) -> Result<u16> {
    let mut buf = [0u8; 2];
    ctrl_in(handle, CMD_FPGA_SPI, REG_RUN, &mut buf)?;
    Ok(u16::from_le_bytes(buf))
}

fn describe_run_state(state: u16) -> &'static str {
    if state & RUNSTATE_IDLE_BIT != 0 {
        "idle"
    } else {
        match state & (RUNSTATE_TRGD_BIT | RUNSTATE_POST_BIT) {
            0 => "pre-trigger sampling",
            x if x == RUNSTATE_POST_BIT => "sampling, waiting for trigger",
            x if x == (RUNSTATE_TRGD_BIT | RUNSTATE_POST_BIT) => "trigger seen, post-trigger sampling",
            _ => "running",
        }
    }
}

fn wait_until_idle(
    handle: &rusb::DeviceHandle<rusb::Context>,
    cancel: &AtomicBool,
    trigger_involved: bool,
    expected_duration: Duration,
    diagnostics: &mut dyn FnMut(DiagnosticEvent),
) -> Result<()> {
    let finish_budget = expected_duration.saturating_add(CAPTURE_TIMEOUT);
    let mut finish_deadline = (!trigger_involved).then(|| Instant::now() + finish_budget);
    let mut previous_state: Option<u16> = None;

    // Give the device a moment to leave idle before polling for its return,
    // otherwise an immediate poll can observe the pre-start idle state.
    std::thread::sleep(CAPTURE_POLL);
    loop {
        if cancel.load(Ordering::Acquire) {
            let _ = set_run_mode(handle, RUNMODE_HALT);
            return Err(CoreError::Cancelled);
        }

        let state = run_state(handle)?;
        if previous_state != Some(state) {
            previous_state = Some(state);
            diagnostics(DiagnosticEvent {
                phase: "kingst-capture".to_string(),
                level: DiagnosticLevel::Info,
                message: format!("run state {state:#06x} ({})", describe_run_state(state)),
            });
        }

        if state & RUNSTATE_IDLE_BIT != 0 {
            return Ok(());
        }

        // When waiting on a hardware trigger, allow indefinite wait until the
        // trigger fires or the user cancels (matching PXLogic behavior). Once
        // the trigger fires, arm the finite post-trigger completion deadline.
        if trigger_involved && finish_deadline.is_none() && (state & RUNSTATE_TRGD_BIT) != 0 {
            finish_deadline = Some(Instant::now() + finish_budget);
        }

        if let Some(deadline) = finish_deadline {
            if Instant::now() > deadline {
                let _ = set_run_mode(handle, RUNMODE_HALT);
                return Err(CoreError::Usb(format!(
                    "Kingst capture did not finish within {finish_budget:?} (run state {state:#06x})"
                )));
            }
        }
        std::thread::sleep(CAPTURE_POLL);
    }
}

fn read_capture_info(handle: &rusb::DeviceHandle<rusb::Context>) -> Result<CaptureInfo> {
    let mut buf = [0u8; 12];
    ctrl_in(handle, CMD_FPGA_SPI, REG_SAMPLING, &mut buf)?;
    Ok(CaptureInfo {
        n_rep_packets: u32::from_le_bytes(buf[0..4].try_into().unwrap()),
        n_rep_packets_before_trigger: u32::from_le_bytes(buf[4..8].try_into().unwrap()),
        write_pos: u32::from_le_bytes(buf[8..12].try_into().unwrap()),
    })
}

/// Tracks the hardware trigger sample index across RLE download chunks.
#[derive(Debug, Default)]
struct TriggerPacketTracker {
    active: bool,
    packets_remaining: u32,
    trigger_sample_index: Option<u64>,
    total_samples: u64,
}

impl TriggerPacketTracker {
    fn new(trigger_involved: bool, n_rep_packets_before_trigger: u32) -> Self {
        if !trigger_involved {
            return Self::default();
        }
        if n_rep_packets_before_trigger == 0 {
            return Self {
                active: true,
                packets_remaining: 0,
                trigger_sample_index: Some(0),
                total_samples: 0,
            };
        }
        Self {
            active: true,
            packets_remaining: n_rep_packets_before_trigger,
            trigger_sample_index: None,
            total_samples: 0,
        }
    }

    #[inline]
    fn on_packet(&mut self, repetitions: u64) {
        self.total_samples += repetitions;
        if self.active && self.trigger_sample_index.is_none() && self.packets_remaining > 0 {
            self.packets_remaining -= 1;
            if self.packets_remaining == 0 {
                self.trigger_sample_index = Some(self.total_samples);
            }
        }
    }
}

/// Expand a raw download chunk into packed sample words while optionally
/// locating the exact hardware trigger sample index from packet count.
fn expand_chunk_with_trigger(
    chunk: &[u8],
    layout: &TransferLayout,
    samples: &mut Vec<u8>,
    tracker: &mut TriggerPacketTracker,
) -> Result<u64> {
    if chunk.len() % layout.transfer_size != 0 {
        return Err(CoreError::Decode(format!(
            "Kingst chunk of {} bytes is not a multiple of the {}-byte transfer size",
            chunk.len(),
            layout.transfer_size
        )));
    }

    let mut emitted = 0u64;
    for transfer in chunk.chunks_exact(layout.transfer_size) {
        let mut cursor = 0usize;
        for _ in 0..layout.packets_per_chunk {
            let value = &transfer[cursor..cursor + layout.unit_size];
            cursor += layout.unit_size;
            let repetitions = transfer[cursor] as usize;
            cursor += 1;
            for _ in 0..repetitions {
                samples.extend_from_slice(value);
            }
            let reps_u64 = repetitions as u64;
            emitted += reps_u64;
            tracker.on_packet(reps_u64);
        }
        // Trailing sequence bytes are deliberately not validated.
        let _ = layout.sequence_size;
    }
    Ok(emitted)
}

#[cfg(test)]
fn expand_chunk(
    chunk: &[u8],
    layout: &TransferLayout,
    samples: &mut Vec<u8>,
) -> Result<u64> {
    let mut tracker = TriggerPacketTracker::default();
    expand_chunk_with_trigger(chunk, layout, samples, &mut tracker)
}

/// Whether a device id belongs to this driver.
///
/// The command layer needs this to route a capture without re-deriving the
/// scheme itself.
pub fn owns(device_id: &str) -> bool {
    device_id
        .split_once(':')
        .is_some_and(|(scheme, _)| scheme == ID_SCHEME)
}

/// Program the input threshold without starting a capture.
///
/// Diagnostic entry point. Comparing [`read_live_pin_state`] across thresholds
/// tells you whether the threshold write reaches the comparator at all: if the
/// live reading never changes, the DAC is not being applied.
pub fn set_input_threshold(device_id: &str, volts: f64) -> Result<()> {
    let driver = KingstLa2016Driver::new();
    // A previous `prepare` may have made the device re-enumerate, so the
    // caller's id can be stale; resolve it rather than trusting it.
    let handle = driver.open_device(&driver.resolve_device_id(device_id)?)?;
    set_threshold_voltage(&handle, volts)
}

/// Dump the whole FPGA register space, for diagnostics.
///
/// The hardware cannot be asked for its configuration, so the register space is
/// the only view of the FPGA's state. The reference has the same helper behind
/// its spew log level.
pub fn dump_fpga_registers(device_id: &str) -> Result<Vec<u8>> {
    let driver = KingstLa2016Driver::new();
    // A previous `prepare` may have made the device re-enumerate, so the
    // caller's id can be stale; resolve it rather than trusting it.
    let handle = driver.open_device(&driver.resolve_device_id(device_id)?)?;
    let mut registers = [0u8; 0x80];
    ctrl_in(&handle, CMD_FPGA_SPI, 0, &mut registers)?;
    Ok(registers.to_vec())
}

/// Read the FPGA's live pin state.
///
/// The device cannot be read back for its configuration, but this register does
/// report the current input levels. That makes it the fastest way to tell a
/// wiring problem from a capture problem: if this register never changes while
/// a signal is applied, the signal is not reaching the FPGA, and nothing about
/// the capture path is at fault.
pub fn read_live_pin_state(device_id: &str) -> Result<u16> {
    let driver = KingstLa2016Driver::new();
    // A previous `prepare` may have made the device re-enumerate, so the
    // caller's id can be stale; resolve it rather than trusting it.
    let handle = driver.open_device(&driver.resolve_device_id(device_id)?)?;
    let mut buf = [0u8; 2];
    ctrl_in(&handle, CMD_FPGA_SPI, REG_PIN_STATE, &mut buf)?;
    Ok(u16::from_le_bytes(buf))
}

/// Acquire into the device's SDRAM, then download the window it wrote.
///
/// The device stops on its own once the requested sample count is reached (and,
/// when hardware triggering is armed, once the post-trigger window completes).
/// Supports cooperative cancellation via `cancel` both while waiting for the
/// trigger/completion and during the bulk download.
fn capture_to_memory(
    handle: &rusb::DeviceHandle<rusb::Context>,
    layout: &TransferLayout,
    sample_count: u64,
    trigger_involved: bool,
    expected_duration: Duration,
    cancel: &AtomicBool,
    on_samples: &mut dyn FnMut(&[u8]),
    progress: &mut dyn FnMut(CaptureProgress),
    diagnostics: &mut dyn FnMut(DiagnosticEvent),
) -> Result<(Vec<u8>, u64, Option<u64>)> {
    set_run_mode(handle, RUNMODE_RUN)?;
    wait_until_idle(handle, cancel, trigger_involved, expected_duration, diagnostics)?;

    let info = read_capture_info(handle)?;
    let transfers = info.n_rep_packets as usize / layout.packets_per_chunk;
    let bytes_to_read = transfers * layout.transfer_size;
    if bytes_to_read == 0 {
        return Err(CoreError::Decode(
            "Kingst capture produced no samples; check the input threshold and the sample rate"
                .to_string(),
        ));
    }
    let read_pos = info.write_pos.wrapping_sub(bytes_to_read as u32);
    diagnostics(DiagnosticEvent {
        phase: "kingst-capture".to_string(),
        level: DiagnosticLevel::Info,
        message: format!(
            "capture info: {} packets ({} before trigger), write_pos {:#010x}, reading {:#010x}..{:#010x} ({} bytes)",
            info.n_rep_packets,
            info.n_rep_packets_before_trigger,
            info.write_pos,
            read_pos,
            read_pos.wrapping_add(bytes_to_read as u32),
            bytes_to_read
        ),
    });

    // Reset the EP6 FIFO and point the bulk engine at the SDRAM window.
    ctrl_out(handle, CMD_BULK_RESET, 0x00, &[])?;
    let mut bulk = [0u8; 8];
    bulk[..4].copy_from_slice(&read_pos.to_le_bytes());
    bulk[4..].copy_from_slice(&(bytes_to_read as u32).to_le_bytes());
    ctrl_out(handle, CMD_FPGA_SPI, REG_BULK, &bulk)?;
    ctrl_out(handle, CMD_BULK_START, 0x00, &[])?;

    let mut samples = Vec::with_capacity(bytes_to_read * 4 / layout.transfer_size);
    let mut remaining = bytes_to_read;
    let mut buffer = vec![0u8; BULK_CHUNK.min(bytes_to_read)];
    let mut samples_read = 0u64;
    let mut tracker = TriggerPacketTracker::new(trigger_involved, info.n_rep_packets_before_trigger);
    // Keep a copy of the leading raw bytes. Interpreting the packet format is
    // exactly the step that can hide a bug, so the raw payload has to be
    // inspectable before expansion.
    let mut raw_preview: Vec<u8> = Vec::new();

    while remaining > 0 {
        if cancel.load(Ordering::Acquire) {
            let _ = ctrl_out(handle, CMD_BULK_RESET, 0x00, &[]);
            let _ = set_run_mode(handle, RUNMODE_HALT);
            if samples_read == 0 {
                return Err(CoreError::Cancelled);
            }
            diagnostics(DiagnosticEvent {
                phase: "kingst-capture".to_string(),
                level: DiagnosticLevel::Info,
                message: format!(
                    "download stopped early after {samples_read} samples ({} bytes remaining)",
                    remaining
                ),
            });
            break;
        }
        let want = remaining.min(buffer.len());
        let got = handle
            .read_bulk(EP_CAPTURE_DATA, &mut buffer[..want], BULK_TIMEOUT)
            .map_err(|error| {
                CoreError::Usb(format!(
                    "Kingst bulk read failed after {samples_read} samples: {error}"
                ))
            })?;
        if got == 0 {
            return Err(CoreError::Usb(
                "Kingst bulk read returned no data before the capture was complete".to_string(),
            ));
        }
        if raw_preview.len() < 64 {
            let take = (64 - raw_preview.len()).min(got);
            raw_preview.extend_from_slice(&buffer[..take]);
        }
        samples_read += expand_chunk_with_trigger(&buffer[..got], layout, &mut samples, &mut tracker)?;
        remaining -= got;
        progress(CaptureProgress {
            bytes_read: (bytes_to_read - remaining) as u64,
            bytes_expected: bytes_to_read as u64,
            samples_read,
            sample_memory_bytes: samples.len() as u64,
        });
    }

    diagnostics(DiagnosticEvent {
        phase: "kingst-capture".to_string(),
        level: DiagnosticLevel::Info,
        message: format!(
            "raw payload head ({} bytes): {}",
            raw_preview.len(),
            raw_preview
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<Vec<_>>()
                .join(" ")
        ),
    });

    // Capture-to-memory stops on a packet boundary, so the last packet's repeat
    // count can push the total past the requested limit. Trim before handing off
    // to `on_samples` so live graph updates match the returned `CaptureData`.
    if sample_count > 0 {
        let wanted = sample_count as usize * layout.unit_size;
        if samples.len() > wanted {
            tracing::debug!(
                target: "sigpilot::capture",
                received_samples = samples.len() / layout.unit_size.max(1),
                kept_samples = sample_count,
                "trimming capture-to-memory to the requested sample count"
            );
            samples.truncate(wanted);
            samples_read = sample_count;
        }
    }

    // Capture-to-memory is atomic from the device's point of view, so the
    // samples only exist once the download is done. Hand them over in one go;
    // there is nothing incremental to report.
    on_samples(&samples);

    Ok((samples, samples_read, tracker.trigger_sample_index))
}

/// Block size that streaming accumulates samples in.
const SAMPLE_BLOCK: usize = 4 * 1024 * 1024;

/// Stream samples, accumulated in fixed-size blocks.
///
/// Appending never moves bytes already in a block, so the hot path stops
/// allocating once the blocks are warm. The blocks are flattened once at the
/// end, after the device has been halted and a long copy can no longer starve
/// the reader.
struct SampleBlocks {
    blocks: Vec<Vec<u8>>,
    open: Vec<u8>,
}

impl SampleBlocks {
    fn for_stream(buffer_size_mb: u64, max_chunk_bytes: usize) -> Self {
        let initial_bytes = if cfg!(all(target_os = "linux", target_pointer_width = "64")) {
            (buffer_size_mb as usize)
                .saturating_mul(1024 * 1024)
                .saturating_add(max_chunk_bytes)
                .max(SAMPLE_BLOCK)
        } else {
            SAMPLE_BLOCK
        };
        Self::new(initial_bytes)
    }

    fn new(initial_bytes: usize) -> Self {
        let mut open = Vec::new();
        if open.try_reserve_exact(initial_bytes).is_err() {
            open.reserve_exact(SAMPLE_BLOCK);
        }
        Self {
            blocks: Vec::new(),
            open,
        }
    }

    /// Appends `bytes` and returns exactly what was appended, as one slice.
    ///
    /// The slice is contiguous because a block is closed only *before* an append
    /// that would not fit, never in the middle of one.
    fn extend(&mut self, bytes: &[u8]) -> &[u8] {
        if !self.open.is_empty() && self.open.len() + bytes.len() > self.open.capacity() {
            self.blocks.push(std::mem::take(&mut self.open));
            self.open.reserve_exact(SAMPLE_BLOCK.max(bytes.len()));
        }
        let before = self.open.len();
        self.open.extend_from_slice(bytes);
        &self.open[before..]
    }

    fn into_vec(self) -> Vec<u8> {
        if self.blocks.is_empty() {
            return self.open;
        }
        let total = self.blocks.iter().map(Vec::len).sum::<usize>() + self.open.len();
        let mut flat = Vec::with_capacity(total);
        for block in self.blocks {
            flat.extend_from_slice(&block);
        }
        flat.extend_from_slice(&self.open);
        flat
    }
}

fn capture_streaming(
    handle: &rusb::DeviceHandle<rusb::Context>,
    stream: &StreamLayout,
    settings: &CaptureSettings,
    cancel: &AtomicBool,
    on_samples: &mut dyn FnMut(&[u8]),
    progress: &mut dyn FnMut(CaptureProgress),
    diagnostics: &mut dyn FnMut(DiagnosticEvent),
) -> Result<(Vec<u8>, u64)> {
    let unit_size = stream.entity_size as u64;

    // USB 2.0 high speed carries roughly 40 MB/s, and the reference warns above
    // 200 Mbps. Exceeding the budget does not fail: the device throttles and
    // samples are lost, so the capture just looks slow and short. Say so rather
    // than letting the user conclude the driver is broken.
    // Measured against the same budget the advertised rates come from, so a
    // configuration the UI offers is not warned about as if it were a mistake.
    let megabits = settings.sample_rate_hz.saturating_mul(stream.channel_masks.len() as u64)
        / 1_000_000;
    if megabits > STREAM_BITS_PER_SECOND_MAX / 1_000_000 {
        // Through the diagnostic sink rather than `tracing`, because this has to
        // reach the UI and the command-line tools, not just the log file.
        diagnostics(DiagnosticEvent {
            phase: "kingst-capture".to_string(),
            level: DiagnosticLevel::Warn,
            message: format!(
                "streaming {} MHz across {} channels needs about {} Mbps, more than USB 2.0 can \
                 carry; the device will throttle and drop samples. Lower the sample rate, enable \
                 fewer channels, or use capture-to-memory mode.",
                settings.sample_rate_hz / 1_000_000,
                stream.channel_masks.len(),
                megabits
            ),
        });
    }

    let stream_chunk = stream.transfer_size(settings.sample_rate_hz)?;
    let depth = stream.queue_depth(settings.sample_rate_hz, stream_chunk);
    let stall_timeout = stream.stall_timeout(settings.sample_rate_hz, stream_chunk);
    let padded = stream.channel_masks.contains(&0);

    diagnostics(DiagnosticEvent {
        phase: "kingst-capture".to_string(),
        level: DiagnosticLevel::Info,
        message: format!(
            "streaming {} wire lanes (padding={padded}), {} bytes per block of {} samples, {stream_chunk} bytes per read, {depth} queued reads, until cancelled",
            stream.channel_masks.len(),
            stream.block_bytes(),
            StreamLayout::SAMPLES_PER_BLOCK,
        ),
    });

    let mut parser = StreamParser::default();
    let expanded_chunk = stream_chunk.div_ceil(stream.block_bytes())
        * StreamLayout::SAMPLES_PER_BLOCK
        * stream.entity_size;
    let mut blocks = SampleBlocks::for_stream(settings.buffer_size_mb, expanded_chunk);
    let mut expanded = Vec::with_capacity(expanded_chunk);
    let mut samples_read = 0u64;
    let mut raw_preview: Vec<u8> = Vec::new();
    let mut worst_gap = Duration::ZERO;
    // A per-second rate line, because "it stopped early" needs a timeline to be
    // diagnosable: this shows whether the device produced steadily and then
    // stopped, or trickled from the start.
    let mut rate_mark = 0u64;
    // Experiment, not a feature: hold the reader still for a chosen number of
    // milliseconds, once, after data has started arriving. Whatever the device
    // does next is a direct measurement of how much host jitter its buffering
    // absorbs — the slack that decides whether a stray scheduling delay ends the
    // capture. Set by the check tool; absent in normal operation.
    let stall_probe_ms: u64 = std::env::var("SIGPILOT_KINGST_STALL_PROBE_MS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    let mut stall_probe: Option<u64> = (stall_probe_ms > 0).then_some(stall_probe_ms);
    let mut stall_at: Option<u64> = None;

    let mut pool = BulkInPool::start(handle, EP_CAPTURE_DATA, stream_chunk, depth)?;
    if let Err(error) = set_run_mode(handle, RUNMODE_RUN)
        .and_then(|()| ctrl_out(handle, CMD_BULK_START, 0x00, &[]))
    {
        pool.stop();
        let _ = set_run_mode(handle, RUNMODE_HALT);
        return Err(error);
    }

    let mut last_data = Instant::now();
    let mut rate_window = last_data;
    let mut stalled = false;
    let mut failure: Option<CoreError> = None;
    loop {
        if cancel.load(Ordering::Acquire) {
            break;
        }
        if let Some(ms) = stall_probe.take() {
            stall_at = Some(samples_read);
            std::thread::sleep(Duration::from_millis(ms));
        }

        let serviced = pool.service(SERVICE_SLICE, &mut |chunk: &[u8]| {
            if cancel.load(Ordering::Acquire) {
                return Ok(());
            }
            let now = Instant::now();
            worst_gap = worst_gap.max(now.duration_since(last_data));
            last_data = now;
            if !padded && raw_preview.len() < 64 {
                let take = (64 - raw_preview.len()).min(chunk.len());
                raw_preview.extend_from_slice(&chunk[..take]);
            }
            // Publish only what this chunk added, so the graph grows live
            // instead of the whole capture landing at the end.
            expanded.clear();
            samples_read += expand_stream_chunk(chunk, stream, &mut parser, &mut expanded)?;
            on_samples(blocks.extend(&expanded));
            if rate_window.elapsed() >= Duration::from_secs(1) {
                let elapsed = rate_window.elapsed();
                diagnostics(DiagnosticEvent {
                    phase: "kingst-capture".to_string(),
                    level: DiagnosticLevel::Info,
                    message: format!(
                        "stream rate: {:.2} Ms/s over {:.2} s ({} samples so far, worst read gap {:.1} ms)",
                        (samples_read - rate_mark) as f64 / elapsed.as_secs_f64() / 1e6,
                        elapsed.as_secs_f64(),
                        samples_read,
                        worst_gap.as_secs_f64() * 1000.0
                    ),
                });
                rate_mark = samples_read;
                rate_window = Instant::now();
            }
            progress(CaptureProgress {
                bytes_read: samples_read * unit_size,
                // A stream has no planned length; the caller decides when to
                // stop, so report what has arrived as the expectation too.
                bytes_expected: samples_read * unit_size,
                samples_read,
                // Bytes, not samples: the caller accounts capture memory in
                // bytes, and reporting samples here makes the buffer limit
                // take `unit_size` times too long to trip.
                sample_memory_bytes: samples_read * unit_size,
            });
            Ok(())
        });

        let delivered = match serviced {
            Ok(delivered) => delivered,
            Err(error) => {
                failure = Some(error);
                break;
            }
        };
        if pool.device_gone() {
            failure = Some(CoreError::Usb(
                "the Kingst device disappeared during a stream".to_string(),
            ));
            break;
        }
        if delivered.bytes == 0
            && last_data.elapsed() >= stall_timeout
            && !cancel.load(Ordering::Acquire)
        {
            stalled = true;
            diagnostics(DiagnosticEvent {
                phase: STREAM_STALLED_PHASE.to_string(),
                level: DiagnosticLevel::Warn,
                message: format!(
                    "no stream data for {stall_timeout:?}; stopping after {samples_read} samples"
                ),
            });
            break;
        }
    }

    // Cancel before halting: the device must not be told to stop while the host
    // still has reads queued against it.
    pool.stop();
    let halt = set_run_mode(handle, RUNMODE_HALT);
    if let Some(error) = failure {
        tracing::error!(
            target: "sigpilot::capture",
            samples_read,
            bytes = samples_read * unit_size,
            error = error.to_string(),
            "Kingst stream ended on an error"
        );
        return Err(error);
    }

    halt?;

    // Both the log file and the diagnostic sink: the sink reaches the UI, which
    // is no help when reading a log after the fact, and this is the one line
    // that explains a capture that ended earlier than the caller expected.
    let reason = if stalled {
        "the device went quiet"
    } else {
        "cancelled by the caller"
    };
    tracing::info!(
        target: "sigpilot::device",
        samples = samples_read,
        bytes = samples_read * unit_size,
        depth,
        stream_chunk,
        worst_gap_ms = worst_gap.as_secs_f64() * 1000.0,
        reason,
        "Kingst stream finished"
    );

    diagnostics(DiagnosticEvent {
        phase: "kingst-capture".to_string(),
        level: DiagnosticLevel::Info,
        message: format!(
            "stream stopped after {samples_read} samples ({}); raw head ({} bytes): {}",
            if stalled {
                "the device went quiet"
            } else {
                "cancelled by the caller"
            },
            raw_preview.len(),
            raw_preview
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<Vec<_>>()
                .join(" ")
        ),
    });

    // The worst gap in the read loop is the number that explains a capture which
    // ended earlier than the caller expected: a gap long enough for the device's
    // FIFO to overflow is what stops the stream, and it is otherwise invisible.
    diagnostics(DiagnosticEvent {
        phase: "kingst-capture".to_string(),
        level: DiagnosticLevel::Info,
        message: format!(
            "stream read statistics: {samples_read} samples, worst read gap {:.1} ms",
            worst_gap.as_secs_f64() * 1000.0
        ),
    });
    if let Some(at) = stall_at {
        diagnostics(DiagnosticEvent {
            phase: "kingst-capture".to_string(),
            level: DiagnosticLevel::Info,
            message: format!(
                "stall probe: held the reader for {} ms at {at} samples; {} samples arrived afterwards",
                stall_probe_ms,
                samples_read.saturating_sub(at)
            ),
        });
    }

    if samples_read == 0 && !stalled && cancel.load(Ordering::Acquire) {
        return Err(CoreError::Cancelled);
    }
    Ok((blocks.into_vec(), samples_read))
}

/// Build the capture metadata.
///
/// Used twice: once with a zero count to announce the capture before any data
/// exists, and once with the achieved count for the result.
fn capture_metadata(
    device_id: &str,
    effective_rate: u64,
    channel_count: u8,
    enabled_channels: &[u8],
    unitsize: u8,
    sample_count: u64,
    trigger: Option<CaptureTriggerMetadata>,
) -> CaptureMetadata {
    CaptureMetadata {
        version: 1,
        // The app treats `source_device` as the device *id*, not a label: after a
        // capture it feeds this value back in as the session's device and passes
        // it to the next command. Every other driver stores the device id here,
        // so a friendly name makes the session stop resolving and every later
        // capture fails.
        source_device: device_id.to_string(),
        sample_rate_hz: effective_rate,
        channel_count,
        enabled_channels: enabled_channels.to_vec(),
        unitsize,
        sample_count,
        captured_at: chrono::Utc::now(),
        labels: (0..channel_count)
            .map(|channel| format!("D{channel}"))
            .collect(),
        trigger,
    }
}

/// Capture samples and return them in SigPilot's packed format.
///
/// Convenience wrapper over [`capture_with_trigger`] for callers that do not
/// observe live hardware trigger notifications.
pub fn capture(
    device_id: &str,
    settings: &CaptureSettings,
    cancel: &AtomicBool,
    started: &mut dyn FnMut(&CaptureMetadata),
    on_samples: &mut dyn FnMut(&[u8]),
    diagnostics: &mut dyn FnMut(DiagnosticEvent),
    progress: &mut dyn FnMut(CaptureProgress),
) -> Result<CaptureData> {
    let mut ignored_trigger = |_: &CaptureTriggerMetadata| {};
    capture_with_trigger(
        device_id,
        settings,
        cancel,
        started,
        on_samples,
        &mut ignored_trigger,
        diagnostics,
        progress,
    )
}

/// Capture samples and return them in SigPilot's packed format, reporting
/// hardware trigger hits via `on_trigger` and [`CaptureMetadata::trigger`].
///
/// Two acquisition modes, matching [`CaptureMode`]:
///
/// * [`CaptureMode::Buffer`] samples into the device's SDRAM (with optional
///   FPGA hardware triggering and pre-trigger capture ratio) and downloads
///   afterwards. Cancellable both while waiting for the trigger/completion
///   and during bulk download.
/// * [`CaptureMode::Stream`] streams continuously to the host without touching
///   SDRAM until `cancel` is set.
///
/// Readiness is ensured first: [`KingstLa2016Driver::bring_up`] is idempotent and
/// returns quickly once the FPGA bitstream is running, so a caller that forgot
/// to `prepare` still works.
#[allow(clippy::too_many_arguments)]
pub fn capture_with_trigger(
    device_id: &str,
    settings: &CaptureSettings,
    cancel: &AtomicBool,
    started: &mut dyn FnMut(&CaptureMetadata),
    on_samples: &mut dyn FnMut(&[u8]),
    on_trigger: &mut dyn FnMut(&CaptureTriggerMetadata),
    diagnostics: &mut dyn FnMut(DiagnosticEvent),
    progress: &mut dyn FnMut(CaptureProgress),
) -> Result<CaptureData> {
    let driver = KingstLa2016Driver::new();
    let capture_started_at = std::time::Instant::now();
    tracing::info!(
        target: "sigpilot::capture",
        device_id,
        mode = format!("{:?}", settings.mode),
        sample_rate_hz = settings.sample_rate_hz,
        duration_ms = settings.duration_ms,
        requested_channels = settings.channel_count,
        trigger_enabled = settings.trigger_enabled,
        "Kingst capture requested"
    );
    driver.bring_up(device_id, diagnostics)?;

    // `bring_up` may have just made the device re-enumerate, so resolve again
    // rather than trusting the caller's id. Reporting the resolved id back in
    // the metadata is what lets the caller adopt it and heal a stale session.
    let device_id = driver.resolve_device_id(device_id)?;
    let handle = driver.open_device(&device_id)?;
    let identity = read_identity(&handle)?;
    let model = identity.model();
    let layout = TransferLayout::for_model(model);

    if settings.channel_count > model.channels {
        tracing::error!(
            target: "sigpilot::capture",
            device_id,
            model = model.name,
            requested_channels = settings.channel_count,
            max_channels = model.channels,
            "more channels were asked for than the identified model has"
        );
        return Err(CoreError::InvalidChannelCount(settings.channel_count));
    }

    if matches!(settings.mode, CaptureMode::Buffer) && model.memory_bits == 0 {
        return Err(CoreError::Decode(format!(
            "Kingst {} has no SDRAM; use Stream mode instead of Buffer mode",
            model.name
        )));
    }

    let sample_count = sample_count_from_duration(settings.sample_rate_hz, settings.duration_ms);

    // The LA series always samples its full channel width into fixed-size words;
    // there is no narrower capture mode. So the metadata must report the
    // *device's* width, not whatever the caller asked for: the graph derives the
    // expected word size from `channel_count` and rejects the pair as
    // inconsistent if they disagree. A caller asking for fewer channels gets
    // them through `enabled_channels`, not by narrowing the capture.
    let channel_count = model.channels;
    let enabled_channels =
        resolve_enabled_channels(channel_count, &settings.enabled_channels)?;
    let mut trigger_cfg =
        build_trigger_config(&enabled_channels, model.channels, model.memory_bits, settings)?;
    let sampling_cfg = build_sampling_config(
        model,
        settings.sample_rate_hz,
        sample_count,
        trigger_cfg.trigger_involved(),
        settings.trigger_position_percent,
    )?;
    let stream = (settings.mode == CaptureMode::Stream).then(|| {
        StreamLayout::for_model(model, &enabled_channels, sampling_cfg.effective_rate_hz)
    });
    if let Some(layout) = &stream {
        trigger_cfg.channels = layout.wire_mask;
    }

    // Configuration order follows the reference: threshold, capture mode,
    // trigger (which carries the enabled-channel mask), then the sampling
    // configuration last. User PWM (`REG_PWM_EN`) is independent of the input
    // threshold DAC (`REG_THRESHOLD`), so active user PWM outputs are preserved.
    let threshold = if settings.threshold_volts > 0.0 {
        settings.threshold_volts
    } else {
        DEFAULT_THRESHOLD_VOLTS
    };
    let capture_mode = match settings.mode {
        CaptureMode::Buffer => CAPTMODE_TO_RAM,
        CaptureMode::Stream => CAPTMODE_STREAM,
    };
    set_threshold_voltage(&handle, threshold)?;
    ctrl_out(&handle, CMD_FPGA_SPI, REG_CAPT_MODE, &[capture_mode])?;
    configure_trigger(&handle, &trigger_cfg)?;
    configure_sampling(&handle, &sampling_cfg)?;
    let effective_rate = sampling_cfg.effective_rate_hz;
    ctrl_out(&handle, CMD_BULK_RESET, 0x00, &[])?;

    // Announce the capture before any data exists, exactly as the other
    // backends do. The graph session has to be open before samples can be
    // appended, and appending as they arrive is what makes the waveform grow
    // live instead of appearing all at once when the capture ends.
    started(&capture_metadata(
        &device_id,
        effective_rate,
        channel_count,
        &enabled_channels,
        layout.unit_size as u8,
        0,
        None,
    ));
    tracing::info!(
        target: "sigpilot::capture",
        device_id = device_id.as_str(),
        model = model.name,
        mode = format!("{:?}", settings.mode),
        effective_sample_rate_hz = effective_rate,
        requested_sample_rate_hz = settings.sample_rate_hz,
        channels = channel_count,
        enabled_channels = enabled_channels.len(),
        sample_count,
        threshold_volts = threshold,
        trigger_involved = trigger_cfg.trigger_involved(),
        pre_trigger_samples = sampling_cfg.pre_trigger_samples,
        "Kingst capture started"
    );

    let expected_duration = Duration::from_millis(settings.duration_ms);
    let (samples, samples_read, trigger_sample_index) = match stream {
        None => capture_to_memory(
            &handle,
            &layout,
            sample_count,
            trigger_cfg.trigger_involved(),
            expected_duration,
            cancel,
            on_samples,
            progress,
            diagnostics,
        )?,
        Some(stream) => {
            let (buf, count) = capture_streaming(
                &handle,
                &stream,
                settings,
                cancel,
                on_samples,
                progress,
                diagnostics,
            )?;
            (buf, count, None)
        }
    };

    let trigger_meta = trigger_sample_index.map(|raw_idx| {
        let clamped_idx = if samples_read > 0 {
            raw_idx.min(samples_read - 1)
        } else {
            0
        };
        CaptureTriggerMetadata {
            sample_index: clamped_idx,
            channel: settings.trigger_channel,
            kind: Some(settings.trigger_kind),
            protocol: None,
        }
    });
    if let Some(ref trigger) = trigger_meta {
        let kind_label = trigger
            .kind
            .map(|k| format!("{k:?}"))
            .unwrap_or_else(|| "Trigger".to_string());
        diagnostics(DiagnosticEvent {
            phase: "kingst-capture".to_string(),
            level: DiagnosticLevel::Info,
            message: format!(
                "hardware trigger hit on D{} ({kind_label}) at sample {} ({:.6} ms)",
                trigger.channel,
                trigger.sample_index,
                (trigger.sample_index as f64 / effective_rate.max(1) as f64) * 1_000.0
            ),
        });
        on_trigger(trigger);
    }

    tracing::info!(
        target: "sigpilot::capture",
        device_id = device_id.as_str(),
        model = model.name,
        mode = format!("{:?}", settings.mode),
        samples = samples_read,
        requested_samples = sample_count,
        bytes = samples.len(),
        triggered_at = trigger_meta.as_ref().map(|t| t.sample_index),
        elapsed_ms = capture_started_at.elapsed().as_secs_f64() * 1_000.0,
        "Kingst capture completed"
    );
    if settings.mode == CaptureMode::Buffer && sample_count > 0 && samples_read < sample_count {
        // Running out of sample memory is the documented reason, and it looks
        // identical to a stalled device from the outside.
        tracing::warn!(
            target: "sigpilot::capture",
            device_id = device_id.as_str(),
            model = model.name,
            samples = samples_read,
            requested_samples = sample_count,
            "capture returned fewer samples than requested; the device may have run out of sample memory"
        );
    }

    Ok(CaptureData {
        // The achieved count can fall short of the request when the device runs
        // out of sample memory.
        metadata: capture_metadata(
            &device_id,
            effective_rate,
            channel_count,
            &enabled_channels,
            layout.unit_size as u8,
            samples_read,
            trigger_meta,
        ),
        samples,
    })
}

/// Streaming memory layout, which is nothing like the run-length layout used
/// for capture-to-memory.
///
/// Each entity is a pin-value word carrying **16 consecutive samples of a single
/// channel**, least significant bit first. Once every wire lane has
/// contributed one entity, a block of 16 samples is complete:
/// sample `n` is assembled from bit `n` of each channel's entity.
struct StreamLayout {
    wire_mask: u32,
    channel_masks: Vec<u32>,
    /// Bytes per entity: 2 for 16-channel models, 4 for 32-channel models.
    entity_size: usize,
}

impl StreamLayout {
    const SAMPLES_PER_BLOCK: usize = 16;

    fn for_model(model: &KingstModel, enabled: &[u8], rate: u64) -> Self {
        let selected = enabled_channel_mask(enabled);
        let mut wire_mask = selected;
        if model.name == "LA2016" && rate <= 1_000_000 && selected.is_power_of_two() {
            wire_mask |= 1 << (selected.trailing_zeros() ^ 1);
        }
        Self {
            wire_mask,
            channel_masks: (0..model.channels)
                .map(|channel| 1u32 << channel)
                .filter(|mask| wire_mask & mask != 0)
                .map(|mask| selected & mask)
                .collect(),
            entity_size: if model.channels > 16 { 4 } else { 2 },
        }
    }

    /// Bytes one full round over the enabled channels occupies.
    fn block_bytes(&self) -> usize {
        self.channel_masks.len() * self.entity_size
    }

    fn wire_bytes_per_second(&self, sample_rate_hz: u64) -> u64 {
        sample_rate_hz.saturating_mul(self.block_bytes() as u64) / Self::SAMPLES_PER_BLOCK as u64
    }

    fn transfer_size(&self, sample_rate_hz: u64) -> Result<usize> {
        let normal =
            pxview_capture_transfer_size(sample_rate_hz, self.channel_masks.len() as u8, false)?
                .max(32 * 1024);
        let target = self
            .wire_bytes_per_second(sample_rate_hz)
            .saturating_mul(STREAM_TARGET_READ_MS)
            .div_ceil(1_000);
        let bytes = target.clamp(1, normal as u64) as usize;
        Ok(bytes.next_multiple_of(STREAM_PACKET_BYTES))
    }

    fn queue_depth(&self, sample_rate_hz: u64, chunk_bytes: usize) -> usize {
        let target = self
            .wire_bytes_per_second(sample_rate_hz)
            .saturating_mul(STREAM_QUEUE_TARGET.as_millis() as u64);
        target
            .div_ceil(1000 * chunk_bytes as u64)
            .clamp(2, STREAM_QUEUE_DEPTH_MAX as u64) as usize
    }

    fn stall_timeout(&self, sample_rate_hz: u64, chunk_bytes: usize) -> Duration {
        let bytes_per_second = self.wire_bytes_per_second(sample_rate_hz).max(1);
        let fill_time = Duration::from_secs((chunk_bytes as u64).div_ceil(bytes_per_second));
        fill_time.clamp(
            bulk_in_pool::DEFAULT_TRANSFER_TIMEOUT * 4,
            Duration::from_secs(10),
        )
    }
}

/// Carries the partial block across reads.
///
/// A USB read has no reason to land on a block boundary, so the channel cursor
/// and the samples assembled so far have to survive between chunks. The
/// reference keeps exactly the same state in its stream context.
#[derive(Default)]
struct StreamParser {
    channel_index: usize,
    sample_data: [u32; StreamLayout::SAMPLES_PER_BLOCK],
}

/// Expand a streaming chunk into packed sample words.
fn expand_stream_chunk(
    chunk: &[u8],
    layout: &StreamLayout,
    parser: &mut StreamParser,
    samples: &mut Vec<u8>,
) -> Result<u64> {
    if layout.channel_masks.is_empty() {
        return Err(CoreError::InvalidChannelCount(0));
    }
    if chunk.len() % layout.entity_size != 0 {
        return Err(CoreError::Decode(format!(
            "Kingst stream chunk of {} bytes is not a multiple of the {}-byte entity size",
            chunk.len(),
            layout.entity_size
        )));
    }

    let mut emitted = 0u64;
    for entity in chunk.chunks_exact(layout.entity_size) {
        let value = entity
            .iter()
            .enumerate()
            .fold(0u32, |acc, (byte, raw)| acc | (u32::from(*raw) << (8 * byte)));

        let mask = layout.channel_masks[parser.channel_index];
        for bit in 0..StreamLayout::SAMPLES_PER_BLOCK {
            if value & (1 << bit) != 0 {
                parser.sample_data[bit] |= mask;
            }
        }

        parser.channel_index += 1;
        if parser.channel_index != layout.channel_masks.len() {
            continue;
        }

        for bit in 0..StreamLayout::SAMPLES_PER_BLOCK {
            let sample = parser.sample_data[bit];
            samples.extend_from_slice(&sample.to_le_bytes()[..layout.entity_size]);
        }
        emitted += StreamLayout::SAMPLES_PER_BLOCK as u64;
        parser.sample_data = [0; StreamLayout::SAMPLES_PER_BLOCK];
        parser.channel_index = 0;
    }

    Ok(emitted)
}

/// Sample rates the hardware offers, in the 1/2/5 steps the reference driver
/// uses.
///
/// The device divides its base clock, so not every rate is reachable, and this
/// series is what both the reference driver and the vendor client expose. The
/// old list here was the base clock divided by ten each time — 200, 20 and 2 MHz
/// — which silently omitted 100, 50, 10, 5 and 1 MHz that the hardware supports
/// and the vendor client offers.
pub fn model_sample_rates(max_hz: u64) -> Vec<u64> {
    const SERIES_HZ: [u64; 14] = [
        500_000_000,
        200_000_000,
        100_000_000,
        50_000_000,
        20_000_000,
        10_000_000,
        5_000_000,
        2_000_000,
        1_000_000,
        500_000,
        200_000,
        100_000,
        50_000,
        20_000,
    ];
    SERIES_HZ
        .iter()
        .copied()
        .filter(|rate| *rate <= max_hz)
        .collect()
}

/// What USB 2.0 can carry while streaming, in bits per second.
///
/// Taken from the vendor client's own brackets, which are all about this figure:
/// three channels at 100 MHz, six at 50 and sixteen at 20 come to 300, 300 and
/// 320 Mbps. Streaming does not compress, so the limit is the channel-and-rate
/// product; the reference driver says as much and only warns, while the vendor
/// client caps the rate instead. Capping is what a user of that client expects,
/// and a capture that silently drops samples is worse than one the UI will not
/// let you ask for.
const STREAM_BITS_PER_SECOND_MAX: u64 = 320_000_000;

/// Channel counts that get their own streaming ceiling.
///
/// The vendor client brackets at 3, 6 and all channels; those are the boundaries
/// where the rate it offers steps down.
fn stream_channel_brackets(device_channels: u8) -> Vec<u8> {
    let mut brackets = vec![3u8, 6, device_channels];
    brackets.retain(|channels| *channels <= device_channels);
    brackets.sort_unstable();
    brackets.dedup();
    brackets
}

/// Rates a stream may be run at with `channels` channels enabled.
///
/// The budget is a limit on the channel-and-rate product, not a rate, so the
/// answer is the fastest rate in the series that stays under it. Advertising the
/// raw quotient would put 106 MHz in the channel list, which is not a rate the
/// hardware has.
fn stream_rates(model_max_hz: u64, channels: u8) -> Vec<u64> {
    let budget = STREAM_BITS_PER_SECOND_MAX / u64::from(channels.max(1));
    let ceiling = model_max_hz.min(budget);
    model_sample_rates(model_max_hz)
        .into_iter()
        .filter(|rate| *rate <= ceiling)
        .collect()
}

/// Samples for a duration, matching how the rest of the app derives limits.
fn sample_count_from_duration(sample_rate_hz: u64, duration_ms: u64) -> u64 {
    if duration_ms == 0 {
        return 0;
    }
    sample_rate_hz.saturating_mul(duration_ms) / 1_000
}

// ---------------------------------------------------------------------------
// Driver
// ---------------------------------------------------------------------------

fn kingst_open_error(error: rusb::Error) -> CoreError {
    let mut message = format!("cannot open Kingst device: {error}");
    if error == rusb::Error::Access {
        if cfg!(target_os = "windows") {
            message.push_str(
                "; close KingstVIS and other capture applications, then check the Kingst USB \
                 driver in Device Manager. SigPilot uses libusb and requires a compatible \
                 driver such as WinUSB. If changing the driver with Zadig, select only the \
                 Kingst device; replacing its vendor driver may affect KingstVIS. Reconnect \
                 the device and refresh after correcting access",
            );
        } else if cfg!(target_os = "linux") {
            message.push_str(
                "; run `sudo sigpilot udev install` (or install packaging/linux/70-sigpilot-usb.rules into /etc/udev/rules.d/)",
            );
        } else {
            message.push_str("; check USB access permissions and close other capture applications");
        }
    }
    CoreError::Usb(message)
}

/// [`DeviceDriver`] for the Kingst LA series.
pub struct KingstLa2016Driver {
    descriptor: DeviceDescriptor,
}

impl KingstLa2016Driver {
    pub const DRIVER_ID: &'static str = "kingst-la2016";

    pub fn new() -> Self {
        Self {
            descriptor: DeviceDescriptor {
                driver_id: Self::DRIVER_ID.to_string(),
                display_name: "Kingst LA series".to_string(),
                protocol_version: DeviceDescriptor::PROTOCOL_VERSION,
                vendor: Some("Qingdao Kingst".to_string()),
                isolation: DriverIsolation::InProcess,
                id_schemes: vec![ID_SCHEME.to_string()],
            },
        }
    }

    fn context() -> Result<rusb::Context> {
        rusb::Context::new().map_err(|error| CoreError::Usb(format!("libusb init failed: {error}")))
    }

    /// Open the device behind a `usb-kingst:...` id, with interface 0 claimed.
    ///
    /// Claiming is not optional: the FPGA bitstream and the sample data both
    /// travel over bulk endpoints, and an unclaimed interface rejects them with
    /// `LIBUSB_ERROR_NOT_FOUND` even though control transfers still work.
    fn open_device(&self, device_id: &str) -> Result<rusb::DeviceHandle<rusb::Context>> {
        let context = Self::context()?;
        for device in context.devices()?.iter() {
            let desc = device.device_descriptor()?;
            if !is_kingst(desc.vendor_id(), desc.product_id()) {
                continue;
            }
            let candidate = device_id_for(
                desc.vendor_id(),
                desc.product_id(),
                device.bus_number(),
                device.address(),
            );
            if candidate != device_id {
                continue;
            }

            let handle = device
                .open()
                .map_err(kingst_open_error)?;
            return match handle.claim_interface(USB_INTERFACE) {
                Ok(()) => {
                    tracing::debug!(
                        target: "sigpilot::device",
                        device_id,
                        vid = format!("{:04x}", desc.vendor_id()),
                        pid = format!("{:04x}", desc.product_id()),
                        bus = device.bus_number(),
                        address = device.address(),
                        interface = USB_INTERFACE,
                        "opened Kingst device and claimed its interface"
                    );
                    Ok(handle)
                }
                Err(error) => {
                    // Claiming is the step that fails when another program or
                    // kernel driver already holds the device, which is the most
                    // common reason a working analyzer suddenly will not open.
                    tracing::error!(
                        target: "sigpilot::device",
                        device_id,
                        interface = USB_INTERFACE,
                        error = error.to_string(),
                        "cannot claim the Kingst interface; the device stays closed"
                    );
                    match error {
                        rusb::Error::Busy => Err(CoreError::Usb(
                            "cannot claim the Kingst interface: another program or driver is using it"
                                .to_string(),
                        )),
                        rusb::Error::NoDevice => {
                            Err(CoreError::Usb("the Kingst device has been disconnected".to_string()))
                        }
                        other => Err(CoreError::Usb(format!(
                            "cannot claim the Kingst interface: {other}"
                        ))),
                    }
                }
            };
        }
        Err(CoreError::UnsupportedDevice)
    }

    /// Id of the Kingst device that is running its firmware.
    ///
    /// A device id embeds bus and address, and the FX2 re-enumerates after a
    /// firmware upload, so the id captured before the upload can go stale. This
    /// re-derives it. It assumes a single Kingst device is attached — with two,
    /// the re-enumeration cannot be attributed without port paths, which libusb
    /// only exposes through `libusb_get_port_numbers`.
    /// Resolve which device to actually talk to.
    ///
    /// A device id embeds the USB bus and address, and both change whenever the
    /// device re-enumerates: once when the FX2 firmware is uploaded, and again
    /// when it is unplugged and replugged. A caller holding an id from an
    /// earlier enumeration therefore has a stale one, and refusing to work with
    /// it would leave the session stuck until the caller re-listed devices.
    ///
    /// A programmed device is preferred, since it is the one already running.
    /// Failing that, any Kingst device will do: `bring_up` exists precisely to
    /// program an unprogrammed one.
    fn resolve_device_id(&self, device_id: &str) -> Result<String> {
        if self.open_device(device_id).is_ok() {
            return Ok(device_id.to_string());
        }
        if let Ok(prepared) = self.prepared_device_id() {
            return Ok(prepared);
        }
        self.list_devices()?
            .into_iter()
            .next()
            .map(|device| device.id)
            .ok_or(CoreError::UnsupportedDevice)
    }

    fn prepared_device_id(&self) -> Result<String> {
        let context = Self::context()?;
        for device in context.devices()?.iter() {
            let desc = device.device_descriptor()?;
            if is_kingst(desc.vendor_id(), desc.product_id()) && has_endpoints(&device) {
                return Ok(device_id_for(
                    desc.vendor_id(),
                    desc.product_id(),
                    device.bus_number(),
                    device.address(),
                ));
            }
        }
        Err(CoreError::Usb(
            "no programmed Kingst device found; it may not have re-enumerated".to_string(),
        ))
    }

    /// Bring the device from "unprogrammed" to "capturable".
    ///
    /// Idempotent: the FPGA is only re-flashed when the plausibility check
    /// says the current bitstream is not running.
    fn bring_up(&self, device_id: &str, sink: &mut dyn FnMut(DiagnosticEvent)) -> Result<()> {
        let firmware_dir = firmware_dir().ok_or_else(|| {
            CoreError::Usb(
                "no Kingst firmware directory found; set SIGPILOT_KINGST_FIRMWARE_DIR".into(),
            )
        })?;

        // The caller's id embeds bus and address, and a previous `prepare` may
        // have made the FX2 re-enumerate, so the id it holds can be stale.
        let mut device_id = self.resolve_device_id(device_id)?;

        // Step 1: get the MCU firmware running. A device that answers the
        // EEPROM request is already running it.
        let mcu_running = self
            .open_device(&device_id)
            .map(|handle| read_identity(&handle).is_ok())
            .unwrap_or(false);

        if !mcu_running {
            sink(info("Uploading Kingst MCU firmware".to_string()));
            let firmware = read_firmware(&firmware_dir, &format!("kingst-la-{KINGST_PID:04x}.fw"))?;

            let handle = self.open_device(&device_id)?;
            upload_mcu_firmware(&handle, &firmware)?;
            drop(handle);

            // The FX2 re-enumerates and very likely comes back at a different
            // address, so re-derive the id rather than reusing the old one.
            let _ = wait_for_reenumeration()?;
            device_id = self.prepared_device_id()?;
        }

        // Step 2: identify the model from the EEPROM.
        let handle = self.open_device(&device_id)?;
        let identity = read_identity(&handle)?;
        let model = identity.model();
        sink(info(format!(
            "Kingst {} (magic {:#04x}/{:#04x}{})",
            model.name,
            identity.magic,
            identity.magic2,
            identity
                .manufactured
                .as_deref()
                .map(|date| format!(", made {date}"))
                .unwrap_or_default()
        )));

        // Step 3: FPGA bitstream, if it is not already running.
        //
        // Board revisions differ in how the input channels are routed to the
        // FPGA, and the bitstream has to match. The EEPROM magic is supposed to
        // select it, but the model table does not cover every magic pair seen in
        // the field, so both the file and the "is it already loaded" decision
        // can be overridden for testing.
        let file = match crate::product_env_string("SIGPILOT_KINGST_FPGA_STEM") {
            Some(stem) => format!("kingst-{stem}-fpga.bitstream"),
            None => model.bitstream_file(),
        };
        let force = crate::product_env("SIGPILOT_KINGST_FORCE_FPGA").is_some();
        let mut ready = !force && fpga_is_ready(&handle);
        if !force && !ready {
            // If a previous process was killed mid-capture (e.g. waiting on a trigger),
            // the FPGA bitstream is still loaded but `REG_RUN` is non-idle (`0x85ea`).
            // Halting it avoids a ~600 ms bitstream reload and preserves active PWM1/PWM2.
            let mut init = [0u8; 1];
            let mut run = [0u8; 2];
            if ctrl_in(&handle, CMD_FPGA_INIT, 0, &mut init).is_ok()
                && init[0] == 0
                && read_fpga_register(&handle, REG_RUN, &mut run).is_ok()
            {
                let state = u16::from_le_bytes(run);
                if state != 0 && (state & !0xf) == 0x85e0 && (state & 0x3) != 0x1 {
                    let _ = set_run_mode(&handle, RUNMODE_HALT);
                    std::thread::sleep(CAPTURE_POLL);
                    ready = fpga_is_ready(&handle);
                }
            }
        }
        if !ready {
            sink(info(format!("Uploading Kingst FPGA bitstream {file}")));
            let bitstream = read_firmware(&firmware_dir, &file)?;
            upload_fpga_bitstream(&handle, &bitstream)?;
            PWM_ENABLE_MASK.store(0, Ordering::Release);
            LAST_THRESHOLD_MV.store(i32::MIN, Ordering::Release);
            enable_fpga(&handle)?;
        }

        // Clear any stale samples left in the EP6 FIFO.
        ctrl_out(&handle, CMD_BULK_RESET, 0x00, &[])?;

        Ok(())
    }

    fn is_device_programmed(&self, device_id: &str) -> Result<bool> {
        let context = Self::context()?;
        for device in context.devices()?.iter() {
            let desc = match device.device_descriptor() {
                Ok(desc) => desc,
                Err(_) => continue,
            };
            if !is_kingst(desc.vendor_id(), desc.product_id()) {
                continue;
            }
            let candidate = device_id_for(
                desc.vendor_id(),
                desc.product_id(),
                device.bus_number(),
                device.address(),
            );
            if candidate == device_id {
                return Ok(has_endpoints(&device));
            }
        }
        Err(CoreError::UnsupportedDevice)
    }
}

/// Build [`HardwareCaptureCapabilities`] for a resolved (or provisional cold-plug) Kingst model.
pub fn capabilities_for_model(
    device_id: &str,
    model: &KingstModel,
    profile_model_override: Option<String>,
) -> HardwareCaptureCapabilities {
    let rates = model_sample_rates(model.samplerate);

    let depth_samples = (model.memory_bits as u64)
        .saturating_mul(1024 * 1024 * 1024)
        .checked_div(model.channels as u64)
        .filter(|depth| *depth > 0)
        .unwrap_or(MEMORY_SAMPLES);

    let min_rate = rates.last().copied().unwrap_or(model.samplerate);
    let mut modes = Vec::new();
    // Capture-to-memory is bounded by the device's SDRAM (only on models with SDRAM).
    if model.memory_bits > 0 {
        modes.push(HardwareChannelModeInfo {
            id: format!("KINGST_BUFFER{}", model.channels),
            stream: false,
            channels: model.channels,
            default_sample_rate_hz: model.samplerate,
            default_sample_limit: depth_samples,
            min_sample_rate_hz: min_rate,
            max_sample_rate_hz: model.samplerate,
            sample_rates: rates.clone(),
            description: format!(
                "Use {} Channels (Max {}MHz, into device memory)",
                model.channels,
                model.samplerate / 1_000_000
            ),
        });
    }
    for channels in stream_channel_brackets(model.channels) {
        let bracket_rates = stream_rates(model.samplerate, channels);
        let fastest = bracket_rates.first().copied().unwrap_or(model.samplerate);
        modes.push(HardwareChannelModeInfo {
            id: format!("KINGST_STREAM{channels}"),
            stream: true,
            channels,
            default_sample_rate_hz: fastest,
            default_sample_limit: 0,
            min_sample_rate_hz: min_rate,
            max_sample_rate_hz: fastest,
            sample_rates: bracket_rates,
            description: format!(
                "Use {channels} Channels (Max {}MHz, streamed)",
                fastest / 1_000_000
            ),
        });
    }

    let default_rate = modes
        .first()
        .map(|mode| mode.default_sample_rate_hz)
        .or_else(|| rates.first().copied())
        .unwrap_or(model.samplerate);

    HardwareCaptureCapabilities {
        device_id: device_id.to_string(),
        profile_vendor: Some("Qingdao Kingst".to_string()),
        profile_model: profile_model_override.or_else(|| Some(model.name.to_string())),
        usb_speed: Some("high".to_string()),
        logic_mode: None,
        max_channels: model.channels,
        max_analog_channels: 0,
        analog_sample_rates: Vec::new(),
        default_channel_count: model.channels,
        default_sample_rate_hz: default_rate,
        sample_rates: rates,
        threshold_volts: THRESHOLD_VOLTS.to_vec(),
        channel_modes: modes,
    }
}

impl Default for KingstLa2016Driver {
    fn default() -> Self {
        Self::new()
    }
}

impl DeviceDriver for KingstLa2016Driver {
    fn descriptor(&self) -> &DeviceDescriptor {
        &self.descriptor
    }

    fn list_devices(&self) -> Result<Vec<DeviceInfo>> {
        let context = Self::context()?;
        let mut devices = Vec::new();

        for device in context.devices()?.iter() {
            let desc = match device.device_descriptor() {
                Ok(desc) => desc,
                Err(_) => continue,
            };
            if !is_kingst(desc.vendor_id(), desc.product_id()) {
                continue;
            }
            // Deliberately no `iProduct` check here: the unprogrammed FX2 has no
            // string descriptors, and that is precisely the state we need to
            // enumerate in order to upload firmware to it.

            let bus = device.bus_number();
            let address = device.address();
            let programmed = has_endpoints(&device);

            // Only the programmed device can answer the EEPROM request, and
            // only then do we know which model it is.
            let (label, model, probe_error) = if programmed {
                match device.open() {
                    Ok(handle) => match read_identity(&handle) {
                        Ok(identity) => (
                            format!("Kingst {}", identity.model().name),
                            Some(identity.model().name.to_string()),
                            None,
                        ),
                        Err(_) => (
                            "Kingst logic analyzer".to_string(),
                            None,
                            Some("EEPROM identification failed".to_string()),
                        ),
                    },
                    Err(error) => (
                        "Kingst logic analyzer".to_string(),
                        None,
                        Some(format!("cannot open device: {error}")),
                    ),
                }
            } else {
                (
                    "Kingst logic analyzer (firmware not loaded)".to_string(),
                    None,
                    None,
                )
            };

            devices.push(DeviceInfo {
                id: device_id_for(desc.vendor_id(), desc.product_id(), bus, address),
                kind: DeviceKind::Usb,
                vid: desc.vendor_id(),
                pid: desc.product_id(),
                bus: Some(bus),
                address: Some(address),
                label,
                // Unprogrammed devices still enumerate, and `prepare` will
                // program them, so they are usable — not merely "found".
                ready: true,
                manufacturer: Some("Qingdao Kingst".to_string()),
                product: model.clone(),
                serial_number: None,
                usb_speed: Some(format!("{:?}", device.speed()).to_lowercase()),
                logic_mode: None,
                profile_model: model,
                probe_error,
            });
        }

        Ok(devices)
    }

    fn capabilities(&self, device_id: &str) -> Result<HardwareCaptureCapabilities> {
        // Cold-plugged unprogrammed FX2 devices cannot answer CMD_EEPROM until
        // MCU firmware is uploaded during `prepare` / `capture`. Return
        // provisional LA2016 capabilities so desktop UI and CLI `devices --caps`
        // work immediately on first plug-in without throwing a USB error.
        if let Ok(false) = self.is_device_programmed(device_id) {
            tracing::debug!(
                target: "sigpilot::device",
                device_id,
                "Kingst FX2 is unprogrammed; returning provisional LA2016 capabilities until prepare()"
            );
            return Ok(capabilities_for_model(
                device_id,
                &PROVISIONAL_COLDPLUG_MODEL,
                Some("LA2016 (unprepared)".to_string()),
            ));
        }

        // Same staleness caveat as `prepare`: the id may predate a
        // re-enumeration caused by a firmware upload.
        let handle = match self.open_device(device_id) {
            Ok(handle) => handle,
            Err(_) => {
                // Falling back to a different device than the caller asked for
                // is invisible otherwise: the capabilities look perfectly valid
                // and belong to another board.
                if let Ok(prepared) = self.prepared_device_id() {
                    tracing::warn!(
                        target: "sigpilot::device",
                        device_id,
                        resolved_device_id = prepared.as_str(),
                        "requested device id would not open; asking the programmed device instead"
                    );
                    self.open_device(&prepared)?
                } else {
                    // Check if any unprogrammed Kingst board is present.
                    let any_kingst = self.list_devices()?.into_iter().next();
                    if let Some(dev) = any_kingst {
                        return Ok(capabilities_for_model(
                            &dev.id,
                            &PROVISIONAL_COLDPLUG_MODEL,
                            Some("LA2016 (unprepared)".to_string()),
                        ));
                    }
                    return Err(CoreError::UnsupportedDevice);
                }
            }
        };
        let identity = match read_identity(&handle) {
            Ok(identity) => identity,
            Err(err) => {
                tracing::warn!(
                    target: "sigpilot::device",
                    device_id,
                    error = %err,
                    "EEPROM identity read failed; returning provisional LA2016 capabilities"
                );
                return Ok(capabilities_for_model(
                    device_id,
                    &PROVISIONAL_COLDPLUG_MODEL,
                    Some("LA2016 (unprepared)".to_string()),
                ));
            }
        };
        let model = identity.model();
        let capabilities = capabilities_for_model(device_id, model, None);
        tracing::debug!(
            target: "sigpilot::device",
            device_id,
            model = model.name,
            max_channels = model.channels,
            default_sample_rate_hz = capabilities.default_sample_rate_hz,
            sample_rates = capabilities.sample_rates.len(),
            channel_modes = capabilities.channel_modes.len(),
            "Kingst capabilities resolved"
        );
        Ok(capabilities)
    }

    fn prepare(&self, device_id: &str, sink: &mut dyn FnMut(DiagnosticEvent)) -> Result<()> {
        self.bring_up(device_id, sink)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The layout the reference driver documents, taken from a real unit:
    /// `magic, ~magic, magic2, ~magic2, magic, ~magic, magic2, ~magic2`.
    fn identity_bytes(magic: u8, magic2: u8) -> [u8; 8] {
        [magic, !magic, magic2, !magic2, magic, !magic, magic2, !magic2]
    }

    #[test]
    fn reads_the_primary_identity_copy() {
        assert_eq!(parse_identity_bytes(&identity_bytes(0x08, 0x10)), Some((0x08, 0x10)));
    }

    #[test]
    fn falls_back_to_the_backup_identity_copy() {
        let mut buf = identity_bytes(0x02, 0x01);
        // Corrupt the primary copy's complement pair.
        buf[1] = 0x00;
        assert_eq!(parse_identity_bytes(&buf), Some((0x02, 0x01)));
    }

    #[test]
    fn accepts_a_two_byte_only_check_with_unknown_secondary_magic() {
        let mut buf = identity_bytes(0x02, 0x01);
        // Only the first pair is intact; the secondary magic is unreadable.
        buf[2] = 0x00;
        buf[3] = 0x00;
        buf[4] = 0x00;
        buf[5] = 0x00;
        buf[6] = 0x00;
        buf[7] = 0x00;
        assert_eq!(parse_identity_bytes(&buf), Some((0x02, 0)));
    }

    #[test]
    fn rejects_inconsistent_identity_bytes() {
        assert_eq!(parse_identity_bytes(&[0x11; 8]), None);
    }

    #[test]
    fn resolves_the_la2016_magics_observed_on_hardware() {
        // This unit reports 0x08/0x10; the table's 0x08 entry accepts any
        // secondary magic, so it resolves to the a1 bitstream.
        let index = lookup_model(0x08, 0x10).expect("0x08 must resolve");
        assert_eq!(MODELS[index].name, "LA2016");
        assert_eq!(MODELS[index].bitstream_file(), "kingst-la2016a1-fpga.bitstream");
        assert_eq!(MODELS[index].samplerate, 200_000_000);
        assert_eq!(MODELS[index].channels, 16);
    }

    #[test]
    fn prefers_the_entry_that_names_the_secondary_magic() {
        // 0x02/0x01 has its own entry and must not fall through to 0x02/0x00.
        let index = lookup_model(0x02, 0x01).expect("0x02/0x01 must resolve");
        assert_eq!(MODELS[index].fpga_stem, "la2016a1");
    }

    #[test]
    fn distinguishes_models_that_share_a_magic() {
        let la1016 = lookup_model(0x03, 0x00).expect("0x03 must resolve");
        assert_eq!(MODELS[la1016].name, "LA1016");
        assert_eq!(MODELS[la1016].samplerate, 100_000_000);
        let la5032 = lookup_model(0x06, 0x00).expect("0x06 must resolve");
        assert_eq!(MODELS[la5032].channels, 32);
    }

    #[test]
    fn rejects_an_unknown_magic() {
        assert_eq!(lookup_model(0x7f, 0x00), None);
    }

    #[test]
    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    fn bounded_stream_reuses_its_storage_when_the_last_chunk_crosses_the_budget() {
        let mut blocks = SampleBlocks::for_stream(8, 1024);
        let original = blocks.open.as_ptr();
        let chunk = vec![1; SAMPLE_BLOCK - 16];
        blocks.extend(&chunk);
        blocks.extend(&chunk);
        blocks.extend(&[2; 1024]);
        let samples = blocks.into_vec();
        assert_eq!(samples.as_ptr(), original);
        assert_eq!(samples.len(), 2 * chunk.len() + 1024);
        assert_eq!(samples.last(), Some(&2));
    }

    #[test]
    fn stream_falls_back_to_blocks_when_the_budget_cannot_be_reserved() {
        let mut blocks = SampleBlocks::for_stream(u64::MAX, 1024);
        assert_eq!(blocks.open.capacity(), SAMPLE_BLOCK);
        assert_eq!(blocks.extend(&[2, 3]), &[2, 3]);
    }

    #[test]
    fn stream_queue_covers_host_jitter_without_unbounded_usb_allocations() {
        let model = &MODELS[lookup_model(0x08, 0x10).unwrap()];
        let full = StreamLayout::for_model(model, &(0..16).collect::<Vec<_>>(), 20_000_000);
        let chunk = full.transfer_size(20_000_000).unwrap();
        assert_eq!(chunk, 448 * 1024);
        assert_eq!(full.wire_bytes_per_second(20_000_000), 40_000_000);
        assert_eq!(full.queue_depth(20_000_000, chunk), 22);
        assert_eq!(full.stall_timeout(20_000_000, chunk), Duration::from_secs(2));

        let fast = StreamLayout::for_model(model, &[0, 1, 8], 100_000_000);
        let chunk = fast.transfer_size(100_000_000).unwrap();
        assert_eq!(fast.queue_depth(100_000_000, chunk), STREAM_QUEUE_DEPTH_MAX);

        let slow = StreamLayout::for_model(model, &[8], 20_000);
        let chunk = slow.transfer_size(20_000).unwrap();
        assert_eq!(chunk, 512);
        assert_eq!(slow.queue_depth(20_000, chunk), 3);
        assert_eq!(slow.stall_timeout(20_000, chunk), Duration::from_secs(2));
    }

    #[test]
    fn low_rate_la2016_keeps_only_the_requested_lane_in_either_wire_position() {
        let model = la2016_model();
        for channel in [8, 9] {
            let layout = StreamLayout::for_model(model, &[channel], 1_000_000);
            assert_eq!(layout.wire_mask, 0x300);
            let mut parser = StreamParser::default();
            let mut samples = Vec::new();
            for lane in [8, 9] {
                let word = if lane == channel { 0x8001u16 } else { u16::MAX };
                expand_stream_chunk(&word.to_le_bytes(), &layout, &mut parser, &mut samples)
                    .unwrap();
            }
            assert_eq!(samples.len(), 32);
            for (index, sample) in samples.chunks_exact(2).enumerate() {
                let expected = if index == 0 || index == 15 {
                    1 << channel
                } else {
                    0
                };
                assert_eq!(u16::from_le_bytes([sample[0], sample[1]]), expected);
            }
        }
        let other = &MODELS[lookup_model(0x09, 0x00).unwrap()];
        assert_eq!(
            StreamLayout::for_model(other, &[8], 20_000).wire_mask,
            0x100
        );
        assert_eq!(
            StreamLayout::for_model(model, &[8], 2_000_000).wire_mask,
            0x100
        );
        assert_eq!(
            StreamLayout::for_model(model, &[0, 8], 20_000).wire_mask,
            0x101
        );
    }

    #[test]
    fn expands_stream_entities_into_packed_samples() {
        let model = &MODELS[lookup_model(0x08, 0x00).unwrap()];
        let layout = StreamLayout::for_model(model, &[0, 1, 2, 3], 20_000_000);
        assert_eq!(layout.entity_size, 2);
        assert_eq!(layout.block_bytes(), 8);

        // One entity per enabled channel. Bit n of a channel's entity is that
        // channel's level at sample n.
        let entities: [(u16, &str); 4] = [
            (0b0000_0000_0000_0001, "ch0 high only at sample 0"),
            (0b0000_0000_0000_0010, "ch1 high only at sample 1"),
            (0b0000_0000_0000_0000, "ch2 never high"),
            (0b1000_0000_0000_0000, "ch3 high only at sample 15"),
        ];
        let mut chunk = Vec::new();
        for (value, _) in entities {
            chunk.extend_from_slice(&value.to_le_bytes());
        }

        let mut parser = StreamParser::default();
        let mut samples = Vec::new();
        let emitted = expand_stream_chunk(&chunk, &layout, &mut parser, &mut samples).unwrap();
        assert_eq!(emitted, StreamLayout::SAMPLES_PER_BLOCK as u64);
        assert_eq!(samples.len(), 16 * 2);

        let word = |index: usize| u16::from_le_bytes([samples[index * 2], samples[index * 2 + 1]]);
        assert_eq!(word(0), 1 << 0);
        assert_eq!(word(1), 1 << 1);
        assert_eq!(word(2), 0);
        assert_eq!(word(14), 0);
        assert_eq!(word(15), 1 << 3);
    }

    #[test]
    fn carries_a_partial_stream_block_across_chunks() {
        let model = &MODELS[lookup_model(0x08, 0x00).unwrap()];
        let layout = StreamLayout::for_model(model, &[0, 1], 20_000_000);
        assert_eq!(layout.block_bytes(), 4);

        let mut parser = StreamParser::default();
        let mut samples = Vec::new();

        // Two entities arrive first, completing exactly one block.
        let mut first = Vec::new();
        first.extend_from_slice(&0b1u16.to_le_bytes()); // ch0, sample 0 high
        first.extend_from_slice(&0b0u16.to_le_bytes()); // ch1, nothing
        assert_eq!(
            expand_stream_chunk(&first, &layout, &mut parser, &mut samples).unwrap(),
            16
        );

        // Then a single entity, which must not emit anything on its own: the
        // parser has to hold it until the second channel's entity arrives.
        let mut second = Vec::new();
        second.extend_from_slice(&0b10u16.to_le_bytes()); // ch0, sample 1 high
        assert_eq!(
            expand_stream_chunk(&second, &layout, &mut parser, &mut samples).unwrap(),
            0
        );
        assert_eq!(samples.len(), 16 * 2);

        // Completing the block emits the second batch.
        let mut third = Vec::new();
        third.extend_from_slice(&0b0u16.to_le_bytes()); // ch1
        assert_eq!(
            expand_stream_chunk(&third, &layout, &mut parser, &mut samples).unwrap(),
            16
        );
        assert_eq!(samples.len(), 32 * 2);

        let word = |index: usize| u16::from_le_bytes([samples[index * 2], samples[index * 2 + 1]]);
        // First block: the ch0 entity had bit 0 set.
        assert_eq!(word(0), 1 << 0);
        assert_eq!(word(1), 0);
        // Second block: the held entity had bit 1 set, so sample 0 is clear and
        // sample 1 carries the channel. The two samples straddling the chunk
        // boundary are what prove the partial block survived.
        assert_eq!(word(16), 0);
        assert_eq!(word(17), 1 << 0);
    }

    #[test]
    fn rejects_a_stream_chunk_that_is_not_entity_aligned() {
        let model = &MODELS[lookup_model(0x08, 0x00).unwrap()];
        let layout = StreamLayout::for_model(model, &[0, 1], 20_000_000);
        let mut parser = StreamParser::default();
        let mut samples = Vec::new();
        assert!(expand_stream_chunk(&[0u8; 3], &layout, &mut parser, &mut samples).is_err());
    }

    #[test]
    fn block_accumulation_returns_the_appended_bytes_and_the_whole_capture() {
        // The published slice has to be exactly what this call appended, because
        // the caller forwards it to the graph as new samples; and the flattened
        // result has to equal the concatenation, because that is the capture.
        let mut blocks = SampleBlocks::new(8);
        let mut expected: Vec<u8> = Vec::new();

        // Deliberately not block-aligned: the interesting case is an append that
        // straddles a block boundary, which must still come back contiguous.
        for chunk in [&[1u8, 2, 3, 4, 5][..], &[6, 7, 8][..], &[9, 10, 11, 12, 13, 14][..]] {
            let added = blocks.extend(chunk);
            assert_eq!(added, chunk);
            expected.extend_from_slice(chunk);
        }

        assert_eq!(blocks.blocks.len(), 1);
        assert_eq!(blocks.into_vec(), expected);
    }

    #[test]
    fn offers_the_rates_the_hardware_actually_has() {
        // The vendor client and the reference driver both expose the 1/2/5
        // series. This used to be the base clock divided by ten, which offered
        // 200, 20 and 2 MHz and silently omitted everything between.
        let rates = model_sample_rates(200_000_000);
        assert_eq!(
            rates,
            vec![
                200_000_000,
                100_000_000,
                50_000_000,
                20_000_000,
                10_000_000,
                5_000_000,
                2_000_000,
                1_000_000,
                500_000,
                200_000,
                100_000,
                50_000,
                20_000,
            ]
        );
        // A model whose ceiling is lower stops at its own ceiling.
        assert_eq!(model_sample_rates(100_000_000).first(), Some(&100_000_000));
        assert!(!model_sample_rates(100_000_000).contains(&200_000_000));
    }

    #[test]
    fn streams_the_rate_the_vendor_client_streams_at_each_channel_count() {
        // The brackets measured from the Kingst client on an LA2016: three
        // channels reach 100 MHz, six reach 50, all sixteen reach 20. Each is
        // about 320 Mbps, which is what the link carries, so the ceiling has to
        // come out of the budget rather than out of a table that would only ever
        // be right for this one model.
        assert_eq!(stream_channel_brackets(16), vec![3, 6, 16]);
        for (channels, expected) in [(3u8, 100_000_000u64), (6, 50_000_000), (16, 20_000_000)] {
            assert_eq!(
                stream_rates(200_000_000, channels).first().copied(),
                Some(expected),
                "{channels} channels should top out at {expected} Hz"
            );
        }
        // Every advertised rate has to be one the hardware actually has, not the
        // raw quotient of the budget.
        for rate in stream_rates(200_000_000, 3) {
            assert!(model_sample_rates(200_000_000).contains(&rate));
        }
    }

    #[test]
    fn never_brackets_a_device_at_more_channels_than_it_has() {
        assert_eq!(stream_channel_brackets(4), vec![3, 4]);
        assert_eq!(stream_channel_brackets(2), vec![2]);
    }

    #[test]
    fn every_model_reports_a_word_size_the_graph_accepts() {
        // The graph derives the expected word size from `channel_count` and
        // rejects the pair when they disagree, so a capture has to report the
        // *device's* width. Regression: reporting the caller's requested count
        // (the client's session defaults to 8) while keeping the 2-byte word
        // produced "capture metadata is invalid" and an empty view.
        for model in MODELS {
            let layout = TransferLayout::for_model(model);
            let expected = match model.channels {
                1..=8 => 1,
                9..=16 => 2,
                17..=32 => 4,
                other => panic!("unexpected channel count {other}"),
            };
            assert_eq!(
                layout.unit_size, expected,
                "{} reports {} channels but {} byte words",
                model.name, model.channels, layout.unit_size
            );
        }
    }

    #[test]
    fn builds_the_enabled_channel_mask_the_device_needs() {
        // Regression: the first word of the trigger configuration is the enabled
        // channel mask, not a trigger field. Sending zero there made the device
        // capture nothing at all — every sample read back as zero, at every
        // threshold, which looks exactly like a wiring fault.
        assert_eq!(enabled_channel_mask(&(0..16).collect::<Vec<u8>>()), 0xffff);
        assert_eq!(enabled_channel_mask(&[0, 1, 2, 3]), 0x000f);
        assert_eq!(enabled_channel_mask(&[15]), 0x8000);
        assert_eq!(enabled_channel_mask(&[]), 0);
    }

    #[test]
    fn device_ids_carry_bus_and_address() {
        assert_eq!(device_id_for(0x77a1, 0x01a2, 3, 9), "usb-kingst:77a1:01a2:3:9");
    }

    #[test]
    fn routes_only_its_own_device_ids() {
        assert!(owns("usb-kingst:77a1:01a2:3:9"));
        // The PXLogic driver owns the bare `usb` scheme.
        assert!(!owns("usb:1a86:5237:1:4"));
        assert!(!owns("fake:sigpilot-demo"));
        assert!(!owns("usb-kingst"));
        assert!(!owns(""));
    }

    #[test]
    fn transfer_layout_matches_the_documented_memory_map() {
        let sixteen = TransferLayout::for_model(&MODELS[lookup_model(0x08, 0x00).unwrap()]);
        assert_eq!(sixteen.transfer_size, 16);
        assert_eq!(sixteen.unit_size, 2);
        assert_eq!(sixteen.sequence_size, 1);
        assert_eq!(sixteen.packets_per_chunk, 5);

        let thirty_two = TransferLayout::for_model(&MODELS[lookup_model(0x06, 0x00).unwrap()]);
        assert_eq!(thirty_two.transfer_size, 32);
        assert_eq!(thirty_two.unit_size, 4);
        assert_eq!(thirty_two.sequence_size, 2);
        assert_eq!(thirty_two.packets_per_chunk, 6);
    }

    #[test]
    fn expands_run_length_packets_into_packed_samples() {
        let layout = TransferLayout::for_model(&MODELS[lookup_model(0x08, 0x00).unwrap()]);
        // One transfer: three packets of value 0x1234 held for 2, 1 and 3
        // samples, plus two zero-repeat packets, then the sequence byte.
        let mut chunk = Vec::new();
        for (value, repetitions) in [(0x1234u16, 2u8), (0x1234, 1), (0x00ff, 3), (0, 0), (0, 0)] {
            chunk.extend_from_slice(&value.to_le_bytes());
            chunk.push(repetitions);
        }
        chunk.push(0x5a); // sequence number, ignored
        assert_eq!(chunk.len(), layout.transfer_size);

        let mut samples = Vec::new();
        let emitted = expand_chunk(&chunk, &layout, &mut samples).unwrap();
        assert_eq!(emitted, 6);
        assert_eq!(samples.len(), 6 * layout.unit_size);
        assert_eq!(&samples[0..2], &[0x34, 0x12]);
        assert_eq!(&samples[4..6], &[0x34, 0x12]);
        assert_eq!(&samples[6..8], &[0xff, 0x00]);
    }

    #[test]
    fn rejects_a_chunk_that_is_not_transfer_aligned() {
        let layout = TransferLayout::for_model(&MODELS[lookup_model(0x08, 0x00).unwrap()]);
        let mut samples = Vec::new();
        assert!(expand_chunk(&[0u8; 15], &layout, &mut samples).is_err());
    }

    #[test]
    fn the_driver_owns_its_own_scheme() {
        let driver = KingstLa2016Driver::new();
        let descriptor = driver.descriptor();
        assert_eq!(descriptor.id_schemes, vec![ID_SCHEME.to_string()]);
        // The PXLogic driver owns the bare `usb` scheme; a collision here would
        // make `DeviceRegistry::new` reject the built-in set.
        assert!(!descriptor.id_schemes.iter().any(|scheme| scheme == "usb"));
        assert!(driver.owns_device("usb-kingst:77a1:01a2:3:9"));
        assert!(!driver.owns_device("usb:1a86:5237:1:4"));
    }

    #[test]
    fn encodes_rising_and_falling_edge_triggers_with_level_guards() {
        let mut settings = CaptureSettings {
            mode: CaptureMode::Buffer,
            trigger_enabled: true,
            trigger_channel: 0,
            trigger_kind: CaptureTriggerKind::Rising,
            trigger_high_mask: 1 << 2,
            trigger_low_mask: 1 << 3,
            trigger_position_percent: 25,
            ..Default::default()
        };
        let cfg = build_trigger_config(&[0, 1, 2, 3], 16, 1, &settings).unwrap();
        assert_eq!(cfg.channels, 0b1111);
        // Triggering channels: D0 (rising), D2 (high), D3 (low)
        assert_eq!(cfg.enabled, (1 << 0) | (1 << 2) | (1 << 3));
        // Level bits: D2 and D3 are level; D0 is edge (0)
        assert_eq!(cfg.level, (1 << 2) | (1 << 3));
        // high_or_falling: D0 rising (0), D2 high (1), D3 low (0)
        assert_eq!(cfg.high_or_falling, 1 << 2);
        let bytes = cfg.to_le_bytes();
        assert_eq!(u32::from_le_bytes(bytes[0..4].try_into().unwrap()), 0b1111);
        assert_eq!(u32::from_le_bytes(bytes[4..8].try_into().unwrap()), cfg.enabled);
        assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), cfg.level);
        assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), cfg.high_or_falling);

        // Falling edge sets bit in high_or_falling while keeping level bit 0
        settings.trigger_kind = CaptureTriggerKind::Falling;
        let falling = build_trigger_config(&[0, 1, 2, 3], 16, 1, &settings).unwrap();
        assert_eq!(falling.level, (1 << 2) | (1 << 3));
        assert_eq!(falling.high_or_falling, (1 << 0) | (1 << 2));
    }

    #[test]
    fn encodes_level_only_triggers_and_rejects_invalid_trigger_configs() {
        let high_only = CaptureSettings {
            mode: CaptureMode::Buffer,
            trigger_enabled: true,
            trigger_channel: 1,
            trigger_kind: CaptureTriggerKind::High,
            trigger_low_mask: 1 << 0,
            ..Default::default()
        };
        let cfg = build_trigger_config(&[0, 1], 16, 1, &high_only).unwrap();
        assert_eq!(cfg.enabled, 0b11);
        assert_eq!(cfg.level, 0b11);
        assert_eq!(cfg.high_or_falling, 1 << 1);

        // Stream mode cannot use hardware trigger
        let mut stream_trig = high_only.clone();
        stream_trig.mode = CaptureMode::Stream;
        assert!(build_trigger_config(&[0, 1], 16, 1, &stream_trig).is_err());

        // Memory-less LA1010 cannot use hardware trigger
        assert!(build_trigger_config(&[0, 1], 16, 0, &high_only).is_err());

        // Conflicting high & low on same channel
        let mut conflict = high_only.clone();
        conflict.trigger_high_mask = 1 << 0;
        assert!(build_trigger_config(&[0, 1], 16, 1, &conflict).is_err());

        // Edge + level on same channel
        let edge_conflict = CaptureSettings {
            mode: CaptureMode::Buffer,
            trigger_enabled: true,
            trigger_channel: 0,
            trigger_kind: CaptureTriggerKind::Rising,
            trigger_high_mask: 1 << 0,
            ..Default::default()
        };
        assert!(build_trigger_config(&[0, 1], 16, 1, &edge_conflict).is_err());

        // Trigger channel not enabled
        assert!(build_trigger_config(&[1, 2], 16, 1, &edge_conflict).is_err());
    }

    #[test]
    fn encodes_sampling_config_with_pre_trigger_and_500mhz_baseclock() {
        let la2016 = &MODELS[lookup_model(0x08, 0x00).unwrap()];
        let cfg = build_sampling_config(la2016, 50_000_000, 1_000_000, true, 25).unwrap();
        assert_eq!(cfg.divider, 4);
        assert_eq!(cfg.effective_rate_hz, 50_000_000);
        assert_eq!(cfg.limit_samples, 1_000_000);
        assert_eq!(cfg.pre_trigger_samples, 250_000);
        // 1 Gbit = 128 MiB -> 25% = 32 MiB
        assert_eq!(cfg.pre_trigger_memory, 32 * 1024 * 1024);
        let wire = cfg.to_le_bytes();
        assert_eq!(wire[13..15], 4u16.to_le_bytes());
        assert_eq!(wire[15], 0);

        // LA5016 uses an 800 MHz baseclock: 500 MHz -> div 1 capped to 500 MHz; 200 MHz -> div 4
        let la5016 = &MODELS[lookup_model(0x05, 0x00).unwrap()];
        let fast = build_sampling_config(la5016, 500_000_000, 100_000, false, 0).unwrap();
        assert_eq!(fast.divider, 1);
        assert_eq!(fast.effective_rate_hz, 500_000_000);
        assert_eq!(fast.pre_trigger_samples, 0);
        assert_eq!(fast.pre_trigger_memory, 0x100);
        let mid = build_sampling_config(la5016, 200_000_000, 100_000, false, 0).unwrap();
        assert_eq!(mid.divider, 4);
        assert_eq!(mid.effective_rate_hz, 200_000_000);
    }

    #[test]
    fn locates_exact_trigger_sample_index_from_rle_packet_count() {
        let layout = TransferLayout::for_model(&MODELS[lookup_model(0x08, 0x00).unwrap()]);
        let mut chunk = Vec::new();
        // 5 packets in one 16-byte transfer: reps = 10, 20, 5, 15, 3
        for (pins, reps) in [(0x0000u16, 10u8), (0x0001, 20), (0x0000, 5), (0x0002, 15), (0x0003, 3)] {
            chunk.extend_from_slice(&pins.to_le_bytes());
            chunk.push(reps);
        }
        chunk.push(0x01); // seq byte

        // Trigger after 2 packets -> sample index = 10 + 20 = 30
        let mut samples = Vec::new();
        let mut tracker = TriggerPacketTracker::new(true, 2);
        let emitted = expand_chunk_with_trigger(&chunk, &layout, &mut samples, &mut tracker).unwrap();
        assert_eq!(emitted, 53);
        assert_eq!(tracker.trigger_sample_index, Some(30));

        // 0 packets before trigger -> sample index = 0
        let mut samples0 = Vec::new();
        let mut tracker0 = TriggerPacketTracker::new(true, 0);
        expand_chunk_with_trigger(&chunk, &layout, &mut samples0, &mut tracker0).unwrap();
        assert_eq!(tracker0.trigger_sample_index, Some(0));
    }

    #[test]
    fn encodes_kingst_pwm_config_across_frequency_and_duty_range() {
        let (cfg, payload) = build_pwm_config(&PwmSettings {
            enabled: true,
            frequency_hz: 1_000_000.0,
            duty_percent: 25.0,
        })
        .unwrap();
        assert_eq!(cfg.period_ticks, 200);
        assert_eq!(cfg.high_ticks, 50);
        assert!((cfg.effective_frequency_hz - 1_000_000.0).abs() < 1e-6);
        assert!((cfg.effective_duty_percent - 25.0).abs() < 1e-6);
        assert_eq!(&payload[0..4], &200u32.to_le_bytes());
        assert_eq!(&payload[4..8], &50u32.to_le_bytes());

        // Max 20 MHz -> period = 10, 50% duty -> high = 5
        let (fast, _) = build_pwm_config(&PwmSettings {
            enabled: true,
            frequency_hz: 20_000_000.0,
            duty_percent: 50.0,
        })
        .unwrap();
        assert_eq!(fast.period_ticks, 10);
        assert_eq!(fast.high_ticks, 5);

        // Out of bounds rejected
        assert!(build_pwm_config(&PwmSettings {
            enabled: true,
            frequency_hz: 25_000_000.0,
            duty_percent: 50.0,
        })
        .is_err());
        assert!(build_pwm_config(&PwmSettings {
            enabled: true,
            frequency_hz: 1_000.0,
            duty_percent: 105.0,
        })
        .is_err());
    }

    #[test]
    fn builds_capabilities_for_coldplug_la2016_and_memoryless_la1010() {
        let cold = capabilities_for_model(
            "usb-kingst:77a1:01a2:1:2",
            &PROVISIONAL_COLDPLUG_MODEL,
            Some("LA2016 (unprepared)".to_string()),
        );
        assert_eq!(cold.max_channels, 16);
        assert_eq!(cold.profile_model.as_deref(), Some("LA2016 (unprepared)"));
        assert!(cold.channel_modes.iter().any(|m| !m.stream && m.id == "KINGST_BUFFER16"));
        assert!(cold.channel_modes.iter().any(|m| m.stream && m.channels == 3));
        assert!(cold.threshold_volts.contains(&1.8));
        assert!(cold.threshold_volts.contains(&0.8));

        let la1010 = &MODELS[lookup_model(0x04, 0x00).unwrap()];
        let la1010_caps = capabilities_for_model("usb-kingst:77a1:01a2:1:3", la1010, None);
        assert!(!la1010_caps.channel_modes.iter().any(|m| !m.stream));
        assert!(la1010_caps.channel_modes.iter().any(|m| m.stream));
    }
}
