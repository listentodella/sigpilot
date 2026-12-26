#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{
    collections::HashMap,
    fs,
    path::Path,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine as _};
use parking_lot::Mutex;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use sigpilot_core::{
    build_pxview_pwm0_register_script, AnalyzerDecodeSettings, CaptureMetadata, CaptureProgress,
    CaptureSettings, CaptureTriggerMetadata, DecodedFrame, DecoderBackendKind,
    DemoAnalyzerSettings, DeviceInfo, DeviceRegistry, DiagnosticEvent, DiagnosticLevel,
    ExportFormat, FakeBackend, HardwareCaptureCapabilities, PwmConfiguration, PwmSettings,
    SaleaeNativeDecoder, SigrokDecoderCatalog, SigrokNativeDecoder, SparseCaptureData,
};
use sigpilot_graph::{
    AnalyzerFrameTableRequest, AnalyzerFrameTableWindow, CaptureMemoryUsage,
    DigitalPointMeasurement, GraphFrameRequest, GraphFrameResponse, GraphSession,
    NativeAnalyzerDecodeProgress, NearestDigitalTransition, SessionView, ViewIntent, ViewLimits,
};
use sigpilot_core::protocol_trigger::{validate_request as validate_protocol_trigger, ProtocolTriggerConfig};
use sigpilot_graph::protocol_trigger_capture::{ProtocolTriggerCapture, ProtocolTriggerReport};
use sigpilot_waveform::{
    DigitalRangeMeasurementRequest, DigitalRangeMeasurementStats, WaveformRequest, WaveformTile,
};
use std::sync::mpsc;
use tauri::{AppHandle, Emitter, Manager, State};

#[cfg(feature = "rusb-transport")]
use sigpilot_core::RusbBackend;

type CommandResult<T> = Result<T, String>;

fn encode_graph_frame_response(frame: GraphFrameResponse) -> CommandResult<tauri::ipc::Response> {
    encode_graph_frame_bytes(frame).map(tauri::ipc::Response::new)
}

fn encode_graph_frame_bytes(frame: GraphFrameResponse) -> CommandResult<Vec<u8>> {
    sigpilot_graph::transport::encode_graph_frame(frame).map_err(to_string)
}

#[derive(Default)]
struct DeviceInventory {
    devices: Vec<DeviceInfo>,
    capabilities: HashMap<String, HardwareCaptureCapabilities>,
}

#[derive(Clone)]
struct AppState {
    remote_events: Arc<sigpilot_remote::events::Events>,
    workbench: Arc<sigpilot_workbench::WorkbenchService>,
    mcp: Arc<tokio::sync::Mutex<Option<sigpilot_mcp::desktop::DesktopMcpServer>>>,
    cancel: Arc<AtomicBool>,
    active_capture: Arc<Mutex<Option<ActiveCapture>>>,
    inventory: Arc<Mutex<DeviceInventory>>,
    /// Hardware-agnostic device drivers. Every device-id lookup goes through this,
    /// so adding a vendor is a registration change rather than a command-layer change.
    devices: Arc<DeviceRegistry>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            workbench: Arc::default(),
            remote_events: Arc::default(),
            mcp: Arc::default(),
            cancel: Arc::default(),
            active_capture: Arc::default(),
            inventory: Arc::default(),
            devices: Arc::new(DeviceRegistry::with_builtin_drivers()),
        }
    }
}

impl AppState {
    fn list_devices(&self) -> Vec<DeviceInfo> {
        let active = self.active_capture.lock();
        let mut inventory = self.inventory.lock();
        if !active.as_ref().is_some_and(ActiveCapture::uses_hardware) {
            let devices = self.devices.list_devices();
            inventory.capabilities.retain(|id, _| devices.iter().any(|device| device.id == *id && device.ready));
            inventory.devices = devices;
        }
        inventory.devices.clone()
    }

    fn device_capabilities(&self, id: &str) -> CommandResult<HardwareCaptureCapabilities> {
        let active = self.active_capture.lock();
        let mut inventory = self.inventory.lock();
        if active.as_ref().is_some_and(ActiveCapture::uses_hardware) && id != FakeBackend::DEVICE_ID {
            return inventory.capabilities.get(id).cloned()
                .ok_or_else(|| "Refresh devices after the active capture finishes".to_string());
        }
        let capabilities = self.devices.capabilities(id)
            .map_err(|error| format!("device {id} is not currently connected ({error})"))?;
        inventory.capabilities.insert(id.to_string(), capabilities.clone());
        Ok(capabilities)
    }

    fn session(&self, session_id: &str) -> CommandResult<Arc<GraphSession>> {
        let session = self.workbench.session(session_id).map_err(to_string)?;
        self.workbench
            .set_gui_attached(session_id, true)
            .map_err(to_string)?;
        Ok(session.graph.clone())
    }

    fn existing_session(&self, session_id: &str) -> CommandResult<Arc<GraphSession>> {
        self.workbench
            .existing_session(session_id)
            .map(|s| s.graph.clone())
            .map_err(to_string)
    }

    /// Drop any cached device state, e.g. after a USB error invalidated the FPGA
    /// configuration. The owning driver decides what "cached" means.
    fn forget_prepared_device(&self, device_id: &str) {
        self.devices.invalidate(device_id);
    }
}

#[derive(Debug, Clone)]
struct ActiveCapture {
    device_id: String,
    session_id: String,
}

impl ActiveCapture {
    fn uses_hardware(&self) -> bool {
        self.device_id != FakeBackend::DEVICE_ID
    }
}

#[cfg(test)]
mod device_inventory_tests {
    use super::*;
    use sigpilot_core::{fake::FakeDriver, pxview_profile::generic_logic_capture_capabilities};

    #[test]
    fn hardware_capture_reuses_inventory_until_idle_scan() {
        let state = AppState {
            devices: Arc::new(DeviceRegistry::new(vec![Arc::new(FakeDriver::new())]).unwrap()),
            ..AppState::default()
        };
        let mut device = state.list_devices().remove(0);
        device.id = "usb:test".into();
        device.kind = sigpilot_core::DeviceKind::Usb;
        let capabilities = generic_logic_capture_capabilities(&device.id, "Test USB");
        state.inventory.lock().devices.push(device.clone());
        state.inventory.lock().capabilities.insert(device.id.clone(), capabilities.clone());
        *state.active_capture.lock() = Some(ActiveCapture {
            session_id: "remote-test".into(), device_id: device.id.clone(),
        });
        assert!(state.list_devices().contains(&device));
        assert_eq!(state.device_capabilities(&device.id).unwrap(), capabilities);
        assert!(state.device_capabilities("usb:unknown").is_err());
        *state.active_capture.lock() = None;
        assert!(!state.list_devices().contains(&device));
        assert!(!state.inventory.lock().capabilities.contains_key(&device.id));
    }
}

#[derive(Debug, Clone, Serialize)]
struct CaptureSummary {
    metadata: CaptureMetadata,
    bytes: usize,
    stream_interrupted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    protocol_trigger: Option<ProtocolTriggerReport>,
}

#[derive(Debug, Clone, Serialize)]
struct OpenCaptureResult {
    summary: CaptureSummary,
    saleae_session: Option<sigpilot_file::SaleaeSessionMetadata>,
}

fn sparse_capture_summary(capture: &SparseCaptureData) -> CaptureSummary {
    let bytes = capture
        .channels
        .iter()
        .map(|channel| channel.transitions.len().saturating_mul(8))
        .sum();
    CaptureSummary {
        metadata: capture.metadata.clone(),
        bytes,
        stream_interrupted: false,
        protocol_trigger: None,
    }
}

#[derive(Debug, Clone, Serialize)]
struct CaptureUpdatedEvent {
    session_id: String,
    summary: CaptureSummary,
}

#[derive(Debug, Clone, Serialize)]
struct CaptureMemoryUpdatedEvent {
    session_id: String,
    usage: CaptureMemoryUsage,
}

#[derive(Debug, Clone, Serialize)]
struct CaptureTriggeredEvent {
    session_id: String,
    trigger: CaptureTriggerMetadata,
}

