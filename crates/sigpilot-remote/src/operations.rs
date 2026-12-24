use crate::{auth::Client, failure, response, result, CaptureJob, ControlRequest, Service, SessionControl};
use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, Path, State},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Extension, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sigpilot_core::{AnalyzerDecodeSettings, CaptureSettings};
use sigpilot_graph::{GraphFrameRequest, GraphViewport, ViewIntent, ViewLimits};
use sigpilot_workbench::{
    models::{ApplyAnnotationsRequest, CaptureRef},
    presentation::{SetPresentationRequest, MAX_PRESENTATION_REQUEST_BYTES},
    AnnotationSource, Caller, CaptureContext, WorkbenchError,
};
use std::{
    collections::HashMap,
    io::Read,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

fn devices_conflict(a: &str, b: &str) -> bool {
    a == b || a.is_empty() || b.is_empty()
}

#[derive(Default)]
pub(crate) struct Viewports {
    entries: HashMap<(String, String), (String, Arc<GraphViewport>)>,
}

impl Viewports {
    pub(crate) fn remove_client(&mut self, client_id: &str) {
        self.entries.retain(|(cid, _), _| cid != client_id);
    }

    pub(crate) fn remove_session(&mut self, session_id: &str) {
        self.entries.retain(|(_, sid), _| sid != session_id);
    }
}

fn viewport(s: &Service, client: &Client, reference: &CaptureRef) -> Result<Arc<GraphViewport>, String> {
    let auth = &mut *s.authorization.lock().unwrap();
    if !auth.contains(&client.id) {
        return Err("Browser authorization was revoked".into());
    }
    let mut viewports = s.viewports.lock().unwrap();
    let key = (client.id.clone(), reference.session_id.clone());
    if !viewports.entries.contains_key(&key) {
        let client_count = viewports
            .entries
            .keys()
            .filter(|(cid, _)| cid == &client.id)
            .count();
        if client_count >= 64 {
            return Err("Too many remote viewports".into());
        }
    }
    let entry = viewports.entries.entry(key).or_default();
    if entry.0 != reference.capture_id {
        *entry = (reference.capture_id.clone(), Arc::default());
    }
    Ok(entry.1.clone())
}

fn parse<T: serde::de::DeserializeOwned>(b: &Bytes) -> Result<T, String> {
    serde_json::from_slice(b).map_err(|e| e.to_string())
}
async fn blocking<F>(s: Arc<Service>, f: F) -> Response
where
    F: FnOnce() -> Result<Value, String> + Send + 'static,
{
    let Ok(permit) = s.permits.clone().try_acquire_owned() else {
        return failure(StatusCode::TOO_MANY_REQUESTS, "Host is busy; retry shortly");
    };
    result(
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            f()
        })
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r),
    )
}
fn graph(s: &Service, id: &str) -> Result<Arc<sigpilot_graph::GraphSession>, String> {
    s.workbench
        .existing_session(id)
        .map(|session| session.graph.clone())
        .map_err(|e| e.to_string())
}
fn capture(s: &Service, id: &str, expected: &CaptureRef) -> Result<CaptureContext, String> {
    let current = s.workbench.context(id).map_err(|e| e.to_string())?;
    if expected.session_id != id
        || expected.capture_id != current.capture.capture_id
        || (current.finalized && expected.data_revision != current.capture.data_revision)
    {
        return Err("Capture changed; refresh the host snapshot".into());
    }
    Ok(current)
}
async fn sessions(State(s): State<Arc<Service>>, Extension(client): Extension<Client>) -> Response {
    s.prune_stale_controllers();
    let session_ids = s.workbench.session_ids();
    let remote_sessions = s.remote_sessions.lock().unwrap().clone();
    let imported_sessions = s.imported_sessions.lock().unwrap().clone();
    let can_control = s.settings.can_edit || s.settings.can_capture;
    let mut newly_assigned = Vec::<(String, SessionControl)>::new();
    let controls_snapshot = {
        let mut controls = s.session_controls.lock().unwrap();
        // Prune control entries for sessions that no longer exist in the workbench.
        controls.retain(|sid, _| session_ids.iter().any(|existing| existing == sid));
        if can_control {
            for id in &session_ids {
                // Only auto-assign sessions that have never been claimed yet (e.g. initial host sessions).
                // Explicitly released or timed-out sessions keep an entry with controller_id: None
                // so another browser must click Claim (avoiding silently wiping their local scratchpad).
                if !controls.contains_key(id) {
                    let control = SessionControl {
                        controller_id: Some(client.id.clone()),
                        controller_name: Some(client.name.clone()),
                        pending_request: None,
                    };
                    controls.insert(id.clone(), control.clone());
                    newly_assigned.push((id.clone(), control));
                }
            }
        }
        controls.clone()
    };
    for (id, control) in newly_assigned {
        s.publish_session_control(&id, &control);
    }
    let values = session_ids.into_iter().filter_map(|id| {
        let g = graph(&s, &id).ok()?;
        let c = s.workbench.context(&id).ok()?;
        let metadata = g.metadata()?;
        let bytes = if c.finalized {
            g.capture().map(|capture| capture.samples.len())
                .or_else(|| g.sparse_capture().map(|capture| capture.channels.iter().map(|channel| channel.transitions.len().saturating_mul(8)).sum()))
                .unwrap_or(0)
        } else {
            usize::try_from(metadata.sample_count).unwrap_or(usize::MAX)
                .saturating_mul(usize::from(metadata.unitsize))
        };
        let control = controls_snapshot.get(&id);
        let controlled_by_me = control
            .and_then(|entry| entry.controller_id.as_deref())
            == Some(client.id.as_str());
        let controller = control.and_then(|entry| {
            entry.controller_id.as_ref().map(|cid| {
                json!({
                    "id": cid,
                    "name": entry.controller_name.as_deref().unwrap_or("Browser"),
                })
            })
        });
        let pending_control_request = control.and_then(|entry| entry.pending_request.clone());
        let is_remote_session = remote_sessions.contains(&id);
        let is_imported = imported_sessions.contains(&id);
        Some(json!({
            "id": id,
            "metadata": metadata,
            "bytes": bytes,
            "finalized": c.finalized,
            "capture": c.capture,
            "owned": is_remote_session && controlled_by_me,
            "remote_session": is_remote_session,
            "imported": is_imported,
            "controlled_by_me": controlled_by_me,
            "controller": controller,
            "pending_control_request": pending_control_request,
        }))
    }).collect::<Vec<_>>();
    let (jobs, hardware_busy) = {
        let guard = s.jobs.lock().unwrap();
        let jobs = guard
            .iter()
            .map(|j| {
                let mut v = serde_json::to_value(j).unwrap();
                v["owned"] = json!(j.owner == client.id);
                if j.owner == client.id && (j.state == "running" || j.summary.is_some()) {
                    v["settings"] = json!(j.settings);
                }
                v
            })
            .collect::<Vec<_>>();
        let hardware_busy = guard
            .iter()
            .filter(|j| j.state == "running")
            .map(|j| {
                json!({
                    "device_id": j.settings.device_id,
                    "job_id": j.id,
                    "session_id": j.session_id,
                    "client_id": j.owner,
                    "client_name": j.owner_name,
                })
            })
            .collect::<Vec<_>>();
        (jobs, hardware_busy)
    };
    let clients = s.authorization.lock().unwrap().clients();
    response(json!({
        "sessions": values,
        "captures": jobs,
        "clients": clients,
        "hardware_busy": hardware_busy,
    }))
}
async fn context(State(s): State<Arc<Service>>, Path(id): Path<String>) -> Response {
    result(s.workbench.context(&id).map(|context| json!(context.capture)).map_err(|error| error.to_string()))
}

