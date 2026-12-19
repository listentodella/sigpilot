//! Saleae Logic Pro 16 direct-USB logic analyzer driver (`21a9:1006`).
//!
//! Drives the hardware directly over libusb (`rusb`) without loading or talking
//! to Saleae's host application or `libgraph_server_shared.so`.
//!
//! # Bring-up sequence
//!
//! 1. **Cypress FX3 bootloader (`21a9:1006`, 0 bulk endpoints)**: upload the B0
//!    FX3 RAM image (`saleae-logicpro16-fx3.img`) via vendor control request
//!    `0xA0` and jump to its entry address. The device re-enumerates on USB
//!    with bulk endpoints `0x01` (OUT), `0x81` (IN), and `0x82` (capture IN).
//! 2. **Encrypted control channel (EP `0x01` / `0x81`)**: `clear_halt(0x81)`,
//!    send a 5-byte reseed packet encrypted with the fixed key `0x354B248E`,
//!    and verify `Ping` (`0x7D 0x55 -> 0xAA`).
//! 3. **Hardware revision & FPGA bitstream**: read the board revision from
//!    EEPROM (`0x20..0x26`, `"REV" + major: u8`), select the matching Xilinx
//!    Spartan-6 (rev 0/1/3) or Lattice ECP5 (rev 4/5/6/10/13/14/15) bitstream,
//!    and stream it via `0x7E` (ResetFpga) + `0x7F` (WriteConfigurationData) if
//!    register `0x7F` is not already responsive.
//! 4. **Streaming capture (EP `0x82`)**: power the input banks (`reg 0x15`),
//!    program digital channel mask / clock divider / threshold / USB bandwidth
//!    registers with readback verification, send `COMMAND_START_READ` (`0x01`),
//!    arm [`BulkInPool`] on EP `0x82`, and assert capture start (`reg 0x00 = 1`).
//!    Each enabled digital channel arrives as interleaved 32-bit little-endian
//!    words carrying 32 consecutive samples MSB-first (bit 31 = oldest sample).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rusb::UsbContext;

use crate::{
    bulk_in_pool::BulkInPool,
    capture::resolve_enabled_channels,
    device::{DeviceDescriptor, DeviceDriver, DriverIsolation},
    error::{CoreError, Result},
    models::{
        CaptureData, CaptureMetadata, CaptureMode, CaptureProgress, CaptureSettings, DeviceInfo,
        DeviceKind, DiagnosticEvent, DiagnosticLevel, HardwareCaptureCapabilities,
        HardwareChannelModeInfo,
    },
};

pub const SALEAE_VID: u16 = 0x21a9;
pub const SALEAE_PRO16_PID: u16 = 0x1006;

/// Device-id scheme owned by this driver (disjoint from `fake`, `usb`, `usb-kingst`).
pub const ID_SCHEME: &str = "usb-saleae";

const USB_INTERFACE: u8 = 0;
const EP_CMD_OUT: u8 = 0x01;
const EP_CMD_IN: u8 = 0x81;
const EP_CAPTURE_DATA: u8 = 0x82;

const FX3_FW_UPLOAD_REQUEST: u8 = 0xA0;
const FX3_FW_CHUNK: usize = 4096;
const FX3_FIRMWARE_FILE: &str = "saleae-logicpro16-fx3.img";

const RESEED_KEY: u32 = 0x354B_248E;

const CMD_START_READ: u8 = 0x01;
const CMD_STOP_STREAM: u8 = 0x02;
const CMD_READ_EEPROM: u8 = 0x07;
const CMD_PING: u8 = 0x7D;
const CMD_RESET_FPGA: u8 = 0x7E;
const CMD_WRITE_CONFIG_DATA: u8 = 0x7F;
const CMD_WRITE_REGISTERS: u8 = 0x80;
const CMD_READ_REGISTERS: u8 = 0x81;

const MAX_REG_WRITE_COUNT: usize = 31;
const MAX_REG_READ_COUNT: usize = 31;
/// Max FPGA bitstream payload bytes per `CMD_WRITE_CONFIG_DATA` packet.
/// Wire size is `1 (enc header) + 1 (cmd 0x7F) + 2 (u16 len) + chunk <= wMaxPacketSize`
/// (`512` on USB 2.0, `1024` on USB 3.0), matching the FX3 `CommandRxChannel` DMA buffer
/// size and Logic 2.4.51's `0x1FC` / `0x3FC` chunking.
const FPGA_CONFIG_CHUNK_USB2: usize = 508;
const FPGA_CONFIG_CHUNK_USB3: usize = 1020;

const PRO16_CHANNELS: u8 = 16;
const PRO16_UNIT_SIZE: usize = 2;
const PRO16_MAX_SAMPLE_RATE_HZ: u64 = 500_000_000;
const PRO16_DIVIDED_BASE_HZ: u64 = 100_000_000;

/// Supported Logic Pro 16 voltage threshold options (1.2V, 1.8V, 3.3+V).
const THRESHOLD_VOLTS: &[f64] = &[1.2, 1.8, 3.3];
const DEFAULT_THRESHOLD_VOLTS: f64 = 3.3;

/// Digital sample rates offered by Logic Pro 16 (descending).
const DIGITAL_SAMPLE_RATES: &[u64] = &[
    500_000_000,
    250_000_000,
    125_000_000,
    100_000_000,
    50_000_000,
    25_000_000,
    20_000_000,
    10_000_000,
    5_000_000,
    4_000_000,
    2_000_000,
    1_000_000,
    500_000,
    250_000,
    100_000,
    50_000,
    25_000,
    10_000,
];

/// Conservative sustained streaming ceilings by USB speed (bits/s).
const USB2_STREAM_BPS_MAX: u64 = 200_000_000;
const USB3_STREAM_BPS_MAX: u64 = 2_000_000_000;

const CONTROL_TIMEOUT: Duration = Duration::from_millis(2000);
const RENUM_TIMEOUT: Duration = Duration::from_secs(6);
const RENUM_GONE_DELAY: Duration = Duration::from_millis(1200);
const RENUM_POLL: Duration = Duration::from_millis(150);

const POOL_DEPTH: usize = 16;
const SERVICE_SLICE: Duration = Duration::from_millis(20);
const STREAM_STALL_TIMEOUT: Duration = Duration::from_secs(3);
const SAMPLE_BLOCK: usize = 4 * 1024 * 1024;

fn diag_info(phase: &str, message: String) -> DiagnosticEvent {
    DiagnosticEvent {
        phase: phase.to_string(),
        level: DiagnosticLevel::Info,
        message,
    }
}

fn diag_warn(phase: &str, message: String) -> DiagnosticEvent {
    DiagnosticEvent {
        phase: phase.to_string(),
        level: DiagnosticLevel::Warn,
        message,
    }
}

/// Whether a device id belongs to the Saleae direct-USB driver.
pub fn owns(device_id: &str) -> bool {
    device_id
        .split_once(':')
        .is_some_and(|(scheme, _)| scheme == ID_SCHEME)
}

fn is_saleae_pro16(vid: u16, pid: u16) -> bool {
    vid == SALEAE_VID && pid == SALEAE_PRO16_PID
}

fn device_id_for(vid: u16, pid: u16, bus: u8, address: u8) -> String {
    format!("{ID_SCHEME}:{vid:04x}:{pid:04x}:{bus}:{address}")
}

fn is_usb3_speed(speed: rusb::Speed) -> bool {
    matches!(speed, rusb::Speed::Super | rusb::Speed::SuperPlus)
}

fn speed_label(speed: rusb::Speed) -> &'static str {
    match speed {
        rusb::Speed::Low => "low",
        rusb::Speed::Full => "full",
        rusb::Speed::High => "high",
        rusb::Speed::Super => "super",
        rusb::Speed::SuperPlus => "super_plus",
        _ => "unknown",
    }
}

/// Whether interface 0 alternate setting 0 exposes the running FX3 bulk endpoints.
fn has_running_endpoints<T: UsbContext>(device: &rusb::Device<T>) -> bool {
    let Ok(config) = device.active_config_descriptor() else {
        return false;
    };
    let mut has_out = false;
    let mut has_in_cmd = false;
    let mut has_in_data = false;
    for iface in config.interfaces() {
        if iface.number() != USB_INTERFACE {
            continue;
        }
        for desc in iface.descriptors() {
            if desc.setting_number() != 0 {
                continue;
            }
            for ep in desc.endpoint_descriptors() {
                match ep.address() {
                    EP_CMD_OUT => has_out = true,
                    EP_CMD_IN => has_in_cmd = true,
                    EP_CAPTURE_DATA => has_in_data = true,
                    _ => {}
                }
            }
        }
    }
    has_out && has_in_cmd && has_in_data
}

// ---------------------------------------------------------------------------
// Firmware discovery
// ---------------------------------------------------------------------------

/// Locate the directory holding the extracted Saleae FX3 & FPGA resources.
///
/// Search order:
/// 1. `SIGPILOT_SALEAE_FIRMWARE_DIR`
/// 2. `.app-data/saleae/logic-2.4.51/firmware` (or any `.app-data/saleae/*/firmware`)
/// 3. `resources/firmware/saleae`, `src-tauri/resources/firmware/saleae`, macOS bundle
/// 4. `~/.local/share/sigpilot/firmware/saleae`, sigrok-firmware system directories
pub fn firmware_dir() -> Option<PathBuf> {
    if let Some(dir) = crate::product_env_string("SIGPILOT_SALEAE_FIRMWARE_DIR") {
        let path = PathBuf::from(dir);
        if path.is_dir() {
            return Some(path);
        }
    }

    for candidate in candidate_firmware_dirs() {
        if candidate.join(FX3_FIRMWARE_FILE).is_file() {
            return Some(candidate);
        }
        let nested = candidate.join("logic-pro-16");
        if nested.join(FX3_FIRMWARE_FILE).is_file() {
            return Some(nested);
        }
    }

    candidate_firmware_dirs()
        .into_iter()
        .find(|path| path.is_dir())
}