#[derive(Debug, Clone, Deserialize)]
struct TrimCaptureRequest {
    trim_before_sample: Option<u64>,
    trim_after_sample: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
struct NearestDigitalTransitionRequest {
    channel: u8,
    sample: u64,
}

#[derive(Debug, Clone, Deserialize)]
struct DigitalPointMeasurementRequest {
    channel: u8,
    sample: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ScreenshotPathRequest {
    connected_device_name: Option<String>,
    previous_path: Option<String>,
    session_name: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WriteScreenshotRequest {
    data_base64: String,
    path: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WriteTextFileRequest {
    contents: String,
    path: String,
}

#[derive(Debug, Clone, Deserialize)]
struct AnalyzerDecodeBatchRequest {
    analyzer_id: String,
    backend: DecoderBackendKind,
    settings: AnalyzerDecodeSettings,
}

#[derive(Debug, Clone, Serialize)]
struct AnalyzerDecodeBatchResult {
    analyzer_id: String,
    frames: Vec<DecodedFrame>,
}

#[derive(Debug, Clone, Serialize)]
struct AnalyzerDecodeBatchSummaryResult {
    analyzer_id: String,
    frame_count: usize,
}

#[derive(Debug, Clone, Serialize)]
struct AnalyzerDecodeBackgroundProgressResult {
    analyzer_id: String,
    frame_count: usize,
    processed_edges: usize,
    total_edges: usize,
    progress: f64,
    complete: bool,
    cancelled: bool,
}

#[derive(Debug, Clone, Deserialize)]
struct AnalyzerDecodeFrameSliceRequest {
    backend: DecoderBackendKind,
    end: usize,
    settings: AnalyzerDecodeSettings,
    start: usize,
}

#[derive(Debug, Clone, Serialize)]
struct AnalyzerDecodeFrameSliceResult {
    frame_count: usize,
    frames: Vec<DecodedFrame>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct ExtensionTemplateRequest {
    author: String,
    description: String,
    name: String,
    path: String,
    #[serde(rename = "type")]
    extension_type: String,
}

#[derive(Debug, Clone, Serialize)]
struct ExtensionPackage {
    manifest: serde_json::Value,
    path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    readme: Option<String>,
}

#[tauri::command]
fn list_devices(state: State<'_, AppState>) -> CommandResult<Vec<DeviceInfo>> {
    Ok(state.list_devices())
}

#[tauri::command]
fn device_capabilities(
    state: State<'_, AppState>,
    device_id: String,
) -> CommandResult<HardwareCaptureCapabilities> {
    state.device_capabilities(&device_id)
}

/// Prepare any device, whichever driver owns it.
///
/// The owning driver owns the prepare cache, so "already prepared?" is answered
/// by whoever actually flashed the FPGA.
fn prepare_device_cached(
    state: &AppState,
    device_id: &str,
    sink: &mut dyn FnMut(DiagnosticEvent),
) -> sigpilot_core::Result<()> {
    let result = state.devices.prepare(device_id, sink);
    if result.is_err() {
        // A failed prepare must not leave a stale "already prepared" answer behind.
        state.devices.invalidate(device_id);
    }
    result
}

#[tauri::command]
async fn prepare_device(
    app: AppHandle,
    state: State<'_, AppState>,
    device_id: String,
) -> CommandResult<()> {
    let app_state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let active = app_state.active_capture.lock();
        if let Some(capture) = active.as_ref() {
            if capture.device_id == device_id {
                return Ok(());
            }
            return Err("Cannot prepare a device while capture is active".into());
        }
        let diagnostics_app = app.clone();
        let mut diagnostics = |event: DiagnosticEvent| {
            let _ = diagnostics_app.emit("usb_diagnostic", &event);
        };
        prepare_device_cached(&app_state, &device_id, &mut diagnostics).map_err(to_string)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn configure_pwm(
    app: AppHandle,
    state: State<'_, AppState>,
    device_id: String,
    settings: PwmSettings,
) -> CommandResult<PwmConfiguration> {
    if let Some(active) = state.active_capture.lock().clone() {
        return Err(format!(
            "cannot configure PWM0 while session {} is capturing from {}",
            active.session_id, active.device_id
        ));
    }
    if device_id == FakeBackend::DEVICE_ID {
        return build_pxview_pwm0_register_script(&settings)
            .map(|(configuration, _)| configuration)
            .map_err(to_string);
    }

    if sigpilot_core::saleae_logic_pro::owns(&device_id) {
        tracing::warn!(target: "sigpilot::device", device_id, "PWM requested for a Saleae Logic Pro device, which has no PWM output");
        return Err("PWM output is not supported on Saleae Logic Pro devices".to_string());
    }

    tracing::debug!(target: "sigpilot::device", device_id, frequency_hz = settings.frequency_hz, "configure_pwm");

    #[cfg(feature = "rusb-transport")]
    {
        if sigpilot_core::kingst_la2016::owns(&device_id) {
            return tauri::async_runtime::spawn_blocking(move || {
                let diagnostics_app = app.clone();
                let mut diagnostics = |event: DiagnosticEvent| {
                    let _ = diagnostics_app.emit("usb_diagnostic", &event);
                };
                sigpilot_core::kingst_la2016::configure_pwm(&device_id, &settings, &mut diagnostics)
                    .map_err(to_string)
            })
            .await
            .map_err(|error| error.to_string())?;
        }
        let app_state = state.inner().clone();
        return tauri::async_runtime::spawn_blocking(move || {
            let real = RusbBackend::default();
            let diagnostics_app = app.clone();
            let mut diagnostics = |event: DiagnosticEvent| {
                let _ = diagnostics_app.emit("usb_diagnostic", &event);
            };
            prepare_device_cached(&app_state, &device_id, &mut diagnostics).map_err(to_string)?;
            real.configure_pwm0_with_trace(&device_id, &settings, &mut diagnostics)
                .map_err(to_string)
        })
        .await
        .map_err(|error| error.to_string())?;
    }

    #[allow(unreachable_code)]
    Err("real USB backend is not enabled in this build".to_string())
}

/// Writes a line from the webview into the application log.
///
/// Without this the log file is backend-only, which makes a frontend problem
/// undiagnosable from it: an event that never arrived and a handler that decided
/// not to act leave exactly the same trace, which is none.
///
/// The target is the `webview` module rather than a free-standing one, so the
/// panel's per-module filter can quieten the frontend without touching the
/// backend.
/// One arm per module so each branch can carry a literal `target:`.
///
/// The macro needs the target at compile time, so a `format!`d string is not
/// usable here — hence the expansion rather than a loop.
macro_rules! dispatch_webview_log {
    ($level:ident, $module:expr, $message:expr) => {
        match $module {
            "main" => tracing::$level!(target: "sigpilot::main", "{}", $message),
            "device" => tracing::$level!(target: "sigpilot::device", "{}", $message),
            "capture" => tracing::$level!(target: "sigpilot::capture", "{}", $message),
            "transport" => tracing::$level!(target: "sigpilot::transport", "{}", $message),
            "decoders" => tracing::$level!(target: "sigpilot::decoders", "{}", $message),
            "graph" => tracing::$level!(target: "sigpilot::graph", "{}", $message),
            "rendering" => tracing::$level!(target: "sigpilot::rendering", "{}", $message),
            "measurements" => tracing::$level!(target: "sigpilot::measurements", "{}", $message),
            "extensions" => tracing::$level!(target: "sigpilot::extensions", "{}", $message),
            _ => tracing::$level!(target: "sigpilot::webview", "{}", $message),
        }
    };
}

#[tauri::command]
fn frontend_log(level: Option<String>, module: Option<String>, message: String) {
    // The webview is not one module: the waveform worker reports under
    // `rendering`. Without carrying the module across, its warnings would land
    // in the `webview` bucket and the panel's `rendering` level would control
    // nothing that reaches the file. An unknown name falls back rather than
    // failing a log call.
    let module = module.as_deref().unwrap_or("webview");
    match level.as_deref() {
        Some("warn") => dispatch_webview_log!(warn, module, message),
        Some("error") => dispatch_webview_log!(error, module, message),
        // The webview keeps `debug`/`trace` in its own buffer by default and
        // only forwards them for a module the user explicitly turned up. They
        // are honoured here rather than folded into `info`, because a record
        // that says `INFO` when the panel says the module is at `debug` is
        // exactly the kind of thing that makes a log untrustworthy.
        Some("debug") => dispatch_webview_log!(debug, module, message),
        Some("trace") => dispatch_webview_log!(trace, module, message),
        _ => dispatch_webview_log!(info, module, message),
    }
}

/// Change the backend log level while the app is running.
///
/// A user who hits a hardware bug cannot restart with `SIGPILOT_LOG=trace` set
/// without losing the state that reproduces it.
#[tauri::command]
fn set_log_level(level: String) -> CommandResult<String> {
    let Some(level) = logging::level_from_str(&level) else {
        return Err(format!("unknown log level `{level}`"));
    };
    logging::set_level(level);
    Ok(logging::level_to_str(logging::current_level()).to_string())
}

/// Change the default log level and the per-module levels together.
///
/// One call rather than one per module: the levels are read together by the
/// panel, and a filter swap that lands halfway through is a log that is briefly
/// shaped like neither of the two settings the user asked for.
#[tauri::command]
fn set_log_levels(
    default_level: String,
    modules: HashMap<String, String>,
) -> CommandResult<String> {
    let Some(default) = logging::level_from_str(&default_level) else {
        return Err(format!("unknown log level `{default_level}`"));
    };
    let mut levels = Vec::with_capacity(modules.len());
    for (module, level) in modules {
        if !logging::is_module(&module) {
            return Err(format!("unknown log module `{module}`"));
        }
        let Some(level) = logging::level_from_str(&level) else {
            return Err(format!("unknown log level `{level}` for module `{module}`"));
        };
        levels.push((module, level));
    }
    logging::set_levels(default, &levels);
    Ok(logging::level_to_str(logging::current_level()).to_string())
}

#[tauri::command]
fn log_level() -> String {
    logging::level_to_str(logging::current_level()).to_string()
}

/// Where the backend log files live and how much they currently take, so the
/// panel can state the cost instead of leaving the user to guess.
#[tauri::command]
fn log_status() -> logging::LogStatus {
    logging::status()
}

/// Stop writing to disk without stopping the app.
#[tauri::command]
fn set_log_paused(paused: bool) {
    logging::set_paused(paused);
}

#[tauri::command]
fn clear_logs() {
    logging::clear();
}

/// The diagnostics text, for the clipboard.
///
/// The frontend hands over its own log because the webview is the only place it
/// exists; everything else is read from disk here. This is the primary way a
/// user shares logs — pasting into an issue beats choosing a path, finding it
/// in a file manager and attaching it.
#[tauri::command]
fn read_diagnostics(frontend_log: String, max_bytes: Option<u64>) -> String {
    logging::diagnostics(
        &frontend_log,
        max_bytes.unwrap_or(logging::DIAGNOSTICS_BYTES),
    )
}

/// Write the diagnostics bundle the user chose a path for.
///
/// Kept alongside the clipboard route because attaching a file is still the
/// better move when the report goes somewhere that takes attachments.
#[tauri::command]
fn export_logs(path: String, frontend_log: String) -> CommandResult<()> {
    let path = PathBuf::from(&path);
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !matches!(extension.as_str(), "log" | "txt") {
        return Err("diagnostics must use a .log or .txt extension".to_string());
    }
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent).map_err(to_string)?;
    }
    fs::write(
        path,
        logging::diagnostics(&frontend_log, logging::DIAGNOSTICS_BYTES),
    )
    .map_err(to_string)
}

/// What `copy_log_files` put on the clipboard, so the UI can say what to expect.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CopiedLogFiles {
    /// Absolute path of the archive, which is also what is on the pasteboard.
    pub path: String,
    pub name: String,
    pub bytes: u64,
    /// `(name, bytes)` per log file inside it, newest first.
    pub files: Vec<(String, u64)>,
}

/// Where the bundle is staged before it goes on the pasteboard.
///
/// A fixed name in a per-app cache directory, not `temp_dir()`: pasting is not
/// instantaneous, and a name the OS may clean up underneath the user would make
/// the pasteboard point at nothing. Resolved from the environment for the same
/// reason [`logging`] resolves the log directory that way.
fn bundle_staging_path() -> PathBuf {
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|home| home.join("Library/Caches"))
        .unwrap_or_else(std::env::temp_dir);
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))
        .unwrap_or_else(std::env::temp_dir);

    let directory = base.join("SigPilot");
    let _ = fs::create_dir_all(&directory);
    directory.join("sigpilot-diagnostics.zip")
}

/// Put one archive of the retained logs on the clipboard.
///
/// The user asked for the file, not its contents: pasting hundreds of kilobytes
/// of log text into a chat window is unusable, whereas pasting the file lets
/// them attach it and lets the recipient open it properly. The clipboard plugin
/// only speaks text and images, so the pasteboard is written directly.
///
/// One archive rather than one clipboard item per file, because the retained
/// files are one per *launch*: five separate items meant five attachments from
/// five different runs, with the user left to work out which one matters.
#[cfg(target_os = "macos")]
#[tauri::command]
fn copy_log_files(frontend_log: String) -> CommandResult<CopiedLogFiles> {
    use objc2::runtime::ProtocolObject;
    use objc2_app_kit::{NSPasteboard, NSPasteboardWriting};
    use objc2_foundation::{NSArray, NSString, NSURL};

    if logging::retained_files().is_empty() {
        return Err("there are no log files to copy".to_string());
    }

    let path = bundle_staging_path();
    let files = logging::write_bundle(&path, &frontend_log).map_err(to_string)?;
    if files.is_empty() {
        return Err("there are no log files to copy".to_string());
    }

    // The URL has to stay alive across the write, so it is built first and
    // handed over as an owned reference.
    let url = ProtocolObject::<dyn NSPasteboardWriting>::from_retained(NSURL::fileURLWithPath(
        &NSString::from_str(&path.to_string_lossy()),
    ));

    let pasteboard = NSPasteboard::generalPasteboard();
    pasteboard.clearContents();
    if !pasteboard.writeObjects(&NSArray::from_retained_slice(&[url])) {
        return Err("the pasteboard rejected the log bundle".to_string());
    }

    Ok(CopiedLogFiles {
        name: path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        bytes: fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0),
        path: path.to_string_lossy().into_owned(),
        files,
    })
}

#[cfg(not(target_os = "macos"))]
#[tauri::command]
fn copy_log_files(frontend_log: String) -> CommandResult<CopiedLogFiles> {
    if logging::retained_files().is_empty() {
        return Err("there are no log files to copy".to_string());
    }
    let path = bundle_staging_path();
    let files = logging::write_bundle(&path, &frontend_log).map_err(to_string)?;
    if files.is_empty() {
        return Err("there are no log files to copy".to_string());
    }
    file_clipboard::copy_files(&path)?;
    Ok(CopiedLogFiles {
        name: path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        bytes: fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0),
        path: path.to_string_lossy().into_owned(),
        files,
    })
}

/// Publishes capture UI updates from a thread of its own.
///
/// The capture thread must never wait on the webview. `emit` serialises the
/// payload and hands it to the IPC channel, and when the webview is busy that
/// takes milliseconds; for those milliseconds no USB read is in flight, the
/// device's FIFO overflows and the stream stops. That is the same failure mode
/// as a buffer reallocation, and it fired thirty times a second from inside the
/// read loop.
#[derive(Clone)]
struct UiPublisher {
    sender: mpsc::SyncSender<UiMessage>,
}

enum UiMessage {
    Progress(CaptureProgress, CaptureMemoryUpdatedEvent),
    Updated(CaptureUpdatedEvent),
    Triggered(CaptureTriggeredEvent),
    Diagnostic(DiagnosticEvent),
}

impl UiMessage {
    fn emit(self, app: &AppHandle) {
        let events = app.state::<AppState>().remote_events.clone();
        match self {
            UiMessage::Progress(progress, memory) => {
                events.publish(serde_json::json!({"kind":"capture_progress","session_id":memory.session_id,"progress":progress,"usage":memory.usage}));
                let _ = app.emit("capture_progress", &progress);
                let _ = app.emit("capture_memory_updated", &memory);
            }
            UiMessage::Updated(event) => {
                events.publish(serde_json::json!({"kind":"capture_updated","update":event}));
                let _ = app.emit("capture_updated", &event);
            }
            UiMessage::Triggered(event) => {
                events.publish(serde_json::json!({"kind":"capture_triggered","session_id":event.session_id,"trigger":event.trigger}));
                let _ = app.emit("capture_triggered", &event);
            }
            UiMessage::Diagnostic(event) => {
                let _ = app.emit("usb_diagnostic", &event);
            }
        }
    }
}

