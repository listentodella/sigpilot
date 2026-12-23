use crate::{auth::Client, failure, Service};
use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, Path, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Extension, Router,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;
use sigpilot_core::{
    hla_backend::HlaDecoder, user_data_dirs, AnalyzerDecodeSettings, DecoderBackendKind,
    NativeDecodeSettings, NativeOptionValue, SaleaeNativeDecoder, SigrokDecoderCatalogItem,
    SigrokDecoderOption, SigrokNativeDecoder,
};
use sigpilot_file::SaleaeAnalyzerMetadata;
use sigpilot_graph::{
    AnalyzerFrameTableRequest, AnalyzerFrameTableWindow, AnalyzerRenderRequest,
    AnalyzerRenderResult, AnalyzerTrackRequest, PreparedAnalyzerFrames,
};
use sigpilot_waveform::WaveformRequest;
use sigpilot_workbench::{
    analyzers::ReplaceAnalyzersRequest, AnnotationSource, Caller, CaptureContext, CaptureRef,
    WorkbenchError,
};
use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    sync::{Arc, Mutex, OnceLock},
};
use tokio::sync::Semaphore;

const MAX_ANALYZERS: usize = 4;
const MAX_TRACKS: usize = 32;
const MAX_CATALOG_ENTRIES: usize = 512;
const MAX_VISIBLE_CATALOG_ENTRIES: usize = 1024;
const MAX_CACHE_ENTRIES: usize = 12;
const MAX_CACHE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
type ApiResult<T> = Result<T, (StatusCode, &'static str)>;

pub(crate) struct Analysis {
    pub(crate) permit: Arc<Semaphore>,
    catalog: OnceLock<Vec<CatalogEntry>>,
    cache: Mutex<VecDeque<CacheEntry>>,
}

impl Default for Analysis {
    fn default() -> Self {
        Self {
            permit: Arc::new(Semaphore::new(4)),
            catalog: OnceLock::new(),
            cache: Mutex::default(),
        }
    }
}

struct CacheEntry {
    capture: CaptureRef,
    backend: DecoderBackendKind,
    settings: AnalyzerDecodeSettings,
    decoded: Result<Arc<PreparedAnalyzerFrames>, (StatusCode, &'static str)>,
    bytes: u64,
}

#[derive(Clone, Serialize)]
struct CatalogEntry {
    id: String,
    name: String,
    backend: DecoderBackendKind,
    native: Option<SigrokDecoderCatalogItem>,
}

fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 80
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn decoder_identifier(value: &str) -> bool {
    let bare = value.strip_prefix("python:").unwrap_or(value);
    identifier(bare)
}

fn label(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && !value.contains(['\\', ':'])
        && !value.chars().any(char::is_control)
        && !value
            .split_whitespace()
            .any(|part| part.starts_with('/') && part.len() > 1)
}

fn finite_number(value: &Value) -> bool {
    value
        .as_f64()
        .is_some_and(|number| number.abs() <= f64::from(i32::MAX))
}

fn supported_option(option: &SigrokDecoderOption) -> bool {
    if !option.id.as_deref().is_some_and(label) || option.values.len() > 128 {
        return false;
    }
    if option.values.is_empty() {
        option.default.is_boolean() || finite_number(&option.default)
    } else {
        option.values.iter().all(|value| {
            value.is_boolean() || finite_number(value) || value.as_str().is_some_and(label)
        }) && option_value_valid(option, &option.default)
    }
}

fn option_value_valid(option: &SigrokDecoderOption, value: &Value) -> bool {
    if !option.values.is_empty() {
        return option.values.iter().any(|allowed| {
            allowed == value || (allowed.is_number() && allowed.as_f64() == value.as_f64())
        });
    }
    if option.default.is_boolean() {
        value.is_boolean()
    } else if matches!(option.value_type.as_deref(), Some("d" | "double" | "float")) {
        finite_number(value)
    } else {
        value.as_i64().is_some_and(|number| {
            i32::try_from(number).is_ok()
                && (!matches!(option.value_type.as_deref(), Some("t" | "u" | "q" | "y"))
                    || number >= 0)
        })
    }
}

fn desktop_protocol(
    item: &SigrokDecoderCatalogItem,
    backend: DecoderBackendKind,
) -> Option<&'static str> {
    match (backend, item.runner_status.as_deref()?, item.id.as_deref()?) {
        (DecoderBackendKind::SaleaeNative, "generic_sparse_saleae", "serial")
        | (DecoderBackendKind::SigrokNative, "verified_sparse_c", "uart_c") => Some("uart"),
        (DecoderBackendKind::SaleaeNative, "generic_sparse_saleae", "i2c")
        | (DecoderBackendKind::SigrokNative, "verified_sparse_c", "i2c_c") => Some("i2c"),
        (DecoderBackendKind::SaleaeNative, "generic_sparse_saleae", "spi")
        | (DecoderBackendKind::SigrokNative, "verified_sparse_c", "spi_c") => Some("spi"),
        (DecoderBackendKind::SaleaeNative, "generic_sparse_saleae", "i2s")
        | (DecoderBackendKind::SigrokNative, "verified_sparse_c", "i2s_c") => Some("i2s"),
        (DecoderBackendKind::SaleaeNative, "generic_sparse_saleae", "can")
        | (DecoderBackendKind::SigrokNative, "verified_sparse_c", "can_c") => Some("can"),
        (DecoderBackendKind::SigrokNative, "verified_sparse_c", "can_fd_c") => Some("can_fd"),
        (DecoderBackendKind::SaleaeNative, "generic_sparse_saleae", "lin")
        | (DecoderBackendKind::SigrokNative, "verified_sparse_c", "lin_c") => Some("lin"),
        (DecoderBackendKind::SaleaeNative, "generic_sparse_saleae", "simple_parallel")
        | (DecoderBackendKind::SigrokNative, "verified_sparse_c", "parallel_c") => Some("parallel"),
        _ => None,
    }
}

fn native_catalog_entry(
    mut item: SigrokDecoderCatalogItem,
    backend: DecoderBackendKind,
    prefix: &str,
) -> Option<CatalogEntry> {
    let id = item.id.as_deref().filter(|id| decoder_identifier(id))?;
    let mut channel_ids = HashSet::new();
    let channel_count = item.channels.len() + item.optional_channels.len();
    if (item.channels.is_empty() && desktop_protocol(&item, backend).is_none())
        || channel_count > MAX_TRACKS + 1
        || item.options.len() > 64
    {
        return None;
    }
    for channel in item.channels.iter_mut().chain(&mut item.optional_channels) {
        let key = channel.id.as_deref().filter(|id| label(id))?;
        if !channel_ids.insert(key.to_owned()) {
            return None;
        }
        channel.name = Some(
            channel
                .name
                .take()
                .filter(|name| label(name))
                .unwrap_or_else(|| key.to_owned()),
        );
        channel.desc = None;
        channel.idn = None;
        channel.type_name = None;
    }
    let mut option_ids = HashSet::new();
    item.options
        .retain(|option| supported_option(option) && option_ids.insert(option.id.clone()));
    for option in &mut item.options {
        option.desc = None;
        option.idn = None;
    }
    let name = item
        .name
        .take()
        .filter(|name| label(name))
        .unwrap_or_else(|| id.to_owned());
    item.name = Some(name.clone());
    item.longname = None;
    item.license = None;
    item.desc = None;
    item.inputs.clear();
    item.outputs.clear();
    item.tags.clear();
    item.annotations.clear();
    item.annotation_rows.clear();
    item.binary.clear();
    Some(CatalogEntry {
        id: format!("{prefix}:{id}"),
        name,
        backend,
        native: Some(item),
    })
}

fn discover_catalog() -> Vec<CatalogEntry> {
    let mut catalog = [("uart", "Async Serial"), ("i2c", "I2C"), ("spi", "SPI")]
        .into_iter()
        .map(|(id, name)| CatalogEntry {
            id: format!("builtin:{id}"),
            name: name.into(),
            backend: DecoderBackendKind::LegacyRust,
            native: None,
        })
        .collect::<Vec<_>>();
    if cfg!(unix) {
        if let Ok(items) = SaleaeNativeDecoder::from_env_cached()
            .and_then(|decoder| decoder.runnable_decoder_catalog())
        {
            catalog.extend(
                items
                    .into_iter()
                    .filter(|item| item.runner_status.as_deref() == Some("generic_sparse_saleae"))
                    .filter_map(|item| {
                        native_catalog_entry(item, DecoderBackendKind::SaleaeNative, "saleae")
                    })
                    .take(MAX_CATALOG_ENTRIES - catalog.len()),
            );
        }
        if let Ok(decoder) = SigrokNativeDecoder::from_env_cached() {
            let items = decoder
                .decoder_catalog()
                .map(|catalog| catalog.decoders)
                .or_else(|_| decoder.isolated_c_decoder_catalog())
                .unwrap_or_default();
            catalog.extend(
                items
                    .into_iter()
                    .filter(|item| {
                        matches!(
                            item.runner_status.as_deref(),
                            Some(
                                "verified_sparse_c"
                                    | "generic_sparse_c"
                                    | "verified_sparse_python"
                                    | "generic_sparse_python"
                            )
                        )
                    })
                    .filter_map(|item| {
                        native_catalog_entry(item, DecoderBackendKind::SigrokNative, "sigrok")
                    })
                    .take(MAX_CATALOG_ENTRIES.saturating_sub(catalog.len())),
            );
        }
    }
    let mut ids = HashSet::new();
    catalog.retain(|entry| ids.insert(entry.id.clone()));
    catalog
}

fn visible_catalog(runnable: &[CatalogEntry]) -> Vec<CatalogEntry> {
    let mut visible = runnable.to_vec();
    if !cfg!(unix) {
        return visible;
    }
    let Ok(decoder) = SigrokNativeDecoder::from_env_cached() else { return visible; };
    let catalog = decoder.cached_decoder_catalog()
        .or_else(|| decoder.isolated_c_decoder_catalog().ok())
        .unwrap_or_default();
    let mut ids = runnable.iter().map(|entry| entry.id.clone()).collect::<HashSet<_>>();
    for item in catalog {
        let Some(id) = item.id.filter(|id| label(id)) else { continue; };
        let catalog_id = format!("sigrok:{id}");
        if visible.len() >= MAX_VISIBLE_CATALOG_ENTRIES { break; }
        if !ids.insert(catalog_id.clone()) { continue; }
        let name = item.name.filter(|name| label(name)).unwrap_or_else(|| id.clone());
        visible.push(CatalogEntry {
            id: catalog_id,
            name: name.clone(),
            backend: DecoderBackendKind::SigrokNative,
            native: Some(SigrokDecoderCatalogItem {
                id: Some(id), name: Some(name),
                longname: item.longname.filter(|name| label(name)),
                desc: None, license: None,
                kind: item.kind.filter(|kind| matches!(kind.as_str(), "c" | "python")),
                runner_status: Some("remote_unavailable".into()),
                inputs: vec![], outputs: vec![], tags: vec![], channels: vec![],
                optional_channels: vec![], options: vec![], annotations: vec![],
                annotation_rows: vec![], binary: vec![],
            }),
        });
    }
    visible
}

fn invalid_settings() -> (StatusCode, &'static str) {
    (
        StatusCode::BAD_REQUEST,
        "Invalid decoder settings for the host catalog",
    )
}

fn capture_changed() -> (StatusCode, &'static str) {
    (
        StatusCode::CONFLICT,
        "Capture changed; refresh the host snapshot",
    )
}

fn check_capture(service: &Service, id: &str, capture: &CaptureRef) -> ApiResult<CaptureContext> {
    let context = service
        .workbench
        .context(id)
        .map_err(|_| capture_changed())?;
    if context.capture != *capture {
        return Err(capture_changed());
    }
    if !context.finalized {
        return Err((
            StatusCode::CONFLICT,
            "Decode becomes available when recording finishes",
        ));
    }
    Ok(context)
}

fn parse<T: DeserializeOwned>(body: &[u8]) -> ApiResult<T> {
    serde_json::from_slice(body).map_err(|_| (StatusCode::BAD_REQUEST, "Invalid analysis request"))
}

async fn run(
    service: Arc<Service>,
    work: impl FnOnce(&Service) -> ApiResult<Vec<u8>> + Send + 'static,
) -> Response {
    let Ok(permit) = service.analysis.permit.clone().try_acquire_owned() else {
        return failure(
            StatusCode::TOO_MANY_REQUESTS,
            "Host is decoding; retry shortly",
        );
    };
    let result = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        work(&service)
    })
    .await
    .unwrap_or_else(|_| Err((StatusCode::INTERNAL_SERVER_ERROR, "Host analysis failed")));
    answer(result)
}