fn candidate_firmware_dirs() -> Vec<PathBuf> {
    let mut bases = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        bases.push(cwd);
    }
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    if let Some(workspace_root) = manifest_dir.parent().and_then(Path::parent) {
        bases.push(workspace_root.to_path_buf());
    }
    bases.push(manifest_dir);
    if let Ok(exe) = std::env::current_exe() {
        bases.extend(exe.ancestors().take(8).map(Path::to_path_buf));
    }

    let mut dirs = Vec::new();
    if !crate::is_running_from_workspace() {
        for data_dir in crate::user_data_dirs() {
            dirs.push(data_dir.join("firmware/saleae"));
        }
    }
    for base in &bases {
        dirs.push(base.join(".app-data/saleae/logic-2.4.51/firmware"));
        let app_data_saleae = base.join(".app-data/saleae");
        if let Ok(entries) = std::fs::read_dir(&app_data_saleae) {
            let mut versions: Vec<PathBuf> = entries
                .flatten()
                .map(|entry| entry.path().join("firmware"))
                .filter(|path| path.is_dir())
                .collect();
            versions.sort();
            versions.reverse();
            dirs.extend(versions);
        }
        dirs.push(base.join("resources/firmware/saleae"));
        dirs.push(base.join("src-tauri/resources/firmware/saleae"));
        dirs.push(base.join("Resources/resources/firmware/saleae"));
    }

    for data_dir in crate::user_data_dirs() {
        dirs.push(data_dir.join("firmware/saleae"));
    }
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        dirs.push(home.join(".local/share/sigpilot/firmware/saleae"));
        dirs.push(home.join(".local/share/sigrok-firmware"));
    }
    dirs.push(PathBuf::from("/usr/local/share/sigrok-firmware"));
    dirs.push(PathBuf::from("/opt/homebrew/share/sigrok-firmware"));
    dirs.push(PathBuf::from("/usr/share/sigrok-firmware"));

    let mut deduped = Vec::new();
    for dir in dirs {
        if !deduped.contains(&dir) {
            deduped.push(dir);
        }
    }
    deduped
}

fn read_firmware_file(dir: &Path, filename: &str) -> Result<Vec<u8>> {
    let direct = dir.join(filename);
    let path = if direct.is_file() {
        direct
    } else {
        let nested = dir.join("logic-pro-16").join(filename);
        if nested.is_file() {
            nested
        } else {
            direct
        }
    };
    std::fs::read(&path).map_err(|error| {
        CoreError::Usb(format!(
            "cannot read Saleae firmware file {}: {error}; run tools/saleae/extract_resources.py \
             or set SIGPILOT_SALEAE_FIRMWARE_DIR",
            path.display()
        ))
    })
}

// ---------------------------------------------------------------------------
// Cypress FX3 B0 image parser & uploader
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
struct Fx3Segment {
    address: u32,
    data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Fx3Image {
    entry_address: u32,
    segments: Vec<Fx3Segment>,
}

fn parse_fx3_b0_image(bytes: &[u8]) -> Result<Fx3Image> {
    if bytes.len() < 16 || &bytes[0..2] != b"CY" || bytes[3] != 0xB0 {
        return Err(CoreError::Decode(
            "expected a valid Cypress FX3 B0 firmware image".to_string(),
        ));
    }

    let mut pos = 4usize;
    let mut checksum = 0u32;
    let mut segments = Vec::new();

    while pos + 8 <= bytes.len() {
        let words = u32::from_le_bytes(bytes[pos..pos + 4].try_into().unwrap()) as usize;
        let address = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap());
        pos += 8;

        if words == 0 {
            if pos + 4 != bytes.len() {
                return Err(CoreError::Decode(
                    "invalid FX3 B0 terminal record length".to_string(),
                ));
            }
            let stored = u32::from_le_bytes(bytes[pos..pos + 4].try_into().unwrap());
            if checksum != stored {
                return Err(CoreError::Decode(format!(
                    "FX3 B0 image checksum mismatch: computed {checksum:#010x}, stored {stored:#010x}"
                )));
            }
            return Ok(Fx3Image {
                entry_address: address,
                segments,
            });
        }

        let byte_len = words
            .checked_mul(4)
            .ok_or_else(|| CoreError::Decode("FX3 segment size overflow".to_string()))?;
        if pos + byte_len > bytes.len() {
            return Err(CoreError::Decode("truncated FX3 B0 segment".to_string()));
        }

        let slice = &bytes[pos..pos + byte_len];
        for word in slice.chunks_exact(4) {
            checksum = checksum.wrapping_add(u32::from_le_bytes(word.try_into().unwrap()));
        }
        segments.push(Fx3Segment {
            address,
            data: slice.to_vec(),
        });
        pos += byte_len;
    }

    Err(CoreError::Decode(
        "FX3 B0 image missing terminal record".to_string(),
    ))
}

fn upload_fx3_firmware(handle: &rusb::DeviceHandle<rusb::Context>, image: &Fx3Image) -> Result<()> {
    let request_type = rusb::request_type(
        rusb::Direction::Out,
        rusb::RequestType::Vendor,
        rusb::Recipient::Device,
    );

    for seg in &image.segments {
        let mut addr = seg.address;
        for chunk in seg.data.chunks(FX3_FW_CHUNK) {
            let written = handle
                .write_control(
                    request_type,
                    FX3_FW_UPLOAD_REQUEST,
                    (addr & 0xFFFF) as u16,
                    (addr >> 16) as u16,
                    chunk,
                    CONTROL_TIMEOUT,
                )
                .map_err(|error| {
                    CoreError::Usb(format!(
                        "Saleae FX3 firmware upload failed at {addr:#010x}: {error}"
                    ))
                })?;
            if written != chunk.len() {
                return Err(CoreError::Usb(format!(
                    "Saleae FX3 firmware short write at {addr:#010x}: {written}/{}",
                    chunk.len()
                )));
            }
            addr = addr.wrapping_add(chunk.len() as u32);
        }
    }

    // Boot FX3 by issuing a 0-byte vendor control write to the entry address.
    // The device may reset immediately before completing the status stage, so
    // Pipe / NoDevice / Io on this final transfer is benign if re-enumeration succeeds.
    let boot_res = handle.write_control(
        request_type,
        FX3_FW_UPLOAD_REQUEST,
        (image.entry_address & 0xFFFF) as u16,
        (image.entry_address >> 16) as u16,
        &[],
        CONTROL_TIMEOUT,
    );
    match boot_res {
        Ok(_)
        | Err(rusb::Error::NoDevice)
        | Err(rusb::Error::Pipe)
        | Err(rusb::Error::Io) => Ok(()),
        Err(error) => Err(CoreError::Usb(format!(
            "Saleae FX3 boot jump to {:#010x} failed: {error}",
            image.entry_address
        ))),
    }
}

fn wait_for_reenumeration() -> Result<String> {
    std::thread::sleep(RENUM_GONE_DELAY);
    let deadline = Instant::now() + RENUM_TIMEOUT;
    loop {
        if let Ok(context) = rusb::Context::new() {
            if let Ok(devices) = context.devices() {
                for device in devices.iter() {
                    let Ok(desc) = device.device_descriptor() else {
                        continue;
                    };
                    if is_saleae_pro16(desc.vendor_id(), desc.product_id())
                        && has_running_endpoints(&device)
                    {
                        return Ok(device_id_for(
                            desc.vendor_id(),
                            desc.product_id(),
                            device.bus_number(),
                            device.address(),
                        ));
                    }
                }
            }
        }
        if Instant::now() >= deadline {
            return Err(CoreError::Usb(
                "Saleae Logic Pro 16 did not re-enumerate with bulk endpoints after FX3 firmware upload"
                    .to_string(),
            ));
        }
        std::thread::sleep(RENUM_POLL);
    }
}

// ---------------------------------------------------------------------------
// SimpleEncryption & verified FX3 control channel
// ---------------------------------------------------------------------------

fn advance_seed(mut seed: u32) -> u32 {
    let iters = (seed & 0x1F) + 0x23;
    for _ in 0..iters {
        let bit = ((seed ^ (seed >> 1) ^ (seed >> 21) ^ (seed >> 31)) & 1) << 31;
        seed = (seed >> 1) | bit;
    }
    seed
}

fn encode_reseed_packet(new_seed: u32) -> [u8; 5] {
    let bytes = new_seed.to_le_bytes();
    let mut out = [0u8; 5];
    out[0] = ((bytes[0] & 0xD7) | 0x20) ^ ((RESEED_KEY as u8) & 0xD7);
    for i in 1..=4 {
        out[i] = bytes[i - 1] ^ ((RESEED_KEY >> ((i % 4) * 8)) as u8);
    }
    out
}

fn encode_tx_packet(seed: &mut u32, payload: &[u8], flag_bit3: bool) -> Vec<u8> {
    debug_assert!(!payload.is_empty());
    let s = *seed;
    let mut out = vec![0u8; payload.len() + 1];
    let hdr = (payload[0] & 0xD7) | if flag_bit3 { 0x08 } else { 0x00 };
    out[0] = hdr ^ ((s as u8) & 0xD7);
    for (idx, &byte) in payload.iter().enumerate() {
        let pos = idx + 1;
        out[pos] = byte ^ ((s >> ((pos % 4) * 8)) as u8);
    }
    *seed = advance_seed(s);
    out
}

fn decrypt_rx_in_place(seed: &mut u32, buf: &mut [u8]) {
    let s = *seed;
    for (idx, byte) in buf.iter_mut().enumerate() {
        *byte ^= (s >> ((idx % 4) * 8)) as u8;
    }
    *seed = advance_seed(s);
}

fn generate_session_seed() -> u32 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0x1234_5678);
    let mixed = ((nanos as u32) ^ ((nanos >> 32) as u32) ^ 0xA55A_1234).wrapping_mul(0x9E37_79B1);
    if mixed == 0 {
        0x1357_9BDF
    } else {
        mixed
    }
}

/// Active encrypted control session over EP `0x01` / `0x81`.
struct SaleaeSession<'a> {
    handle: &'a rusb::DeviceHandle<rusb::Context>,
    seed: u32,
    is_usb3: bool,
}

impl<'a> SaleaeSession<'a> {
    fn connect(handle: &'a rusb::DeviceHandle<rusb::Context>, is_usb3: bool) -> Result<Self> {
        let mut session = Self {
            handle,
            seed: RESEED_KEY,
            is_usb3,
        };
        session.ping()?;
        Ok(session)
    }