impl UiPublisher {
    fn new(app: AppHandle) -> Self {
        // Capacity one, and `try_send` rather than `send`: a full queue drops the
        // incoming update instead of waiting for room. The queue drains within one
        // update interval, so the cost is showing a progress value one tick old —
        // not worth blocking a USB read for. The worker exits when the last
        // publisher handle goes away and the channel closes.
        let (sender, receiver) = mpsc::sync_channel::<UiMessage>(1);
        std::thread::Builder::new()
            .name("sigpilot-ui".to_string())
            .spawn(move || {
                while let Ok(message) = receiver.recv() {
                    message.emit(&app);
                }
            })
            .ok();
        Self { sender }
    }

    /// Hands over an update without waiting for the webview.
    fn send(&self, message: UiMessage) {
        let _ = self.sender.try_send(message);
    }
}

/// The watchdog is owned by this acquisition. Joining it before releasing the
/// active-capture guard prevents a delayed timeout from cancelling the next run.
struct ProtocolTriggerWatchdog {
    stop: Option<mpsc::Sender<()>>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl ProtocolTriggerWatchdog {
    fn start(
        controller: Arc<Mutex<Option<ProtocolTriggerCapture>>>,
        cancel: Arc<AtomicBool>,
    ) -> CommandResult<Self> {
        let (stop, receiver) = mpsc::channel();
        let worker = std::thread::Builder::new()
            .name("sigpilot-protocol-trigger".into())
            .spawn(move || loop {
                match receiver.recv_timeout(Duration::from_millis(50)) {
                    Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
                if cancel.load(Ordering::Acquire) {
                    break;
                }
                if controller.lock().as_mut().is_some_and(|trigger| trigger.tick()) {
                    cancel.store(true, Ordering::Release);
                    break;
                }
            })
            .map_err(|error| format!("Cannot start protocol trigger watchdog: {error}"))?;
        Ok(Self { stop: Some(stop), worker: Some(worker) })
    }
}

impl Drop for ProtocolTriggerWatchdog {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() { let _ = stop.send(()); }
        if let Some(worker) = self.worker.take() { let _ = worker.join(); }
    }
}

#[tauri::command]
async fn start_capture(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    settings: CaptureSettings,
    demo_analyzers: Option<Vec<DemoAnalyzerSettings>>,
    protocol_trigger: Option<ProtocolTriggerConfig>,
) -> CommandResult<CaptureSummary> {
    if let Some(config) = &protocol_trigger {
        validate_protocol_trigger(config, &settings)?;
    }
    // The entry log is what makes a failed capture explainable after the fact:
    // it records which device was asked for and with what configuration, so a
    // later error can be attributed to the request rather than guessed at.
    tracing::info!(
        target: "sigpilot::capture",
        session_id,
        device_id = %settings.device_id,
        sample_rate_hz = settings.sample_rate_hz,
        channel_count = settings.channel_count,
        enabled_channels = ?settings.enabled_channels,
        decode_cross = settings.decode_cross,
        duration_ms = settings.duration_ms,
        buffer_size_mb = settings.buffer_size_mb,
        threshold_volts = settings.threshold_volts,
        mode = ?settings.mode,
        trigger_enabled = settings.trigger_enabled,
        protocol_trigger_enabled = protocol_trigger.is_some(),
        "start_capture requested"
    );

    let graph = state.session(&session_id)?;
    {
        let mut active = state.active_capture.lock();
        if active.is_some() { return Err("Another capture is already running".into()); }
        *active = Some(ActiveCapture { device_id: settings.device_id.clone(), session_id: session_id.clone() });
        state.cancel.store(false, Ordering::Release);
    }
    if session_id.starts_with("mcp-") {
        let analyzers: Vec<_> = demo_analyzers
            .as_deref()
            .unwrap_or_default()
            .iter()
            .map(|analyzer| &analyzer.settings)
            .collect();
        let _ = app.emit(
            "mcp_capture_started",
            &serde_json::json!({
                "session_id": session_id, "settings": settings, "analyzers": analyzers,
            }),
        );
    }
    let cancel = state.cancel.clone();
    let active_capture = state.active_capture.clone();
    let app_state = state.inner().clone();

    let result = tauri::async_runtime::spawn_blocking(move || {
        struct CaptureGuard(Arc<Mutex<Option<ActiveCapture>>>);
        impl Drop for CaptureGuard { fn drop(&mut self) { *self.0.lock() = None; } }
        let _capture_guard = CaptureGuard(active_capture.clone());
        let buffer_bytes = settings.buffer_size_mb.saturating_mul(1024 * 1024);
        let has_protocol_trigger = protocol_trigger.is_some();
        let protocol_controller = Arc::new(Mutex::new(protocol_trigger.map(ProtocolTriggerCapture::new)));
        let watchdog = if has_protocol_trigger {
            Some(ProtocolTriggerWatchdog::start(protocol_controller.clone(), cancel.clone())?)
        } else { None };
        let buffer_limit = Arc::new(AtomicBool::new(false));
        let progress_buffer_limit = buffer_limit.clone();
        // Stream mode on Kingst and Saleae reports bytes_expected == bytes_read
        // for every live update; only the memory budget identifies a capacity stop.
        let progress_has_sample_limit = !(sigpilot_core::kingst_la2016::owns(&settings.device_id)
            && matches!(settings.mode, sigpilot_core::CaptureMode::Stream))
            && !(sigpilot_core::saleae_logic_pro::owns(&settings.device_id)
                && matches!(settings.mode, sigpilot_core::CaptureMode::Stream));
        let publisher = UiPublisher::new(app.clone());
        let progress_app = publisher.clone();
        let progress_graph = graph.clone();
        let progress_session_id = session_id.clone();
        let progress_cancel = cancel.clone();
        let mut last_progress_emit = Instant::now()
            .checked_sub(Duration::from_secs(1))
            .unwrap_or_else(Instant::now);
        let mut progress = |event: CaptureProgress| {
            if progress_has_sample_limit && event.bytes_expected > 0 && event.bytes_read >= event.bytes_expected {
                progress_buffer_limit.store(true, Ordering::Release);
            }
            let usage =
                progress_graph.capture_memory_usage(buffer_bytes, Some(event.sample_memory_bytes));
            if usage.total_bytes >= buffer_bytes {
                progress_buffer_limit.store(true, Ordering::Release);
                // The only thing that stops a capture from this side, so record
                // the numbers when it fires: "it stopped early" is otherwise
                // impossible to tell from "the device went quiet".
                tracing::info!(
                    target: "sigpilot::capture",
                    samples_read = event.samples_read,
                    sample_memory_bytes = event.sample_memory_bytes,
                    total_bytes = usage.total_bytes,
                    buffer_bytes,
                    "capture buffer limit reached; stopping"
                );
                progress_cancel.store(true, Ordering::Release);
            }
            // Capture values are informational UI state. Publishing every USB
            // transfer couples React work to hardware throughput, so keep this
            // at Logic 2's 5 Hz status cadence while enforcing memory limits on
            // every callback above.
            if last_progress_emit.elapsed() < Duration::from_millis(200) {
                return;
            }
            last_progress_emit = Instant::now();
            progress_app.send(UiMessage::Progress(
                event,
                CaptureMemoryUpdatedEvent {
                    session_id: progress_session_id.clone(),
                    usage,
                },
            ));
        };
        let diagnostics_app = publisher.clone();
        let mut stream_interrupted = false;
        let mut diagnostics = |event: DiagnosticEvent| {
            stream_interrupted |= event.phase == sigpilot_core::kingst_la2016::STREAM_STALLED_PHASE;
            diagnostics_app.send(UiMessage::Diagnostic(event));
        };
        let graph_error = Arc::new(Mutex::new(None::<String>));
        // Cross-lane packing is a PXLogic wire format, and `decode_cross`
        // defaults to true in the client, so gating on it alone routes every
        // Kingst capture down the packed path. That path expects
        // `append_cross_lanes`, which the Kingst driver never produces, so the
        // graph received nothing while the capture ran — no live waveform — and
        // only got the samples when `finish_capture` replaced the capture.
        let use_packed_graph = settings.device_id != FakeBackend::DEVICE_ID
            && !sigpilot_core::kingst_la2016::owns(&settings.device_id)
            && !sigpilot_core::saleae_logic_pro::owns(&settings.device_id)
            && settings.decode_cross;
        let started_graph = graph.clone();
        let started_error = graph_error.clone();
        let started_controller = protocol_controller.clone();
        let started_cancel = cancel.clone();
        let mut started = move |metadata: &CaptureMetadata| {
            if let Some(controller) = started_controller.lock().as_mut() {
                if let Err(error) = controller.start(metadata) {
                    *started_error.lock() = Some(error);
                    started_cancel.store(true, Ordering::Release);
                    return;
                }
            }
            if let Err(error) = started_graph.begin_capture(metadata.clone()) {
                *started_error.lock() = Some(error.to_string());
                started_cancel.store(true, Ordering::Release);
            }
        };
        let samples_graph = graph.clone();
        let samples_error = graph_error.clone();
        let update_app = publisher.clone();
        let update_session_id = session_id.clone();
        let samples_controller = protocol_controller.clone();
        let samples_cancel = cancel.clone();
        let protocol_app = publisher.clone();
        let protocol_session_id = session_id.clone();
        let mut last_update = Instant::now()
            .checked_sub(Duration::from_secs(1))
            .unwrap_or_else(Instant::now);
        let mut samples = move |chunk: &[u8]| {
            if samples_error.lock().is_some() {
                return;
            }
            if !use_packed_graph {
                if let Err(error) = samples_graph.append_samples(chunk) {
                    *samples_error.lock() = Some(error.to_string());
                    samples_cancel.store(true, Ordering::Release);
                    return;
                }
            }
            if has_protocol_trigger {
                let mut controller = samples_controller.lock();
                if let Some(controller) = controller.as_mut() {
                    match controller.feed(chunk) {
                        Ok(Some(trigger)) => {
                            if let Err(error) = samples_graph.set_trigger(trigger.clone()) {
                                *samples_error.lock() = Some(error.to_string());
                                samples_cancel.store(true, Ordering::Release);
                                return;
                            }
                            protocol_app.send(UiMessage::Triggered(CaptureTriggeredEvent {
                                session_id: protocol_session_id.clone(), trigger,
                            }));
                        }
                        Ok(None) => {}
                        Err(error) => {
                            *samples_error.lock() = Some(error);
                            samples_cancel.store(true, Ordering::Release);
                            return;
                        }
                    }
                    if controller.should_stop() { samples_cancel.store(true, Ordering::Release); }
                }
            }
            let metadata = samples_graph.metadata();
            if last_update.elapsed() < Duration::from_millis(50) {
                return;
            }
            last_update = Instant::now();
            if let Some(metadata) = metadata {
                // The viewport is clamped to the count the client is told, so a
                // waveform that stops growing on screen while the capture
                // continues means this number is wrong. Record it rather than
                // guessing which layer lost it.
                tracing::debug!(
                    target: "sigpilot::capture",
                    sample_count = metadata.sample_count,
                    graph_sample_count = samples_graph.sample_count(),
                    "capture_updated"
                );
                let summary = CaptureSummary {
                    bytes: usize::try_from(metadata.sample_count)
                        .unwrap_or(usize::MAX)
                        .saturating_mul(usize::from(metadata.unitsize)),
                    metadata,
                    stream_interrupted: false,
                    protocol_trigger: None,
                };
                update_app.send(UiMessage::Updated(CaptureUpdatedEvent {
                    session_id: update_session_id.clone(),
                    summary,
                }));
            }
        };
        let cross_graph = graph.clone();
        let cross_error = graph_error.clone();
        let mut cross_lanes = move |enabled_channels: &[u8], chunk: &[u8]| {
            if cross_error.lock().is_some() {
                return;
            }
            if let Err(error) = cross_graph.append_cross_lanes(enabled_channels, chunk, false) {
                *cross_error.lock() = Some(error.to_string());
            }
        };
        let trigger_graph = graph.clone();
        let trigger_error = graph_error.clone();
        let trigger_app = app.clone();
        let trigger_session_id = session_id.clone();
        let mut triggered = move |trigger: &CaptureTriggerMetadata| {
            if let Err(error) = trigger_graph.set_trigger(trigger.clone()) {
                *trigger_error.lock() = Some(error.to_string());
                return;
            }
            let _ = trigger_app.emit(
                "capture_triggered",
                &CaptureTriggeredEvent {
                    session_id: trigger_session_id.clone(),
                    trigger: trigger.clone(),
                },
            );
        };

        // TODO(capture-path): this branch is the last place the command layer still
        // knows which driver it is talking to. Enumeration, capability resolution and
        // `prepare` all go through `DeviceRegistry` now; capture does not, because the
        // demo source (`capture_streaming_with_analyzers`) and real hardware
        // (`capture_with_trace_streaming`) have genuinely different entry points.
        // Unifying them means moving capture onto `DeviceDriver` with a shared
        // `CaptureSink`, which touches the hot path and is deferred.
        let route = if settings.device_id == FakeBackend::DEVICE_ID {
            "demo"
        } else if sigpilot_core::kingst_la2016::owns(&settings.device_id) {
            "kingst"
        } else if sigpilot_core::saleae_logic_pro::owns(&settings.device_id) {
            "saleae"
        } else {
            "pxlogic"
        };
        tracing::debug!(target: "sigpilot::device", route, device_id = %settings.device_id, "capture route selected");

        let capture = if settings.device_id == FakeBackend::DEVICE_ID {
            FakeBackend::default().capture_streaming_with_analyzers(
                &settings,
                demo_analyzers.as_deref().unwrap_or_default(),
                &cancel,
                &mut progress,
                &mut started,
                &mut samples,
            )
        } else if sigpilot_core::kingst_la2016::owns(&settings.device_id) {
            // Stream mode feeds the common sample callback; Buffer mode
            // acquires into on-device SDRAM with optional FPGA hardware trigger.
            #[cfg(feature = "rusb-transport")]
            {
                sigpilot_core::kingst_la2016::capture_with_trigger(
                    &settings.device_id,
                    &settings,
                    &cancel,
                    &mut started,
                    &mut samples,
                    &mut triggered,
                    &mut diagnostics,
                    &mut progress,
                )
            }
            #[cfg(not(feature = "rusb-transport"))]
            {
                Err(sigpilot_core::CoreError::UnsupportedDevice)
            }
        } else if sigpilot_core::saleae_logic_pro::owns(&settings.device_id) {
            #[cfg(feature = "rusb-transport")]
            {
                sigpilot_core::saleae_logic_pro::capture(
                    &settings.device_id,
                    &settings,
                    &cancel,
                    &mut started,
                    &mut samples,
                    &mut diagnostics,
                    &mut progress,
                )
            }
            #[cfg(not(feature = "rusb-transport"))]
            {
                Err(sigpilot_core::CoreError::UnsupportedDevice)
            }
        } else {
            #[cfg(feature = "rusb-transport")]
            {
                let real = RusbBackend::default();
                diagnostics(DiagnosticEvent {
                    phase: "prepare".to_string(),
                    level: DiagnosticLevel::Info,
                    message: "auto prepare before capture".to_string(),
                });
                match prepare_device_cached(&app_state, &settings.device_id, &mut diagnostics)
                {
                    Ok(()) => real.capture_with_trace_streaming(
                        &settings,
                        &cancel,
                        &mut progress,
                        &mut diagnostics,
                        &mut started,
                        &mut samples,
                        &mut cross_lanes,
                        &mut triggered,
                    ),
                    Err(error) => Err(error),
                }
            }
            #[cfg(not(feature = "rusb-transport"))]
            {
                Err(sigpilot_core::CoreError::UnsupportedDevice)
            }
        };

        drop(watchdog);
        // Preserve the protocol timeout result instead of presenting it as a
        // driver failure; genuine USB errors still follow the error path.
        let capture = match capture {
            Err(sigpilot_core::CoreError::Cancelled) => protocol_controller
                .lock()
                .as_ref()
                .and_then(ProtocolTriggerCapture::empty_capture_if_timed_out)
                .ok_or(sigpilot_core::CoreError::Cancelled),
            other => other,
        };
        match capture {
            Ok(capture) => {
                tracing::info!(
                    target: "sigpilot::capture",
                    source_device = %capture.metadata.source_device,
                    sample_count = capture.metadata.sample_count,
                    channel_count = capture.metadata.channel_count,
                    unitsize = capture.metadata.unitsize,
                    sample_rate_hz = capture.metadata.sample_rate_hz,
                    bytes = capture.samples.len(),
                    "capture finished"
                );
                if let Some(error) = graph_error.lock().take() {
                    return Err(error);
                }
                let summary = if let Some(controller) = protocol_controller.lock().as_mut() {
                    let (metadata, bytes, report) = controller.finish(
                        &graph, capture, buffer_limit.load(Ordering::Acquire),
                    )?;
                    tracing::info!(target: "sigpilot::capture", ?report, "protocol trigger capture finished");
                    CaptureSummary {
                        metadata,
                        bytes,
                        stream_interrupted,
                        protocol_trigger: Some(report),
                    }
                } else {
                    let summary = CaptureSummary {
                        metadata: capture.metadata.clone(),
                        bytes: capture.samples.len(),
                        stream_interrupted,
                        protocol_trigger: None,
                    };
                    graph.finish_capture(capture).map_err(to_string)?;
                    summary
                };
                let _ = app.emit(
                    "capture_memory_updated",
                    &CaptureMemoryUpdatedEvent {
                        session_id: session_id.clone(),
                        usage: graph.capture_memory_usage(buffer_bytes, None),
                    },
                );
                let _ = app.emit("capture_completed", &summary);
                app_state.remote_events.publish(serde_json::json!({"kind":"capture_finished","session_id":session_id}));
                Ok(summary)
            }
            Err(sigpilot_core::CoreError::Cancelled) if cancel.load(Ordering::Acquire) => {
                if let Some(error) = graph_error.lock().take() {
                    return Err(error);
                }
                Err("capture_stopped_empty".to_string())
            }
            Err(error) => {
                #[cfg(feature = "rusb-transport")]
                if settings.device_id != FakeBackend::DEVICE_ID
                    && matches!(error, sigpilot_core::CoreError::Usb(_))
                {
                    app_state.forget_prepared_device(&settings.device_id);
                }
                let message = error.to_string();
                tracing::error!(
                    target: "sigpilot::capture",
                    device_id = %settings.device_id,
                    error = %message,
                    "capture failed"
                );
                let _ = app.emit(
                    "usb_diagnostic",
                    &DiagnosticEvent {
                        phase: "error".to_string(),
                        level: DiagnosticLevel::Error,
                        message: message.clone(),
                    },
                );
                let _ = app.emit("capture_failed", &message);
                Err(message)
            }
        }
    })
    .await
    .map_err(|error| error.to_string())?;

    result
}

#[tauri::command]
fn cancel_capture(app: AppHandle, state: State<'_, AppState>) -> CommandResult<()> {
    state.cancel.store(true, Ordering::Release);
    let active_capture = state.active_capture.lock().clone();
    if let Some(active_capture) = active_capture {
        let _ = app.emit(
            "usb_diagnostic",
            &DiagnosticEvent {
                phase: "capture".to_string(),
                level: DiagnosticLevel::Info,
                message: format!(
                    "stop requested for {} on {}; cancelling the active USB read",
                    active_capture.session_id, active_capture.device_id
                ),
            },
        );
    }

    Ok(())
}

#[tauri::command]
fn open_capture(
    session_id: String,
    path: String,
    state: State<'_, AppState>,
) -> CommandResult<OpenCaptureResult> {
    let source_path = PathBuf::from(&path);
    let extension = source_path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase());
    if matches!(extension.as_deref(), Some("pxl")) {
        let project = sigpilot_file::open_pxl(source_path).map_err(to_string)?;
        let summary = match project.capture {
            sigpilot_file::PxlogicProjectCapture::Packed(capture) => {
                let summary = CaptureSummary {
                    metadata: capture.metadata.clone(),
                    bytes: capture.samples.len(),
                    stream_interrupted: false,
                    protocol_trigger: None,
                };
                state
                    .session(&session_id)?
                    .replace_capture(capture)
                    .map_err(to_string)?;
                summary
            }
            sigpilot_file::PxlogicProjectCapture::Sparse(capture) => {
                let summary = sparse_capture_summary(&capture);
                state
                    .session(&session_id)?
                    .replace_sparse_capture(capture)
                    .map_err(to_string)?;
                summary
            }
        };
        state
            .workbench
            .restore_annotations(&session_id, &project.session)
            .map_err(to_string)?;
        state.remote_events.publish(serde_json::json!({"kind":"capture_imported","session_id":session_id}));
        return Ok(OpenCaptureResult {
            summary,
            saleae_session: Some(project.session),
        });
    }

