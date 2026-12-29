//! Independent CPython HLA host. This is process isolation, not a security sandbox.
use crate::{
    AnalyzerDecodeSettings, CaptureData, CoreError, DecoderBackendKind, DecoderDiagnostic,
    DecoderField, DecoderFieldValue, DecoderOutput, DecoderOutputFrame, Result,
    SaleaeNativeDecoder, SparseCaptureView,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc, Mutex, OnceLock,
    },
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RationalTime {
    pub numerator: i64,
    pub denominator: u64,
}
impl Default for RationalTime {
    fn default() -> Self {
        Self {
            numerator: 0,
            denominator: 1,
        }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HlaDecodeSettings {
    pub manifest_path: String,
    pub entry_point: String,
    #[serde(default)]
    pub settings: BTreeMap<String, Value>,
    pub upstream_id: String,
    pub upstream: Box<AnalyzerDecodeSettings>,
    #[serde(default)]
    pub time_origin: RationalTime,
}
impl HlaDecodeSettings {
    pub fn validate(&self) -> Result<()> {
        if self.manifest_path.is_empty()
            || self.entry_point.is_empty()
            || self.upstream_id.is_empty()
        {
            return Err(CoreError::Decode(
                "HLA requires an extension entry point and upstream analyzer".into(),
            ));
        }
        let valid_upstream = match self.upstream.as_ref() {
            AnalyzerDecodeSettings::Uart(_)
            | AnalyzerDecodeSettings::I2c(_)
            | AnalyzerDecodeSettings::Spi(_) => true,
            AnalyzerDecodeSettings::Native(native) => {
                native.decoder_id.eq_ignore_ascii_case("i3c")
            }
            AnalyzerDecodeSettings::Hla(_) => false,
        };
        if !valid_upstream {
            return Err(CoreError::Decode(
                "HLA v1 supports only Saleae UART, I2C, I3C or SPI upstreams (no HLA chains)".into(),
            ));
        }
        if self.time_origin.denominator == 0 {
            return Err(CoreError::Decode(
                "HLA time origin denominator must be positive".into(),
            ));
        }
        Ok(())
    }
}
/// Lossless transport separate from display-only DecoderFieldValue.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum HlaValue {
    Text(String),
    Signed(i64),
    Unsigned(u64),
    Float(f64),
    Boolean(bool),
    Bytes(Vec<u8>),
    Null(()),
    List(Vec<HlaValue>),
    Map(BTreeMap<String, HlaValue>),
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HlaInputFrame {
    #[serde(rename = "type")]
    pub frame_type: String,
    pub start_sample: u64,
    pub end_sample: u64,
    pub data: BTreeMap<String, HlaValue>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HlaOutputFrame {
    #[serde(flatten)]
    pub frame: HlaInputFrame,
    pub text: String,
    #[serde(default)]
    pub detail_markdown: Option<String>,
    #[serde(default)]
    pub severity: Option<String>,
}

static CHILDREN: OnceLock<Mutex<HashMap<u64, Arc<Mutex<Child>>>>> = OnceLock::new();
static NEXT_CHILD: AtomicU64 = AtomicU64::new(1);
const TIMEOUT: Duration = Duration::from_secs(120);
static CANCEL_EPOCH: AtomicU64 = AtomicU64::new(0);
fn registry() -> &'static Mutex<HashMap<u64, Arc<Mutex<Child>>>> {
    CHILDREN.get_or_init(|| Mutex::new(HashMap::new()))
}
fn decode_error(message: impl Into<String>) -> CoreError {
    CoreError::Decode(message.into())
}

struct HostProcess {
    id: u64,
    child: Arc<Mutex<Child>>,
    stdin: Option<ChildStdin>,
    responses: mpsc::Receiver<std::io::Result<String>>,
    stderr: Arc<Mutex<Vec<u8>>>,
}
impl HostProcess {
    fn spawn(mut command: Command) -> Result<Self> {
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn()?;
        let stdin = child.stdin.take();
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| decode_error("host stdout unavailable"))?;
        let mut err = child
            .stderr
            .take()
            .ok_or_else(|| decode_error("host stderr unavailable"))?;
        let (sender, responses) = mpsc::channel();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let mut line = String::new();
                match reader.read_line(&mut line) {
                    Ok(0) => break,
                    Ok(_) => {
                        if sender.send(Ok(line)).is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        let _ = sender.send(Err(e));
                        break;
                    }
                }
            }
        });
        let stderr = Arc::new(Mutex::new(Vec::new()));
        let tail = stderr.clone();
        std::thread::spawn(move || {
            let mut buffer = [0; 4096];
            while let Ok(size) = err.read(&mut buffer) {
                if size == 0 {
                    break;
                }
                let mut bytes = tail.lock().unwrap_or_else(|e| e.into_inner());
                bytes.extend_from_slice(&buffer[..size]);
                if bytes.len() > 16_384 {
                    let drop_count = bytes.len() - 16_384;
                    bytes.drain(..drop_count);
                }
            }
        });
        let id = NEXT_CHILD.fetch_add(1, Ordering::Relaxed);
        let child = Arc::new(Mutex::new(child));
        registry()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, child.clone());
        Ok(Self {
            id,
            child,
            stdin,
            responses,
            stderr,
        })
    }
    fn error(&self, message: &str) -> CoreError {
        let tail = self.stderr.lock().unwrap_or_else(|e| e.into_inner());
        decode_error(format!("{message}: {}", String::from_utf8_lossy(&tail)))
    }
    fn send(&mut self, request: &Value) -> Result<()> {
        let mut input = self
            .stdin
            .take()
            .ok_or_else(|| decode_error("host input closed"))?;
        let mut bytes = serde_json::to_vec(request).map_err(|e| decode_error(e.to_string()))?;
        bytes.push(b'\n');
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let result = input.write_all(&bytes).and_then(|_| input.flush());
            let _ = tx.send((input, result));
        });
        let (input, result) = rx
            .recv_timeout(TIMEOUT)
            .map_err(|_| self.error("host input timed out or decode cancelled"))?;
        self.stdin = Some(input);
        result?;
        Ok(())
    }
    fn response(&self) -> Result<Value> {
        let started = Instant::now();
        loop {
            match self.responses.recv_timeout(Duration::from_millis(50)) {
                Ok(line) => {
                    let value: Value = serde_json::from_str(&line?)
                        .map_err(|e| self.error(&format!("invalid host response: {e}")))?;
                    if let Some(message) = value.get("error").and_then(Value::as_str) {
                        return Err(self.error(message));
                    }
                    return Ok(value);
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Err(self.error("host exited or decode cancelled"))
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if started.elapsed() >= TIMEOUT {
                        return Err(self.error("HLA host timed out"));
                    }
                }
            }
        }
    }
    fn transact(&mut self, request: &Value) -> Result<Value> {
        self.send(request)?;
        self.response()
    }
    fn finish(&mut self) -> Result<()> {
        self.stdin.take();
        let started = Instant::now();
        loop {
            if let Some(status) = self
                .child
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .try_wait()?
            {
                return if status.success() {
                    Ok(())
                } else {
                    Err(self.error("host failed on exit"))
                };
            }
            if started.elapsed() >= Duration::from_secs(5) {
                return Err(self.error("host did not exit"));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}
impl Drop for HostProcess {
    fn drop(&mut self) {
        self.stdin.take();
        let mut child = self.child.lock().unwrap_or_else(|e| e.into_inner());
        let _ = child.kill();
        let _ = child.wait();
        drop(child);
        registry()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.id);
    }
}

/// Native one-shot raw decode is supervised by the same cancel registry as Python.
pub(crate) fn native_raw_decode(
    path: &Path,
    root: &Path,
    request: Value,
) -> Result<Vec<HlaInputFrame>> {
    let mut command = Command::new(path);
    command.arg("--runtime-root").arg(root).arg("--decode");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut process = HostProcess::spawn(command)?;
    process.send(&request)?;
    process.stdin.take();
    let response = process.response()?;
    process.finish()?;
    if response["format"] != "sigpilot.hla.raw.v1" {
        return Err(decode_error(
            "native runtime does not support original FrameV2; rebuild native resources",
        ));
    }
    serde_json::from_value(response["frames"].clone()).map_err(|e| decode_error(e.to_string()))
}

#[derive(Debug, Clone, Serialize)]
pub struct InstalledHlaManifest {
    pub bundled: bool,
    pub alias: String,
    pub path: String,
    pub manifest: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub readme: Option<String>,
}

pub fn manifest_contains_hla_entry(manifest: &Value, entry_point: &str) -> bool {
    manifest
        .get("extensions")
        .and_then(Value::as_object)
        .is_some_and(|exts| {
            exts.values().any(|feature| {
                feature.get("type").and_then(Value::as_str) == Some("HighLevelAnalyzer")
                    && feature.get("entryPoint").and_then(Value::as_str) == Some(entry_point)
            })
        })
}

fn manifest_has_any_hla(manifest: &Value) -> bool {
    manifest
        .get("extensions")
        .and_then(Value::as_object)
        .is_some_and(|exts| {
            exts.values().any(|feature| {
                feature.get("type").and_then(Value::as_str) == Some("HighLevelAnalyzer")
                    && feature
                        .get("entryPoint")
                        .and_then(Value::as_str)
                        .is_some_and(|ep| !ep.is_empty())
            })
        })
}

/// Resolve a single distribution's HLA store, separate from writable user installs.
/// Never search the capture directory or arbitrary ancestors for Python extensions.
fn bundled_hla_store(data_dirs: &[PathBuf]) -> Option<PathBuf> {
    let mut stores = Vec::new();
    if let Some(path) = crate::product_env("SIGPILOT_BUNDLED_HLAS") {
        stores.push(PathBuf::from(path));
    }
    for dir in crate::current_exe_ancestors(1) {
        stores.push(dir.join("resources/hlas"));
        if dir.ends_with("MacOS") {
            stores.push(dir.join("../Resources/resources/hlas"));
        }
    }
    if crate::is_running_from_workspace() {
        stores.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../resources/hlas"));
    }
    stores.extend(data_dirs.iter().map(|dir| dir.join("bundled/hlas")));
    stores.into_iter().find(|path| path.is_dir())
}

/// Shared by desktop, remote workbench and CLI. User-installed entries take
/// precedence, including older packages containing only part of a bundled HLA.
pub fn discover_installed_hla_manifests() -> Vec<InstalledHlaManifest> {
    let data_dirs = crate::user_data_dirs();
    let user_stores = data_dirs.iter().map(|dir| dir.join("hlas"));
    discover_hla_stores(user_stores, bundled_hla_store(&data_dirs))
}

fn discover_hla_stores(
    user_stores: impl Iterator<Item = PathBuf>,
    bundle: Option<PathBuf>,
) -> Vec<InstalledHlaManifest> {
    let mut seen_paths = HashSet::new();
    let mut user_entries = HashSet::new();
    let mut packages = Vec::new();
    let stores = user_stores
        .map(|dir| (dir, false))
        .chain(bundle.map(|dir| (dir, true)));
    for (store, bundled) in stores {
        let Ok(entries) = std::fs::read_dir(&store) else {
            continue;
        };
        let mut dirs: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        dirs.sort();
        for dir in dirs {
            let manifest_path = dir.join("extension.json");
            if !manifest_path.is_file() {
                continue;
            }
            let canonical = std::fs::canonicalize(&manifest_path).unwrap_or(manifest_path);
            let canonical_str = canonical.to_string_lossy().into_owned();
            if !seen_paths.insert(canonical_str.clone()) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&canonical) else {
                continue;
            };
            let Ok(mut manifest) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            if let Some(features) = manifest.get_mut("extensions").and_then(Value::as_object_mut) {
                features.retain(|title, feature| {
                    if feature["type"] != "HighLevelAnalyzer" {
                        return true;
                    }
                    let Some(entry) = feature["entryPoint"].as_str() else {
                        return true;
                    };
                    let key = (title.to_ascii_lowercase(), entry.to_owned());
                    if bundled {
                        return !user_entries.contains(&key);
                    }
                    user_entries.insert(key);
                    true
                });
            }
            if !manifest_has_any_hla(&manifest) {
                continue;
            }
            let alias = dir
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("")
                .to_string();
            let readme = ["README.md", "readme.md", "Readme.md", "README.txt"]
                .into_iter()
                .find_map(|name| std::fs::read_to_string(dir.join(name)).ok());
            packages.push(InstalledHlaManifest {
                bundled,
                alias,
                path: canonical_str,
                manifest,
                readme,
            });
        }
    }
    packages
}