    fn bulk_out(&self, data: &[u8]) -> Result<()> {
        let written = self
            .handle
            .write_bulk(EP_CMD_OUT, data, CONTROL_TIMEOUT)
            .map_err(|error| {
                CoreError::Usb(format!("Saleae control OUT (EP {EP_CMD_OUT:#04x}) failed: {error}"))
            })?;
        if written != data.len() {
            return Err(CoreError::Usb(format!(
                "Saleae control OUT short write: {written}/{}",
                data.len()
            )));
        }
        Ok(())
    }

    fn bulk_in(&self, len: usize) -> Result<Vec<u8>> {
        let mut buf = vec![0u8; len];
        let read = self
            .handle
            .read_bulk(EP_CMD_IN, &mut buf, CONTROL_TIMEOUT)
            .map_err(|error| {
                CoreError::Usb(format!("Saleae control IN (EP {EP_CMD_IN:#04x}) failed: {error}"))
            })?;
        if read != len {
            return Err(CoreError::Usb(format!(
                "Saleae control IN short read: {read}/{len}"
            )));
        }
        Ok(buf)
    }

    fn reseed(&mut self, new_seed: u32) -> Result<()> {
        let packet = encode_reseed_packet(new_seed);
        self.bulk_out(&packet)?;
        self.seed = new_seed;
        Ok(())
    }

    fn tx(&mut self, payload: &[u8], flag_bit3: bool) -> Result<()> {
        let encoded = encode_tx_packet(&mut self.seed, payload, flag_bit3);
        self.bulk_out(&encoded)
    }

    fn rx(&mut self, len: usize) -> Result<Vec<u8>> {
        let mut buf = self.bulk_in(len)?;
        decrypt_rx_in_place(&mut self.seed, &mut buf);
        Ok(buf)
    }

    fn ping(&mut self) -> Result<()> {
        // NEVER call `clear_halt(EP_CMD_OUT)` on Saleae Logic Pro FX3 firmware:
        // its CLEAR_FEATURE(ENDPOINT_HALT) handler for EP 0x01 restarts
        // `CommandRxChannel` with `SetXfer(ch, 0)` (infinite) instead of `1`,
        // causing `LogicProEventLoop`'s post-command `SetXfer(ch, 1)` to fail
        // and trap the firmware in its assert loop until power-cycled.
        // Clearing EP 0x81 (`CommandTxChannel`, infinite mode `0`) is safe and
        // flushes any stale reply bytes from an interrupted session.
        self.handle.clear_halt(EP_CMD_IN).map_err(|error| {
            CoreError::Usb(format!(
                "Saleae clear_halt(EP {EP_CMD_IN:#04x}) failed: {error}"
            ))
        })?;
        self.reseed(generate_session_seed())?;
        self.tx(&[CMD_PING, 0x55], false)?;
        let reply = self.rx(1)?;
        if reply != [0xAA] {
            return Err(CoreError::Usb(format!(
                "Saleae ping returned {:#04x}, expected 0xaa",
                reply[0]
            )));
        }
        Ok(())
    }