    if matches!(extension.as_deref(), Some("sigcap" | "sal" | "sr" | "vcd")) {
        let loaded = match extension.as_deref() {
            Some("sigcap") => sigpilot_file::open_sigcap(source_path).map_err(to_string)?,
            Some("sal") => sigpilot_file::open_sal(source_path).map_err(to_string)?,
            Some("sr") => sigpilot_file::open_sr(source_path).map_err(to_string)?,
            Some("vcd") => sigpilot_file::open_vcd(source_path).map_err(to_string)?,
            _ => unreachable!(),
        };
        let summary = sparse_capture_summary(&loaded.capture);
        state
            .session(&session_id)?
            .replace_sparse_capture(loaded.capture)
            .map_err(to_string)?;
        state
            .workbench
            .restore_annotations(&session_id, &loaded.session)
            .map_err(to_string)?;
        state.remote_events.publish(serde_json::json!({"kind":"capture_imported","session_id":session_id}));
        return Ok(OpenCaptureResult {
            summary,
            saleae_session: Some(loaded.session),
        });
    }

    let capture = sigpilot_file::open_pxcap(source_path).map_err(to_string)?;
    let summary = CaptureSummary {
        metadata: capture.metadata.clone(),
        bytes: capture.samples.len(),
        stream_interrupted: false,
        protocol_trigger: None,
    };
    state
        .session(&session_id)?
        .replace_capture(capture)
        .map_err(to_string)?;
    state.remote_events.publish(serde_json::json!({"kind":"capture_imported","session_id":session_id}));
    Ok(OpenCaptureResult {
        summary,
        saleae_session: None,
    })
}

#[tauri::command]
fn save_capture(
    session_id: String,
    path: String,
    saleae_session: Option<sigpilot_file::SaleaeSessionMetadata>,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    let session = state.existing_session(&session_id)?;
    let path = PathBuf::from(path);
    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase());
    match extension.as_deref() {
        Some("pxl") => state.workbench.save_project(
            &session_id,
            &path,
            saleae_session.unwrap_or_default(),
        ),
        Some("sigcap") => {
            let metadata = saleae_session.unwrap_or_default();
            if let Some(sparse) = session.sparse_capture() {
                sigpilot_file::save_sigcap(&path, &sparse, &metadata).map_err(to_string)
            } else if let Some(packed) = session.capture() {
                sigpilot_file::save_sigcap_from_packed(&path, &packed, &metadata).map_err(to_string)
            } else {
                Err("no capture is loaded".to_string())
            }
        }
        Some("sal") => {
            let metadata = saleae_session.unwrap_or_default();
            if let Some(sparse) = session.sparse_capture() {
                sigpilot_file::export_sal(&path, &sparse, &metadata).map_err(to_string)
            } else if let Some(packed) = session.capture() {
                let sparse = sigpilot_file::capture_to_sparse(&packed).map_err(to_string)?;
                sigpilot_file::export_sal(&path, &sparse, &metadata).map_err(to_string)
            } else {
                Err("no capture is loaded".to_string())
            }
        }
        _ => {
            let capture = session
                .capture()
                .ok_or_else(|| "this save format requires a packed capture".to_string())?;
            sigpilot_file::save_pxcap(path, &capture).map_err(to_string)
        }
    }
}

#[derive(Serialize)]
struct CaptureConvertResult {
    input_path: String,
    output_path: String,
    output_format: String,
    sample_rate_hz: u64,
    sample_count: u64,
    channel_count: usize,
    total_transitions: usize,
    output_bytes: u64,
}