fn answer(result: ApiResult<Vec<u8>>) -> Response {
    match result {
        Ok(body) => ([(header::CONTENT_TYPE, "application/json")], body).into_response(),
        Err((status, message)) => failure(status, message),
    }
}

fn encode(value: impl Serialize) -> ApiResult<Vec<u8>> {
    let body = serde_json::to_vec(&value).map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Could not encode analysis response",
        )
    })?;
    if body.len() > MAX_RESPONSE_BYTES {
        return Err((
            StatusCode::PAYLOAD_TOO_LARGE,
            "Analysis response exceeded the host limit; zoom in",
        ));
    }
    Ok(body)
}

#[derive(Clone, Serialize)]
struct HlaExtensionPackage {
    path: String,
    manifest: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    readme: Option<String>,
}

fn discover_hla_extensions() -> Vec<HlaExtensionPackage> {
    let mut seen_dirs = HashSet::new();
    let mut packages = Vec::new();
    for data_dir in user_data_dirs() {
        let store = data_dir.join("hlas");
        let Ok(entries) = std::fs::read_dir(&store) else {
            continue;
        };
        let mut dirs: Vec<std::path::PathBuf> = entries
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
            if !seen_dirs.insert(canonical_str.clone()) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&canonical) else {
                continue;
            };
            let Ok(manifest) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            let has_hla = manifest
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
                });
            if !has_hla {
                continue;
            }
            let readme = ["README.md", "readme.md", "README.txt"]
                .into_iter()
                .find_map(|name| std::fs::read_to_string(dir.join(name)).ok());
            packages.push(HlaExtensionPackage {
                path: canonical_str,
                manifest,
                readme,
            });
        }
    }
    packages
}