    fn read_eeprom(&mut self, offset: u16, len: u16) -> Result<Vec<u8>> {
        let mut last_err = None;
        for _ in 0..3 {
            let cmd = [
                CMD_READ_EEPROM,
                0x33,
                0x81,
                (offset & 0xFF) as u8,
                (offset >> 8) as u8,
                (len & 0xFF) as u8,
                (len >> 8) as u8,
            ];
            match self.tx(&cmd, false).and_then(|_| self.rx(usize::from(len))) {
                Ok(data) => return Ok(data),
                Err(error) => {
                    last_err = Some(error);
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        }
        Err(last_err.unwrap_or_else(|| CoreError::Usb("Saleae EEPROM read failed".to_string())))
    }

    fn reset_fpga(&mut self) -> Result<()> {
        self.tx(&[CMD_RESET_FPGA], false)?;
        let ack = self.rx(1)?;
        if ack != [0x00] {
            return Err(CoreError::Usb(format!(
                "Saleae ResetFpga returned {:#04x}, expected 0x00",
                ack[0]
            )));
        }
        Ok(())
    }

    fn write_config_data(&mut self, bitstream: &[u8]) -> Result<()> {
        let max_chunk = if self.is_usb3 {
            FPGA_CONFIG_CHUNK_USB3
        } else {
            FPGA_CONFIG_CHUNK_USB2
        };
        let mut pkt = Vec::with_capacity(max_chunk + 3);
        for (offset, chunk) in bitstream.chunks(max_chunk).enumerate() {
            pkt.clear();
            pkt.push(CMD_WRITE_CONFIG_DATA);
            pkt.push((chunk.len() & 0xFF) as u8);
            pkt.push((chunk.len() >> 8) as u8);
            pkt.extend_from_slice(chunk);
            self.tx(&pkt, true)?;
            let ack = self.rx(1)?;
            if ack != [0x00] {
                return Err(CoreError::Usb(format!(
                    "Saleae FPGA configuration chunk #{offset} failed with {:#04x}",
                    ack[0]
                )));
            }
        }
        Ok(())
    }

    /// Write FPGA registers. On Logic Pro FX3 firmware, `CMD_WRITE_REGISTERS`
    /// (`0x80`) ALWAYS emits a 1-byte `0x00` acknowledgement on EP `0x81`.
    fn write_registers(&mut self, pairs: &[(u8, u8)]) -> Result<()> {
        if pairs.is_empty() {
            return Ok(());
        }
        let mut pkt = Vec::with_capacity(2 + MAX_REG_WRITE_COUNT * 2);
        for chunk in pairs.chunks(MAX_REG_WRITE_COUNT) {
            pkt.clear();
            pkt.push(CMD_WRITE_REGISTERS);
            pkt.push(chunk.len() as u8);
            for &(addr, val) in chunk {
                pkt.push(addr);
                pkt.push(val);
            }
            self.tx(&pkt, false)?;
            let ack = self.rx(1)?;
            if ack != [0x00] {
                return Err(CoreError::Usb(format!(
                    "Saleae WriteRegisters ack was {:#04x}, expected 0x00",
                    ack[0]
                )));
            }
        }
        Ok(())
    }

    fn read_registers(&mut self, addrs: &[u8]) -> Result<Vec<u8>> {
        if addrs.is_empty() {
            return Ok(Vec::new());
        }
        let mut out = Vec::with_capacity(addrs.len());
        let mut pkt = Vec::with_capacity(2 + MAX_REG_READ_COUNT);
        for chunk in addrs.chunks(MAX_REG_READ_COUNT) {
            pkt.clear();
            pkt.push(CMD_READ_REGISTERS);
            pkt.push(chunk.len() as u8);
            pkt.extend_from_slice(chunk);
            self.tx(&pkt, false)?;
            out.extend_from_slice(&self.rx(chunk.len())?);
        }
        Ok(out)
    }

    fn is_fpga_responsive(&mut self, family: FpgaFamily) -> Result<bool> {
        self.write_registers(&[(0x7F, 0xAA)])?;
        self.write_registers(&[(0x7F, 0xAA)])?;
        let val = self.read_registers(&[0x7F])?;
        if val != [0xAA] {
            return Ok(false);
        }
        if family == FpgaFamily::LatticeEcp5 {
            let _ = self.read_registers(&[0x6E, 0x6F, 0x70, 0x71])?;
        }
        Ok(true)
    }

    fn write_ad9637_register(&mut self, addr: u16, value: u16) -> Result<()> {
        self.write_registers(&[
            (0x03, (addr & 0xFF) as u8),
            (0x16, ((addr >> 8) & 0x1F) as u8),
            (0x04, (value & 0xFF) as u8),
            (0x05, ((value >> 8) & 0xFF) as u8),
        ])
    }

    fn reset_xilinx_fpga_datapath(&mut self) -> Result<()> {
        // Verified from Logic 2.4.51 (0x28bddc4..0x28bde41): staged release of
        // Xilinx Spartan-6 control/reset bits in FPGA register 0x00.
        for val in [0x1Eu8, 0x1C, 0x18, 0x08, 0x00] {
            self.write_registers(&[(0x00, val)])?;
        }
        Ok(())
    }

    fn init_ad9637(&mut self) -> Result<()> {
        // Verified from Logic 2.4.51 CommonDeviceInit (0x28bc010) for Pro 16 Rev 1.
        self.write_ad9637_register(0x08, 0x03)?;
        self.write_ad9637_register(0x08, 0x00)?;
        std::thread::sleep(Duration::from_millis(10));
        self.write_ad9637_register(0x0D, 0x00)?;
        self.write_ad9637_register(0x15, 0x21)?;
        self.write_ad9637_register(0x21, 0xC2)?;
        self.write_ad9637_register(0x05, 0x0F)?;
        self.write_ad9637_register(0x04, 0x0F)?;
        self.write_ad9637_register(0x10, 0x00)?;
        self.write_ad9637_register(0x18, 0x04)?;
        Ok(())
    }

    fn set_ad9637_power(&mut self, family: FpgaFamily, enable: bool) -> Result<()> {
        // Verified from Logic 2.4.51 SetBankPower -> AD9637 handler (0x28be4b0).
        if enable {
            self.write_ad9637_register(0x08, 0x00)?;
            std::thread::sleep(Duration::from_millis(1));
            self.write_ad9637_register(0x08, 0x03)?;
            self.write_ad9637_register(0x08, 0x00)?;
            std::thread::sleep(Duration::from_millis(50));
        } else {
            self.write_ad9637_register(0x08, 0x01)?;
        }
        if family == FpgaFamily::XilinxSpartan6 {
            self.reset_xilinx_fpga_datapath()?;
        }
        Ok(())
    }

    fn load_xilinx_eeprom_key(&mut self) -> Result<()> {
        // Verified from Logic 2.4.51 CommonDeviceInit (0x28bd780..0x28bd91d):
        // Xilinx Spartan-6 bitstreams require the 16-byte device key at EEPROM
        // offset 0x10..0x20 to be streamed into FPGA register 0x17 after
        // pulsing reg 0x00 = 0x40; otherwise the FPGA stays silent on EP 0x82.
        self.write_registers(&[(0x00, 0x00)])?;
        self.write_registers(&[(0x00, 0x40)])?;
        std::thread::sleep(Duration::from_millis(1));
        let key = self.read_eeprom(0x10, 16)?;
        if key.iter().any(|&b| b != 0xFF) {
            for &byte in &key {
                self.write_registers(&[(0x17, byte)])?;
            }
        }
        self.write_registers(&[(0x00, 0x00)])?;
        Ok(())
    }

    fn set_bank_power(&mut self, spec: Pro16BitstreamSpec, enable: bool) -> Result<()> {
        let val = if enable { 0x03 } else { 0x00 };
        self.write_registers(&[(0x15, val)])?;
        if spec.adc == AdcType::Ad9637 {
            self.set_ad9637_power(spec.family, enable)?;
        }
        if enable && spec.family == FpgaFamily::LatticeEcp5 {
            std::thread::sleep(Duration::from_millis(5));
            let status = self.read_registers(&[0x40])?[0];
            if status & 0x80 == 0 {
                return Err(CoreError::Usb(format!(
                    "Saleae Lattice FPGA PLL did not lock after enabling bank power (reg 0x40 = {status:#04x})"
                )));
            }
        }
        Ok(())
    }

    fn start_read(&mut self) -> Result<()> {
        self.tx(&[CMD_START_READ], false)?;
        let reply = self.rx(2)?;
        if reply != [0x07, 0x00] {
            return Err(CoreError::Usb(format!(
                "Saleae COMMAND_START_READ returned {:02x?}, expected [07, 00]",
                reply
            )));
        }
        Ok(())
    }

    fn stop_stream(&mut self) -> Result<()> {
        self.tx(&[CMD_STOP_STREAM], false)?;
        let reply = self.rx(2)?;
        if reply != [0x07, 0x00] {
            return Err(CoreError::Usb(format!(
                "Saleae COMMAND_STOP_STREAM returned {:02x?}, expected [07, 00]",
                reply
            )));
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Hardware revision & FPGA bitstream dispatch
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FpgaFamily {
    XilinxSpartan6,
    LatticeEcp5,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdcType {
    Hmcad1100,
    Ad9637,
    Ads528x,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaleaeHardwareRevision {
    pub major: u8,
    pub minor: u8,
    pub device_id_hex: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pro16BitstreamSpec {
    pub family: FpgaFamily,
    pub adc: AdcType,
    pub filename: &'static str,
    pub adc_name: &'static str,
}

pub fn bitstream_for_pro16_revision(major: u8) -> Result<Pro16BitstreamSpec> {
    match major {
        0 => Ok(Pro16BitstreamSpec {
            family: FpgaFamily::XilinxSpartan6,
            adc: AdcType::Hmcad1100,
            filename: "saleae-logicpro16-fpga-xilinx-rev0.bitstream",
            adc_name: "HMCAD1100",
        }),
        1 => Ok(Pro16BitstreamSpec {
            family: FpgaFamily::XilinxSpartan6,
            adc: AdcType::Ad9637,
            filename: "saleae-logicpro16-fpga-xilinx-rev1.bitstream",
            adc_name: "AD9637",
        }),
        3 => Ok(Pro16BitstreamSpec {
            family: FpgaFamily::XilinxSpartan6,
            adc: AdcType::Ads528x,
            filename: "saleae-logicpro16-fpga-xilinx-rev3.bitstream",
            adc_name: "ADS528x",
        }),
        4 => Ok(Pro16BitstreamSpec {
            family: FpgaFamily::LatticeEcp5,
            adc: AdcType::Ads528x,
            filename: "saleae-logicpro16-fpga-00.bitstream",
            adc_name: "ADS528x",
        }),
        5 | 6 => Ok(Pro16BitstreamSpec {
            family: FpgaFamily::LatticeEcp5,
            adc: AdcType::Ads528x,
            filename: "saleae-logicpro16-fpga-01.bitstream",
            adc_name: "ADS528x",
        }),
        10 => Ok(Pro16BitstreamSpec {
            family: FpgaFamily::LatticeEcp5,
            adc: AdcType::Ads528x,
            filename: "saleae-logicpro16-fpga-02.bitstream",
            adc_name: "ADS528x",
        }),
        13 => Ok(Pro16BitstreamSpec {
            family: FpgaFamily::LatticeEcp5,
            adc: AdcType::Ads528x,
            filename: "saleae-logicpro16-fpga-03.bitstream",
            adc_name: "ADS528x",
        }),
        14 => Ok(Pro16BitstreamSpec {
            family: FpgaFamily::LatticeEcp5,
            adc: AdcType::Ads528x,
            filename: "saleae-logicpro16-fpga-04.bitstream",
            adc_name: "ADS528x",
        }),
        15 => Ok(Pro16BitstreamSpec {
            family: FpgaFamily::LatticeEcp5,
            adc: AdcType::Ads528x,
            filename: "saleae-logicpro16-fpga-05.bitstream",
            adc_name: "ADS528x",
        }),
        other => Err(CoreError::Usb(format!(
            "unsupported Saleae Logic Pro 16 hardware revision {other}"
        ))),
    }
}

fn parse_hardware_revision(eeprom_head: &[u8]) -> Result<SaleaeHardwareRevision> {
    if eeprom_head.len() < 0x26 {
        return Err(CoreError::Decode(format!(
            "Saleae EEPROM header too short ({} bytes)",
            eeprom_head.len()
        )));
    }
    let device_id_hex = eeprom_head[0x08..0x10]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let rev = &eeprom_head[0x20..0x26];
    let (major, minor) = if &rev[0..3] == b"REV" {
        let major = rev[3];
        let minor = if rev[4] == b'.' { rev[5] } else { 0 };
        (major, minor)
    } else {
        // Pre-REV EEPROMs default to Rev 0 (HMCAD1100) in Logic 2.
        (0, 0)
    };
    Ok(SaleaeHardwareRevision {
        major,
        minor,
        device_id_hex,
    })
}

fn read_hardware_revision(session: &mut SaleaeSession<'_>) -> Result<SaleaeHardwareRevision> {
    let eeprom = session.read_eeprom(0x00, 0x30)?;
    parse_hardware_revision(&eeprom)
}

// ---------------------------------------------------------------------------
// Capture parameter math (clock divider, voltage threshold, bandwidth)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DigitalRateConfig {
    effective_rate_hz: u64,
    div_lo: u8,
    div_hi: u8,
    reg_1a: u8,
}

fn digital_rate_config(sample_rate_hz: u64) -> Result<DigitalRateConfig> {
    if sample_rate_hz == 0 || sample_rate_hz > PRO16_MAX_SAMPLE_RATE_HZ {
        return Err(CoreError::InvalidSamplerate(sample_rate_hz));
    }
    if sample_rate_hz >= 500_000_000 {
        return Ok(DigitalRateConfig {
            effective_rate_hz: 500_000_000,
            div_lo: 0,
            div_hi: 0,
            reg_1a: 0,
        });
    }
    if sample_rate_hz >= 250_000_000 {
        return Ok(DigitalRateConfig {
            effective_rate_hz: 250_000_000,
            div_lo: 0,
            div_hi: 0,
            reg_1a: 1,
        });
    }
    if sample_rate_hz >= 125_000_000 {
        return Ok(DigitalRateConfig {
            effective_rate_hz: 125_000_000,
            div_lo: 0,
            div_hi: 0,
            reg_1a: 2,
        });
    }

    let clamped = sample_rate_hz.min(PRO16_DIVIDED_BASE_HZ);
    let divider = (PRO16_DIVIDED_BASE_HZ / clamped).clamp(1, u16::MAX as u64);
    let effective_rate_hz = PRO16_DIVIDED_BASE_HZ / divider;
    Ok(DigitalRateConfig {
        effective_rate_hz,
        div_lo: (divider & 0xFF) as u8,
        div_hi: ((divider >> 8) & 0xFF) as u8,
        reg_1a: 0,
    })
}

/// Map SigPilot's threshold voltage to Logic Pro 16's 3-level selector:
/// `0` = 1.2V (`0x01`), `1` = 1.8V (`0x02`), `2` = 3.3+V (`0x04`).
fn voltage_threshold_index(volts: f64) -> u8 {
    let v = if volts > 0.0 {
        volts
    } else {
        DEFAULT_THRESHOLD_VOLTS
    };
    if v < 1.5 {
        0
    } else if v < 2.5 {
        1
    } else {
        2
    }
}

fn build_digital_capture_registers(
    family: FpgaFamily,
    enabled_channels: &[u8],
    rate: DigitalRateConfig,
    threshold_volts: f64,
    is_usb3: bool,
) -> Result<Vec<(u8, u8)>> {
    if enabled_channels.is_empty() || enabled_channels.len() > usize::from(PRO16_CHANNELS) {
        return Err(CoreError::InvalidChannelCount(enabled_channels.len() as u8));
    }
    let digital_mask: u16 = enabled_channels
        .iter()
        .fold(0u16, |mask, &ch| mask | (1u16 << ch));
    let voltage_idx = voltage_threshold_index(threshold_volts);
    let total_bps = rate
        .effective_rate_hz
        .saturating_mul(enabled_channels.len() as u64);
    let words_per_sec = (total_bps / 32).max(1);
    let reg_14 = ((99_999_999u64 + words_per_sec) / words_per_sec).min(0xFF) as u8;

    let mut params = Vec::with_capacity(16);
    params.push((0x00, 0x00));
    params.push((0x08, 0x00)); // analog channel mask lo
    params.push((0x09, 0x00)); // analog channel mask hi
    params.push((0x06, (digital_mask & 0xFF) as u8));
    params.push((0x07, (digital_mask >> 8) as u8));
    params.push((0x0A, 0x00)); // analog decimation lo
    if family == FpgaFamily::LatticeEcp5 {
        params.push((0x1B, 0x00)); // analog decimation hi
    }
    params.push((0x0B, rate.div_lo));
    params.push((0x0C, rate.div_hi));
    params.push((0x1A, rate.reg_1a));
    params.push((0x0D, 0x00)); // analog words per packet
    params.push((0x0E, enabled_channels.len() as u8)); // digital 32-bit words per packet
    params.push((0x12, 1u8 << voltage_idx));
    params.push((0x13, if is_usb3 { 0x01 } else { 0x00 }));
    params.push((0x14, reg_14));
    Ok(params)
}

fn stream_transfer_size(effective_rate_hz: u64, enabled_channels: usize, is_usb3: bool) -> usize {
    let bytes_per_sec = effective_rate_hz
        .saturating_mul(enabled_channels as u64)
        / 8;
    // Target ~10 ms of samples per USB transfer, page-aligned.
    let target = (bytes_per_sec / 100) as usize;
    let max_bytes = if is_usb3 { 512 * 1024 } else { 128 * 1024 };
    let min_bytes = 16 * 1024;
    let clamped = target.clamp(min_bytes, max_bytes);
    // Round up to a 4 KiB boundary (multiple of both 512B USB2 and 1024B USB3 packets).
    (clamped + 4095) & !4095
}

fn sample_count_from_duration(sample_rate_hz: u64, duration_ms: u64) -> u64 {
    if duration_ms == 0 {
        return 0;
    }
    sample_rate_hz.saturating_mul(duration_ms) / 1_000
}

// ---------------------------------------------------------------------------
// EP 0x82 digital sample disaggregator (32-bit GPIF -> packed u16 samples)
// ---------------------------------------------------------------------------

/// Unpacks Logic Pro 16's 32-bit GPIF digital stream into SigPilot's packed
/// `u16` per-sample format (bit `c` = channel `Dc`).
///
/// On the wire, each 32-sample block contains `N` little-endian `u32` words
/// (one per enabled digital channel in ascending physical channel order).
/// Within each word `w`, bit 31 is sample 0 (oldest) and bit 0 is sample 31
/// (newest).
struct SaleaeStreamParser {
    channel_masks: Vec<u16>,
    rem: [u8; 4],
    rem_len: usize,
    channel_index: usize,
    sample_words: [u16; 32],
}

impl SaleaeStreamParser {
    fn new(enabled_channels: &[u8]) -> Result<Self> {
        if enabled_channels.is_empty() {
            return Err(CoreError::InvalidChannelCount(0));
        }
        // FPGA emits enabled channels in ascending physical channel order
        // (matching the bit order in register 0x06/0x07).
        let mut sorted = enabled_channels.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        Ok(Self {
            channel_masks: sorted.into_iter().map(|ch| 1u16 << ch).collect(),
            rem: [0; 4],
            rem_len: 0,
            channel_index: 0,
            sample_words: [0; 32],
        })
    }

    #[inline]
    fn push_word(&mut self, word: u32, out: &mut Vec<u8>) -> u64 {
        let mask = self.channel_masks[self.channel_index];
        if word == u32::MAX {
            for sample in &mut self.sample_words {
                *sample |= mask;
            }
        } else {
            let mut bits = word;
            while bits != 0 {
                let sample_idx = bits.leading_zeros() as usize;
                self.sample_words[sample_idx] |= mask;
                bits &= !(1u32 << (31 - sample_idx));
            }
        }

        self.channel_index += 1;
        if self.channel_index != self.channel_masks.len() {
            return 0;
        }

        for &sample in &self.sample_words {
            out.extend_from_slice(&sample.to_le_bytes());
        }
        self.sample_words = [0; 32];
        self.channel_index = 0;
        32
    }

    fn expand_chunk(&mut self, mut chunk: &[u8], out: &mut Vec<u8>) -> u64 {
        let mut emitted = 0u64;

        if self.rem_len > 0 {
            let need = 4 - self.rem_len;
            let take = need.min(chunk.len());
            self.rem[self.rem_len..self.rem_len + take].copy_from_slice(&chunk[..take]);
            self.rem_len += take;
            chunk = &chunk[take..];
            if self.rem_len == 4 {
                let word = u32::from_le_bytes(self.rem);
                self.rem_len = 0;
                emitted += self.push_word(word, out);
            } else {
                return 0;
            }
        }

        let words_iter = chunk.chunks_exact(4);
        let tail = words_iter.remainder();
        for raw in words_iter {
            let word = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
            emitted += self.push_word(word, out);
        }

        if !tail.is_empty() {
            self.rem[..tail.len()].copy_from_slice(tail);
            self.rem_len = tail.len();
        }

        emitted
    }
}

/// Accumulates unpacked samples in fixed 4 MiB blocks so `Vec` reallocation
/// pauses never starve the live USB bulk-IN pool.
struct SampleBlocks {
    blocks: Vec<Vec<u8>>,
    open: Vec<u8>,
}

impl SampleBlocks {
    fn new() -> Self {
        let mut open = Vec::new();
        open.reserve_exact(SAMPLE_BLOCK);
        Self {
            blocks: Vec::new(),
            open,
        }
    }

    fn extend(&mut self, bytes: &[u8]) -> &[u8] {
        if !self.open.is_empty() && self.open.len() + bytes.len() > SAMPLE_BLOCK {
            let full = std::mem::take(&mut self.open);
            self.blocks.push(full);
            self.open.reserve_exact(SAMPLE_BLOCK);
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
        for block in &self.blocks {
            flat.extend_from_slice(block);
        }
        flat.extend_from_slice(&self.open);
        flat
    }
}

// ---------------------------------------------------------------------------
// Capabilities & metadata helpers
// ---------------------------------------------------------------------------

fn rates_for_budget(max_bps: u64, channels: u8) -> Vec<u64> {
    let ceiling = (max_bps / u64::from(channels.max(1))).min(PRO16_MAX_SAMPLE_RATE_HZ);
    let mut rates: Vec<u64> = DIGITAL_SAMPLE_RATES
        .iter()
        .copied()
        .filter(|&rate| rate <= ceiling)
        .collect();
    if rates.is_empty() {
        rates.push(*DIGITAL_SAMPLE_RATES.last().unwrap());
    }
    rates
}

fn channel_brackets(is_usb3: bool) -> Vec<u8> {
    if is_usb3 {
        vec![4, 8, 16]
    } else {
        vec![2, 4, 8, 16]
    }
}

fn capabilities_for_speed(device_id: &str, speed: rusb::Speed) -> HardwareCaptureCapabilities {
    let usb3 = is_usb3_speed(speed);
    let max_bps = if usb3 {
        USB3_STREAM_BPS_MAX
    } else {
        USB2_STREAM_BPS_MAX
    };
    let all_rates = rates_for_budget(max_bps, 1);
    let full_ch_rates = rates_for_budget(max_bps, PRO16_CHANNELS);
    let default_rate = full_ch_rates
        .first()
        .copied()
        .unwrap_or(10_000_000);
    let min_rate = *all_rates.last().unwrap_or(&10_000);

    let mut channel_modes = Vec::new();
    for stream in [false, true] {
        let suffix = if stream { "streamed" } else { "single-shot" };
        for channels in channel_brackets(usb3) {
            let bracket_rates = rates_for_budget(max_bps, channels);
            let fastest = bracket_rates.first().copied().unwrap_or(default_rate);
            channel_modes.push(HardwareChannelModeInfo {
                id: format!(
                    "SALEAE_PRO16_{}_{channels}",
                    if stream { "STREAM" } else { "BUFFER" }
                ),
                stream,
                channels,
                default_sample_rate_hz: fastest,
                default_sample_limit: 0,
                min_sample_rate_hz: min_rate,
                max_sample_rate_hz: fastest,
                sample_rates: bracket_rates,
                description: format!(
                    "Use {channels} Channels (Max {}MHz, {suffix})",
                    fastest / 1_000_000
                ),
            });
        }
    }

    HardwareCaptureCapabilities {
        device_id: device_id.to_string(),
        profile_vendor: Some("Saleae".to_string()),
        profile_model: Some("Logic Pro 16".to_string()),
        usb_speed: Some(speed_label(speed).to_string()),
        logic_mode: None,
        max_channels: PRO16_CHANNELS,
        max_analog_channels: 0,
        analog_sample_rates: Vec::new(),
        default_channel_count: PRO16_CHANNELS,
        default_sample_rate_hz: default_rate,
        sample_rates: all_rates,
        threshold_volts: THRESHOLD_VOLTS.to_vec(),
        channel_modes,
    }
}

fn capture_metadata(
    device_id: &str,
    effective_rate: u64,
    enabled_channels: &[u8],
    sample_count: u64,
) -> CaptureMetadata {
    CaptureMetadata {
        version: 1,
        source_device: device_id.to_string(),
        sample_rate_hz: effective_rate,
        channel_count: PRO16_CHANNELS,
        enabled_channels: enabled_channels.to_vec(),
        unitsize: PRO16_UNIT_SIZE as u8,
        sample_count,
        captured_at: chrono::Utc::now(),
        labels: (0..PRO16_CHANNELS).map(|ch| format!("D{ch}")).collect(),
        trigger: None,
    }
}

// ---------------------------------------------------------------------------
// Driver
// ---------------------------------------------------------------------------

fn saleae_open_error(error: rusb::Error) -> CoreError {
    let mut message = format!("cannot open Saleae Logic Pro 16: {error}");
    if error == rusb::Error::Access {
        if cfg!(target_os = "linux") {
            message.push_str(
                "; install tools/saleae/70-sigpilot-saleae.rules into /etc/udev/rules.d/ \
                 and ensure your user is in the plugdev group",
            );
        } else {
            message.push_str("; check USB access permissions and close Saleae Logic 2");
        }
    }
    CoreError::Usb(message)
}

/// Direct-USB [`DeviceDriver`] for Saleae Logic Pro 16.
pub struct SaleaeLogicProDriver {
    descriptor: DeviceDescriptor,
}

impl SaleaeLogicProDriver {
    pub const DRIVER_ID: &'static str = "saleae-logic-pro";

    pub fn new() -> Self {
        Self {
            descriptor: DeviceDescriptor {
                driver_id: Self::DRIVER_ID.to_string(),
                display_name: "Saleae Logic Pro 16".to_string(),
                protocol_version: DeviceDescriptor::PROTOCOL_VERSION,
                vendor: Some("Saleae".to_string()),
                isolation: DriverIsolation::InProcess,
                id_schemes: vec![ID_SCHEME.to_string()],
            },
        }
    }

    fn context() -> Result<rusb::Context> {
        rusb::Context::new().map_err(|error| CoreError::Usb(format!("libusb init failed: {error}")))
    }

    fn open_device(
        &self,
        device_id: &str,
    ) -> Result<(rusb::DeviceHandle<rusb::Context>, rusb::Speed, bool)> {
        let context = Self::context()?;
        for device in context.devices()?.iter() {
            let Ok(desc) = device.device_descriptor() else {
                continue;
            };
            if !is_saleae_pro16(desc.vendor_id(), desc.product_id()) {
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

            let speed = device.speed();
            let running = has_running_endpoints(&device);
            let handle = device.open().map_err(saleae_open_error)?;
            handle.claim_interface(USB_INTERFACE).map_err(|error| match error {
                rusb::Error::Busy => CoreError::Usb(
                    "cannot claim Saleae USB interface: another program (e.g. Saleae Logic 2) is using it"
                        .to_string(),
                ),
                rusb::Error::NoDevice => {
                    CoreError::Usb("the Saleae Logic Pro 16 was disconnected".to_string())
                }
                other => CoreError::Usb(format!("cannot claim Saleae USB interface: {other}")),
            })?;
            return Ok((handle, speed, running));
        }
        Err(CoreError::UnsupportedDevice)
    }

    fn find_running_device_id(&self) -> Result<String> {
        let context = Self::context()?;
        for device in context.devices()?.iter() {
            let Ok(desc) = device.device_descriptor() else {
                continue;
            };
            if is_saleae_pro16(desc.vendor_id(), desc.product_id()) && has_running_endpoints(&device)
            {
                return Ok(device_id_for(
                    desc.vendor_id(),
                    desc.product_id(),
                    device.bus_number(),
                    device.address(),
                ));
            }
        }
        Err(CoreError::Usb(
            "no running Saleae Logic Pro 16 found; it may not have re-enumerated".to_string(),
        ))
    }

    fn resolve_device_id(&self, device_id: &str) -> Result<String> {
        let context = Self::context()?;
        for device in context.devices()?.iter() {
            let Ok(desc) = device.device_descriptor() else {
                continue;
            };
            if is_saleae_pro16(desc.vendor_id(), desc.product_id()) {
                let candidate = device_id_for(
                    desc.vendor_id(),
                    desc.product_id(),
                    device.bus_number(),
                    device.address(),
                );
                if candidate == device_id {
                    return Ok(candidate);
                }
            }
        }
        if let Ok(running) = self.find_running_device_id() {
            return Ok(running);
        }
        self.list_devices()?
            .into_iter()
            .next()
            .map(|dev| dev.id)
            .ok_or(CoreError::UnsupportedDevice)
    }

    /// Upload FX3 firmware (if in bootloader mode), read EEPROM board revision,
    /// and program the matching Xilinx/Lattice FPGA bitstream if needed.
    fn bring_up(
        &self,
        device_id: &str,
        sink: &mut dyn FnMut(DiagnosticEvent),
    ) -> Result<(String, SaleaeHardwareRevision, Pro16BitstreamSpec)> {
        let fw_dir = firmware_dir().ok_or_else(|| {
            CoreError::Usb(
                "no Saleae firmware directory found; extract Logic 2.4.51 resources with \
                 tools/saleae/extract_resources.py or set SIGPILOT_SALEAE_FIRMWARE_DIR"
                    .to_string(),
            )
        })?;

        let mut resolved_id = self.resolve_device_id(device_id)?;
        let (handle, _speed, running) = self.open_device(&resolved_id)?;

        if !running {
            sink(diag_info(
                "saleae-prepare",
                format!("Uploading Saleae Logic Pro 16 FX3 firmware from {}", fw_dir.display()),
            ));
            let fx3_bytes = read_firmware_file(&fw_dir, FX3_FIRMWARE_FILE)?;
            let fx3_image = parse_fx3_b0_image(&fx3_bytes)?;
            upload_fx3_firmware(&handle, &fx3_image)?;
            drop(handle);

            resolved_id = wait_for_reenumeration()?;
            sink(diag_info(
                "saleae-prepare",
                format!("Saleae FX3 re-enumerated as {resolved_id}"),
            ));
        } else {
            drop(handle);
        }

        let (handle, speed, running) = self.open_device(&resolved_id)?;
        if !running {
            return Err(CoreError::Usb(
                "Saleae Logic Pro 16 still lacks bulk endpoints after FX3 upload".to_string(),
            ));
        }
        let is_usb3 = is_usb3_speed(speed);
        let mut session = SaleaeSession::connect(&handle, is_usb3)?;

        let rev = read_hardware_revision(&mut session)?;
        let spec = bitstream_for_pro16_revision(rev.major)?;
        sink(diag_info(
            "saleae-prepare",
            format!(
                "Saleae Logic Pro 16 REV {}.{} (id {}, {:?}, ADC {}, USB {})",
                rev.major,
                rev.minor,
                rev.device_id_hex,
                spec.family,
                spec.adc_name,
                speed_label(speed)
            ),
        ));

        let force_fpga = crate::product_env("SIGPILOT_SALEAE_FORCE_FPGA").is_some();
        if force_fpga || !session.is_fpga_responsive(spec.family)? {
            sink(diag_info(
                "saleae-prepare",
                format!("Programming Saleae FPGA bitstream {}", spec.filename),
            ));
            let bitstream = read_firmware_file(&fw_dir, spec.filename)?;
            let started = Instant::now();
            session.reset_fpga()?;
            session.write_config_data(&bitstream)?;
            if !session.is_fpga_responsive(spec.family)? {
                return Err(CoreError::Usb(format!(
                    "Saleae FPGA did not respond on register 0x7F after uploading {}",
                    spec.filename
                )));
            }
            if spec.adc == AdcType::Ad9637 {
                session.init_ad9637()?;
                session.write_registers(&[(0x15, 0x00)])?;
                session.set_ad9637_power(spec.family, false)?;
                session.set_ad9637_power(spec.family, true)?;
            }
            if spec.family == FpgaFamily::XilinxSpartan6 {
                session.load_xilinx_eeprom_key()?;
            }
            if spec.adc == AdcType::Ad9637 {
                session.set_ad9637_power(spec.family, false)?;
            }
            let _ = session.read_registers(&[0x19])?;
            session.write_registers(&[(0x12, 0x04)])?;
            sink(diag_info(
                "saleae-prepare",
                format!(
                    "Programmed {} ({} bytes) in {:.2}s",
                    spec.filename,
                    bitstream.len(),
                    started.elapsed().as_secs_f64()
                ),
            ));
        } else if spec.family == FpgaFamily::XilinxSpartan6 {
            // Ensure the Xilinx EEPROM hardware key is loaded even if the FPGA
            // was programmed before this session.
            session.load_xilinx_eeprom_key()?;
        }

        Ok((resolved_id, rev, spec))
    }
}

impl Default for SaleaeLogicProDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl DeviceDriver for SaleaeLogicProDriver {
    fn descriptor(&self) -> &DeviceDescriptor {
        &self.descriptor
    }

    fn list_devices(&self) -> Result<Vec<DeviceInfo>> {
        let context = Self::context()?;
        let mut devices = Vec::new();

        for device in context.devices()?.iter() {
            let Ok(desc) = device.device_descriptor() else {
                continue;
            };
            if !is_saleae_pro16(desc.vendor_id(), desc.product_id()) {
                continue;
            }
            let bus = device.bus_number();
            let address = device.address();
            let running = has_running_endpoints(&device);
            let label = if running {
                "Saleae Logic Pro 16".to_string()
            } else {
                "Saleae Logic Pro 16 (firmware not loaded)".to_string()
            };

            devices.push(DeviceInfo {
                id: device_id_for(desc.vendor_id(), desc.product_id(), bus, address),
                kind: DeviceKind::Usb,
                vid: desc.vendor_id(),
                pid: desc.product_id(),
                bus: Some(bus),
                address: Some(address),
                label,
                ready: true,
                manufacturer: Some("Saleae".to_string()),
                product: Some("Logic Pro 16".to_string()),
                serial_number: None,
                usb_speed: Some(speed_label(device.speed()).to_string()),
                logic_mode: None,
                profile_model: Some("Logic Pro 16".to_string()),
                probe_error: None,
            });
        }

        Ok(devices)
    }

    fn capabilities(&self, device_id: &str) -> Result<HardwareCaptureCapabilities> {
        let resolved = self.resolve_device_id(device_id)?;
        let context = Self::context()?;
        for device in context.devices()?.iter() {
            let Ok(desc) = device.device_descriptor() else {
                continue;
            };
            if !is_saleae_pro16(desc.vendor_id(), desc.product_id()) {
                continue;
            }
            let candidate = device_id_for(
                desc.vendor_id(),
                desc.product_id(),
                device.bus_number(),
                device.address(),
            );
            if candidate == resolved {
                return Ok(capabilities_for_speed(&resolved, device.speed()));
            }
        }
        Err(CoreError::UnsupportedDevice)
    }

    fn prepare(&self, device_id: &str, sink: &mut dyn FnMut(DiagnosticEvent)) -> Result<()> {
        let _ = self.bring_up(device_id, sink)?;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Streaming capture entry point
// ---------------------------------------------------------------------------

/// Capture digital samples from a Saleae Logic Pro 16 in SigPilot's packed `u16` format.
///
/// Works for both [`CaptureMode::Stream`] (runs until `cancel` is set) and
/// [`CaptureMode::Buffer`] (stops and trims cleanly once `duration_ms` worth of
/// samples arrive, or when `cancel` is set).
pub fn capture(
    device_id: &str,
    settings: &CaptureSettings,
    cancel: &AtomicBool,
    started: &mut dyn FnMut(&CaptureMetadata),
    on_samples: &mut dyn FnMut(&[u8]),
    diagnostics: &mut dyn FnMut(DiagnosticEvent),
    progress: &mut dyn FnMut(CaptureProgress),
) -> Result<CaptureData> {
    let driver = SaleaeLogicProDriver::new();
    let capture_started_at = Instant::now();
    tracing::info!(
        target: "sigpilot::capture",
        device_id,
        mode = format!("{:?}", settings.mode),
        sample_rate_hz = settings.sample_rate_hz,
        duration_ms = settings.duration_ms,
        requested_channels = settings.channel_count,
        "Saleae Logic Pro 16 capture requested"
    );

    if settings.channel_count > PRO16_CHANNELS {
        return Err(CoreError::InvalidChannelCount(settings.channel_count));
    }

    let (resolved_id, _rev, spec) = driver.bring_up(device_id, diagnostics)?;
    let (handle, speed, running) = driver.open_device(&resolved_id)?;
    if !running {
        return Err(CoreError::Usb(
            "Saleae Logic Pro 16 is not running its FX3 firmware".to_string(),
        ));
    }
    let is_usb3 = is_usb3_speed(speed);
    let mut session = SaleaeSession::connect(&handle, is_usb3)?;

    let enabled_channels = resolve_enabled_channels(PRO16_CHANNELS, &settings.enabled_channels)?;
    let rate = digital_rate_config(settings.sample_rate_hz)?;
    let target_samples = if matches!(settings.mode, CaptureMode::Buffer) {
        sample_count_from_duration(rate.effective_rate_hz, settings.duration_ms)
    } else {
        0
    };

    let max_bps = if is_usb3 {
        USB3_STREAM_BPS_MAX
    } else {
        USB2_STREAM_BPS_MAX
    };
    let requested_bps = rate
        .effective_rate_hz
        .saturating_mul(enabled_channels.len() as u64);
    if requested_bps > max_bps {
        diagnostics(diag_warn(
            "saleae-capture",
            format!(
                "capturing {} MHz across {} channels needs {} Mbps, above the conservative {} Mbps \
                 budget for USB {}; lower the rate or channel count if samples drop",
                rate.effective_rate_hz / 1_000_000,
                enabled_channels.len(),
                requested_bps / 1_000_000,
                max_bps / 1_000_000,
                speed_label(speed)
            ),
        ));
    }

    session.set_bank_power(spec, true)?;

    // Ensure bank power is always turned off if setup fails before streaming begins.
    let params = build_digital_capture_registers(
        spec.family,
        &enabled_channels,
        rate,
        settings.threshold_volts,
        is_usb3,
    )?;
    if let Err(error) = session.write_registers(&params) {
        let _ = session.set_bank_power(spec, false);
        return Err(error);
    }
    let addrs: Vec<u8> = params.iter().map(|&(a, _)| a).collect();
    let expected: Vec<u8> = params.iter().map(|&(_, v)| v).collect();
    match session.read_registers(&addrs) {
        Ok(readback) if readback == expected => {}
        Ok(readback) => {
            let _ = session.set_bank_power(spec, false);
            return Err(CoreError::Usb(format!(
                "Saleae FPGA capture parameter readback mismatch: got {:02x?}, expected {:02x?}",
                readback, expected
            )));
        }
        Err(error) => {
            let _ = session.set_bank_power(spec, false);
            return Err(error);
        }
    }

    let transfer_size = stream_transfer_size(rate.effective_rate_hz, enabled_channels.len(), is_usb3);
    diagnostics(diag_info(
        "saleae-capture",
        format!(
            "starting {} capture: {} Hz ({} channels, threshold {:.1}V, {} KiB x {} async transfers)",
            if target_samples > 0 { "single-shot" } else { "streaming" },
            rate.effective_rate_hz,
            enabled_channels.len(),
            if settings.threshold_volts > 0.0 {
                settings.threshold_volts
            } else {
                DEFAULT_THRESHOLD_VOLTS
            },
            transfer_size / 1024,
            POOL_DEPTH
        ),
    ));

    started(&capture_metadata(
        &resolved_id,
        rate.effective_rate_hz,
        &enabled_channels,
        0,
    ));

    if let Err(error) = session.start_read() {
        let _ = session.set_bank_power(spec, false);
        return Err(error);
    }

    let mut pool = match BulkInPool::start(&handle, EP_CAPTURE_DATA, transfer_size, POOL_DEPTH) {
        Ok(pool) => pool,
        Err(error) => {
            let _ = session.stop_stream();
            let _ = session.set_bank_power(spec, false);
            return Err(error);
        }
    };

    if let Err(error) = session.write_registers(&[(0x00, 0x01)]) {
        let _ = session.stop_stream();
        pool.stop();
        let _ = session.set_bank_power(spec, false);
        return Err(error);
    }

    let mut parser = SaleaeStreamParser::new(&enabled_channels)?;
    let mut blocks = SampleBlocks::new();
    let mut expanded = Vec::with_capacity(transfer_size * 2);
    let mut samples_read = 0u64;
    let mut last_data = Instant::now();
    let mut raw_preview = Vec::new();
    let mut stalled = false;
    let mut failure: Option<CoreError> = None;

    let bytes_expected_target = target_samples.saturating_mul(PRO16_UNIT_SIZE as u64);

    loop {
        if cancel.load(Ordering::Acquire) {
            break;
        }
        if target_samples > 0 && samples_read >= target_samples {
            break;
        }
        if last_data.elapsed() > STREAM_STALL_TIMEOUT {
            stalled = true;
            diagnostics(diag_warn(
                "saleae-capture",
                format!(
                    "no EP 0x82 data for {STREAM_STALL_TIMEOUT:?}; stopping after {samples_read} samples"
                ),
            ));
            break;
        }

        let serviced = pool.service(SERVICE_SLICE, &mut |chunk: &[u8]| {
            if raw_preview.len() < 64 {
                let take = (64 - raw_preview.len()).min(chunk.len());
                raw_preview.extend_from_slice(&chunk[..take]);
            }
            expanded.clear();
            let mut got_samples = parser.expand_chunk(chunk, &mut expanded);
            if target_samples > 0 && samples_read + got_samples > target_samples {
                let keep = target_samples.saturating_sub(samples_read);
                expanded.truncate((keep as usize) * PRO16_UNIT_SIZE);
                got_samples = keep;
            }
            if !expanded.is_empty() {
                samples_read += got_samples;
                on_samples(blocks.extend(&expanded));
                let bytes_now = samples_read.saturating_mul(PRO16_UNIT_SIZE as u64);
                progress(CaptureProgress {
                    bytes_read: bytes_now,
                    bytes_expected: if bytes_expected_target > 0 {
                        bytes_expected_target
                    } else {
                        bytes_now
                    },
                    samples_read,
                    sample_memory_bytes: bytes_now,
                });
            }
            Ok(())
        });

        match serviced {
            Ok(delivered) => {
                if delivered.bytes > 0 {
                    last_data = Instant::now();
                }
            }
            Err(error) => {
                failure = Some(error);
                break;
            }
        }
        if pool.device_gone() {
            failure = Some(CoreError::Usb(
                "Saleae Logic Pro 16 disconnected during capture".to_string(),
            ));
            break;
        }
    }

    // Verified Logic 2 stop sequence:
    // 1. FPGA stop (reg 0x00 = 0x00)
    // 2. FX3 COMMAND_STOP_STREAM (0x02 -> [0x07, 0x00])
    // 3. Cancel & drain EP 0x82 async pool
    // 4. Disable bank power (reg 0x15 = 0x00)
    let stop_fpga_res = session.write_registers(&[(0x00, 0x00)]);
    let stop_stream_res = session.stop_stream();
    pool.stop();
    let power_off_res = session.set_bank_power(spec, false);

    if let Some(error) = failure {
        return Err(error);
    }
    if let Err(error) = stop_fpga_res {
        tracing::warn!(target: "sigpilot::capture", error = %error, "Saleae FPGA stop write failed");
    }
    if let Err(error) = stop_stream_res {
        tracing::warn!(target: "sigpilot::capture", error = %error, "Saleae COMMAND_STOP_STREAM failed");
    }
    if let Err(error) = power_off_res {
        tracing::warn!(target: "sigpilot::capture", error = %error, "Saleae bank power off failed");
    }

    let samples = blocks.into_vec();
    diagnostics(diag_info(
        "saleae-capture",
        format!(
            "capture finished: {samples_read} samples ({} bytes) in {:.2}s{}; raw head: {}",
            samples.len(),
            capture_started_at.elapsed().as_secs_f64(),
            if stalled { " [stalled]" } else { "" },
            raw_preview
                .iter()
                .take(32)
                .map(|b| format!("{b:02x}"))
                .collect::<Vec<_>>()
                .join(" ")
        ),
    ));

    Ok(CaptureData {
        metadata: capture_metadata(
            &resolved_id,
            rate.effective_rate_hz,
            &enabled_channels,
            samples_read,
        ),
        samples,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lfsr_seed_advance_is_deterministic_and_nonzero() {
        let s1 = advance_seed(RESEED_KEY);
        let s2 = advance_seed(s1);
        assert_ne!(s1, RESEED_KEY);
        assert_ne!(s2, s1);
        assert_ne!(s1, 0);
        // Verified against the FX3 ARM926 & x86_64 Logic 2.4.51 implementations.
        assert_eq!(advance_seed(0x0123_4567), 0xB1C5_3DE5);
        assert_eq!(advance_seed(RESEED_KEY), 0x5C81_4B61);
    }

    #[test]
    fn reseed_packet_preserves_unencrypted_bit5_and_recovers_seed() {
        for new_seed in [0x0123_4567u32, 0xA55A_1234, 0xFFFF_FFFF, 0x0000_0001] {
            let mut wire = encode_reseed_packet(new_seed);
            // FX3 LogicProEventLoop tests `wire[0] & 0x20 != 0` before decrypting.
            assert_ne!(wire[0] & 0x20, 0);

            // Simulate FX3 HandleReseed XOR with RESEED_KEY.
            for (i, byte) in wire.iter_mut().enumerate() {
                *byte ^= (RESEED_KEY >> ((i % 4) * 8)) as u8;
            }
            let recovered = u32::from_le_bytes([wire[1], wire[2], wire[3], wire[4]]);
            assert_eq!(recovered, new_seed);
        }
    }

    #[test]
    fn tx_and_rx_encryption_roundtrip_matches_fx3() {
        let initial_seed = 0x0123_4567u32;
        let mut host_seed = initial_seed;
        let mut fx3_seed = initial_seed;

        let cmd = [CMD_PING, 0x55];
        let mut wire = encode_tx_packet(&mut host_seed, &cmd, false);
        assert_eq!(wire[0] & 0x20, 0);
        assert_eq!(wire[0] & 0x08, 0);

        // FX3 decrypts wire in place with fx3_seed, advances fx3_seed, reads wire[1..].
        decrypt_rx_in_place(&mut fx3_seed, &mut wire);
        assert_eq!(&wire[1..], &cmd);
        assert_eq!(host_seed, fx3_seed);

        // FX3 encrypts 1-byte reply 0xAA with fx3_seed and advances.
        let mut reply = [0xAAu8];
        decrypt_rx_in_place(&mut fx3_seed, &mut reply);
        // Host decrypts with host_seed and advances.
        decrypt_rx_in_place(&mut host_seed, &mut reply);
        assert_eq!(reply, [0xAA]);
        assert_eq!(host_seed, fx3_seed);

        // Config data packet sets bit 3 in wire[0] without clobbering bit 5.
        let cfg_wire = encode_tx_packet(&mut host_seed, &[CMD_WRITE_CONFIG_DATA, 0x04, 0x00], true);
        assert_eq!(cfg_wire[0] & 0x20, 0);
        assert_ne!(cfg_wire[0] & 0x08, 0);
    }

    #[test]
    fn parse_fx3_b0_validates_segments_and_checksum() {
        let mut img = Vec::new();
        img.extend_from_slice(&[b'C', b'Y', 0x1C, 0xB0]);
        // Segment 1: 2 words at 0x4000_3000
        img.extend_from_slice(&2u32.to_le_bytes());
        img.extend_from_slice(&0x4000_3000u32.to_le_bytes());
        img.extend_from_slice(&0x1122_3344u32.to_le_bytes());
        img.extend_from_slice(&0x5566_7788u32.to_le_bytes());
        // Terminal record: 0 words, entry 0x4000_e020
        img.extend_from_slice(&0u32.to_le_bytes());
        img.extend_from_slice(&0x4000_E020u32.to_le_bytes());
        let checksum = 0x1122_3344u32.wrapping_add(0x5566_7788u32);
        img.extend_from_slice(&checksum.to_le_bytes());

        let parsed = parse_fx3_b0_image(&img).expect("valid FX3 image");
        assert_eq!(parsed.entry_address, 0x4000_E020);
        assert_eq!(parsed.segments.len(), 1);
        assert_eq!(parsed.segments[0].address, 0x4000_3000);
        assert_eq!(parsed.segments[0].data.len(), 8);

        // Flip a byte -> checksum error
        let mut corrupt = img.clone();
        corrupt[12] ^= 0x01;
        assert!(parse_fx3_b0_image(&corrupt).is_err());
    }

    #[test]
    fn hardware_revision_and_bitstream_dispatch_cover_all_pro16_revs() {
        let mut eeprom = vec![0xFFu8; 0x30];
        eeprom[0x08..0x10].copy_from_slice(&[0xc3, 0x88, 0x82, 0xe1, 0xae, 0xe4, 0xdf, 0x93]);
        eeprom[0x20..0x24].copy_from_slice(b"REV\x01");
        let rev = parse_hardware_revision(&eeprom).unwrap();
        assert_eq!(rev.major, 1);
        assert_eq!(rev.minor, 0);
        assert_eq!(rev.device_id_hex, "c38882e1aee4df93");

        assert_eq!(
            bitstream_for_pro16_revision(0).unwrap().family,
            FpgaFamily::XilinxSpartan6
        );
        assert_eq!(
            bitstream_for_pro16_revision(1).unwrap().filename,
            "saleae-logicpro16-fpga-xilinx-rev1.bitstream"
        );
        assert_eq!(
            bitstream_for_pro16_revision(3).unwrap().family,
            FpgaFamily::XilinxSpartan6
        );
        for (major, expected_file) in [
            (4, "saleae-logicpro16-fpga-00.bitstream"),
            (5, "saleae-logicpro16-fpga-01.bitstream"),
            (6, "saleae-logicpro16-fpga-01.bitstream"),
            (10, "saleae-logicpro16-fpga-02.bitstream"),
            (13, "saleae-logicpro16-fpga-03.bitstream"),
            (14, "saleae-logicpro16-fpga-04.bitstream"),
            (15, "saleae-logicpro16-fpga-05.bitstream"),
        ] {
            let spec = bitstream_for_pro16_revision(major).unwrap();
            assert_eq!(spec.family, FpgaFamily::LatticeEcp5);
            assert_eq!(spec.filename, expected_file);
        }
        assert!(bitstream_for_pro16_revision(99).is_err());
    }

    #[test]
    fn digital_rate_config_matches_pro16_dividers() {
        assert_eq!(
            digital_rate_config(500_000_000).unwrap(),
            DigitalRateConfig {
                effective_rate_hz: 500_000_000,
                div_lo: 0,
                div_hi: 0,
                reg_1a: 0,
            }
        );
        assert_eq!(
            digital_rate_config(250_000_000).unwrap(),
            DigitalRateConfig {
                effective_rate_hz: 250_000_000,
                div_lo: 0,
                div_hi: 0,
                reg_1a: 1,
            }
        );
        assert_eq!(
            digital_rate_config(125_000_000).unwrap(),
            DigitalRateConfig {
                effective_rate_hz: 125_000_000,
                div_lo: 0,
                div_hi: 0,
                reg_1a: 2,
            }
        );
        assert_eq!(
            digital_rate_config(10_000_000).unwrap(),
            DigitalRateConfig {
                effective_rate_hz: 10_000_000,
                div_lo: 10,
                div_hi: 0,
                reg_1a: 0,
            }
        );
        assert_eq!(
            digital_rate_config(10_000).unwrap(),
            DigitalRateConfig {
                effective_rate_hz: 10_000,
                div_lo: (10_000u16 & 0xFF) as u8,
                div_hi: (10_000u16 >> 8) as u8,
                reg_1a: 0,
            }
        );
        assert!(digital_rate_config(0).is_err());
        assert!(digital_rate_config(600_000_000).is_err());
    }

    #[test]
    fn stream_parser_unpacks_msb_first_words_across_arbitrary_splits() {
        // Two enabled channels: D2 and D11.
        // D2: bit 31 = 1 (sample 0), bit 0 = 1 (sample 31), all others 0 -> 0x8000_0001
        // D11: bit 30 = 1 (sample 1), bit 31 = 1 (sample 0) -> 0xC000_0000
        let mut raw = Vec::new();
        raw.extend_from_slice(&0x8000_0001u32.to_le_bytes());
        raw.extend_from_slice(&0xC000_0000u32.to_le_bytes());

        // Feed in ugly 3-byte chunks to verify residual framing works across USB splits.
        let mut parser = SaleaeStreamParser::new(&[11, 2]).unwrap();
        let mut out = Vec::new();
        let mut total = 0;
        for part in raw.chunks(3) {
            total += parser.expand_chunk(part, &mut out);
        }
        assert_eq!(total, 32);
        assert_eq!(out.len(), 64);

        let samples: Vec<u16> = out
            .chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect();
        assert_eq!(samples[0], (1 << 2) | (1 << 11));
        assert_eq!(samples[1], 1 << 11);
        for s in 2..31 {
            assert_eq!(samples[s], 0, "sample {s} should be 0");
        }
        assert_eq!(samples[31], 1 << 2);
    }

    #[test]
    fn capture_registers_set_digital_mask_and_voltage() {
        let rate = digital_rate_config(10_000_000).unwrap();
        let regs = build_digital_capture_registers(
            FpgaFamily::XilinxSpartan6,
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
            rate,
            3.3,
            false,
        )
        .unwrap();
        let find = |addr: u8| regs.iter().find(|&&(a, _)| a == addr).map(|&(_, v)| v);
        assert_eq!(find(0x06), Some(0xFF));
        assert_eq!(find(0x07), Some(0xFF));
        assert_eq!(find(0x08), Some(0x00));
        assert_eq!(find(0x09), Some(0x00));
        assert_eq!(find(0x0B), Some(10));
        assert_eq!(find(0x0E), Some(16));
        assert_eq!(find(0x12), Some(0x04));
        assert_eq!(find(0x13), Some(0x00));
        assert_eq!(find(0x14), Some(20));
        assert_eq!(find(0x1B), None);

        let lattice_regs = build_digital_capture_registers(
            FpgaFamily::LatticeEcp5,
            &[0, 1],
            rate,
            1.2,
            true,
        )
        .unwrap();
        let lfind = |addr: u8| lattice_regs.iter().find(|&&(a, _)| a == addr).map(|&(_, v)| v);
        assert_eq!(lfind(0x06), Some(0x03));
        assert_eq!(lfind(0x07), Some(0x00));
        assert_eq!(lfind(0x12), Some(0x01));
        assert_eq!(lfind(0x13), Some(0x01));
        assert_eq!(lfind(0x1B), Some(0x00));
    }

    #[test]
    fn fpga_config_wire_packets_fit_fx3_command_rx_dma_buffers() {
        let mut seed = 0x1234_5678u32;
        for (chunk_len, max_packet) in [
            (FPGA_CONFIG_CHUNK_USB2, 512usize),
            (FPGA_CONFIG_CHUNK_USB3, 1024usize),
        ] {
            let mut pkt = vec![0u8; chunk_len + 3];
            pkt[0] = CMD_WRITE_CONFIG_DATA;
            pkt[1] = (chunk_len & 0xFF) as u8;
            pkt[2] = (chunk_len >> 8) as u8;
            let wire = encode_tx_packet(&mut seed, &pkt, true);
            assert_eq!(wire.len(), max_packet);
        }
    }

    #[test]
    fn owns_matches_only_saleae_scheme() {
        assert!(owns("usb-saleae:21a9:1006:1:82"));
        assert!(!owns("usb-kingst:77a1:01a2:1:4"));
        assert!(!owns("usb:1a86:5237:1:4"));
        assert!(!owns("fake:sigpilot-demo"));
    }
}