#[tauri::command]
fn convert_capture_file(
    input_path: String,
    output_path: String,
) -> CommandResult<CaptureConvertResult> {
    let input = PathBuf::from(&input_path);
    let output = PathBuf::from(&output_path);
    let output_format = output
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .ok_or_else(|| "Output path must end with .sigcap, .sal, .sr, or .vcd".to_string())?;
    if !matches!(output_format.as_str(), "sigcap" | "sal" | "sr" | "vcd") {
        return Err(format!(
            "Unsupported target format '.{output_format}'; expected .sigcap, .sal, .sr, or .vcd"
        ));
    }

    let loaded = sigpilot_file::open_any_capture(&input).map_err(to_string)?;
    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent).map_err(to_string)?;
    }

    match output_format.as_str() {
        "sigcap" => sigpilot_file::save_sigcap(&output, &loaded.capture, &loaded.session)
            .map_err(to_string)?,
        "sal" => sigpilot_file::export_sal(&output, &loaded.capture, &loaded.session)
            .map_err(to_string)?,
        "sr" => sigpilot_file::export_sr_sparse(&output, &loaded.capture).map_err(to_string)?,
        "vcd" => sigpilot_file::export_vcd_sparse(&output, &loaded.capture).map_err(to_string)?,
        _ => unreachable!(),
    }

    let output_bytes = std::fs::metadata(&output).map_err(to_string)?.len();
    let total_transitions = loaded
        .capture
        .channels
        .iter()
        .map(|channel| channel.transitions.len())
        .sum();
    Ok(CaptureConvertResult {
        input_path,
        output_path,
        output_format,
        sample_rate_hz: loaded.capture.metadata.sample_rate_hz,
        sample_count: loaded.capture.metadata.sample_count,
        channel_count: loaded.capture.metadata.enabled_channels.len(),
        total_transitions,
        output_bytes,
    })
}

#[tauri::command]
fn export_capture(
    session_id: String,
    path: String,
    format: ExportFormat,
    state: State<'_, AppState>,
) -> CommandResult<()> {
    let session = state.existing_session(&session_id)?;
    let path = PathBuf::from(path);
    if let Some(capture) = session.capture() {
        return match format {
            ExportFormat::Pxcap => sigpilot_file::save_pxcap(path, &capture),
            ExportFormat::Sr => sigpilot_file::export_sr(path, &capture),
            ExportFormat::Vcd => sigpilot_file::export_vcd(path, &capture),
        }
        .map_err(to_string);
    }
    if let Some(sparse) = session.sparse_capture() {
        return match format {
            ExportFormat::Pxcap => {
                Err("this export format requires a packed capture".to_string())
            }
            ExportFormat::Sr => sigpilot_file::export_sr_sparse(path, &sparse).map_err(to_string),
            ExportFormat::Vcd => sigpilot_file::export_vcd_sparse(path, &sparse).map_err(to_string),
        };
    }
    Err("no capture is loaded".to_string())
}

#[tauri::command]
async fn trim_capture(
    session_id: String,
    request: TrimCaptureRequest,
    state: State<'_, AppState>,
) -> CommandResult<CaptureSummary> {
    let session = state.existing_session(&session_id)?;
    let total_samples = session.sample_count();
    if total_samples == 0 {
        return Err("capture is empty".to_string());
    }

    let start = request.trim_before_sample.unwrap_or(0).min(total_samples);
    let end = request
        .trim_after_sample
        .unwrap_or(total_samples)
        .min(total_samples);
    if end <= start {
        return Err("delete data interval would remove the entire capture".to_string());
    }
    let workbench = state.workbench.clone();
    let events = state.remote_events.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (metadata, bytes) = workbench
            .trim_capture(&session_id, start, end)
            .map_err(to_string)?;
        events.publish(serde_json::json!({"kind":"capture_changed","session_id":session_id}));
        Ok(CaptureSummary {
            metadata,
            bytes,
            stream_interrupted: false,
            protocol_trigger: None,
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedScreenshotPath {
    basename_without_index: String,
    dirname: PathBuf,
    extension: String,
    index: Option<u64>,
}

fn screenshot_numeric_index(basename: &str) -> Option<(usize, usize, u64)> {
    let bytes = basename.as_bytes();
    for start in 0..bytes.len() {
        if bytes[start] != b'_' {
            continue;
        }
        let mut end = start + 1;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
        if end > start + 1 {
            let index = basename[start + 1..end].parse().ok()?;
            return Some((start, end, index));
        }
    }
    None
}

fn parse_screenshot_path(path: &Path) -> ParsedScreenshotPath {
    let dirname = path.parent().unwrap_or_else(|| Path::new("")).to_path_buf();
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| format!(".{extension}"))
        .unwrap_or_default();
    let basename = path
        .file_stem()
        .and_then(|basename| basename.to_str())
        .unwrap_or_default()
        .to_string();
    let (basename_without_index, index) = match screenshot_numeric_index(&basename) {
        Some((start, end, index)) => {
            let mut without_index = basename;
            without_index.replace_range(start..end, "");
            (without_index, Some(index))
        }
        None => (basename, None),
    };
    ParsedScreenshotPath {
        basename_without_index,
        dirname,
        extension,
        index,
    }
}

fn increment_screenshot_path(path: &Path) -> PathBuf {
    let parsed = parse_screenshot_path(path);
    let next_index = parsed.index.map_or(2, |index| index + 1);
    parsed.dirname.join(format!(
        "{}_{}{}",
        parsed.basename_without_index, next_index, parsed.extension
    ))
}

fn is_default_session_name(name: &str) -> bool {
    name.strip_prefix("Session ").is_some_and(|suffix| {
        !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit())
    })
}

fn next_screenshot_path_with_exists(
    home_dir: &Path,
    request: &ScreenshotPathRequest,
    path_exists: impl Fn(&Path) -> bool,
) -> PathBuf {
    let parsed_previous = request
        .previous_path
        .as_deref()
        .map(Path::new)
        .map(parse_screenshot_path);
    let extension = parsed_previous
        .as_ref()
        .map(|parsed| parsed.extension.as_str())
        .filter(|extension| !extension.is_empty())
        .unwrap_or(".png");
    let derived_basename = match request.session_name.as_deref() {
        Some(session_name) if !is_default_session_name(session_name) => session_name,
        _ => request
            .connected_device_name
            .as_deref()
            .unwrap_or("Logic 2"),
    };
    let derived_path = home_dir.join(format!("{derived_basename}{extension}"));

    let next_path = match (&request.previous_path, &parsed_previous) {
        (Some(previous_path), Some(previous)) => {
            let previous_was_derived = is_default_session_name(&previous.basename_without_index)
                || request.connected_device_name.as_deref()
                    == Some(previous.basename_without_index.as_str())
                || previous.basename_without_index == "Logic 2";
            if previous_was_derived {
                let derived = parse_screenshot_path(&derived_path);
                if previous.basename_without_index == derived.basename_without_index {
                    PathBuf::from(previous_path)
                } else {
                    derived_path
                }
            } else {
                PathBuf::from(previous_path)
            }
        }
        _ => derived_path,
    };

    if path_exists(&next_path) {
        increment_screenshot_path(&next_path)
    } else {
        next_path
    }
}

#[tauri::command]
fn next_screenshot_path(app: AppHandle, request: ScreenshotPathRequest) -> CommandResult<String> {
    let home_dir = app.path().home_dir().map_err(to_string)?;
    Ok(
        next_screenshot_path_with_exists(&home_dir, &request, Path::exists)
            .to_string_lossy()
            .to_string(),
    )
}

#[tauri::command]
fn write_screenshot_file(request: WriteScreenshotRequest) -> CommandResult<()> {
    let path = PathBuf::from(&request.path);
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !matches!(extension.as_str(), "png" | "jpg" | "jpeg") {
        return Err("screenshots must use a .png, .jpg, or .jpeg extension".to_string());
    }
    let encoded = request
        .data_base64
        .split_once(',')
        .map_or(request.data_base64.as_str(), |(_, data)| data);
    let bytes = BASE64_STANDARD.decode(encoded).map_err(to_string)?;
    if bytes.is_empty() {
        return Err("screenshot image is empty".to_string());
    }
    fs::write(path, bytes).map_err(to_string)
}

#[tauri::command]
fn write_text_file(request: WriteTextFileRequest) -> CommandResult<()> {
    let path = PathBuf::from(&request.path);
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !matches!(extension.as_str(), "csv" | "txt") {
        return Err("analyzer exports must use a .csv or .txt extension".to_string());
    }
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent).map_err(to_string)?;
    }
    fs::write(path, request.contents).map_err(to_string)
}

#[cfg(target_os = "macos")]
#[tauri::command]
async fn capture_screenshot_png(app: AppHandle) -> CommandResult<String> {
    use block2::RcBlock;
    use objc2::runtime::AnyObject;
    use objc2_app_kit::{
        NSBitmapImageFileType, NSBitmapImageRep, NSBitmapImageRepPropertyKey, NSImage,
    };
    use objc2_foundation::{NSDictionary, NSError};
    use objc2_web_kit::WKWebView;

    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "main webview is unavailable".to_string())?;
    let (sender, receiver) = std::sync::mpsc::sync_channel::<CommandResult<String>>(1);
    window
        .with_webview(move |webview| unsafe {
            let view: &WKWebView = &*webview.inner().cast();
            let completion = RcBlock::new(move |image: *mut NSImage, error: *mut NSError| {
                let result = if !error.is_null() {
                    Err("WKWebView screenshot failed".to_string())
                } else if image.is_null() {
                    Err("WKWebView returned an empty screenshot".to_string())
                } else {
                    let image = &*image;
                    image
                        .TIFFRepresentation()
                        .ok_or_else(|| "screenshot TIFF encoding failed".to_string())
                        .and_then(|tiff| {
                            NSBitmapImageRep::imageRepWithData(&tiff)
                                .ok_or_else(|| "screenshot bitmap conversion failed".to_string())
                        })
                        .and_then(|bitmap| {
                            let properties =
                                NSDictionary::<NSBitmapImageRepPropertyKey, AnyObject>::new();
                            bitmap
                                .representationUsingType_properties(
                                    NSBitmapImageFileType::PNG,
                                    &properties,
                                )
                                .ok_or_else(|| "screenshot PNG encoding failed".to_string())
                        })
                        .map(|png| BASE64_STANDARD.encode(png.to_vec()))
                };
                let _ = sender.send(result);
            });
            view.takeSnapshotWithConfiguration_completionHandler(None, &completion);
        })
        .map_err(to_string)?;

    tauri::async_runtime::spawn_blocking(move || {
        receiver
            .recv_timeout(Duration::from_secs(10))
            .map_err(|_| "WKWebView screenshot timed out".to_string())?
    })
    .await
    .map_err(to_string)?
}

#[cfg(not(target_os = "macos"))]
#[tauri::command]
async fn capture_screenshot_png(_app: AppHandle) -> CommandResult<String> {
    Err("native screenshots are not supported on this platform".to_string())
}

#[cfg(test)]
mod screenshot_tests {
    use super::*;