async fn snapshot(State(s): State<Arc<Service>>, Extension(client): Extension<Client>, Path(id): Path<String>) -> Response {
    let work = s.clone();
    blocking(s, move || {
        work.workbench
            .gui_snapshot_for(&id, &client.id)
            .map_err(|e| e.to_string())
            .and_then(|mut v| {
                v.analyzers.retain_mut(|entry| crate::analysis::sanitize_metadata(&work, &v.context, &mut entry.metadata).is_ok());
                v.context.derivation = None;
                serde_json::to_value(v).map_err(|e| e.to_string())
            })
    }).await
}

async fn edit_presentation(
    State(service): State<Arc<Service>>,
    Extension(client): Extension<Client>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    if !service.settings.can_edit {
        return failure(StatusCode::FORBIDDEN, "The host has not allowed capture edits");
    }
    if let Err(error) = service.require_controller(&id, &client) {
        return failure(StatusCode::FORBIDDEN, error);
    }
    let request = match parse::<SetPresentationRequest>(&body) {
        Ok(request) if request.capture.session_id == id => request,
        _ => return failure(StatusCode::BAD_REQUEST, "Invalid capture presentation request"),
    };
    match service.workbench.set_presentation(request) {
        Ok(status) => response(json!(status)),
        Err(error @ (WorkbenchError::SessionNotFound | WorkbenchError::CaptureVersionConflict
            | WorkbenchError::PresentationVersionConflict(_) | WorkbenchError::Read(_))) => {
            failure(StatusCode::CONFLICT, error)
        }
        Err(error) => failure(StatusCode::BAD_REQUEST, error),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Frame {
    capture: CaptureRef,
    request: GraphFrameRequest,
}
async fn frame(State(s): State<Arc<Service>>, Extension(client): Extension<Client>, Path(id): Path<String>, body: Bytes) -> Response {
    let input = match parse::<Frame>(&body) {
        Ok(v) => v,
        Err(e) => return failure(StatusCode::BAD_REQUEST, e),
    };
    let mut request = input.request;
    if request.waveform.pixels == 0
        || request.waveform.pixels > 4096
        || request.waveform.channels.len() > 32
        || request.analyzer_view.as_ref().is_some_and(|view| !(1..=4096).contains(&view.pixels) || view.sample_count == 0)
        || request.analyzers.len() > 32
        || request.analyzers.iter().map(|item| item.tracks.len()).sum::<usize>() > 64
    {
        return failure(
            StatusCode::BAD_REQUEST,
            "Use up to 4096 pixels, 32 channels and 64 analyzer tracks",
        );
    }
    let analyzers = std::mem::take(&mut request.analyzers);
    let Ok(permit) = s.permits.clone().try_acquire_owned() else {
        return failure(StatusCode::TOO_MANY_REQUESTS, "Host is busy; retry shortly");
    };
    let value = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, String> {
        let _permit = permit;
        let context = capture(&s, &id, &input.capture)?;
        let g = graph(&s, &id)?;
        let view = viewport(&s, &client, &input.capture)?;
        let mut frame = g.render_frame_with_viewport(&request, &view).map_err(|e| e.to_string())?;
        if context.finalized && !analyzers.is_empty() {
            let _analysis = s.analysis.permit.try_acquire().map_err(|_| "Host analyzer is busy; retry shortly")?;
            let mut waveform = request.analyzer_view.clone().unwrap_or_else(|| {
                let (start_sample, sample_count) = frame.data_view.sample_window(frame.sample_count);
                sigpilot_waveform::WaveformRequest { start_sample, sample_count, pixels: frame.tile.pixels, channels: Vec::new() }
            });
            waveform.sample_count = waveform.sample_count.min(frame.sample_count.saturating_sub(waveform.start_sample));
            if waveform.sample_count > 0 {
                frame.analyzers = crate::analysis::render_desktop_tracks(&s, &context, analyzers, &waveform);
            }
        }
        capture(&s, &id, &input.capture)?;
        let bytes = sigpilot_graph::transport::encode_graph_frame(frame).map_err(|e| e.to_string())?;
        if bytes.len() > 8 * 1024 * 1024 {
            return Err("Graph frame exceeds the remote response limit".into());
        }
        Ok(bytes)
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);
    match value {
        Ok(bytes) => ([(header::CONTENT_TYPE, "application/octet-stream")], bytes).into_response(),
        Err(e) => failure(StatusCode::CONFLICT, e),
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum ViewAction {
    Gesture { intent: ViewIntent },
    Limits { limits: ViewLimits },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ViewRequest {
    capture: CaptureRef,
    action: ViewAction,
}

async fn view(State(s): State<Arc<Service>>, Extension(client): Extension<Client>, Path(id): Path<String>, body: Bytes) -> Response {
    let input = match parse::<ViewRequest>(&body) {
        Ok(input) => input,
        Err(error) => return failure(StatusCode::BAD_REQUEST, error),
    };
    result((|| {
        let current = capture(&s, &id, &input.capture)?;
        let viewport = viewport(&s, &client, &input.capture)?;
        let total = current.sample_count.0;
        let value = match input.action {
            ViewAction::Gesture { intent } => viewport.apply_view_intent(total, &intent),
            ViewAction::Limits { limits } => viewport.set_view_limits(total, limits),
        };
        Ok(json!(value))
    })())
}
async fn annotations(
    State(s): State<Arc<Service>>,
    Extension(client): Extension<Client>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    if !s.settings.can_edit {
        return failure(
            StatusCode::FORBIDDEN,
            "The host has not allowed annotation edits",
        );
    }
    if let Err(error) = s.require_controller(&id, &client) {
        return failure(StatusCode::FORBIDDEN, error);
    }
    let request = match parse::<ApplyAnnotationsRequest>(&body) {
        Ok(v) => v,
        Err(e) => return failure(StatusCode::BAD_REQUEST, e),
    };
    if request.capture.session_id != id {
        return failure(
            StatusCode::BAD_REQUEST,
            "Capture identity does not match the route",
        );
    }
    result(
        s.workbench
            .apply_annotations(
                Caller {
                    id: &client.id,
                    source: AnnotationSource::User,
                },
                &request,
            )
            .map_err(|e| e.to_string())
            .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
    )
}
async fn undo(
    State(s): State<Arc<Service>>,
    Extension(client): Extension<Client>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    if !s.settings.can_edit {
        return failure(
            StatusCode::FORBIDDEN,
            "The host has not allowed annotation edits",
        );
    }
    if let Err(error) = s.require_controller(&id, &client) {
        return failure(StatusCode::FORBIDDEN, error);
    }
    let request = match parse::<sigpilot_workbench::undo::UndoAnnotationsRequest>(&body) {
        Ok(v) => v,
        Err(e) => return failure(StatusCode::BAD_REQUEST, e),
    };
    if request.capture.session_id != id {
        return failure(
            StatusCode::BAD_REQUEST,
            "Capture identity does not match the route",
        );
    }
    result(
        s.workbench
            .undo_annotations(
                Caller {
                    id: &client.id,
                    source: AnnotationSource::User,
                },
                &request,
            )
            .map_err(|e| e.to_string())
            .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
    )
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Decode {
    capture: CaptureRef,
    settings: AnalyzerDecodeSettings,
    query: String,
    start: usize,
    end: usize,
}
fn safe_settings(settings: &AnalyzerDecodeSettings) -> bool {
    matches!(
        settings,
        AnalyzerDecodeSettings::Uart(_)
            | AnalyzerDecodeSettings::I2c(_)
            | AnalyzerDecodeSettings::Spi(_)
    )
}
async fn decode(State(s): State<Arc<Service>>, Path(id): Path<String>, body: Bytes) -> Response {
    let request = match parse::<Decode>(&body) {
        Ok(v) => v,
        Err(e) => return failure(StatusCode::BAD_REQUEST, e),
    };
    if !safe_settings(&request.settings)
        || request.query.len() > 512
        || request.start > request.end
        || request.end - request.start > 100
    {
        return failure(
            StatusCode::BAD_REQUEST,
            "Use UART/I2C/SPI and a decode page of at most 100 rows",
        );
    }
    crate::analysis::legacy_decode(s, id, request.capture, request.settings, request.query, request.start, request.end)
    .await
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Point {
    channel: u8,
    sample: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Measurement {
    capture: CaptureRef,
    request: Point,
}
async fn measurement(
    State(s): State<Arc<Service>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    point_measurement(s, id, body, false).await
}

async fn nearest_transition(State(s): State<Arc<Service>>, Path(id): Path<String>, body: Bytes) -> Response {
    point_measurement(s, id, body, true).await
}

async fn point_measurement(s: Arc<Service>, id: String, body: Bytes, snap: bool) -> Response {
    let request = match parse::<Measurement>(&body) {
        Ok(v) => v,
        Err(e) => return failure(StatusCode::BAD_REQUEST, e),
    };
    let sample = match request.request.sample.parse::<u64>() {
        Ok(v) => v,
        Err(_) => return failure(StatusCode::BAD_REQUEST, "Invalid exact sample"),
    };
    let work = s.clone();
    blocking(s, move || {
        capture(&work, &id, &request.capture)?;
        let graph = graph(&work, &id)?;
        let channel = request.request.channel;
        let value = if snap {
            json!(graph.nearest_transition(channel, sample).map_err(|e| e.to_string())?)
        } else {
            json!(graph.measure_point(channel, sample).map_err(|e| e.to_string())?)
        };
        capture(&work, &id, &request.capture)?;
        Ok(value)
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RangeMeasurement {
    capture: CaptureRef,
    request: sigpilot_waveform::DigitalRangeMeasurementRequest,
}

async fn range_measurement(
    State(s): State<Arc<Service>>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let RangeMeasurement { capture: expected, request } = match parse(&body) {
        Ok(value) => value,
        Err(error) => return failure(StatusCode::BAD_REQUEST, error),
    };
    if request.start_sample >= request.end_sample
        || request.end_sample - request.start_sample > 16 * 1024 * 1024
    {
        return failure(StatusCode::BAD_REQUEST, "Select a range of up to 16 Mi samples");
    }
    let work = s.clone();
    blocking(s, move || {
        capture(&work, &id, &expected)?;
        let session = graph(&work, &id)?;
        let snapshot = session.capture_snapshot().map_err(|error| error.to_string())?;
        if !snapshot.finalized
            || request.end_sample > snapshot.metadata.sample_count
            || !snapshot.metadata.enabled_channels.contains(&request.channel)
        {
            return Err("Select an enabled channel and a range within the finished capture".into());
        }
        let data = session.capture().ok_or_else(|| "Range measurements require a packed capture".to_owned())?;
        let stats = sigpilot_waveform::measure_digital_range(&data, &request)
            .map_err(|error| error.to_string())?;
        capture(&work, &id, &expected)?;
        serde_json::to_value(stats).map_err(|error| error.to_string())
    })
    .await
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Poll {
    after: String,
}
async fn events(
    State(s): State<Arc<Service>>,
    Extension(client): Extension<Client>,
    body: Bytes,
) -> Response {
    let Ok(request) = parse::<Poll>(&body) else {
        return failure(StatusCode::BAD_REQUEST, "Invalid event cursor");
    };
    let Ok(after) = request.after.parse::<u64>() else {
        return failure(StatusCode::BAD_REQUEST, "Invalid event cursor");
    };
    let Ok(_permit) = s.polls.clone().try_acquire_owned() else {
        return failure(
            StatusCode::TOO_MANY_REQUESTS,
            "Event connection limit reached",
        );
    };
    s.authorization.lock().unwrap().touch(&client.id);
    let events = s.events.read(after).await;
    if !s.authorization.lock().unwrap().touch(&client.id) {
        return failure(
            StatusCode::UNAUTHORIZED,
            "Browser authorization was revoked",
        );
    }
    response(events)
}
async fn devices(State(s): State<Arc<Service>>) -> Response {
    let work = s.clone();
    blocking(s, move || {
        work.controller
            .devices()
            .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
    })
    .await
}
async fn capabilities(State(s): State<Arc<Service>>, Path(id): Path<String>) -> Response {
    let work = s.clone();
    blocking(s, move || {
        work.controller
            .capabilities(&id)
            .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
    })
    .await
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum DeviceAction {
    Prepare,
    Pwm { settings: sigpilot_core::PwmSettings },
}

async fn device_action(
    State(s): State<Arc<Service>>,
    Extension(client): Extension<Client>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    if !s.settings.can_capture {
        return failure(StatusCode::FORBIDDEN, "The host has not allowed device control");
    }
    let Ok(action) = parse::<DeviceAction>(&body) else {
        return failure(StatusCode::BAD_REQUEST, "Invalid device settings");
    };
    if let Some(holder) = s
        .jobs
        .lock()
        .unwrap()
        .iter()
        .find(|j| j.state == "running" && j.owner != client.id && devices_conflict(&j.settings.device_id, &id))
        .map(|j| j.owner_name.clone())
    {
        return failure(
            StatusCode::CONFLICT,
            format!("Hardware is currently in use by {holder}"),
        );
    }
    let Ok(_permit) = s.permits.clone().try_acquire_owned() else {
        return failure(StatusCode::TOO_MANY_REQUESTS, "Host is busy; retry shortly");
    };
    result(match action {
        DeviceAction::Prepare => s.controller.prepare(id).await,
        DeviceAction::Pwm { settings } => s.controller.pwm(id, settings).await,
    })
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StartCapture {
    settings: CaptureSettings,
    #[serde(default)]
    analyzers: Vec<AnalyzerDecodeSettings>,
    session_id: Option<String>,
    replace: Option<CaptureRef>,
    protocol_trigger: Option<sigpilot_core::protocol_trigger::ProtocolTriggerConfig>,
}

fn remote_session_id(id: &str) -> bool {
    id.strip_prefix("remote-").is_some_and(|key| key.len() == 32 && key.bytes().all(|byte| byte.is_ascii_hexdigit()))
}
async fn start_capture(
    State(s): State<Arc<Service>>,
    Extension(client): Extension<Client>,
    body: Bytes,
) -> Response {
    if !s.settings.can_capture {
        return failure(
            StatusCode::FORBIDDEN,
            "The host has not allowed remote capture",
        );
    }
    let request = match parse::<StartCapture>(&body) {
        Ok(v) => v,
        Err(e) => return failure(StatusCode::BAD_REQUEST, e),
    };
    if !(1..=60_000).contains(&request.settings.duration_ms)
        || !(1..=4096).contains(&request.settings.buffer_size_mb)
        || request.settings.channel_count == 0
        || request.settings.channel_count > 32
        || request.analyzers.len() > 8
        || request.analyzers.iter().any(|a| !safe_settings(a))
    {
        return failure(StatusCode::BAD_REQUEST,"Remote captures support 1–60000 ms and up to 4096 MiB / 32 channels");
    }
    if let Some(trigger) = &request.protocol_trigger {
        if trigger.max_wait_ms > 60_000 {
            return failure(StatusCode::BAD_REQUEST, "Remote protocol triggers can wait up to 60 seconds");
        }
        if let Err(error) = sigpilot_core::protocol_trigger::validate_request(trigger, &request.settings) {
            return failure(StatusCode::BAD_REQUEST, error);
        }
        let width = sigpilot_core::unitsize_for_channel_count(request.settings.channel_count).unwrap_or(4);
        let planned = u128::from(trigger.pre_trigger_ms.saturating_add(trigger.post_trigger_ms))
            * u128::from(request.settings.sample_rate_hz) * u128::from(width) / 1000;
        if planned > u128::from(request.settings.buffer_size_mb) * 1024 * 1024 {
            return failure(StatusCode::BAD_REQUEST, "The protocol trigger window exceeds the capture buffer");
        }
    }
    // Buffer mode sizes the actual acquisition from rate × duration. The buffer
    // field alone only bounds stream mode. Use the same alignment as the driver.
    let settings = &request.settings;
    let fits = sigpilot_core::unitsize_for_channel_count(settings.channel_count)
        .and_then(|width| {
            sigpilot_core::sample_count_from_settings(settings, width)
                .map(|samples| samples.checked_mul(u64::from(width)))
        })
        .is_ok_and(|bytes| bytes.is_some_and(|n| n <= settings.buffer_size_mb * 1024 * 1024));
    if settings.sample_rate_hz == 0
        || !fits
        || (settings.trigger_enabled && (settings.trigger_channel >= settings.channel_count || settings.trigger_position_percent > 100))
        || settings.enabled_channels.len() > usize::from(settings.channel_count)
        || settings
            .enabled_channels
            .iter()
            .any(|ch| *ch >= settings.channel_count)
    {
        return failure(
            StatusCode::BAD_REQUEST,
            "Check the channels, sample rate, duration and buffer size",
        );
    }
    let session_id = request.session_id.unwrap_or_else(|| format!("remote-{}", uuid::Uuid::new_v4().simple()));
    if !remote_session_id(&session_id) {
        return failure(StatusCode::BAD_REQUEST, "Invalid remote session ID");
    }
    if let Some(expected) = &request.replace {
        if !s.remote_sessions.lock().unwrap().contains(&session_id) {
            return failure(StatusCode::FORBIDDEN, "Only replace a capture created remotely");
        }
        if s.imported_sessions.lock().unwrap().contains(&session_id) {
            return failure(StatusCode::FORBIDDEN, "Cannot overwrite an imported capture file");
        }
        if let Err(error) = s.require_controller(&session_id, &client) {
            return failure(StatusCode::FORBIDDEN, error);
        }
        if !capture(&s, &session_id, expected).is_ok_and(|context| context.finalized) {
            return failure(StatusCode::CONFLICT, "Capture changed or is still in progress");
        }
    }
    let mut jobs = s.jobs.lock().unwrap();
    let mut remote_sessions = s.remote_sessions.lock().unwrap();
    if request.replace.is_none() {
        if remote_sessions.contains(&session_id) || s.workbench.existing_session(&session_id).is_ok() {
            return failure(StatusCode::CONFLICT, "The requested capture tab already exists");
        } else if s.workbench.session_ids().len() >= 32 {
            return failure(
                StatusCode::TOO_MANY_REQUESTS,
                "Close captures on the host before recording more",
            );
        }
    }
    if let Some(busy) = jobs
        .iter()
        .find(|j| j.state == "running" && devices_conflict(&j.settings.device_id, &request.settings.device_id))
    {
        return failure(
            StatusCode::CONFLICT,
            format!("Hardware is currently in use by {}", busy.owner_name),
        );
    }
    let job = CaptureJob {
        id: uuid::Uuid::new_v4().simple().to_string(),
        session_id,
        state: "running".into(),
        error: None,
        summary: None,
        settings: request.settings.clone(),
        owner: client.id.clone(),
        owner_name: client.name.clone(),
        cancel_requested: false,
    };
    jobs.retain(|e| e.session_id != job.session_id);
    while jobs.len() >= 8 {
        jobs.remove(0);
    }
    jobs.push(job.clone());
    remote_sessions.insert(job.session_id.clone());
    let control = SessionControl {
        controller_id: Some(client.id.clone()),
        controller_name: Some(client.name.clone()),
        pending_request: None,
    };
    s.session_controls
        .lock()
        .unwrap()
        .insert(job.session_id.clone(), control.clone());
    drop(remote_sessions);
    drop(jobs);
    let value = serde_json::to_value(&job).unwrap();
    s.publish_session_control(&job.session_id, &control);
    s.events.publish(json!({"kind":"capture_started","session_id":job.session_id}));
    tokio::spawn(async move {
        let future =
            s.controller
                .start(job.session_id.clone(), request.settings, request.analyzers, request.protocol_trigger);
        tokio::pin!(future);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(60);
        let result = loop {
            tokio::select! {
                value=&mut future=>break value,
                _=tokio::time::sleep(std::time::Duration::from_millis(20))=>{
                    if std::time::Instant::now()>=deadline {
                        if let Some(j)=s.jobs.lock().unwrap().iter_mut().find(|j|j.id==job.id) {j.cancel_requested=true;j.error=Some("Remote acquisition reached its 60-second limit".into());}
                    }
                    let requested=s.jobs.lock().unwrap().iter().any(|j|j.id==job.id&&j.cancel_requested);
                    if requested {let _=s.controller.cancel(&job.session_id);}
                }
            }
        };
        let mut jobs = s.jobs.lock().unwrap();
        if result.is_err() && !s.workbench.context(&job.session_id).is_ok_and(|context| context.finalized) {
            s.workbench.release_session(&job.session_id);
            s.remote_sessions.lock().unwrap().remove(&job.session_id);
            s.session_controls.lock().unwrap().remove(&job.session_id);
            s.viewports.lock().unwrap().remove_session(&job.session_id);
        }
        if let Some(j) = jobs.iter_mut().find(|j| j.id == job.id) {
            match result {
                Ok(v) => {
                    j.state = if j.cancel_requested {
                        "cancelled"
                    } else {
                        "completed"
                    }
                    .into();
                    j.summary = Some(v);
                }
                Err(e) => {
                    j.state = if j.cancel_requested {
                        "cancelled"
                    } else {
                        "failed"
                    }
                    .into();
                    j.error = Some(e);
                }
            }
        }
        drop(jobs);
        s.events
            .publish(json!({"kind":"capture_finished","session_id":job.session_id}));
    });
    (
        StatusCode::ACCEPTED,
        [(header::CONTENT_TYPE, "application/json")],
        value.to_string(),
    )
        .into_response()
}
async fn cancel_capture(
    State(s): State<Arc<Service>>,
    Extension(client): Extension<Client>,
    Path(id): Path<String>,
) -> Response {
    if !s.settings.can_capture {
        return failure(StatusCode::FORBIDDEN, "The host has not allowed device control");
    }
    let job = {
        let mut jobs = s.jobs.lock().unwrap();
        jobs.iter_mut()
            .find(|j| j.id == id && j.owner == client.id && j.state == "running")
            .map(|j| {
                j.cancel_requested = true;
                j.clone()
            })
    };
    let Some(job) = job else {
        return failure(
            StatusCode::NOT_FOUND,
            "Active capture does not belong to this browser",
        );
    };
    // The job may still be entering the capture controller. Its independent
    // task retries cancellation after activation, without touching desktop jobs.
    let _ = s.controller.cancel(&job.session_id);
    response(json!({"ok":true}))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Release {
    capture: CaptureRef,
}
async fn release(
    State(s): State<Arc<Service>>,
    Extension(client): Extension<Client>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    if !(s.settings.can_edit || s.settings.can_capture) {
        return failure(
            StatusCode::FORBIDDEN,
            "The host has not allowed closing remote captures",
        );
    }
    if !s.remote_sessions.lock().unwrap().contains(&id) {
        return failure(
            StatusCode::FORBIDDEN,
            "Only close captures created remotely",
        );
    }
    if let Err(error) = s.require_controller(&id, &client) {
        return failure(StatusCode::FORBIDDEN, error);
    }
    let request = match parse::<Release>(&body) {
        Ok(v) => v,
        Err(e) => return failure(StatusCode::BAD_REQUEST, e),
    };
    if s.jobs
        .lock()
        .unwrap()
        .iter()
        .any(|j| j.session_id == id && j.state == "running")
    {
        return failure(
            StatusCode::CONFLICT,
            "Stop the acquisition before closing it",
        );
    }
    if let Err(e) = capture(&s, &id, &request.capture) {
        return failure(StatusCode::CONFLICT, e);
    }
    if !s.workbench.context(&id).is_ok_and(|c| c.finalized) {
        return failure(StatusCode::CONFLICT, "The capture is still being recorded");
    }
    s.workbench.release_session(&id);
    s.remote_sessions.lock().unwrap().remove(&id);
    s.imported_sessions.lock().unwrap().remove(&id);
    s.session_controls.lock().unwrap().remove(&id);
    s.viewports.lock().unwrap().remove_session(&id);
    s.jobs.lock().unwrap().retain(|j| j.session_id != id);
    s.events
        .publish(json!({"kind":"capture_closed","session_id":id}));
    response(json!({"ok":true}))
}

struct Temporary(std::path::PathBuf);
impl Temporary {
    fn new(s: &Service) -> Self {
        Self(
            s.directory
                .join(format!("{}.pxl", uuid::Uuid::new_v4().simple())),
        )
    }
}
impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
async fn download(State(s): State<Arc<Service>>, Path(id): Path<String>) -> Response {
    download_capture(s, id, "pxl".into(), None).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Download {
    capture: CaptureRef,
    name: String,
    notes: String,
}

async fn export(State(s): State<Arc<Service>>, Path((id, format)): Path<(String, String)>, body: Bytes) -> Response {
    let input = match parse::<Download>(&body) {
        Ok(input) if input.name.len() <= 512 && input.notes.len() <= 64 * 1024 => input,
        _ => return failure(StatusCode::BAD_REQUEST, "Invalid export settings"),
    };
    download_capture(s, id, format, Some(input)).await
}

async fn download_capture(s: Arc<Service>, id: String, format: String, input: Option<Download>) -> Response {
    let filename = match format.as_str() {
        "pxl" => "attachment; filename=\"sigpilot-capture.pxl\"",
        "sigcap" => "attachment; filename=\"sigpilot-capture.sigcap\"",
        "sal" => "attachment; filename=\"sigpilot-capture.sal\"",
        "pxcap" => "attachment; filename=\"sigpilot-capture.pxcap\"",
        "sr" => "attachment; filename=\"sigpilot-capture.sr\"",
        "vcd" => "attachment; filename=\"sigpilot-capture.vcd\"",
        _ => return failure(StatusCode::BAD_REQUEST, "Unsupported capture format"),
    };
    let Ok(permit) = s.permits.clone().try_acquire_owned() else {
        return failure(StatusCode::TOO_MANY_REQUESTS, "Host is busy; retry shortly");
    };
    let value = tokio::task::spawn_blocking(move || -> Result<Vec<u8>, String> {
        let _permit = permit;
        let path = Temporary::new(&s);
        let mut metadata = sigpilot_file::SaleaeSessionMetadata::default();
        if let Some(input) = input {
            if !capture(&s, &id, &input.capture)?.finalized {
                return Err("Finish the capture before saving it".into());
            }
            metadata.name = input.name;
            metadata.notes = input.notes;
        }
        if format == "pxl" {
            s.workbench.save_project(&id, &path.0, metadata)?;
        } else if format == "sigcap" || format == "sal" {
            let g = graph(&s, &id)?;
            if let Some(sparse) = g.sparse_capture() {
                if format == "sigcap" {
                    sigpilot_file::save_sigcap(&path.0, &sparse, &metadata)
                } else {
                    sigpilot_file::export_sal(&path.0, &sparse, &metadata)
                }
                .map_err(|error| error.to_string())?;
            } else if let Some(packed) = g.capture() {
                if format == "sigcap" {
                    sigpilot_file::save_sigcap_from_packed(&path.0, &packed, &metadata)
                } else {
                    let sparse = sigpilot_file::capture_to_sparse(&packed).map_err(|error| error.to_string())?;
                    sigpilot_file::export_sal(&path.0, &sparse, &metadata)
                }
                .map_err(|error| error.to_string())?;
            } else {
                return Err("No capture is loaded".into());
            }
        } else {
            let g = graph(&s, &id)?;
            if let Some(capture) = g.capture() {
                if capture.samples.len() > 128 * 1024 * 1024 || (format == "vcd" && capture.samples.len() > 1024 * 1024) {
                    return Err("Capture exceeds the export budget for this format; trim it first".into());
                }
                match format.as_str() {
                    "pxcap" => sigpilot_file::save_pxcap(&path.0, &capture),
                    "sr" => sigpilot_file::export_sr(&path.0, &capture),
                    _ => sigpilot_file::export_vcd(&path.0, &capture),
                }.map_err(|error| error.to_string())?;
            } else if let Some(sparse) = g.sparse_capture() {
                match format.as_str() {
                    "sr" => sigpilot_file::export_sr_sparse(&path.0, &sparse).map_err(|error| error.to_string())?,
                    "vcd" => sigpilot_file::export_vcd_sparse(&path.0, &sparse).map_err(|error| error.to_string())?,
                    _ => return Err("This format requires a packed capture".to_owned()),
                }
            } else {
                return Err("No capture is loaded".into());
            }
        }
        let mut bytes = Vec::new();
        std::fs::File::open(&path.0)
            .map_err(|e| e.to_string())?
            .take(128 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() > 128 * 1024 * 1024 {
            return Err("Capture exceeds the 128 MiB download limit".into());
        }
        Ok(bytes)
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|v| v);
    match value {
        Ok(v) => (
            [
                (header::CONTENT_TYPE, "application/octet-stream"),
                (
                    header::CONTENT_DISPOSITION,
                    filename,
                ),
            ],
            v,
        )
            .into_response(),
        Err(e) => failure(StatusCode::CONFLICT, e),
    }
}
async fn upload(
    State(s): State<Arc<Service>>,
    Extension(client): Extension<Client>,
    body: Bytes,
) -> Response {
    import_capture(s, client, "pxl".into(), body).await
}

async fn upload_format(State(s): State<Arc<Service>>, Extension(client): Extension<Client>, Path(format): Path<String>, body: Bytes) -> Response {
    import_capture(s, client, format, body).await
}

async fn import_capture(s: Arc<Service>, client: Client, format: String, body: Bytes) -> Response {
    if !s.settings.can_edit {
        return failure(StatusCode::FORBIDDEN, "The host has not allowed imports");
    }
    if s.workbench.session_ids().len() >= 32 {
        return failure(
            StatusCode::TOO_MANY_REQUESTS,
            "Close captures on the host before importing more",
        );
    }
    let work = s.clone();
    blocking(s, move || {
        let path = Temporary::new(&work);
        std::fs::write(&path.0, &body).map_err(|e| e.to_string())?;
        let (data, mut metadata) = match format.as_str() {
            "pxl" => {
                let project = sigpilot_file::open_pxl_bounded(&path.0, 32 * 1024 * 1024).map_err(|e| e.to_string())?;
                (project.capture, Some(project.session))
            }
            "sigcap" => {
                let loaded = sigpilot_file::open_sigcap_bounded(&path.0, 32 * 1024 * 1024).map_err(|e| e.to_string())?;
                (sigpilot_file::PxlogicProjectCapture::Sparse(loaded.capture), Some(loaded.session))
            }
            "sal" => {
                let loaded = sigpilot_file::open_sal_bounded(&path.0, 32 * 1024 * 1024).map_err(|e| e.to_string())?;
                (sigpilot_file::PxlogicProjectCapture::Sparse(loaded.capture), Some(loaded.session))
            }
            "sr" => {
                let loaded = sigpilot_file::open_sr_bounded(&path.0, 32 * 1024 * 1024).map_err(|e| e.to_string())?;
                (sigpilot_file::PxlogicProjectCapture::Sparse(loaded.capture), Some(loaded.session))
            }
            "vcd" => {
                let loaded = sigpilot_file::open_vcd_bounded(&path.0, 32 * 1024 * 1024).map_err(|e| e.to_string())?;
                (sigpilot_file::PxlogicProjectCapture::Sparse(loaded.capture), Some(loaded.session))
            }
            "pxcap" => {
                let packed = sigpilot_file::open_pxcap_bounded(&path.0, 32 * 1024 * 1024).map_err(|e| e.to_string())?;
                (sigpilot_file::PxlogicProjectCapture::Packed(packed), None)
            }
            _ => return Err("Unsupported capture format".into()),
        };
        let summary = match &data {
            sigpilot_file::PxlogicProjectCapture::Packed(data) => json!({"metadata":data.metadata,"bytes":data.samples.len()}),
            sigpilot_file::PxlogicProjectCapture::Sparse(data) => json!({"metadata":data.metadata,"bytes":data.channels.iter().map(|channel| channel.transitions.len().saturating_mul(8)).sum::<usize>()}),
        };
        let id = format!("remote-{}", uuid::Uuid::new_v4().simple());
        let context = work.workbench
            .import_capture(&id, data)
            .map_err(|e| e.to_string())?;
        if let Some(metadata) = metadata.as_mut() {
            metadata.analyzers.retain_mut(|entry| crate::analysis::sanitize_metadata(&work, &context, entry).is_ok());
            metadata.workbench_analyzers.retain_mut(|entry| {
                let Ok(mut analyzer) = serde_json::from_value::<sigpilot_workbench::analyzers::AnalyzerInstance>(entry.clone()) else { return false };
                if crate::analysis::sanitize_metadata(&work, &context, &mut analyzer.metadata).is_err() {
                    return false;
                }
                *entry = json!(analyzer);
                true
            });
            if let Err(error) = work.workbench.restore_annotations(&id, metadata) {
                work.workbench.release_session(&id);
                return Err(error.to_string());
            }
        }
        work.remote_sessions.lock().unwrap().insert(id.clone());
        work.imported_sessions.lock().unwrap().insert(id.clone());
        let control = SessionControl {
            controller_id: Some(client.id.clone()),
            controller_name: Some(client.name.clone()),
            pending_request: None,
        };
        work.session_controls
            .lock()
            .unwrap()
            .insert(id.clone(), control.clone());
        work.publish_session_control(&id, &control);
        work.events
            .publish(json!({"kind":"capture_imported","session_id":id}));
        let saleae_session = metadata.map(|metadata| json!({"name":metadata.name,"notes":metadata.notes,"analyzers":metadata.analyzers,"user_annotations":metadata.user_annotations}));
        Ok(json!({"session_id":id,"summary":summary,"saleae_session":saleae_session}))
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Trim {
    capture: CaptureRef,
    trim_before_sample: Option<u64>,
    trim_after_sample: Option<u64>,
}

async fn trim(State(s): State<Arc<Service>>, Extension(client): Extension<Client>, Path(id): Path<String>, body: Bytes) -> Response {
    if !s.settings.can_edit || !s.remote_sessions.lock().unwrap().contains(&id) {
        return failure(StatusCode::FORBIDDEN, "Only trim captures created remotely with editing enabled");
    }
    if let Err(error) = s.require_controller(&id, &client) {
        return failure(StatusCode::FORBIDDEN, error);
    }
    let input = match parse::<Trim>(&body) {
        Ok(input) => input,
        Err(error) => return failure(StatusCode::BAD_REQUEST, error),
    };
    let work = s.clone();
    blocking(s, move || {
        let context = capture(&work, &id, &input.capture)?;
        let total = context.sample_count.0;
        let start = input.trim_before_sample.unwrap_or(0).min(total);
        let end = input.trim_after_sample.unwrap_or(total).min(total);
        if !context.finalized || end <= start {
            return Err("Select a non-empty interval in a finished capture".into());
        }
        let (metadata, bytes) = work.workbench.trim_capture_at(&id, start, end, Some(&input.capture)).map_err(|error| error.to_string())?;
        work.events.publish(json!({"kind":"capture_changed","session_id":id}));
        Ok(json!({"metadata":metadata,"bytes":bytes}))
    }).await
}
async fn claim_control(
    State(s): State<Arc<Service>>,
    Extension(client): Extension<Client>,
    Path(id): Path<String>,
) -> Response {
    if !(s.settings.can_edit || s.settings.can_capture) {
        return failure(StatusCode::FORBIDDEN, "The host has not allowed editing or capture control");
    }
    if s.workbench.existing_session(&id).is_err() {
        return failure(StatusCode::NOT_FOUND, "Session not found");
    }
    s.prune_stale_controllers();
    let control = {
        let mut controls = s.session_controls.lock().unwrap();
        let entry = controls.entry(id.clone()).or_default();
        match &entry.controller_id {
            Some(current_id) if current_id != &client.id => {
                let holder = entry.controller_name.as_deref().unwrap_or("another browser");
                return failure(
                    StatusCode::CONFLICT,
                    format!("Session is currently controlled by {holder}. Send a control request instead."),
                );
            }
            _ => {
                entry.controller_id = Some(client.id.clone());
                entry.controller_name = Some(client.name.clone());
                entry.pending_request = None;
                entry.clone()
            }
        }
    };
    s.publish_session_control(&id, &control);
    response(json!({ "ok": true, "control": control }))
}

async fn request_control(
    State(s): State<Arc<Service>>,
    Extension(client): Extension<Client>,
    Path(id): Path<String>,
) -> Response {
    if !(s.settings.can_edit || s.settings.can_capture) {
        return failure(StatusCode::FORBIDDEN, "The host has not allowed editing or capture control");
    }
    if s.workbench.existing_session(&id).is_err() {
        return failure(StatusCode::NOT_FOUND, "Session not found");
    }
    s.prune_stale_controllers();
    enum Outcome {
        Granted(SessionControl),
        AlreadyMine(SessionControl),
        Requested {
            control: SessionControl,
            controller_id: String,
            requested_at_ms: u64,
        },
    }
    let outcome = {
        let mut controls = s.session_controls.lock().unwrap();
        let entry = controls.entry(id.clone()).or_default();
        match &entry.controller_id {
            None => {
                entry.controller_id = Some(client.id.clone());
                entry.controller_name = Some(client.name.clone());
                entry.pending_request = None;
                Outcome::Granted(entry.clone())
            }
            Some(current_id) if current_id == &client.id => Outcome::AlreadyMine(entry.clone()),
            Some(current_id) => {
                let requested_at_ms = now_ms();
                let controller_id = current_id.clone();
                entry.pending_request = Some(ControlRequest {
                    requester_id: client.id.clone(),
                    requester_name: client.name.clone(),
                    requested_at_ms,
                });
                Outcome::Requested {
                    control: entry.clone(),
                    controller_id,
                    requested_at_ms,
                }
            }
        }
    };
    match outcome {
        Outcome::Granted(control) => {
            s.publish_session_control(&id, &control);
            response(json!({ "ok": true, "granted": true, "control": control }))
        }
        Outcome::AlreadyMine(control) => {
            response(json!({ "ok": true, "granted": true, "control": control }))
        }
        Outcome::Requested {
            control,
            controller_id,
            requested_at_ms,
        } => {
            s.events.publish(json!({
                "kind": "control_requested",
                "session_id": id,
                "controller_id": controller_id,
                "requester": {
                    "id": client.id,
                    "name": client.name,
                },
                "requested_at_ms": requested_at_ms,
            }));
            s.publish_session_control(&id, &control);
            response(json!({ "ok": true, "granted": false, "control": control }))
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RespondControlBody {
    approve: bool,
    #[serde(default)]
    requester_id: Option<String>,
}

async fn respond_control(
    State(s): State<Arc<Service>>,
    Extension(client): Extension<Client>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let input = match parse::<RespondControlBody>(&body) {
        Ok(v) => v,
        Err(e) => return failure(StatusCode::BAD_REQUEST, e),
    };
    s.prune_stale_controllers();
    let pending = {
        let mut controls = s.session_controls.lock().unwrap();
        let Some(entry) = controls.get_mut(&id) else {
            return failure(StatusCode::NOT_FOUND, "Session has no active controller");
        };
        if entry.controller_id.as_deref() != Some(client.id.as_str()) {
            return failure(StatusCode::FORBIDDEN, "Only the current session controller can respond to control requests");
        }
        let Some(req) = entry.pending_request.clone() else {
            return failure(StatusCode::CONFLICT, "No pending control request for this session");
        };
        if let Some(expected_id) = &input.requester_id {
            if expected_id != &req.requester_id {
                return failure(StatusCode::CONFLICT, "The pending control request has changed");
            }
        }
        entry.pending_request = None;
        req
    };
    if input.approve {
        let target = s
            .authorization
            .lock()
            .unwrap()
            .client_by_id(&pending.requester_id);
        let Some(target) = target else {
            let control = s
                .session_controls
                .lock()
                .unwrap()
                .get(&id)
                .cloned()
                .unwrap_or_default();
            s.publish_session_control(&id, &control);
            return failure(StatusCode::CONFLICT, "Requesting browser is no longer connected");
        };
        let control = {
            let mut controls = s.session_controls.lock().unwrap();
            let entry = controls.entry(id.clone()).or_default();
            entry.controller_id = Some(target.id);
            entry.controller_name = Some(target.name);
            entry.pending_request = None;
            entry.clone()
        };
        s.publish_session_control(&id, &control);
        response(json!({ "ok": true, "approved": true, "control": control }))
    } else {
        let control = s
            .session_controls
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .unwrap_or_default();
        s.events.publish(json!({
            "kind": "control_request_denied",
            "session_id": id,
            "requester_id": pending.requester_id,
            "controller_name": client.name,
        }));
        s.publish_session_control(&id, &control);
        response(json!({ "ok": true, "approved": false, "control": control }))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TransferControlBody {
    target_client_id: String,
}

async fn transfer_control(
    State(s): State<Arc<Service>>,
    Extension(client): Extension<Client>,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let input = match parse::<TransferControlBody>(&body) {
        Ok(v) => v,
        Err(e) => return failure(StatusCode::BAD_REQUEST, e),
    };
    s.prune_stale_controllers();
    {
        let controls = s.session_controls.lock().unwrap();
        let is_controller = controls
            .get(&id)
            .and_then(|entry| entry.controller_id.as_deref())
            == Some(client.id.as_str());
        if !is_controller {
            return failure(StatusCode::FORBIDDEN, "Only the current session controller can transfer control");
        }
    }
    let Some(target) = s
        .authorization
        .lock()
        .unwrap()
        .client_by_id(&input.target_client_id)
    else {
        return failure(StatusCode::NOT_FOUND, "Target browser is not connected");
    };
    let control = {
        let mut controls = s.session_controls.lock().unwrap();
        let entry = controls.entry(id.clone()).or_default();
        entry.controller_id = Some(target.id);
        entry.controller_name = Some(target.name);
        entry.pending_request = None;
        entry.clone()
    };
    s.publish_session_control(&id, &control);
    response(json!({ "ok": true, "control": control }))
}

async fn release_control(
    State(s): State<Arc<Service>>,
    Extension(client): Extension<Client>,
    Path(id): Path<String>,
) -> Response {
    let control = {
        let mut controls = s.session_controls.lock().unwrap();
        let Some(entry) = controls.get_mut(&id) else {
            return failure(StatusCode::NOT_FOUND, "Session has no active controller");
        };
        if entry.controller_id.as_deref() != Some(client.id.as_str()) {
            return failure(StatusCode::FORBIDDEN, "Only the current session controller can release control");
        }
        entry.controller_id = None;
        entry.controller_name = None;
        entry.pending_request = None;
        entry.clone()
    };
    s.publish_session_control(&id, &control);
    response(json!({ "ok": true, "control": control }))
}

pub(crate) fn router() -> Router<Arc<Service>> {
    Router::new()
        .route("/sessions", get(sessions))
        .route(
            "/sessions/import",
            post(upload).layer(DefaultBodyLimit::max(32 * 1024 * 1024)),
        )
        .route("/sessions/import/{format}", post(upload_format).layer(DefaultBodyLimit::max(32 * 1024 * 1024)))
        .route("/sessions/{id}/snapshot", get(snapshot))
        .route("/sessions/{id}/presentation", post(edit_presentation).layer(DefaultBodyLimit::max(MAX_PRESENTATION_REQUEST_BYTES)))
        .route("/sessions/{id}/context", get(context))
        .route("/sessions/{id}/frame", post(frame))
        .route("/sessions/{id}/view", post(view))
        .route("/sessions/{id}/annotations", post(annotations))
        .route("/sessions/{id}/undo", post(undo))
        .route("/sessions/{id}/control/claim", post(claim_control))
        .route("/sessions/{id}/control/request", post(request_control))
        .route("/sessions/{id}/control/respond", post(respond_control))
        .route("/sessions/{id}/control/transfer", post(transfer_control))
        .route("/sessions/{id}/control/release", post(release_control))
        .route("/sessions/{id}/decode", post(decode))
        .route("/sessions/{id}/measurement", post(measurement))
        .route("/sessions/{id}/nearest-transition", post(nearest_transition))
        .route("/sessions/{id}/measurement/range", post(range_measurement))
        .route("/sessions/{id}/download", get(download))
        .route("/sessions/{id}/export/{format}", post(export))
        .route("/sessions/{id}/trim", post(trim))
        .route("/events", post(events))
        .route("/sessions/{id}/release", post(release))
        .route("/devices", get(devices))
        .route("/devices/{id}/capabilities", get(capabilities))
        .route("/devices/{id}/configure", post(device_action))
        .route("/captures", post(start_capture))
        .route("/captures/{id}/cancel", post(cancel_capture))
        .route("/captures/{id}", get(capture_job))
}

async fn capture_job(State(s): State<Arc<Service>>, Extension(client): Extension<Client>, Path(id): Path<String>) -> Response {
    let jobs = s.jobs.lock().unwrap();
    if let Some(job) = jobs.iter().find(|job| job.id == id && job.owner == client.id) {
        response(json!(job))
    } else {
        failure(StatusCode::NOT_FOUND, "Capture job not found")
    }
}