fn extract_extension_folder_hint(raw_path: &str) -> Option<String> {
    let parts: Vec<&str> = raw_path
        .split(['/', '\\'])
        .filter(|part| !part.is_empty())
        .collect();
    let last = *parts.last()?;
    if last.to_ascii_lowercase().ends_with(".json") {
        parts.get(parts.len().checked_sub(2)?).map(|s| (*s).to_string())
    } else {
        Some(last.to_string())
    }
}

/// Resolve an HLA manifest path on the current machine.
///
/// If the stored path does not exist (for example, a capture file saved on another OS/host),
/// attempts to locate a matching user-installed or bundled HLA by
/// extension directory alias + entry point, or by unique entry point match.
pub fn resolve_manifest_path(manifest_path: &str, entry_point: &str) -> Result<PathBuf> {
    let direct = PathBuf::from(manifest_path);
    if direct.is_file() {
        return Ok(direct);
    }
    if direct.is_dir() {
        let joined = direct.join("extension.json");
        if joined.is_file() {
            return Ok(joined);
        }
    }
    let installed = discover_installed_hla_manifests();
    let candidates: Vec<&InstalledHlaManifest> = installed
        .iter()
        .filter(|pkg| manifest_contains_hla_entry(&pkg.manifest, entry_point))
        .collect();
    if let Some(folder_hint) = extract_extension_folder_hint(manifest_path) {
        if let Some(matched) = candidates
            .iter()
            .find(|pkg| pkg.alias.eq_ignore_ascii_case(&folder_hint))
        {
            return Ok(PathBuf::from(&matched.path));
        }
    }
    if candidates.len() == 1 {
        return Ok(PathBuf::from(&candidates[0].path));
    }
    Err(decode_error(format!(
        "HLA extension manifest not found: '{manifest_path}' (entry '{entry_point}'). Install or reload this HLA extension locally."
    )))
}