    // Rust names test threads after the test path ("screenshot_tests::…").
    // ':' and path separators are illegal in Windows path components, so the
    // raw name cannot be embedded in a temp file name on that platform.
    fn temp_file_tag() -> String {
        std::thread::current()
            .name()
            .unwrap_or("test")
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '-'
                }
            })
            .collect()
    }

    fn request(
        previous_path: Option<&str>,
        session_name: Option<&str>,
        connected_device_name: Option<&str>,
    ) -> ScreenshotPathRequest {
        ScreenshotPathRequest {
            connected_device_name: connected_device_name.map(str::to_string),
            previous_path: previous_path.map(str::to_string),
            session_name: session_name.map(str::to_string),
        }
    }

    #[test]
    fn screenshot_path_matches_logic_derived_name_rules() {
        let home = Path::new("/Users/tester");
        assert_eq!(
            next_screenshot_path_with_exists(
                home,
                &request(None, Some("Session 1"), Some("Logic Pro 8")),
                |_| false,
            ),
            home.join("Logic Pro 8.png")
        );
        assert_eq!(
            next_screenshot_path_with_exists(
                home,
                &request(None, Some("powertrain"), Some("Logic Pro 8")),
                |_| false,
            ),
            home.join("powertrain.png")
        );
    }

    #[test]
    fn screenshot_path_preserves_custom_names_and_increments_existing_files() {
        let home = Path::new("/Users/tester");
        assert_eq!(
            next_screenshot_path_with_exists(
                home,
                &request(
                    Some("/tmp/custom_4.jpeg"),
                    Some("Session 2"),
                    Some("PXLogic U2"),
                ),
                |path| path == Path::new("/tmp/custom_4.jpeg"),
            ),
            PathBuf::from("/tmp/custom_5.jpeg")
        );
    }

    #[test]
    fn screenshot_path_preserves_the_previous_name_when_the_device_changes() {
        let home = Path::new("/Users/tester");
        assert_eq!(
            next_screenshot_path_with_exists(
                home,
                &request(
                    Some("/Users/tester/Logic Pro 8_2.png"),
                    Some("Session 3"),
                    Some("PXLogic U2"),
                ),
                |_| false,
            ),
            PathBuf::from("/Users/tester/Logic Pro 8_2.png")
        );
    }

    #[test]
    fn screenshot_writer_decodes_data_urls_and_rejects_unknown_extensions() {
        let path = std::env::temp_dir().join(format!(
            "sigpilot-screenshot-{}-{}.png",
            std::process::id(),
            temp_file_tag()
        ));
        write_screenshot_file(WriteScreenshotRequest {
            data_base64: "data:image/png;base64,c25hcHNob3Q=".to_string(),
            path: path.to_string_lossy().to_string(),
        })
        .expect("valid screenshot data should be written");
        assert_eq!(
            fs::read(&path).expect("screenshot file should exist"),
            b"snapshot"
        );
        fs::remove_file(&path).expect("temporary screenshot should be removable");

        assert!(write_screenshot_file(WriteScreenshotRequest {
            data_base64: "c25hcHNob3Q=".to_string(),
            path: path.with_extension("txt").to_string_lossy().to_string(),
        })
        .is_err());
    }

    #[test]
    fn analyzer_text_writer_allows_csv_and_txt_only() {
        let path = std::env::temp_dir().join(format!(
            "sigpilot-analyzer-export-{}-{}.csv",
            std::process::id(),
            temp_file_tag()
        ));
        write_text_file(WriteTextFileRequest {
            contents: "Type,Value\nData,0x5A\n".to_string(),
            path: path.to_string_lossy().to_string(),
        })
        .expect("valid analyzer export should be written");
        assert_eq!(
            fs::read_to_string(&path).expect("analyzer export should exist"),
            "Type,Value\nData,0x5A\n"
        );
        fs::remove_file(&path).expect("temporary analyzer export should be removable");

        assert!(write_text_file(WriteTextFileRequest {
            contents: "not html".to_string(),
            path: path.with_extension("html").to_string_lossy().to_string(),
        })
        .is_err());
    }
}