fn is_installed_hla(manifest_path: &str, entry_point: &str) -> bool {
    let Ok(requested) = std::fs::canonicalize(manifest_path) else {
        return false;
    };
    let requested_str = requested.to_string_lossy();
    discover_hla_extensions().into_iter().any(|pkg| {
        pkg.path == requested_str
            && pkg
                .manifest
                .get("extensions")
                .and_then(Value::as_object)
                .is_some_and(|exts| {
                    exts.values().any(|feature| {
                        feature.get("type").and_then(Value::as_str) == Some("HighLevelAnalyzer")
                            && feature.get("entryPoint").and_then(Value::as_str)
                                == Some(entry_point)
                    })
                })
    })
}

async fn hla_extensions(State(service): State<Arc<Service>>) -> Response {
    run(service, |_| encode(discover_hla_extensions())).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InspectHlaRequest {
    manifest_path: String,
    entry_point: String,
}

async fn inspect_hla(State(service): State<Arc<Service>>, body: Bytes) -> Response {
    let input = match parse::<InspectHlaRequest>(&body) {
        Ok(input) => input,
        Err((status, message)) => return failure(status, message),
    };
    if !is_installed_hla(&input.manifest_path, &input.entry_point) {
        return failure(StatusCode::BAD_REQUEST, invalid_settings().1);
    }
    run(service, move |_| {
        let settings = serde_json::from_value(serde_json::json!({
            "manifest_path": input.manifest_path,
            "entry_point": input.entry_point,
            "settings": {},
            "upstream_id": "inspect-only",
            "upstream": {
                "protocol": "Uart",
                "settings": {
                    "channel": 0,
                    "baud_rate": 115200,
                    "inverted": false,
                    "data_bits": 8,
                    "stop_bits": 1,
                    "parity": "none",
                    "msb_first": false
                }
            }
        }))
        .map_err(|_| invalid_settings())?;
        let metadata = HlaDecoder::discover()
            .and_then(|decoder| decoder.inspect(&settings))
            .map_err(|_| {
                (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "Host could not inspect HLA extension",
                )
            })?;
        encode(metadata)
    })
    .await
}

async fn cancel_hla() -> Response {
    HlaDecoder::cancel_all();
    ([(header::CONTENT_TYPE, "application/json")], r#"{"ok":true}"#).into_response()
}

async fn catalog(State(service): State<Arc<Service>>) -> Response {
    run(service, |service| {
        encode(visible_catalog(service.analysis.catalog.get_or_init(discover_catalog)))
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AnalyzerSpec {
    id: String,
    catalog_id: String,
    settings: Value,
    display_radix: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NativeSettings {
    channels: BTreeMap<String, Option<u8>>,
    options: BTreeMap<String, NativeOptionValue>,
}

struct Analyzer {
    request: AnalyzerFrameTableRequest,
    tracks: Vec<AnalyzerTrackRequest>,
    channels: Vec<u8>,
}

fn builtin_settings(id: &str, settings: Value) -> ApiResult<AnalyzerDecodeSettings> {
    let (protocol, fields): (&str, &[&str]) = match id {
        "builtin:uart" => (
            "Uart",
            &[
                "channel",
                "baud_rate",
                "inverted",
                "data_bits",
                "stop_bits",
                "parity",
                "msb_first",
            ],
        ),
        "builtin:i2c" => ("I2c", &["sda_channel", "scl_channel"]),
        "builtin:spi" => (
            "Spi",
            &[
                "mosi_channel",
                "miso_channel",
                "clock_channel",
                "enable_channel",
                "enable_active_low",
                "clock_polarity",
                "clock_phase",
                "bits_per_transfer",
                "msb_first",
            ],
        ),
        _ => return Err(invalid_settings()),
    };
    if !settings
        .as_object()
        .is_some_and(|values| values.keys().all(|key| fields.contains(&key.as_str())))
    {
        return Err(invalid_settings());
    }
    serde_json::from_value(serde_json::json!({"protocol":protocol,"settings":settings}))
        .map_err(|_| invalid_settings())
}

fn native_settings(
    item: &SigrokDecoderCatalogItem,
    input: NativeSettings,
) -> ApiResult<AnalyzerDecodeSettings> {
    let known_channels = item.channels.iter().chain(&item.optional_channels);
    if input.channels.keys().any(|id| {
        !known_channels
            .clone()
            .any(|channel| channel.id.as_ref() == Some(id))
    }) || item
        .channels
        .iter()
        .flat_map(|channel| &channel.id)
        .any(|id| !input.channels.get(id).is_some_and(Option::is_some))
        || input.options.iter().any(|(id, value)| {
            !item.options.iter().any(|option| {
                option.id.as_ref() == Some(id)
                    && serde_json::to_value(value)
                        .is_ok_and(|value| option_value_valid(option, &value))
            })
        })
    {
        return Err(invalid_settings());
    }
    let id = item.id.as_ref().ok_or_else(invalid_settings)?;
    let mut assigned = known_channels.filter_map(|channel| {
        let key = channel.id.as_ref()?;
        input.channels.get(key)?.map(|value| (key.as_str(), value))
    });
    let first = assigned.next().ok_or_else(invalid_settings)?;
    let primary_channel = if id == "i2s" {
        std::iter::once(first)
            .chain(assigned)
            .find(|(key, _)| key.eq_ignore_ascii_case("data") || *key == "sd")
            .unwrap_or(first)
            .1
    } else {
        first.1
    };
    let channels = item
        .channels
        .iter()
        .chain(&item.optional_channels)
        .flat_map(|channel| &channel.id)
        .map(|id| (id.clone(), input.channels.get(id).copied().flatten()))
        .collect();
    let options = item
        .options
        .iter()
        .filter_map(|option| {
            let id = option.id.as_ref()?;
            let value = input
                .options
                .get(id)
                .cloned()
                .or_else(|| serde_json::from_value(option.default.clone()).ok())?;
            Some((id.clone(), value))
        })
        .collect();
    Ok(AnalyzerDecodeSettings::Native(NativeDecodeSettings {
        decoder_id: id.clone(),
        protocol_name: item.name.clone().unwrap_or_else(|| id.clone()),
        primary_channel,
        channels,
        options,
    }))
}

fn catalog_roles<'a>(
    item: &'a SigrokDecoderCatalogItem,
    settings: &AnalyzerDecodeSettings,
) -> Option<Vec<(u8, &'a str)>> {
    let AnalyzerDecodeSettings::Native(settings) = settings else {
        return None;
    };
    Some(
        item.channels
            .iter()
            .chain(&item.optional_channels)
            .filter_map(|channel| {
                let id = channel.id.as_ref()?;
                settings
                    .channels
                    .get(id)?
                    .map(|value| (value, channel.name.as_deref().unwrap_or(id)))
            })
            .collect(),
    )
}

fn desktop_option_valid(
    protocol: &str,
    backend: DecoderBackendKind,
    key: &str,
    value: &NativeOptionValue,
) -> bool {
    use NativeOptionValue::{Boolean, Float, Integer, Text};
    let saleae = backend == DecoderBackendKind::SaleaeNative;
    match (protocol, key, value) {
        ("can", "bitrate", Integer(rate)) => (10_000..=if saleae {
            25_000_000
        } else {
            i64::from(i32::MAX)
        })
            .contains(rate),
        ("can_fd", "nominal_bitrate" | "fast_bitrate", Integer(rate)) => {
            (10_000..=i64::from(i32::MAX)).contains(rate)
        }
        ("can" | "can_fd", "sample_point", Integer(point)) => (1..100).contains(point),
        ("can" | "can_fd", "sample_point", Float(point)) => *point > 0.0 && *point < 100.0,
        ("can", "inverted", Boolean(_)) | ("i2s", "signed", Boolean(_)) => true,
        ("lin", "baudrate", Integer(rate)) => (1..=i64::from(i32::MAX)).contains(rate),
        ("lin", "version", Integer(1 | 2)) => true,
        ("i2s", "word_size", Integer(bits)) => (2..=if saleae { 64 } else { 32 }).contains(bits),
        ("i2s", "bit_order", Text(value)) => matches!(value.as_str(), "msb-first" | "lsb-first"),
        ("i2s", "clk_edge", Text(value)) => {
            matches!(value.as_str(), "falling-edge" | "rising-edge")
        }
        ("i2s", "frame_transitions", Text(value)) => matches!(
            value.as_str(),
            "twice-each-word" | "once-each-word" | "twice-every-4-words"
        ),
        ("i2s", "bit_align", Text(value)) => {
            matches!(value.as_str(), "left-aligned" | "right-aligned")
        }
        ("i2s", "bit_shift", Text(value)) => {
            matches!(value.as_str(), "right-shifted by one" | "none")
        }
        ("i2s", "ws_polarity", Text(value)) => matches!(value.as_str(), "right-high" | "left-high"),
        ("parallel", "clock_edge", Text(value)) => {
            matches!(value.as_str(), "rising" | "falling" | "falling-edge")
                || saleae && value == "dual"
        }
        ("parallel", "clock_state", Integer(state)) => {
            (0..=if saleae { 2 } else { 1 }).contains(state)
        }
        ("parallel", "word_size", Integer(0)) => true,
        ("parallel", "endianness", Text(value)) => value == "little",
        _ => false,
    }
}

fn desktop_native_roles(
    settings: &NativeDecodeSettings,
    backend: DecoderBackendKind,
) -> ApiResult<Vec<(u8, &'static str)>> {
    let protocol = settings.decoder_id.as_str();
    let required: &[(&str, &str)] = match protocol {
        "can" | "can_fd" => &[("can_rx", "CAN")],
        "lin" => &[("rx", "Serial")],
        "i2s" => &[("sd", "DATA"), ("sck", "CLOCK"), ("ws", "FRAME")],
        "parallel" => &[("clk", "Clock")],
        _ => return Err(invalid_settings()),
    };
    let data_keys = (protocol == "parallel")
        .then(|| (0..16).map(|index| format!("d{index}")).collect::<Vec<_>>())
        .unwrap_or_default();
    if settings
        .channels
        .keys()
        .any(|key| !required.iter().any(|(id, _)| id == key) && !data_keys.contains(key))
        || settings
            .options
            .iter()
            .any(|(key, value)| !desktop_option_valid(protocol, backend, key, value))
    {
        return Err(invalid_settings());
    }
    let mut roles = data_keys
        .iter()
        .filter_map(|key| Some((settings.channels.get(key).copied().flatten()?, "Data")))
        .collect::<Vec<_>>();
    if protocol == "parallel" && roles.is_empty() {
        return Err(invalid_settings());
    }
    for &(key, role) in required {
        let channel = settings
            .channels
            .get(key)
            .copied()
            .flatten()
            .ok_or_else(invalid_settings)?;
        roles.push((channel, role));
    }
    Ok(roles)
}

fn analyzer(
    context: &CaptureContext,
    id: String,
    name: String,
    backend: DecoderBackendKind,
    settings: AnalyzerDecodeSettings,
    native_roles: Option<Vec<(u8, &str)>>,
) -> ApiResult<Analyzer> {
    let roles: Vec<(u8, &str)> = match &settings {
        AnalyzerDecodeSettings::Uart(uart)
            if uart.baud_rate > 0
                && u64::from(uart.baud_rate) <= context.sample_rate_hz.0 / 2
                && (5..=9).contains(&uart.data_bits) =>
        {
            vec![(uart.channel, "Input")]
        }
        AnalyzerDecodeSettings::I2c(i2c) => {
            vec![(i2c.sda_channel, "SDA"), (i2c.scl_channel, "SCL")]
        }
        AnalyzerDecodeSettings::Spi(spi)
            if (1..=64).contains(&spi.bits_per_transfer)
                && (spi.mosi_channel.is_some() || spi.miso_channel.is_some()) =>
        {
            [
                (spi.mosi_channel, "MOSI"),
                (spi.miso_channel, "MISO"),
                (Some(spi.clock_channel), "Clock"),
                (spi.enable_channel, "Enable"),
            ]
            .into_iter()
            .filter_map(|(channel, role)| channel.map(|channel| (channel, role)))
            .collect()
        }
        AnalyzerDecodeSettings::Native(_) => native_roles.ok_or_else(invalid_settings)?,
        _ => return Err(invalid_settings()),
    };
    let mut used = HashSet::new();
    if roles.iter().any(|(channel, _)| {
        *channel >= context.channel_count
            || !context.enabled_channels.contains(channel)
            || !used.insert(*channel)
    }) {
        return Err(invalid_settings());
    }
    Ok(Analyzer {
        tracks: roles
            .iter()
            .map(|(channel, role)| AnalyzerTrackRequest {
                channel: *channel,
                role: (*role).into(),
            })
            .collect(),
        channels: roles.iter().map(|(channel, _)| *channel).collect(),
        request: AnalyzerFrameTableRequest {
            analyzer_id: id,
            analyzer_name: name,
            backend,
            settings,
            display_radix: "hex".into(),
        },
    })
}

fn desktop_analyzer(
    service: &Service,
    context: &CaptureContext,
    id: String,
    name: String,
    backend: DecoderBackendKind,
    settings: AnalyzerDecodeSettings,
) -> ApiResult<Analyzer> {
    match settings {
        AnalyzerDecodeSettings::Hla(mut hla) => {
            hla.validate().map_err(|_| invalid_settings())?;
            if !is_installed_hla(&hla.manifest_path, &hla.entry_point) {
                return Err(invalid_settings());
            }
            let upstream = desktop_analyzer(
                service,
                context,
                String::new(),
                String::new(),
                DecoderBackendKind::SaleaeNative,
                (*hla.upstream).clone(),
            )?;
            *hla.upstream = upstream.request.settings;
            Ok(Analyzer {
                tracks: upstream.tracks,
                channels: upstream.channels,
                request: AnalyzerFrameTableRequest {
                    analyzer_id: id,
                    analyzer_name: name,
                    backend: DecoderBackendKind::SaleaeNative,
                    settings: AnalyzerDecodeSettings::Hla(hla),
                    display_radix: "hex".into(),
                },
            })
        }
        AnalyzerDecodeSettings::Native(mut settings) => {
            let catalog = service.analysis.catalog.get_or_init(discover_catalog);
            let entries = catalog
                .iter()
                .filter(|entry| backend == DecoderBackendKind::Auto || entry.backend == backend)
                .filter_map(|entry| Some((entry.backend, entry.native.as_ref()?)));
            for (backend, item) in entries.clone() {
                if item.id.as_ref() == Some(&settings.decoder_id) {
                    let input = NativeSettings {
                        channels: settings.channels.clone(),
                        options: settings.options.clone(),
                    };
                    if let Ok(settings) = native_settings(item, input) {
                        let roles = catalog_roles(item, &settings);
                        return analyzer(context, id, name, backend, settings, roles);
                    }
                }
            }
            let (backend, item) = entries
                .into_iter()
                .find(|(backend, item)| {
                    desktop_protocol(item, *backend) == Some(settings.decoder_id.as_str())
                })
                .ok_or_else(invalid_settings)?;
            let roles = desktop_native_roles(&settings, backend)?;
            settings.primary_channel = roles.first().ok_or_else(invalid_settings)?.0;
            settings.protocol_name = item
                .name
                .clone()
                .unwrap_or_else(|| settings.decoder_id.clone());
            analyzer(
                context,
                id,
                name,
                backend,
                AnalyzerDecodeSettings::Native(settings),
                Some(roles),
            )
        }
        builtin => {
            let protocol = match builtin {
                AnalyzerDecodeSettings::Uart(_) => "uart",
                AnalyzerDecodeSettings::I2c(_) => "i2c",
                AnalyzerDecodeSettings::Spi(_) => "spi",
                _ => return Err(invalid_settings()),
            };
            let available = matches!(
                backend,
                DecoderBackendKind::SaleaeNative | DecoderBackendKind::SigrokNative
            ) && service
                .analysis
                .catalog
                .get_or_init(discover_catalog)
                .iter()
                .any(|entry| {
                    entry.backend == backend
                        && entry
                            .native
                            .as_ref()
                            .and_then(|item| desktop_protocol(item, backend))
                            == Some(protocol)
                });
            let backend = if available {
                backend
            } else {
                DecoderBackendKind::LegacyRust
            };
            analyzer(context, id, name, backend, builtin, None)
        }
    }
}

pub(crate) fn render_desktop_tracks(
    service: &Service,
    context: &CaptureContext,
    requests: Vec<AnalyzerRenderRequest>,
    waveform: &WaveformRequest,
) -> Vec<AnalyzerRenderResult> {
    let Ok(session) = service
        .workbench
        .existing_session(&context.capture.session_id)
    else {
        return requests
            .into_iter()
            .map(|request| AnalyzerRenderResult {
                analyzer_id: request.analyzer_id,
                tracks: Vec::new(),
                error: Some("Capture changed; refresh the host snapshot".into()),
            })
            .collect();
    };
    let mut results = vec![None; requests.len()];
    let mut valid_indices = Vec::new();
    let mut valid_requests = Vec::new();
    for (index, mut request) in requests.into_iter().enumerate() {
        let id = request.analyzer_id.clone();
        match desktop_analyzer(
            service,
            context,
            id.clone(),
            String::new(),
            request.backend,
            request.settings,
        ) {
            Ok(analyzer) => {
                if !request.tracks.iter().all(|track| {
                    analyzer.channels.contains(&track.channel) && track.role.len() <= 128
                }) {
                    results[index] = Some(AnalyzerRenderResult {
                        analyzer_id: id,
                        tracks: Vec::new(),
                        error: Some(invalid_settings().1.into()),
                    });
                    continue;
                }
                request.backend = analyzer.request.backend;
                request.settings = analyzer.request.settings;
                valid_indices.push(index);
                valid_requests.push(request);
            }
            Err((_, error)) => {
                results[index] = Some(AnalyzerRenderResult {
                    analyzer_id: id,
                    tracks: Vec::new(),
                    error: Some(error.into()),
                });
            }
        }
    }
    if !valid_requests.is_empty() {
        match session.graph.render_analyzers(&valid_requests, waveform) {
            Ok(rendered) => {
                for (index, item) in valid_indices.into_iter().zip(rendered) {
                    results[index] = Some(item);
                }
            }
            Err(_) => {
                for (index, request) in valid_indices.into_iter().zip(valid_requests) {
                    results[index] = Some(AnalyzerRenderResult {
                        analyzer_id: request.analyzer_id,
                        tracks: Vec::new(),
                        error: Some("Host could not render analyzer tracks".into()),
                    });
                }
            }
        }
    }
    results.into_iter().flatten().collect()
}

pub(crate) fn sanitize_metadata(
    service: &Service,
    context: &CaptureContext,
    metadata: &mut SaleaeAnalyzerMetadata,
) -> ApiResult<()> {
    let mut validated_hla = false;
    if let Some(settings) = metadata.decode_settings.take() {
        validated_hla = matches!(settings, AnalyzerDecodeSettings::Hla(_));
        let validated = desktop_analyzer(
            service,
            context,
            String::new(),
            String::new(),
            metadata.decoder_backend,
            settings,
        )?;
        metadata.decode_settings = Some(validated.request.settings);
    } else if metadata.analyzer_type.eq_ignore_ascii_case("hla")
        || metadata.saleae_metadata.get("hla").is_some()
    {
        return Err(invalid_settings());
    }
    let mut details = serde_json::Map::new();
    for key in [
        "uiAnalyzerId",
        "nativeCatalogKind",
        "nativeRunnerStatus",
        "nativeCatalogChannels",
        "nativeCatalogOptions",
    ] {
        if let Some(value) = metadata.saleae_metadata.get(key) {
            details.insert(key.into(), value.clone());
        }
    }
    if validated_hla {
        if let Some(hla_meta) = metadata.saleae_metadata.get("hla") {
            let manifest_path = hla_meta.get("manifestPath").and_then(Value::as_str);
            let entry_point = hla_meta.get("entryPoint").and_then(Value::as_str);
            if let (Some(manifest_path), Some(entry_point)) = (manifest_path, entry_point) {
                if is_installed_hla(manifest_path, entry_point) {
                    details.insert("hla".into(), hla_meta.clone());
                }
            }
        }
    }
    metadata.saleae_metadata = details.into();
    Ok(())
}

async fn replace_desktop_analyzers(
    State(service): State<Arc<Service>>,
    Extension(client): Extension<Client>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    if !service.settings.can_edit {
        return failure(
            StatusCode::FORBIDDEN,
            "The host has not allowed analyzer edits",
        );
    }
    if let Err(error) = service.require_controller(&id, &client) {
        return failure(StatusCode::FORBIDDEN, error);
    }
    let mut request = match parse::<ReplaceAnalyzersRequest>(&body) {
        Ok(input) => input,
        Err((status, message)) => return failure(status, message),
    };
    run(service, move |service| {
        let context = check_capture(service, &id, &request.capture)?;
        if request.analyzers.len() > 32 {
            return Err(invalid_settings());
        }
        for metadata in &mut request.analyzers {
            sanitize_metadata(service, &context, metadata)?;
        }
        let existing = service
            .workbench
            .gui_snapshot(&id)
            .map_err(|_| capture_changed())?;
        request
            .analyzers
            .extend(existing.analyzers.into_iter().filter_map(|entry| {
                let mut metadata = entry.metadata.clone();
                sanitize_metadata(service, &context, &mut metadata)
                    .err()
                    .map(|_| entry.metadata)
            }));
        let value = service
            .workbench
            .replace_analyzers(
                Caller {
                    id: &client.id,
                    source: AnnotationSource::User,
                },
                &request,
            )
            .map_err(|_| {
                (
                    StatusCode::CONFLICT,
                    "Capture or analyzer settings changed; refresh the snapshot",
                )
            })?;
        encode(value)
    })
    .await
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum DesktopQuery {
    Slice {
        request: AnalyzerFrameTableRequest,
        start: usize,
        end: usize,
    },
    Table {
        requests: Vec<AnalyzerFrameTableRequest>,
        query: String,
        start: usize,
        end: usize,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DesktopAnalysis {
    capture: CaptureRef,
    query: DesktopQuery,
}

async fn desktop_query(
    State(service): State<Arc<Service>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let input = match parse::<DesktopAnalysis>(&body) {
        Ok(input) => input,
        Err((status, message)) => return failure(status, message),
    };
    run(service, move |service| {
        let context = check_capture(service, &id, &input.capture)?;
        let session = service
            .workbench
            .existing_session(&id)
            .map_err(|_| capture_changed())?;
        let validate = |request: AnalyzerFrameTableRequest| -> ApiResult<AnalyzerFrameTableRequest> {
            if !identifier(&request.analyzer_id)
                || request.analyzer_name.len() > 640
                || request.display_radix.len() > 64
            {
                return Err(invalid_settings());
            }
            let mut analyzer = desktop_analyzer(
                service,
                &context,
                request.analyzer_id,
                request.analyzer_name,
                request.backend,
                request.settings,
            )?;
            analyzer.request.display_radix = request.display_radix;
            Ok(analyzer.request)
        };
        let decode_failed = |_| {
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                "Host decoder could not decode this capture with these settings",
            )
        };
        let page_valid = |start: usize, end: usize| end >= start && end - start <= 1024;
        let result = match input.query {
            DesktopQuery::Slice {
                request,
                start,
                end,
            } if page_valid(start, end) => {
                let request = validate(request)?;
                let (count, rows) = session
                    .graph
                    .decode_frame_slice_with_backend(
                        &request.settings,
                        request.backend,
                        start,
                        end,
                    )
                    .map_err(decode_failed)?;
                encode(serde_json::json!({"frame_count": count, "frames": rows}))
            }
            DesktopQuery::Table {
                requests,
                query,
                start,
                end,
            } if requests.len() <= 32 && query.len() <= 512 && page_valid(start, end) => {
                let validated = requests
                    .into_iter()
                    .map(validate)
                    .collect::<ApiResult<Vec<_>>>()?;
                let window = if query.is_empty() {
                    session
                        .graph
                        .decode_frame_table_window(&validated, start, end)
                } else {
                    session
                        .graph
                        .decode_frame_table_search_window(&validated, &query, start, end)
                }
                .map_err(decode_failed)?;
                encode(window)
            }
            _ => Err(invalid_settings()),
        };
        check_capture(service, &id, &input.capture)?;
        result
    })
    .await
}

fn analyzers(
    service: &Service,
    context: &CaptureContext,
    specs: Vec<AnalyzerSpec>,
) -> ApiResult<Vec<Analyzer>> {
    if specs.is_empty() || specs.len() > MAX_ANALYZERS {
        return Err((
            StatusCode::BAD_REQUEST,
            "Use one to four analyzers per request",
        ));
    }
    let catalog = service.analysis.catalog.get_or_init(discover_catalog);
    let mut ids = HashSet::new();
    let mut analyzers = Vec::new();
    for spec in specs {
        if !identifier(&spec.id) || !ids.insert(spec.id.clone()) {
            return Err(invalid_settings());
        }
        let entry = catalog
            .iter()
            .find(|entry| entry.id == spec.catalog_id)
            .ok_or_else(invalid_settings)?;
        let settings = match &entry.native {
            Some(item) => native_settings(
                item,
                serde_json::from_value(spec.settings).map_err(|_| invalid_settings())?,
            )?,
            None => builtin_settings(&entry.id, spec.settings)?,
        };
        let roles = entry
            .native
            .as_ref()
            .and_then(|item| catalog_roles(item, &settings));
        let mut configured = analyzer(
            context,
            spec.id,
            entry.name.clone(),
            entry.backend,
            settings,
            roles,
        )?;
        if let Some(radix) = spec.display_radix {
            if !matches!(
                radix.as_str(),
                "Binary" | "Decimal" | "Hexadecimal" | "Ascii"
            ) {
                return Err(invalid_settings());
            }
            configured.request.display_radix = radix;
        }
        analyzers.push(configured);
    }
    if analyzers
        .iter()
        .map(|analyzer| analyzer.tracks.len())
        .sum::<usize>()
        > MAX_TRACKS
    {
        return Err((StatusCode::BAD_REQUEST, "Use at most 32 analyzer tracks"));
    }
    Ok(analyzers)
}

fn decoded(
    service: &Service,
    capture: &CaptureRef,
    analyzer: &Analyzer,
) -> ApiResult<Arc<PreparedAnalyzerFrames>> {
    let request = &analyzer.request;
    {
        let mut cache = service.analysis.cache.lock().unwrap();
        if let Some(index) = cache.iter().position(|entry| {
            entry.capture == *capture
                && entry.backend == request.backend
                && entry.settings == request.settings
        }) {
            let entry = cache.remove(index).unwrap();
            let result = entry.decoded.clone();
            cache.push_back(entry);
            return result;
        }
    }
    let result = service
        .workbench
        .decode_viewer_frames(
            capture,
            &request.settings,
            request.backend,
            &analyzer.channels,
        )
        .map(Arc::new)
        .map_err(|error| match error {
            WorkbenchError::ResourceLimit(_) => (
                StatusCode::PAYLOAD_TOO_LARGE,
                "Capture exceeds the host decode budget; trim it on the host",
            ),
            WorkbenchError::CaptureVersionConflict
            | WorkbenchError::SessionNotFound
            | WorkbenchError::Read(_) => capture_changed(),
            _ => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "Host decoder could not decode this capture with these settings",
            ),
        });
    let bytes = result.as_ref().map_or(0, |frames| frames.allocated_bytes());
    if bytes > MAX_CACHE_BYTES {
        return Err((
            StatusCode::PAYLOAD_TOO_LARGE,
            "Decoder produced too much data; trim the capture on the host",
        ));
    }
    if !matches!(&result, Err((StatusCode::CONFLICT, _))) {
        let mut cache = service.analysis.cache.lock().unwrap();
        let mut retained = cache.iter().map(|entry| entry.bytes).sum::<u64>();
        while cache.len() >= MAX_CACHE_ENTRIES || retained + bytes > MAX_CACHE_BYTES {
            retained -= cache.pop_front().unwrap().bytes;
        }
        cache.push_back(CacheEntry {
            capture: capture.clone(),
            backend: request.backend,
            settings: request.settings.clone(),
            decoded: result.clone(),
            bytes,
        });
    }
    result
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Window {
    start_sample: u64,
    sample_count: u64,
    pixels: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Tracks {
    capture: CaptureRef,
    analyzers: Vec<AnalyzerSpec>,
    window: Window,
}

async fn tracks(
    State(service): State<Arc<Service>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let input = match parse::<Tracks>(&body) {
        Ok(input) => input,
        Err((status, message)) => return failure(status, message),
    };
    run(service, move |service| {
        let context = check_capture(service, &id, &input.capture)?;
        let window = input.window;
        if window.sample_count == 0
            || !(1..=4096).contains(&window.pixels)
            || window.start_sample.saturating_add(window.sample_count) > context.sample_count.0
        {
            return Err((
                StatusCode::BAD_REQUEST,
                "Use an explicit analysis window within the capture",
            ));
        }
        let waveform = WaveformRequest {
            start_sample: window.start_sample,
            sample_count: window.sample_count,
            pixels: window.pixels,
            channels: Vec::new(),
        };
        let results = analyzers(service, &context, input.analyzers)?
            .into_iter()
            .map(|analyzer| {
                let tracks = decoded(service, &input.capture, &analyzer).and_then(|frames| {
                    frames
                        .render_tracks(&analyzer.tracks, &waveform)
                        .map_err(|_| {
                            (
                                StatusCode::UNPROCESSABLE_ENTITY,
                                "Host could not render analyzer tracks",
                            )
                        })
                });
                match tracks {
                    Ok(tracks) => AnalyzerRenderResult {
                        analyzer_id: analyzer.request.analyzer_id,
                        tracks,
                        error: None,
                    },
                    Err((_, message)) => AnalyzerRenderResult {
                        analyzer_id: analyzer.request.analyzer_id,
                        tracks: Vec::new(),
                        error: Some(message.into()),
                    },
                }
            })
            .collect::<Vec<_>>();
        check_capture(service, &id, &input.capture)?;
        encode(results)
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Results {
    capture: CaptureRef,
    analyzers: Vec<AnalyzerSpec>,
    query: String,
    start: usize,
    end: usize,
}

#[derive(Serialize)]
struct Table {
    #[serde(flatten)]
    rows: AnalyzerFrameTableWindow,
    errors: BTreeMap<String, &'static str>,
}

async fn results(
    State(service): State<Arc<Service>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let input = match parse::<Results>(&body) {
        Ok(input) => input,
        Err((status, message)) => return failure(status, message),
    };
    if input.query.len() > 512 || input.start >= input.end || input.end - input.start > 100 {
        return failure(
            StatusCode::BAD_REQUEST,
            "Use a search up to 512 bytes and a page of at most 100 rows",
        );
    }
    run(service, move |service| {
        let context = check_capture(service, &id, &input.capture)?;
        let analyzers = analyzers(service, &context, input.analyzers)?;
        let mut errors = BTreeMap::new();
        let sources = analyzers
            .iter()
            .filter_map(
                |analyzer| match decoded(service, &input.capture, analyzer) {
                    Ok(frames) => Some((&analyzer.request, frames)),
                    Err((_, message)) => {
                        errors.insert(analyzer.request.analyzer_id.clone(), message);
                        None
                    }
                },
            )
            .collect::<Vec<_>>();
        let rows = PreparedAnalyzerFrames::table_window(
            sources
                .iter()
                .map(|(request, frames)| (*request, frames.as_ref())),
            &input.query,
            input.start,
            input.end,
        );
        check_capture(service, &id, &input.capture)?;
        encode(Table { rows, errors })
    })
    .await
}

pub(crate) async fn legacy_decode(
    service: Arc<Service>,
    id: String,
    capture: CaptureRef,
    settings: AnalyzerDecodeSettings,
    query: String,
    start: usize,
    end: usize,
) -> Response {
    run(service, move |service| {
        let context = check_capture(service, &id, &capture)?;
        let analyzer = analyzer(
            &context,
            "remote-query".into(),
            "Remote query".into(),
            DecoderBackendKind::LegacyRust,
            settings,
            None,
        )?;
        let frames = decoded(service, &capture, &analyzer)?;
        let rows = PreparedAnalyzerFrames::table_window(
            [(&analyzer.request, frames.as_ref())],
            &query,
            start,
            end,
        );
        check_capture(service, &id, &capture)?;
        encode(rows)
    })
    .await
}

pub(crate) fn router() -> Router<Arc<Service>> {
    Router::new()
        .route("/analyzers/catalog", get(catalog))
        .route("/analyzers/hla", get(hla_extensions))
        .route("/analyzers/hla/inspect", post(inspect_hla))
        .route("/analyzers/hla/cancel", post(cancel_hla))
        .route("/sessions/{id}/analysis/tracks", post(tracks))
        .route("/sessions/{id}/analysis/results", post(results))
        .route("/sessions/{id}/analysis/query", post(desktop_query))
        .route(
            "/sessions/{id}/analysis/configuration",
            post(replace_desktop_analyzers),
        )
        .layer(DefaultBodyLimit::max(32 * 1024))
}