#[derive(Debug, Clone)]
pub struct HlaDecoder {
    python: PathBuf,
    script: PathBuf,
}
impl HlaDecoder {
    pub fn discover() -> Result<Self> {
        let workspace = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut roots = Vec::new();
        for ancestor in crate::current_exe_ancestors(4) {
            roots.push(ancestor.join("Resources/resources/native"));
            roots.push(ancestor.join("resources/native"));
            roots.push(ancestor.join("native"));
        }
        if crate::is_running_from_workspace() {
            roots.push(workspace.join("resources/native"));
            for data_dir in crate::user_data_dirs() {
                roots.push(data_dir.join("native"));
            }
        } else {
            for data_dir in crate::user_data_dirs() {
                roots.push(data_dir.join("native"));
            }
            roots.push(workspace.join("resources/native"));
        }
        let python_name = if cfg!(windows) {
            "bin/python.exe"
        } else {
            "bin/python3"
        };
        let python = crate::product_env("SIGPILOT_HLA_PYTHON").map(PathBuf::from)
            .or_else(|| roots.iter().map(|r| r.join("python-runtime").join(python_name)).find(|p| p.is_file()))
            .ok_or_else(|| decode_error("shared CPython runtime missing; prepare native resources or explicitly set SIGPILOT_HLA_PYTHON for development"))?;
        let script = crate::product_env("SIGPILOT_HLA_HOST")
            .map(PathBuf::from)
            .or_else(|| {
                roots
                    .iter()
                    .map(|r| r.join("hla-analyzer-sidecar/main.py"))
                    .find(|p| p.is_file())
            })
            .unwrap_or_else(|| workspace.join("native/hla-analyzer-sidecar/main.py"));
        if !script.is_file() {
            return Err(decode_error("HLA host main.py is missing"));
        }
        Ok(Self { python, script })
    }
    pub fn with_paths(python: PathBuf, script: PathBuf) -> Self {
        Self { python, script }
    }
    fn spawn(&self) -> Result<HostProcess> {
        let mut command = Command::new(&self.python);
        command.arg("-I").arg("-B").arg(&self.script);
        command.env_remove("PYTHONPATH").env_remove("PYTHONHOME");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        HostProcess::spawn(command)
    }
    pub fn cancellation_epoch() -> u64 {
        CANCEL_EPOCH.load(Ordering::SeqCst)
    }
    pub fn check_cancellation(epoch: u64) -> Result<()> {
        if Self::cancellation_epoch() == epoch {
            Ok(())
        } else {
            Err(decode_error("HLA decode cancelled"))
        }
    }
    pub fn cancel_all() {
        CANCEL_EPOCH.fetch_add(1, Ordering::SeqCst);
        let children: Vec<_> = registry()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .cloned()
            .collect();
        for child in children {
            let _ = child.lock().unwrap_or_else(|e| e.into_inner()).kill();
        }
    }
    pub fn inspect(&self, settings: &HlaDecodeSettings) -> Result<Value> {
        let resolved_manifest =
            resolve_manifest_path(&settings.manifest_path, &settings.entry_point)?;
        let mut process = self.spawn()?;
        let result = process.transact(
            &json!({"op":"inspect", "manifest_path":resolved_manifest.to_string_lossy(),
            "entry_point":settings.entry_point, "settings":settings.settings, "sample_rate_hz":1}),
        )?;
        let done = process.transact(&json!({"op":"finish"}))?;
        if done["done"] != true {
            return Err(decode_error("HLA inspect did not finish"));
        }
        process.finish()?;
        Ok(result)
    }
    pub fn decode(
        &self,
        capture: &CaptureData,
        settings: &HlaDecodeSettings,
    ) -> Result<DecoderOutput> {
        settings.validate()?;
        let epoch = CANCEL_EPOCH.load(Ordering::SeqCst);
        let input =
            SaleaeNativeDecoder::from_env_cached()?.raw_frames(capture, &settings.upstream)?;
        self.decode_frames(input, capture.metadata.sample_rate_hz, settings, epoch)
    }
    pub fn decode_sparse_view(
        &self,
        capture: &SparseCaptureView<'_>,
        settings: &HlaDecodeSettings,
    ) -> Result<DecoderOutput> {
        settings.validate()?;
        let epoch = CANCEL_EPOCH.load(Ordering::SeqCst);
        let input = SaleaeNativeDecoder::from_env_cached()?
            .raw_frames_sparse_view(capture, &settings.upstream)?;
        self.decode_frames(input, capture.metadata.sample_rate_hz, settings, epoch)
    }
    pub fn run_frames(
        &self,
        input: &[HlaInputFrame],
        rate: u64,
        settings: &HlaDecodeSettings,
    ) -> Result<Vec<HlaOutputFrame>> {
        self.run_frames_with_epoch(input, rate, settings, CANCEL_EPOCH.load(Ordering::SeqCst))
    }
    fn run_frames_with_epoch(
        &self,
        input: &[HlaInputFrame],
        rate: u64,
        settings: &HlaDecodeSettings,
        epoch: u64,
    ) -> Result<Vec<HlaOutputFrame>> {
        let check_cancel = || {
            if CANCEL_EPOCH.load(Ordering::SeqCst) == epoch {
                Ok(())
            } else {
                Err(decode_error("HLA decode cancelled"))
            }
        };
        check_cancel()?;
        settings.validate()?;
        if rate == 0 {
            return Err(decode_error("HLA sample rate must be positive"));
        }
        let resolved_manifest =
            resolve_manifest_path(&settings.manifest_path, &settings.entry_point)?;
        let mut process = self.spawn()?;
        check_cancel()?;
        let ready = process.transact(
            &json!({"op":"start", "manifest_path":resolved_manifest.to_string_lossy(),
            "entry_point":settings.entry_point, "settings":settings.settings,
            "sample_rate_hz":rate, "time_origin":settings.time_origin}),
        )?;
        if ready["ready"] != true {
            return Err(decode_error("HLA host did not initialize"));
        }
        let mut output = Vec::new();
        for frames in input.chunks(1024) {
            check_cancel()?;
            let response = process.transact(&json!({"op":"batch", "frames":frames}))?;
            let mut decoded: Vec<HlaOutputFrame> =
                serde_json::from_value(response["frames"].clone())
                    .map_err(|e| decode_error(e.to_string()))?;
            output.append(&mut decoded);
        }
        let done = process.transact(&json!({"op":"finish"}))?;
        if done["done"] != true {
            return Err(decode_error("HLA host did not finish"));
        }
        process.finish()?;
        check_cancel()?;
        // Match the ordered track/table contract without changing plugin decode ordering.
        output.sort_by_key(|f| (f.frame.start_sample, f.frame.end_sample));
        Ok(output)
    }
    fn decode_frames(
        &self,
        input: Vec<HlaInputFrame>,
        rate: u64,
        settings: &HlaDecodeSettings,
        epoch: u64,
    ) -> Result<DecoderOutput> {
        let output = self.run_frames_with_epoch(&input, rate, settings, epoch)?;
        let frames = output
            .into_iter()
            .enumerate()
            .map(|(id, out)| DecoderOutputFrame {
                frame_id: id as u64,
                start_sample: out.frame.start_sample,
                end_sample: out.frame.end_sample,
                row: out.frame.frame_type,
                texts: vec![out.text],
                fields: out
                    .frame
                    .data
                    .into_iter()
                    .map(|(name, value)| DecoderField {
                        name,
                        value: display_value(value),
                    })
                    .collect(),
                channel_values: vec![],
                markers: vec![],
                detail_markdown: out.detail_markdown,
                severity: out.severity,
            })
            .collect();
        Ok(DecoderOutput { backend: DecoderBackendKind::SaleaeNative, protocol: "HLA".into(), frames,
            diagnostics: vec![DecoderDiagnostic { level: "info".into(), message: "Independent CPython HLA host; local extensions execute with user permissions, not a sandbox".into() }] })
    }
}
fn display_value(value: HlaValue) -> DecoderFieldValue {
    match value {
        HlaValue::Text(v) => DecoderFieldValue::Text(v),
        HlaValue::Unsigned(v) => DecoderFieldValue::Unsigned(v),
        HlaValue::Signed(v) => DecoderFieldValue::Signed(v),
        HlaValue::Boolean(v) => DecoderFieldValue::Boolean(v),
        HlaValue::Bytes(v) => DecoderFieldValue::Bytes(v),
        HlaValue::Float(v) => DecoderFieldValue::Text(v.to_string()),
        v => DecoderFieldValue::Text(serde_json::to_string(&v).unwrap_or_default()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recursive_values_preserve_float_bytes_and_null() {
        let value = HlaValue::Map(BTreeMap::from([
            ("float".into(), HlaValue::Float(0.125)),
            (
                "list".into(),
                HlaValue::List(vec![HlaValue::Bytes(vec![0, 255]), HlaValue::Null(())]),
            ),
        ]));
        let json = serde_json::to_value(&value).unwrap();
        assert_eq!(serde_json::from_value::<HlaValue>(json).unwrap(), value);
    }
    #[test]
    fn reject_recursive_or_native_upstream() {
        let mut setting = HlaDecodeSettings {
            manifest_path: "extension.json".into(),
            entry_point: "Hla.Hla".into(),
            settings: BTreeMap::new(),
            upstream_id: "uart".into(),
            upstream: Box::new(AnalyzerDecodeSettings::Uart(Default::default())),
            time_origin: Default::default(),
        };
        assert!(setting.validate().is_ok());
        setting.upstream = Box::new(AnalyzerDecodeSettings::Hla(setting.clone()));
        assert!(setting.validate().is_err());
    }
    #[test]
    #[cfg(unix)]
    fn cancel_terminates_active_process_and_invalidates_started_epoch() {
        let mut command = Command::new("sleep");
        command.arg("30");
        let process = HostProcess::spawn(command).unwrap();
        let epoch = CANCEL_EPOCH.load(Ordering::SeqCst);
        HlaDecoder::cancel_all();
        let started = Instant::now();
        assert!(process.response().is_err());
        assert!(started.elapsed() < Duration::from_secs(3));
        assert_ne!(CANCEL_EPOCH.load(Ordering::SeqCst), epoch);
    }

    #[test]
    fn bundled_imu_fills_gaps_without_shadowing_a_user_decoder() {
        let store = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../resources/hlas");
        let packages = discover_hla_stores(std::iter::empty(), Some(store.clone()));
        let imu = packages.iter().find(|p| p.alias == "imu-registers").unwrap();
        assert!(imu.bundled);
        assert_eq!(imu.manifest["extensions"].as_object().unwrap().len(), 8);

        let temp = std::env::temp_dir().join(format!("sigpilot-hla-user-{}", std::process::id()));
        std::fs::create_dir(&temp).unwrap();
        let local = temp.join("custom-qst");
        std::fs::create_dir(&local).unwrap();
        let entry = "HighLevelAnalyzer.Qmi8658Hla";
        let custom = json!({
            "name": "Custom",
            "extensions": {"QMI8658": {"type": "HighLevelAnalyzer", "entryPoint": entry}},
        });
        std::fs::write(local.join("extension.json"), custom.to_string()).unwrap();
        let merged = discover_hla_stores(std::iter::once(temp.clone()), Some(store.clone()));
        std::fs::remove_dir_all(temp).unwrap();
        assert!(!merged[0].bundled);
        assert!(manifest_contains_hla_entry(&merged[0].manifest, entry));
        let rest = merged.iter().find(|p| p.alias == "imu-registers").unwrap();
        assert!(!manifest_contains_hla_entry(&rest.manifest, entry));
        assert_eq!(rest.manifest["extensions"].as_object().unwrap().len(), 7);
        assert!(manifest_contains_hla_entry(
            &rest.manifest,
            "ImuAnalyzer.Bmi323Hla"
        ));
        let repeated = discover_hla_stores(std::iter::once(store.clone()), Some(store));
        assert_eq!(repeated.len(), packages.len());
        assert!(repeated.iter().all(|p| !p.bundled));
    }

    #[test]
    fn extract_extension_folder_hint_handles_posix_and_windows_paths() {
        assert_eq!(
            extract_extension_folder_hint("/home/hml/.local/share/sigpilot/hlas/qmi8660/extension.json").as_deref(),
            Some("qmi8660")
        );
        assert_eq!(
            extract_extension_folder_hint(r"C:\Users\leo\AppData\Local\sigpilot\hlas\sensor_hla\extension.json").as_deref(),
            Some("sensor_hla")
        );
        assert_eq!(
            extract_extension_folder_hint("/Users/dev/hlas/my_ext/").as_deref(),
            Some("my_ext")
        );
    }

    #[test]
    fn resolve_manifest_path_remaps_foreign_host_path_or_reports_clear_error() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let temp_home = std::env::temp_dir().join(format!("sigpilot-hla-resolve-{unique}"));
        let ext_dir = temp_home.join("hlas/sample_sensor");
        std::fs::create_dir_all(&ext_dir).unwrap();
        let manifest_file = ext_dir.join("extension.json");
        std::fs::write(
            &manifest_file,
            serde_json::json!({
                "name": "Sample Sensor",
                "apiVersion": "1.0.0",
                "version": "1.0.0",
                "author": "Test",
                "extensions": {
                    "Sample": {
                        "type": "HighLevelAnalyzer",
                        "entryPoint": "SampleSensor.Hla"
                    }
                }
            })
            .to_string(),
        )
        .unwrap();

        let prev_home = std::env::var_os("SIGPILOT_HOME");
        std::env::set_var("SIGPILOT_HOME", &temp_home);

        // Foreign Linux path resolves to local installed extension
        let resolved_linux = resolve_manifest_path(
            "/nonexistent-host/.local/share/sigpilot/hlas/sample_sensor/extension.json",
            "SampleSensor.Hla",
        )
        .expect("resolve foreign Linux path");
        assert_eq!(
            std::fs::canonicalize(&resolved_linux).unwrap(),
            std::fs::canonicalize(&manifest_file).unwrap()
        );

        // Foreign Windows path resolves to local installed extension
        let resolved_win = resolve_manifest_path(
            r"C:\Users\other\AppData\Local\sigpilot\hlas\sample_sensor\extension.json",
            "SampleSensor.Hla",
        )
        .expect("resolve foreign Windows path");
        assert_eq!(
            std::fs::canonicalize(&resolved_win).unwrap(),
            std::fs::canonicalize(&manifest_file).unwrap()
        );

        // Truly missing extension returns a clear actionable error
        let missing = resolve_manifest_path(
            "/nonexistent-host/.local/share/sigpilot/hlas/missing_ext/extension.json",
            "Missing.Hla",
        )
        .unwrap_err()
        .to_string();
        assert!(missing.contains("HLA extension manifest not found"), "got: {missing}");

        if let Some(prev) = prev_home {
            std::env::set_var("SIGPILOT_HOME", prev);
        } else {
            std::env::remove_var("SIGPILOT_HOME");
        }
        let _ = std::fs::remove_dir_all(&temp_home);
    }
}