#[tauri::command]
async fn get_waveform_tile(
    session_id: String,
    request: WaveformRequest,
    state: State<'_, AppState>,
) -> CommandResult<WaveformTile> {
    let session = state.existing_session(&session_id)?;
    tauri::async_runtime::spawn_blocking(move || {
        session
            .render_frame(&GraphFrameRequest {
                frame_id: 0,
                waveform: request,
                include_tile: true,
                analyzer_view: None,
                analyzers: Vec::new(),
                view: None,
            })
            .map(|frame| frame.tile)
            .map_err(to_string)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn nearest_digital_transition(
    session_id: String,
    request: NearestDigitalTransitionRequest,
    state: State<'_, AppState>,
) -> CommandResult<Option<NearestDigitalTransition>> {
    let session = state.existing_session(&session_id)?;
    tauri::async_runtime::spawn_blocking(move || {
        session
            .nearest_transition(request.channel, request.sample)
            .map_err(to_string)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn measure_digital_point(
    session_id: String,
    request: DigitalPointMeasurementRequest,
    state: State<'_, AppState>,
) -> CommandResult<Option<DigitalPointMeasurement>> {
    let session = state.existing_session(&session_id)?;
    tauri::async_runtime::spawn_blocking(move || {
        session
            .measure_point(request.channel, request.sample)
            .map_err(to_string)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn measure_digital_range(
    session_id: String,
    request: DigitalRangeMeasurementRequest,
    state: State<'_, AppState>,
) -> CommandResult<DigitalRangeMeasurementStats> {
    let capture = state
        .existing_session(&session_id)?
        .capture()
        .ok_or_else(|| "no capture is loaded".to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        sigpilot_waveform::measure_digital_range(&capture, &request).map_err(to_string)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn inspect_hla_extension(
    manifest_path: String,
    entry_point: String,
) -> CommandResult<serde_json::Value> {
    tauri::async_runtime::spawn_blocking(move || {
        let settings = serde_json::from_value(serde_json::json!({
            "manifest_path": manifest_path, "entry_point": entry_point,
            "settings": {}, "upstream_id": "inspect-only",
            "upstream": { "protocol": "Uart", "settings": {
                "channel": 0, "baud_rate": 115200, "inverted": false,
                "data_bits": 8, "stop_bits": 1, "parity": "none", "msb_first": false
            } }
        }))
        .map_err(to_string)?;
        sigpilot_core::hla_backend::HlaDecoder::discover()
            .map_err(to_string)?
            .inspect(&settings)
            .map_err(to_string)
    })
    .await
    .map_err(to_string)?
}

#[tauri::command]
fn cancel_hla_decodes() {
    sigpilot_core::hla_backend::HlaDecoder::cancel_all();
}

#[tauri::command]
async fn decode_analyzer_frames(
    session_id: String,
    backend: DecoderBackendKind,
    settings: AnalyzerDecodeSettings,
    state: State<'_, AppState>,
) -> CommandResult<Vec<DecodedFrame>> {
    let session = state.existing_session(&session_id)?;
    tauri::async_runtime::spawn_blocking(move || {
        session
            .decode_frames_with_backend(&settings, backend)
            .map(|frames| frames.as_ref().clone())
            .map_err(to_string)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn decode_analyzer_frame_batch(
    session_id: String,
    requests: Vec<AnalyzerDecodeBatchRequest>,
    state: State<'_, AppState>,
) -> CommandResult<Vec<AnalyzerDecodeBatchResult>> {
    let session = state.existing_session(&session_id)?;
    tauri::async_runtime::spawn_blocking(move || {
        decode_analyzer_batch_for_session(session, requests)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn decode_analyzer_frame_batch_summary(
    session_id: String,
    requests: Vec<AnalyzerDecodeBatchRequest>,
    state: State<'_, AppState>,
) -> CommandResult<Vec<AnalyzerDecodeBatchSummaryResult>> {
    let session = state.existing_session(&session_id)?;
    tauri::async_runtime::spawn_blocking(move || {
        decode_analyzer_batch_summary_for_session(session, requests)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn decode_saleae_analyzer_background_step(
    session_id: String,
    requests: Vec<AnalyzerDecodeBatchRequest>,
    state: State<'_, AppState>,
) -> CommandResult<Vec<AnalyzerDecodeBackgroundProgressResult>> {
    if requests
        .iter()
        .any(|request| request.backend != DecoderBackendKind::SaleaeNative)
    {
        return Err("background decoder steps currently support Saleae Native only".to_string());
    }
    let session = state.existing_session(&session_id)?;
    tauri::async_runtime::spawn_blocking(move || {
        let settings = requests
            .iter()
            .map(|request| request.settings.clone())
            .collect::<Vec<_>>();
        let progress = session
            .decode_saleae_native_background_step_batch(&settings)
            .map_err(to_string)?;
        if progress.len() != requests.len() {
            return Err(format!(
                "Saleae background decode returned {} results for {} requests",
                progress.len(),
                requests.len()
            ));
        }
        Ok(requests
            .into_iter()
            .zip(progress)
            .map(
                |(request, progress): (
                    AnalyzerDecodeBatchRequest,
                    NativeAnalyzerDecodeProgress,
                )| {
                    AnalyzerDecodeBackgroundProgressResult {
                        analyzer_id: request.analyzer_id,
                        frame_count: progress.frame_count,
                        processed_edges: progress.processed_edges,
                        total_edges: progress.total_edges,
                        progress: progress.progress,
                        complete: progress.complete,
                        cancelled: progress.cancelled,
                    }
                },
            )
            .collect())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn decode_analyzer_frame_slice(
    session_id: String,
    request: AnalyzerDecodeFrameSliceRequest,
    state: State<'_, AppState>,
) -> CommandResult<AnalyzerDecodeFrameSliceResult> {
    let session = state.existing_session(&session_id)?;
    tauri::async_runtime::spawn_blocking(move || {
        let (frame_count, frames) = session
            .decode_frame_slice_with_backend(
                &request.settings,
                request.backend,
                request.start,
                request.end,
            )
            .map_err(to_string)?;
        Ok(AnalyzerDecodeFrameSliceResult {
            frame_count,
            frames,
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn decode_analyzer_frame_table_window(
    session_id: String,
    requests: Vec<AnalyzerFrameTableRequest>,
    start: usize,
    end: usize,
    state: State<'_, AppState>,
) -> CommandResult<AnalyzerFrameTableWindow> {
    let session = state.existing_session(&session_id)?;
    tauri::async_runtime::spawn_blocking(move || {
        session
            .decode_frame_table_window(&requests, start, end)
            .map_err(to_string)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn decode_analyzer_frame_table_search_window(
    session_id: String,
    requests: Vec<AnalyzerFrameTableRequest>,
    query: String,
    start: usize,
    end: usize,
    state: State<'_, AppState>,
) -> CommandResult<AnalyzerFrameTableWindow> {
    let session = state.existing_session(&session_id)?;
    tauri::async_runtime::spawn_blocking(move || {
        session
            .decode_frame_table_search_window(&requests, &query, start, end)
            .map_err(to_string)
    })
    .await
    .map_err(|error| error.to_string())?
}

fn decode_analyzer_batch_for_session(
    session: Arc<GraphSession>,
    requests: Vec<AnalyzerDecodeBatchRequest>,
) -> CommandResult<Vec<AnalyzerDecodeBatchResult>> {
    if requests.is_empty() {
        return Ok(Vec::new());
    }

    let mut results: Vec<Option<AnalyzerDecodeBatchResult>> = vec![None; requests.len()];
    let saleae_indices = requests
        .iter()
        .enumerate()
        .filter_map(|(index, request)| {
            (request.backend == DecoderBackendKind::SaleaeNative).then_some(index)
        })
        .collect::<Vec<_>>();

    if saleae_indices.len() > 1 {
        let settings = saleae_indices
            .iter()
            .map(|index| requests[*index].settings.clone())
            .collect::<Vec<_>>();
        let decoded = session
            .decode_saleae_native_frames_batch(&settings)
            .map_err(to_string)?;
        for (index, frames) in saleae_indices.iter().copied().zip(decoded) {
            results[index] = Some(AnalyzerDecodeBatchResult {
                analyzer_id: requests[index].analyzer_id.clone(),
                frames: frames.as_ref().clone(),
            });
        }
    }

    let remaining = requests
        .into_iter()
        .enumerate()
        .filter(|(index, _)| results[*index].is_none())
        .collect::<Vec<_>>();
    let decoded_remaining = if remaining.len() <= 1 {
        remaining
            .into_iter()
            .map(|(index, request)| {
                decode_analyzer_batch_item(&session, request).map(|result| (index, result))
            })
            .collect::<CommandResult<Vec<_>>>()?
    } else {
        remaining
            .into_par_iter()
            .map(|(index, request)| {
                decode_analyzer_batch_item(&session, request).map(|result| (index, result))
            })
            .collect::<CommandResult<Vec<_>>>()?
    };

    for (index, result) in decoded_remaining {
        results[index] = Some(result);
    }

    results
        .into_iter()
        .map(|result| result.ok_or_else(|| "analyzer batch decode omitted a result".to_string()))
        .collect()
}

fn decode_analyzer_batch_item(
    session: &GraphSession,
    request: AnalyzerDecodeBatchRequest,
) -> CommandResult<AnalyzerDecodeBatchResult> {
    let frames = session
        .decode_frames_with_backend(&request.settings, request.backend)
        .map(|frames| frames.as_ref().clone())
        .map_err(to_string)?;
    Ok(AnalyzerDecodeBatchResult {
        analyzer_id: request.analyzer_id,
        frames,
    })
}

fn decode_analyzer_batch_summary_for_session(
    session: Arc<GraphSession>,
    requests: Vec<AnalyzerDecodeBatchRequest>,
) -> CommandResult<Vec<AnalyzerDecodeBatchSummaryResult>> {
    if requests.is_empty() {
        return Ok(Vec::new());
    }

    let mut results: Vec<Option<AnalyzerDecodeBatchSummaryResult>> = vec![None; requests.len()];
    let saleae_indices = requests
        .iter()
        .enumerate()
        .filter_map(|(index, request)| {
            (request.backend == DecoderBackendKind::SaleaeNative).then_some(index)
        })
        .collect::<Vec<_>>();

    if saleae_indices.len() > 1 {
        let settings = saleae_indices
            .iter()
            .map(|index| requests[*index].settings.clone())
            .collect::<Vec<_>>();
        let decoded = session
            .decode_saleae_native_frames_batch(&settings)
            .map_err(to_string)?;
        for (index, frames) in saleae_indices.iter().copied().zip(decoded) {
            results[index] = Some(AnalyzerDecodeBatchSummaryResult {
                analyzer_id: requests[index].analyzer_id.clone(),
                frame_count: frames.len(),
            });
        }
    }

    let remaining = requests
        .into_iter()
        .enumerate()
        .filter(|(index, _)| results[*index].is_none())
        .collect::<Vec<_>>();
    let decoded_remaining = if remaining.len() <= 1 {
        remaining
            .into_iter()
            .map(|(index, request)| {
                decode_analyzer_batch_summary_item(&session, request).map(|result| (index, result))
            })
            .collect::<CommandResult<Vec<_>>>()?
    } else {
        remaining
            .into_par_iter()
            .map(|(index, request)| {
                decode_analyzer_batch_summary_item(&session, request).map(|result| (index, result))
            })
            .collect::<CommandResult<Vec<_>>>()?
    };

    for (index, result) in decoded_remaining {
        results[index] = Some(result);
    }

    results
        .into_iter()
        .map(|result| result.ok_or_else(|| "analyzer batch summary omitted a result".to_string()))
        .collect()
}

fn decode_analyzer_batch_summary_item(
    session: &GraphSession,
    request: AnalyzerDecodeBatchRequest,
) -> CommandResult<AnalyzerDecodeBatchSummaryResult> {
    let frame_count = session
        .decode_frame_count_with_backend(&request.settings, request.backend)
        .map_err(to_string)?;
    Ok(AnalyzerDecodeBatchSummaryResult {
        analyzer_id: request.analyzer_id,
        frame_count,
    })
}

#[cfg(test)]
mod analyzer_decode_batch_tests {
    use sigpilot_core::{
        capture::generate_sample_words_with_count, CaptureSettings, I2cDecodeSettings,
        SpiDecodeSettings,
    };

    use super::*;

    fn demo_session() -> Arc<GraphSession> {
        let mut settings = CaptureSettings::default();
        settings.channel_count = 16;
        let capture = generate_sample_words_with_count(&settings, 250_000, 2)
            .expect("demo capture should be generated");
        let session = Arc::new(GraphSession::default());
        session
            .begin_capture(capture.metadata.clone())
            .expect("capture should start");
        session
            .append_samples(&capture.samples)
            .expect("samples should append");
        session
    }

    #[test]
    fn analyzer_batch_decode_preserves_request_order() {
        let session = demo_session();
        let output = decode_analyzer_batch_for_session(
            session,
            vec![
                AnalyzerDecodeBatchRequest {
                    analyzer_id: "i2c-analyzer".to_string(),
                    backend: DecoderBackendKind::LegacyRust,
                    settings: AnalyzerDecodeSettings::I2c(I2cDecodeSettings::default()),
                },
                AnalyzerDecodeBatchRequest {
                    analyzer_id: "spi-analyzer".to_string(),
                    backend: DecoderBackendKind::LegacyRust,
                    settings: AnalyzerDecodeSettings::Spi(SpiDecodeSettings::default()),
                },
            ],
        )
        .expect("batch decode should succeed");

        assert_eq!(output.len(), 2);
        assert_eq!(output[0].analyzer_id, "i2c-analyzer");
        assert_eq!(output[1].analyzer_id, "spi-analyzer");
        assert!(
            output.iter().all(|result| !result.frames.is_empty()),
            "each analyzer should return decoded frames"
        );
    }

    #[test]
    fn analyzer_batch_summary_preserves_request_order_without_returning_frames() {
        let session = demo_session();
        let output = decode_analyzer_batch_summary_for_session(
            session,
            vec![
                AnalyzerDecodeBatchRequest {
                    analyzer_id: "i2c-analyzer".to_string(),
                    backend: DecoderBackendKind::LegacyRust,
                    settings: AnalyzerDecodeSettings::I2c(I2cDecodeSettings::default()),
                },
                AnalyzerDecodeBatchRequest {
                    analyzer_id: "spi-analyzer".to_string(),
                    backend: DecoderBackendKind::LegacyRust,
                    settings: AnalyzerDecodeSettings::Spi(SpiDecodeSettings::default()),
                },
            ],
        )
        .expect("batch decode summary should succeed");

        assert_eq!(output.len(), 2);
        assert_eq!(output[0].analyzer_id, "i2c-analyzer");
        assert_eq!(output[1].analyzer_id, "spi-analyzer");
        assert!(
            output.iter().all(|result| result.frame_count > 0),
            "each analyzer should report decoded frame counts"
        );
    }
}

#[cfg(test)]
mod graph_frame_ipc_tests {
    use super::*;

    #[test]
    fn graph_frame_binary_transport_separates_packed_bins_from_json() {
        let packed = vec![1, 2, 3, 4, 5, 6, 7, 8];
        let frame = GraphFrameResponse {
            frame_id: 7,
            revision: 11,
            sample_count: 128,
            view: SessionView::new(32.0, 64.0),
            data_view: SessionView::new(32.0, 64.0),
            tile: WaveformTile {
                start_sample: 32,
                sample_count: 64,
                pixels: 4,
                samples_per_pixel: 16.0,
                channels: vec![sigpilot_waveform::ChannelTile {
                    channel: 2,
                    label: "D2".to_string(),
                    bins: Vec::new(),
                    packed_bins: Some(packed.clone()),
                    segments: Vec::new(),
                    rising_edges: vec![40],
                    falling_edges: vec![48],
                    previous_transition: Some(24),
                    next_transition: Some(104),
                }],
            },
            analyzers: Vec::new(),
        };

        let encoded = encode_graph_frame_bytes(frame).unwrap();
        assert_eq!(&encoded[..5], b"PXGF1");
        let header_length = u64::from_le_bytes(encoded[5..13].try_into().unwrap()) as usize;
        let binary_start = 13 + header_length;
        let header: serde_json::Value = serde_json::from_slice(&encoded[13..binary_start]).unwrap();
        assert_eq!(header["frame_id"], 7);
        assert_eq!(header["tile"]["channels"][0]["packed_bins"]["offset"], 0);
        assert_eq!(
            header["tile"]["channels"][0]["packed_bins"]["length"],
            packed.len()
        );
        assert_eq!(&encoded[binary_start..], packed);
    }

    #[test]
    fn graph_frame_binary_transport_carries_both_viewports() {
        // Regression: the binary transport shipped `tile` and `analyzers` but
        // dropped `view` and `data_view`. The frontend's frame loop rejects a
        // response without them — it cannot draw against an undefined viewport
        // — so every frame was discarded with "frame response is missing its
        // viewport" and no waveform ever appeared.
        let frame = GraphFrameResponse {
            frame_id: 1,
            revision: 1,
            sample_count: 128,
            view: SessionView::new(32.0, 64.0),
            data_view: SessionView::new(16.0, 64.0),
            tile: WaveformTile {
                start_sample: 0,
                sample_count: 128,
                pixels: 4,
                samples_per_pixel: 32.0,
                channels: Vec::new(),
            },
            analyzers: Vec::new(),
        };

        let encoded = encode_graph_frame_bytes(frame).unwrap();
        let header_length = u64::from_le_bytes(encoded[5..13].try_into().unwrap()) as usize;
        let header: serde_json::Value =
            serde_json::from_slice(&encoded[13..13 + header_length]).unwrap();

        assert!(
            header.get("view").is_some_and(|view| !view.is_null()),
            "binary frame response must carry the authoritative viewport"
        );
        assert!(
            header.get("data_view").is_some_and(|view| !view.is_null()),
            "binary frame response must carry the data viewport"
        );
        // The two are distinct on purpose: the frame loop stretches the gap
        // between them while a gesture is in flight.
        assert_ne!(header["view"], header["data_view"]);
    }
}

#[tauri::command]
async fn sigrok_decoder_catalog() -> CommandResult<SigrokDecoderCatalog> {
    tauri::async_runtime::spawn_blocking(move || {
        SigrokNativeDecoder::from_env_cached()
            .and_then(|decoder| decoder.decoder_catalog())
            .map_err(to_string)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn saleae_decoder_catalog() -> CommandResult<SigrokDecoderCatalog> {
    tauri::async_runtime::spawn_blocking(move || {
        let decoder = SaleaeNativeDecoder::from_env_cached().map_err(to_string)?;
        let catalog = decoder.decoder_catalog().map_err(to_string)?;
        warm_saleae_native_sidecar_async(Some(decoder), Duration::ZERO);
        Ok(catalog)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn render_graph_frame(
    session_id: String,
    request: GraphFrameRequest,
    state: State<'_, AppState>,
) -> CommandResult<tauri::ipc::Response> {
    let session = state.existing_session(&session_id)?;
    tauri::async_runtime::spawn_blocking(move || {
        session
            .render_frame(&request)
            .map_err(to_string)
            .and_then(encode_graph_frame_response)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn release_graph_session(session_id: String, state: State<'_, AppState>) -> CommandResult<()> {
    state.workbench.release_session(&session_id);
    Ok(())
}

/// Applies a gesture to the session viewport and returns the authoritative
/// result. This is the entry point for every viewport change that is not already
/// carried by a frame request: zoom to fit, jump to an edge, and scrollbar drags.
#[tauri::command]
fn apply_graph_view_intent(
    session_id: String,
    intent: ViewIntent,
    state: State<'_, AppState>,
) -> CommandResult<SessionView> {
    let session = state.existing_session(&session_id)?;
    Ok(session.apply_view_intent(&intent))
}

/// Tells the session how to clamp viewports. `total_samples` is not part of this
/// because the backend reads it from the capture itself.
#[tauri::command]
fn set_graph_view_limits(
    session_id: String,
    limits: ViewLimits,
    state: State<'_, AppState>,
) -> CommandResult<SessionView> {
    let session = state.existing_session(&session_id)?;
    Ok(session.set_view_limits(limits))
}

#[tauri::command]
fn read_extension_package(path: String) -> CommandResult<ExtensionPackage> {
    let manifest_path = PathBuf::from(&path);
    // An extension that cannot be read is the single most common reason for
    // "the measurement I installed never shows up", so say which path failed.
    let contents = fs::read_to_string(&manifest_path).map_err(|error| {
        tracing::warn!(target: "sigpilot::extensions", path = %manifest_path.display(), %error, "cannot read the extension manifest");
        to_string(error)
    })?;
    let manifest = serde_json::from_str(&contents).map_err(|error| {
        tracing::warn!(target: "sigpilot::extensions", path = %manifest_path.display(), %error, "the extension manifest is not valid JSON");
        to_string(error)
    })?;
    tracing::debug!(target: "sigpilot::extensions", path = %path, "extension package loaded");
    let readme = read_extension_readme(&manifest_path);
    Ok(ExtensionPackage {
        manifest,
        path,
        readme,
    })
}

#[tauri::command]
fn discover_local_hla_extensions() -> CommandResult<Vec<ExtensionPackage>> {
    Ok(
        sigpilot_core::hla_backend::discover_installed_hla_manifests()
            .into_iter()
            .map(|pkg| ExtensionPackage {
                manifest: pkg.manifest,
                path: pkg.path,
                readme: pkg.readme,
            })
            .collect(),
    )
}

#[tauri::command]
fn validate_local_extension_paths(paths: Vec<String>) -> CommandResult<Vec<String>> {
    let existing = paths
        .into_iter()
        .filter(|raw| {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return false;
            }
            let path = PathBuf::from(trimmed);
            if path.is_file() {
                return true;
            }
            if path.is_dir() && path.join("extension.json").is_file() {
                return true;
            }
            false
        })
        .collect();
    Ok(existing)
}

#[tauri::command]
fn create_extension_template(request: ExtensionTemplateRequest) -> CommandResult<ExtensionPackage> {
    let directory = PathBuf::from(&request.path);
    if directory.exists() {
        return Err("the extension directory already exists; choose a new location".to_string());
    }
    fs::create_dir_all(&directory).map_err(to_string)?;
    tracing::info!(target: "sigpilot::extensions", path = %directory.display(), extension_type = %request.extension_type, "creating an extension template");

    let parsed_name = directory
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("My Extension");
    let title = if request.name.trim().is_empty() {
        parsed_name.to_string()
    } else {
        request.name.trim().to_string()
    };
    let author = if request.author.trim().is_empty() {
        "shy coder".to_string()
    } else {
        request.author.trim().to_string()
    };
    let entry_point = match request.extension_type.as_str() {
        "HighLevelAnalyzer" => "HighLevelAnalyzer.Hla".to_string(),
        "DigitalMeasurement" => "DigitalMeasurement.MyDigitalMeasurer".to_string(),
        "AnalogMeasurement" => "AnalogMeasurement.MyAnalogMeasurer".to_string(),
        other => return Err(format!("unsupported extension type: {other}")),
    };
    let feature = if request.extension_type == "HighLevelAnalyzer" {
        serde_json::json!({
            "type": request.extension_type,
            "entryPoint": entry_point,
        })
    } else {
        serde_json::json!({
            "type": request.extension_type,
            "entryPoint": entry_point,
            "metrics": {
                "metricKey": {
                    "name": "<metric_name>",
                    "notation": "<short_notation>"
                }
            }
        })
    };
    let manifest = serde_json::json!({
        "name": title,
        "apiVersion": "1.0.0",
        "author": author,
        "version": "0.0.1",
        "description": request.description,
        "extensions": {
            title.clone(): feature
        }
    });

    let manifest_path = directory.join("extension.json");
    let readme_path = directory.join("README.md");
    let python_path = directory.join(format!("{}.py", request.extension_type));
    let readme = format!(
        "# {title}\n\n## Getting started\n\n1. Update the generated Python entry point for your needs.\n2. Test the extension in SigPilot.\n3. Update this README.\n4. Publish the extension when it is ready.\n"
    );
    let python = extension_python_template(&request.extension_type)?;
    fs::write(
        &manifest_path,
        serde_json::to_string_pretty(&manifest).map_err(to_string)?,
    )
    .map_err(to_string)?;
    fs::write(&readme_path, &readme).map_err(to_string)?;
    fs::write(python_path, python).map_err(to_string)?;

    Ok(ExtensionPackage {
        manifest,
        path: manifest_path.to_string_lossy().to_string(),
        readme: Some(readme),
    })
}

fn read_extension_readme(manifest_path: &Path) -> Option<String> {
    let directory = manifest_path.parent()?;
    ["README.md", "readme.md", "Readme.md"]
        .iter()
        .find_map(|name| fs::read_to_string(directory.join(name)).ok())
}

fn extension_python_template(extension_type: &str) -> CommandResult<&'static str> {
    match extension_type {
        "HighLevelAnalyzer" => Ok(
            "from saleae.analyzers import HighLevelAnalyzer, AnalyzerFrame\n\n\nclass Hla(HighLevelAnalyzer):\n    result_types = {\"frame\": {\"format\": \"{{data.value}}\"}}\n\n    def decode(self, frame: AnalyzerFrame):\n        return AnalyzerFrame(\"frame\", frame.start_time, frame.end_time, {\"value\": frame.type})\n",
        ),
        "DigitalMeasurement" => Ok(
            "class MyDigitalMeasurer:\n    def __init__(self, requested_measurements):\n        self.requested_measurements = requested_measurements\n\n    def process_data(self, data):\n        pass\n\n    def measure(self):\n        return {\"metricKey\": 0}\n",
        ),
        "AnalogMeasurement" => Ok(
            "class MyAnalogMeasurer:\n    def __init__(self, requested_measurements):\n        self.requested_measurements = requested_measurements\n\n    def process_data(self, data):\n        pass\n\n    def measure(self):\n        return {\"metricKey\": 0}\n",
        ),
        other => Err(format!("unsupported extension type: {other}")),
    }
}

fn to_string(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn set_bundled_path(name: &str, path: PathBuf, directory: bool) {
    let exists = if directory {
        path.is_dir()
    } else {
        path.is_file()
    };
    if exists && std::env::var_os(name).is_none() {
        std::env::set_var(name, path);
    }
}

fn configure_bundled_resources(app: &tauri::App) -> tauri::Result<()> {
    let resource_dir = app.path().resource_dir()?.join("resources");
    let bundled_native_dir = resource_dir.join("native");
    #[cfg(debug_assertions)]
    let native_dir = {
        let workspace_native_dir =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../resources/native");
        if workspace_native_dir.is_dir() {
            workspace_native_dir
        } else {
            bundled_native_dir
        }
    };
    #[cfg(not(debug_assertions))]
    let native_dir = bundled_native_dir;
    let python_executable = if cfg!(windows) {
        "bin/python.exe"
    } else {
        "bin/python3"
    };
    set_bundled_path(
        "SIGPILOT_HLA_PYTHON",
        native_dir.join("python-runtime").join(python_executable),
        false,
    );
    set_bundled_path(
        "SIGPILOT_HLA_HOST",
        native_dir.join("hla-analyzer-sidecar/main.py"),
        false,
    );
    let sigrok_dir = native_dir.join("sigrok-analyzer-sidecar");
    #[cfg(target_os = "windows")]
    let sigrok_executable = "sigpilot-sigrok-sidecar.exe";
    #[cfg(not(target_os = "windows"))]
    let sigrok_executable = "sigpilot-sigrok-sidecar";

    set_bundled_path(
        "SIGPILOT_BITSTREAM_DIR",
        resource_dir.join("bitstreams"),
        true,
    );
    set_bundled_path(
        "SIGPILOT_SIGROK_SIDECAR",
        sigrok_dir.join(sigrok_executable),
        false,
    );
    set_bundled_path(
        "SIGPILOT_SIGROK_DECODER_ROOT",
        sigrok_dir.join("decoders/c_decoders"),
        true,
    );
    set_bundled_path(
        "SIGPILOT_SIGROK_PYTHON_DECODER_ROOT",
        sigrok_dir.join("decoders/python_decoders"),
        true,
    );

    #[cfg(windows)]
    let saleae_executable = "sigpilot-saleae-analyzer-sidecar.exe";
    #[cfg(not(windows))]
    let saleae_executable = "sigpilot-saleae-analyzer-sidecar";
    set_bundled_path(
        "SIGPILOT_SALEAE_SIDECAR",
        native_dir
            .join("saleae-analyzer-sidecar")
            .join(saleae_executable),
        false,
    );
    set_bundled_path(
        "SIGPILOT_SALEAE_RUNTIME_ROOT",
        native_dir.join("saleae-analyzer-sidecar").join("runtime"),
        true,
    );
    Ok(())
}

fn warm_saleae_native_sidecar_async(decoder: Option<SaleaeNativeDecoder>, delay: Duration) {
    let _ = std::thread::Builder::new()
        .name("saleae-native-warmup".to_string())
        .spawn(move || {
            if !delay.is_zero() {
                std::thread::sleep(delay);
            }
            let decoder = match decoder {
                Some(decoder) => Ok(decoder),
                None => SaleaeNativeDecoder::from_env_cached(),
            };
            match decoder {
                Ok(decoder) => {
                    let _ = decoder.decoder_catalog();
                    decoder.warm_persistent_pool();
                }
                Err(error) => {
                    tracing::debug!(
                        target: "sigpilot::decoders",
                        component = "tauri",
                        stage = "saleae_native_warmup_unavailable",
                        detail = %error
                    );
                }
            }
        });
}

fn warm_sigrok_native_catalog_async(delay: Duration) {
    let _ = std::thread::Builder::new()
        .name("sigrok-native-warmup".to_string())
        .spawn(move || {
            if !delay.is_zero() {
                std::thread::sleep(delay);
            }
            match SigrokNativeDecoder::from_env_cached() {
                Ok(decoder) => {
                    let _ = decoder.decoder_catalog();
                }
                Err(error) => {
                    tracing::debug!(
                        target: "sigpilot::decoders",
                        component = "tauri",
                        stage = "sigrok_native_warmup_unavailable",
                        detail = %error
                    );
                }
            }
        });
}

#[cfg(not(target_os = "macos"))]
mod file_clipboard;
mod logging;
mod mcp;
#[cfg(target_os = "linux")]
mod native_select;
mod remote;
mod remote_client;
mod terminal;
#[cfg(debug_assertions)]
mod verification;

fn main() {
    // Install the log sink before anything else, so a failure during start-up
    // is recorded too. Losing logs is much better than losing the app, so a
    // failure here is not fatal.
    match logging::init() {
        Some(path) => {
            tracing::info!(target: "sigpilot::main", path = %path.display(), "SigPilot starting")
        }
        None => tracing::warn!(
            target: "sigpilot::main",
            "SigPilot starting without a log file; set SIGPILOT_LOG to control the level"
        ),
    }

    tauri::Builder::default()
        .on_page_load(|webview, payload| {
            #[cfg(debug_assertions)]
            verification::on_page_load(&webview, &payload);
            #[cfg(not(debug_assertions))]
            let _ = (webview, payload);
        })
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            // On Windows, `tauri-build` embeds the multi-resolution ICO (16-256px)
            // into the executable as resource 32512; overriding it with a 1024px
            // PNG is unnecessary and can fail `CreateIcon` on some setups.
            #[cfg(not(target_os = "windows"))]
            {
                let icon = tauri::include_image!("icons/icon.png");
                for window in app.webview_windows().values() {
                    if let Err(err) = window.set_icon(icon.clone()) {
                        tracing::warn!(target: "sigpilot::main", error = %err, "Failed to set window icon");
                    }
                }
            }
            configure_bundled_resources(app)?;
            mcp::bridge_workbench_events(
                app.handle().clone(),
                app.state::<AppState>().workbench.clone(),
            )?;
            mcp::restore_mcp(app.handle().clone());
            warm_saleae_native_sidecar_async(None, Duration::from_millis(350));
            warm_sigrok_native_catalog_async(Duration::from_millis(350));
            Ok(())
        })
        .manage(AppState::default())
        .manage(terminal::TerminalState::default())
        .manage(remote::RemoteState::default())
        .manage(remote_client::RemoteClientProxyState::default())
        .on_window_event(|window, event| {
            if matches!(event, tauri::WindowEvent::Destroyed) && window.label() == "main" {
                window.state::<terminal::TerminalState>().0.close_all();
            }
        })
        .invoke_handler(tauri::generate_handler![
            #[cfg(target_os = "linux")]
            native_select::set_linux_select_theme,
            remote::remote_setup,
            remote::configure_remote,
            remote::revoke_remote_client,
            remote::transfer_remote_session_control,
            remote_client::remote_client_open,
            remote_client::remote_client_request,
            remote_client::remote_client_close,
            remote_client::open_remote_window,
            remote_client::write_binary_file,
            terminal::terminal_open,
            terminal::terminal_poll,
            terminal::terminal_write,
            terminal::terminal_resize,
            terminal::terminal_close,
            frontend_log,
            set_log_level,
            set_log_levels,
            log_level,
            log_status,
            set_log_paused,
            clear_logs,
            read_diagnostics,
            copy_log_files,
            export_logs,
            list_devices,
            device_capabilities,
            prepare_device,
            configure_pwm,
            start_capture,
            cancel_capture,
            open_capture,
            save_capture,
            export_capture,
            convert_capture_file,
            trim_capture,
            capture_screenshot_png,
            next_screenshot_path,
            write_screenshot_file,
            write_text_file,
            get_waveform_tile,
            nearest_digital_transition,
            measure_digital_point,
            render_graph_frame,
            measure_digital_range,
            decode_analyzer_frames,
            decode_analyzer_frame_batch,
            decode_analyzer_frame_batch_summary,
            decode_saleae_analyzer_background_step,
            decode_analyzer_frame_slice,
            decode_analyzer_frame_table_window,
            decode_analyzer_frame_table_search_window,
            saleae_decoder_catalog,
            sigrok_decoder_catalog,
            release_graph_session,
            mcp::workbench_snapshot,
            mcp::workbench_set_presentation,
            mcp::workbench_channel_layout,
            mcp::workbench_report_channel_layout,
            mcp::workbench_replace_analyzers,
            mcp::workbench_apply_annotations,
            mcp::workbench_undo_annotations,
            mcp::mcp_status,
            mcp::mcp_setup_info,
            mcp::check_mcp_connection,
            mcp::open_mcp_client,
            mcp::mcp_authorization_status,
            mcp::mcp_decide_authorization,
            mcp::mcp_revoke_authorization,
            mcp::configure_mcp,
            apply_graph_view_intent,
            set_graph_view_limits,
            read_extension_package,
            discover_local_hla_extensions,
            validate_local_extension_paths,
            create_extension_template,
            inspect_hla_extension,
            cancel_hla_decodes,
        ])
        .run(tauri::generate_context!())
        .expect("failed to run SigPilot");
}
