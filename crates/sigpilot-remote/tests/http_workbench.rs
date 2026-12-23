mod support;
use serde_json::{json, Value};
use sigpilot_remote::{Asset, RemoteServer, Settings, ShareMode};
use std::{
    sync::{atomic::AtomicBool, Arc},
    time::Duration,
};

struct Fixture {
    demo: Arc<support::Demo>,
    server: RemoteServer,
    http: reqwest::Client,
    url: String,
    directory: std::path::PathBuf,
}
impl Fixture {
    async fn new(edit: bool, capture: bool) -> Self {
        Self::with_share_mode(edit, capture, ShareMode::Protected).await
    }

    async fn with_share_mode(edit: bool, capture: bool, share_mode: ShareMode) -> Self {
        let demo = support::Demo::new();
        demo.record(
            "demo",
            &support::Demo::settings(),
            &[support::Demo::uart()],
            &AtomicBool::new(false),
        )
        .unwrap();
        demo.workbench.set_gui_attached("demo", true).unwrap();
        demo.workbench
            .session("demo")
            .unwrap()
            .graph
            .set_session_view(500.0, 1000.0);
        let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = socket.local_addr().unwrap().port();
        drop(socket);
        let url = format!("http://127.0.0.1:{port}");
        let directory = std::env::temp_dir().join(format!(
            "sigpilot-remote-test-{}",
            uuid::Uuid::new_v4().simple()
        ));
        let server = RemoteServer::start(
            demo.workbench.clone(),
            demo.clone(),
            demo.events.clone(),
            Settings {
                port,
                public_url: url.clone(),
                share_mode,
                can_edit: edit,
                can_capture: capture,
                ..Default::default()
            },
            directory.clone(),
            Arc::new(|path| {
                (path == "/web.html").then(|| Asset {
                    bytes: b"<!doctype html>".to_vec(),
                    mime: "text/html".into(),
                })
            }),
        )
        .await
        .unwrap();
        Self {
            demo,
            server,
            http: reqwest::Client::builder().no_proxy().build().unwrap(),
            url,
            directory,
        }
    }
    async fn call(&self, path: &str, cookie: &str, body: Option<Value>) -> (u16, Vec<u8>) {
        let builder = if let Some(body) = body {
            self.http
                .post(format!("{}{path}", self.url))
                .header("origin", &self.url)
                .header("x-sigpilot-remote", "1")
                .body(body.to_string())
        } else {
            self.http.get(format!("{}{path}", self.url))
        };
        let response = builder.header("cookie", cookie).send().await.unwrap();
        (
            response.status().as_u16(),
            response.bytes().await.unwrap().to_vec(),
        )
    }
    async fn login(&self, name: &str) -> String {
        let response = self
            .http
            .post(format!("{}/api/v1/login", self.url))
            .header("origin", &self.url)
            .header("x-sigpilot-remote", "1")
            .body(json!({"code":self.server.status().access_code,"name":name}).to_string())
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        response.headers()["set-cookie"]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .into()
    }
    async fn snapshot(&self, cookie: &str) -> Value {
        let (code, bytes) = self
            .call("/api/v1/sessions/demo/snapshot", cookie, None)
            .await;
        assert_eq!(code, 200);
        serde_json::from_slice(&bytes).unwrap()
    }

    async fn join_public(&self) -> (String, Value) {
        assert!(self.server.status().access_code.is_none());
        let response = self.http.post(format!("{}/api/v1/connection", self.url))
            .header("origin", &self.url)
            .header("x-sigpilot-remote", "1")
            .send().await.unwrap();
        assert_eq!(response.status(), 200);
        let cookie = response.headers()["set-cookie"].to_str().unwrap().split(';').next().unwrap().to_owned();
        let connection = serde_json::from_slice(&response.bytes().await.unwrap()).unwrap();
        (cookie, connection)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}
fn capture(snapshot: &Value) -> Value {
    json!({"session_id":snapshot["context"]["session_id"],"capture_id":snapshot["context"]["capture_id"],"data_revision":snapshot["context"]["data_revision"]})
}
fn annotation(snapshot: &Value, id: &str) -> Value {
    json!({"capture":capture(snapshot),"expected_annotation_revision":snapshot["context"]["annotation_revision"],"request_id":id,"operations":[{"op":"create","id":"at-five","annotation":{"kind":"timing_point","sample":"5","title":"remote test","color":"#e6b35a"}}]})
}

#[tokio::test]
async fn multiple_browsers_are_admitted_up_to_capacity_and_logout_frees_a_slot() {
    let fixture = Fixture::new(true, true).await;
    assert_eq!(fixture.call("/api/v1/connection", "", None).await.0, 401);
    assert_eq!(fixture.call("/api/v1/connection", "", Some(json!({}))).await.0, 403);
    let login = |name: &str| fixture.http.post(format!("{}/api/v1/login", fixture.url))
        .header("origin", &fixture.url).header("x-sigpilot-remote", "1")
        .body(json!({"code":fixture.server.status().access_code,"name":name}).to_string()).send();
    let (first, second) = tokio::join!(login("first"), login("second"));
    let (first, second) = (first.unwrap(), second.unwrap());
    assert_eq!(first.status(), 200);
    assert_eq!(second.status(), 200);
    let cookie = first.headers()["set-cookie"].to_str().unwrap().split(';').next().unwrap().to_owned();
    let original: Value = serde_json::from_slice(&first.bytes().await.unwrap()).unwrap();
    let (status, connection) = fixture.call("/api/v1/connection", &cookie, None).await;
    assert_eq!(status, 200);
    assert_eq!(serde_json::from_slice::<Value>(&connection).unwrap(), original);
    let (status, repeat) = fixture.call("/api/v1/login", &cookie, Some(json!({"code":fixture.server.status().access_code,"name":"same"}))).await;
    assert_eq!(status, 200);
    assert_eq!(serde_json::from_slice::<Value>(&repeat).unwrap(), original);

    // Fill remaining slots up to MAX_CLIENTS (8), then verify 9th is rejected with 409.
    for i in 2..sigpilot_remote::MAX_CLIENTS {
        let name = format!("extra-{i}");
        let resp = login(&name).await.unwrap();
        assert_eq!(resp.status(), 200);
    }
    let overflow = login("overflow").await.unwrap();
    assert_eq!(overflow.status(), 409);
    assert!(!overflow.headers().contains_key("set-cookie"));

    // Logging out the first browser frees a slot for a new browser.
    assert_eq!(fixture.call("/api/v1/logout", &cookie, Some(json!({}))).await.0, 200);
    let next = fixture.login("next").await;
    assert_ne!(cookie, next);
    assert_eq!(fixture.call("/api/v1/sessions", &cookie, None).await.0, 401);
}

#[tokio::test]
async fn public_read_only_share_admits_multiple_browsers_without_edit_permissions() {
    let fixture = Fixture::with_share_mode(false, false, ShareMode::Public).await;
    let connection = "/api/v1/connection";
    let url = format!("{}{connection}", fixture.url);
    assert!(fixture.server.status().access_code.is_none());
    let probe = fixture.http.get(&url).send().await.unwrap();
    assert_eq!(probe.status(), 200);
    assert!(!probe.headers().contains_key("set-cookie"));
    let probe: Value = serde_json::from_slice(&probe.bytes().await.unwrap()).unwrap();
    assert_eq!(probe, json!({"client":null,"share_mode":"public_view","can_edit":false,"can_capture":false}));
    let rejected = fixture.http.post(&url)
        .header("origin", "https://elsewhere.example")
        .header("x-sigpilot-remote", "1")
        .send().await.unwrap();
    assert_eq!(rejected.status(), 403);
    assert!(fixture.server.status().clients.is_empty());
    assert_eq!(fixture.call("/api/v1/sessions", "", None).await.0, 401);
    assert_eq!(fixture.call("/api/v1/login", "", Some(json!({"code":"","name":"guest"}))).await.0, 403);

    let connect = || fixture.http.post(&url)
        .header("origin", &fixture.url).header("x-sigpilot-remote", "1")
        .send();
    let (first, second) = tokio::join!(connect(), connect());
    let (first, second) = (first.unwrap(), second.unwrap());
    assert_eq!(first.status(), 200);
    assert_eq!(second.status(), 200);
    let cookie_header = first.headers()["set-cookie"].to_str().unwrap();
    assert!(cookie_header.contains("HttpOnly; SameSite=Strict"));
    let cookie = cookie_header.split(';').next().unwrap().to_owned();
    let cookie_b = second.headers()["set-cookie"].to_str().unwrap().split(';').next().unwrap().to_owned();
    let guest: Value = serde_json::from_slice(&first.bytes().await.unwrap()).unwrap();
    let id = guest["client"]["id"].as_str().unwrap();
    assert_eq!(guest, json!({"client":guest["client"],"share_mode":"public_view","can_edit":false,"can_capture":false}));
    let (status, resumed) = fixture.call(connection, &cookie, None).await;
    assert_eq!(status, 200);
    assert_eq!(serde_json::from_slice::<Value>(&resumed).unwrap(), guest);
    assert_eq!(fixture.snapshot(&cookie).await["context"]["session_id"], "demo");
    assert_eq!(fixture.snapshot(&cookie_b).await["context"]["session_id"], "demo");
    for path in [
        "/api/v1/sessions/demo/presentation",
        "/api/v1/sessions/demo/annotations",
        "/api/v1/sessions/demo/undo",
        "/api/v1/sessions/demo/analysis/configuration",
        "/api/v1/sessions/demo/trim",
        "/api/v1/sessions/demo/release",
        "/api/v1/sessions/import/pxl",
        "/api/v1/devices/demo/configure",
        "/api/v1/captures",
        "/api/v1/captures/demo/cancel",
    ] {
        assert_eq!(fixture.call(path, &cookie, Some(json!({}))).await.0, 403, "{path}");
    }
    // Revoking browser A does not disconnect browser B.
    fixture.server.revoke(id);
    assert_eq!(fixture.call("/api/v1/sessions", &cookie, None).await.0, 401);
    assert_eq!(fixture.call("/api/v1/sessions", &cookie_b, None).await.0, 200);
    assert_eq!(connect().await.unwrap().status(), 200);
}

#[tokio::test]
async fn public_editor_can_edit_the_host_workbench_but_not_control_devices() {
    let fixture = Fixture::with_share_mode(true, false, ShareMode::Public).await;
    let (cookie, connection) = fixture.join_public().await;
    assert_eq!(connection["can_edit"], true);
    assert_eq!(connection["can_capture"], false);

    let request = annotation(&fixture.snapshot(&cookie).await, "public-edit");
    let annotations = "/api/v1/sessions/demo/annotations";
    assert_eq!(fixture.call(annotations, "", Some(request.clone())).await.0, 401);
    assert_eq!(fixture.call(annotations, &cookie, Some(request)).await.0, 200);
    let desktop = serde_json::to_value(fixture.demo.workbench.gui_snapshot("demo").unwrap()).unwrap();
    assert_eq!(desktop["annotations"][0]["sample"], "5");
    for path in [
        "/api/v1/sessions/demo/trim",
        "/api/v1/sessions/demo/release",
        "/api/v1/devices/demo/configure",
        "/api/v1/captures",
        "/api/v1/captures/demo/cancel",
    ] {
        assert_eq!(fixture.call(path, &cookie, Some(json!({}))).await.0, 403, "{path}");
    }
}

#[tokio::test]
async fn public_device_control_does_not_require_edit_permission() {
    let fixture = Fixture::with_share_mode(false, true, ShareMode::Public).await;
    let (cookie, connection) = fixture.join_public().await;
    assert_eq!(connection["can_edit"], false);
    assert_eq!(connection["can_capture"], true);
    assert_eq!(fixture.call("/api/v1/sessions/demo/annotations", &cookie, Some(json!({}))).await.0, 403);

    let request = json!({"settings":support::Demo::settings()});
    assert_eq!(fixture.call("/api/v1/captures", "", Some(request.clone())).await.0, 401);
    let (status, bytes) = fixture.call("/api/v1/captures", &cookie, Some(request)).await;
    assert_eq!(status, 202);
    let job: Value = serde_json::from_slice(&bytes).unwrap();
    let job_path = format!("/api/v1/captures/{}", job["id"].as_str().unwrap());
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let (status, bytes) = fixture.call(&job_path, &cookie, None).await;
            assert_eq!(status, 200);
            let job: Value = serde_json::from_slice(&bytes).unwrap();
            if job["state"] != "running" {
                assert_eq!(job["state"], "completed", "{job}");
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }).await.unwrap();
    let listing: Value = serde_json::from_slice(&fixture.call("/api/v1/sessions", &cookie, None).await.1).unwrap();
    assert_eq!(listing["captures"][0]["settings"], json!(support::Demo::settings()));
}

#[tokio::test]
async fn reconnect_reports_live_sample_bytes_before_finalization() {
    let fixture = Fixture::new(false, true).await;
    let cookie = fixture.login("operator").await;
    let session = fixture.demo.workbench.existing_session("demo").unwrap();
    let mut metadata = session.graph.metadata().unwrap();
    metadata.channel_count = 32;
    metadata.unitsize = 4;
    metadata.sample_count = 0;
    session.graph.begin_capture(metadata).unwrap();
    session.graph.append_samples(&[0; 64]).unwrap();
    let (status, body) = fixture.call("/api/v1/sessions", &cookie, None).await;
    assert_eq!(status, 200);
    let listing: Value = serde_json::from_slice(&body).unwrap();
    let live = &listing["sessions"][0];
    assert_eq!(live["finalized"], false);
    assert_eq!(live["metadata"]["sample_count"], 16);
    assert_eq!(live["bytes"], 64);
    let limits = json!({"capture":live["capture"],"action":{"kind":"limits","limits":{
        "live":true,"maximum_samples":null,"sample_rate_hz":1_000_000
    }}});
    let path = "/api/v1/sessions/demo/view";
    assert_eq!(fixture.call(path, &cookie, Some(limits)).await.0, 200);
    session.graph.append_samples(&[0; 64]).unwrap();
    let follow = json!({"capture":live["capture"],"action":{"kind":"gesture","intent":{"kind":"keep_current"}}});
    let (status, body) = fixture.call(path, &cookie, Some(follow)).await;
    assert_eq!(status, 200);
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap()["samples"], 32.0);
}

#[tokio::test]
async fn viewer_range_measurement_is_capture_bound_and_bounded() {
    let fixture = Fixture::new(false, false).await;
    let path = "/api/v1/sessions/demo/measurement/range";
    let browser = fixture.login("viewer").await;
    let snapshot = fixture.snapshot(&browser).await;
    let request = json!({"capture": capture(&snapshot), "request": {"channel": 0, "start_sample": 20, "end_sample": 2000}});
    assert_eq!(fixture.call(path, "", Some(request.clone())).await.0, 401);
    let (status, body) = fixture.call(path, &browser, Some(request.clone())).await;
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    let stats: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(stats["duration_samples"], 1980);
    let packed = fixture.demo.workbench.existing_session("demo").unwrap().graph.capture().unwrap();
    let desktop = sigpilot_waveform::measure_digital_range(
        &packed,
        &serde_json::from_value(request["request"].clone()).unwrap(),
    ).unwrap();
    assert_eq!(stats, serde_json::to_value(desktop).unwrap());
    let mut invalid = request.clone();
    invalid["request"]["end_sample"] = json!(1 << 25);
    assert_eq!(fixture.call(path, &browser, Some(invalid)).await.0, 400);
    let mut stale = request;
    stale["capture"]["data_revision"] = json!("98765");
    assert_eq!(fixture.call(path, &browser, Some(stale)).await.0, 409);
}

#[tokio::test]
async fn presentation_shares_capture_metadata_without_granting_capture_control() {
    let fixture = Fixture::new(true, false).await;
    let path = "/api/v1/sessions/demo/presentation";
    let editor = fixture.login("editor").await;
    let initial = fixture.snapshot(&editor).await;
    let mut request = json!({"capture": capture(&initial), "expected_revision": "0", "value": {
        "name": "Demo from desktop", "notes": "Shared notes", "layout": {
            "labels": ["RX", "TX"], "order": [1, 0], "heights": [80, 64], "hidden": [false, true], "manual": true,
            "analog_channels": [{"enabled":true, "height":200, "label":"A0", "offsetVolts":0, "rangeVolts":20,
                "unit":"V", "viewOffsetVolts":1, "viewRangeVolts":10}], "analog_sample_rate_hz": 6250000
        }
    }});
    assert_eq!(fixture.call(path, "", Some(request.clone())).await.0, 401);
    fixture.demo.workbench.set_presentation(serde_json::from_value(request.clone()).unwrap()).unwrap();
    let from_host = fixture.snapshot(&editor).await;
    assert_eq!(from_host["presentation"]["revision"], "1");
    assert_eq!(from_host["presentation"]["value"]["layout"]["order"], json!([1, 0]));
    assert_eq!(from_host["presentation"]["value"]["notes"], "Shared notes");

    request["value"]["notes"] = json!("Edited from the browser");
    assert_eq!(fixture.call(path, &editor, Some(request.clone())).await.0, 409);
    request["expected_revision"] = json!("1");
    let mut malformed = request.clone();
    malformed["value"]["layout"]["order"] = json!([0, 0]);
    assert_eq!(fixture.call(path, &editor, Some(malformed)).await.0, 400);
    assert_eq!(fixture.call(path, &editor, Some(request.clone())).await.0, 200);
    let desktop = serde_json::to_value(fixture.demo.workbench.gui_snapshot("demo").unwrap()).unwrap();
    assert_eq!(desktop["presentation"]["revision"], "2");
    assert_eq!(desktop["presentation"]["value"]["notes"], "Edited from the browser");
    assert_eq!(fixture.call("/api/v1/sessions/demo/release", &editor, Some(json!({}))).await.0, 403);

    let viewer = Fixture::new(false, false).await;
    let viewer_cookie = viewer.login("viewer").await;
    request["capture"] = capture(&viewer.snapshot(&viewer_cookie).await);
    request["expected_revision"] = json!("0");
    assert_eq!(viewer.call(path, &viewer_cookie, Some(request)).await.0, 403);
}

#[tokio::test]
async fn analyzer_catalog_and_read_only_viewer_analysis() {
    let fixture = Fixture::new(false, false).await;
    let catalog_path = "/api/v1/analyzers/catalog";
    let tracks_path = "/api/v1/sessions/demo/analysis/tracks";
    let results_path = "/api/v1/sessions/demo/analysis/results";
    assert_eq!(fixture.call(catalog_path, "", None).await.0, 401);
    let browser = fixture.login("viewer").await;
    let (status, bytes) = fixture.call(catalog_path, &browser, None).await;
    assert_eq!(status, 200);
    let catalog: Vec<Value> = serde_json::from_slice(&bytes).unwrap();
    for id in ["builtin:uart", "builtin:i2c", "builtin:spi"] {
        assert!(catalog.iter().any(|entry| entry["id"] == id));
    }
    assert!(catalog.iter().all(|entry| entry["backend"] != "auto"));
    let snapshot = fixture.snapshot(&browser).await;
    let capture = capture(&snapshot);
    let uart = json!({"id":"client-uart","catalog_id":"builtin:uart","settings":{
        "channel":0,"baud_rate":115200,"inverted":false
    }});
    let request = json!({"capture":capture,"analyzers":[uart],"query":"","start":0,"end":10});
    assert_eq!(fixture.call(results_path, "", Some(request.clone())).await.0, 401);
    let (status, bytes) = fixture.call(results_path, &browser, Some(request.clone())).await;
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&bytes));
    let table: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(table["row_count"].as_u64().unwrap() >= 10);
    assert_eq!(table["rows"].as_array().unwrap().len(), 10);
    assert_eq!(table["rows"][0]["analyzer_id"], "client-uart");
    let mut search = request.clone();
    search["query"] = json!("not-a-real-frame");
    let (_, bytes) = fixture.call(results_path, &browser, Some(search)).await;
    assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap()["row_count"], 0);
    let track_request = json!({"capture":capture,"analyzers":[uart],"window":{
        "start_sample":0,"sample_count":1000,"pixels":800
    }});
    let (status, bytes) = fixture.call(tracks_path, &browser, Some(track_request.clone())).await;
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&bytes));
    let tracks: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(tracks[0]["tracks"][0]["role"], "Input");
    assert!(!tracks[0]["tracks"][0]["bubbles"].as_array().unwrap().is_empty());
    let graph = &fixture.demo.workbench.existing_session("demo").unwrap().graph;
    assert_eq!(graph.session_view().start_sample, 500.0);
    assert!(fixture.demo.workbench.gui_snapshot("demo").unwrap().analyzers.is_empty());
    let mut invalid = track_request;
    invalid["window"]["pixels"] = json!(4097);
    assert_eq!(fixture.call(tracks_path, &browser, Some(invalid)).await.0, 400);

    for (field, value) in [("backend", json!("saleae_native")), ("tracks", json!([])), ("id", json!("../a")), ("catalog_id", json!("saleae:/private/decoder"))] {
        let mut invalid = request.clone();
        invalid["analyzers"][0][field] = value;
        assert_eq!(fixture.call(results_path, &browser, Some(invalid)).await.0, 400, "{field}");
    }
    for (field, value) in [("channel", json!(32)), ("baud_rate", json!(0)), ("manifest_path", json!("/private/hla"))] {
        let mut invalid = request.clone();
        invalid["analyzers"][0]["settings"][field] = value;
        assert_eq!(fixture.call(results_path, &browser, Some(invalid)).await.0, 400, "{field}");
    }
    for (field, value) in [("end", json!(101)), ("query", json!("a".repeat(513))), ("analyzers", json!([uart.clone(), uart]))] {
        let mut invalid = request.clone();
        invalid[field] = value;
        assert_eq!(fixture.call(results_path, &browser, Some(invalid)).await.0, 400, "{field}");
    }
    let mut stale = request;
    stale["capture"]["data_revision"] = json!("0");
    assert_eq!(fixture.call(results_path, &browser, Some(stale)).await.0, 409);
}

#[tokio::test]
async fn viewer_decode_input_limit_applies_before_paging() {
    let fixture = Fixture::new(false, false).await;
    fixture.demo.sparse_fixture("edge-limit", 80_000, true, (1..=65_537).collect()).unwrap();
    let browser = fixture.login("viewer").await;
    let context = fixture.demo.workbench.context("edge-limit").unwrap();
    let settings = support::Demo::uart();
    let (status, bytes) = fixture.call("/api/v1/sessions/edge-limit/analysis/results", &browser, Some(json!({
        "capture": context.capture, "analyzers":[{"id":"edge-test","catalog_id":"builtin:uart","settings":serde_json::to_value(&settings).unwrap()["settings"]}],
        "query":"", "start":0, "end":1
    }))).await;
    assert_eq!(status, 200);
    let table: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(table["row_count"], 0);
    assert!(table["errors"]["edge-test"].as_str().unwrap().contains("budget"));
    assert_eq!(fixture.call("/api/v1/sessions/edge-limit/decode", &browser, Some(json!({
        "capture":context.capture,"settings":settings,"query":"","start":0,"end":1
    }))).await.0, 413);
}

#[cfg(unix)]
#[tokio::test]
#[ignore = "requires a configured Saleae sidecar/runtime"]
async fn native_catalog_can_accepts_both_catalog_and_desktop_settings() {
    let fixture = Fixture::new(true, false).await;
    fixture.demo.can_fixture().unwrap();
    let browser = fixture.login("viewer").await;
    let (status, bytes) = fixture.call("/api/v1/analyzers/catalog", &browser, None).await;
    assert_eq!(status, 200);
    let catalog: Vec<Value> = serde_json::from_slice(&bytes).unwrap();
    let can = catalog.iter().find(|entry| entry["id"] == "saleae:can").expect("CAN must be advertised");
    assert_eq!(can["native"]["channels"][0]["id"], "CAN");
    let path = "/api/v1/sessions/native-can/analysis/results";
    let context = fixture.demo.workbench.context("native-can").unwrap();
    let request = json!({"capture":context.capture,"query":"","start":0,"end":50,"analyzers":[{
        "id":"can-a","catalog_id":"saleae:can","settings":{"channels":{"CAN":0},"options":{"Bit Rate (Bits/s)":100_000}}
    }]});
    let (status, bytes) = fixture.call(path, &browser, Some(request.clone())).await;
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&bytes));
    let table: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(table["errors"], json!({}), "{table}");
    assert!(table["rows"].as_array().unwrap().iter().any(|row| {
        row["frame"]["channel_values"].as_array().unwrap().iter().any(|value| value["role"] == "Identifier" && value["value"] == 0x123)
    }), "{table}");
    let tracks_path = "/api/v1/sessions/native-can/analysis/tracks";
    let (status, bytes) = fixture.call(tracks_path, &browser, Some(json!({
        "capture":context.capture,"analyzers":request["analyzers"],"window":{"start_sample":0,"sample_count":840,"pixels":800}
    }))).await;
    assert_eq!(status, 200);
    let tracks: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(!tracks[0]["tracks"][0]["bubbles"].as_array().unwrap().is_empty(), "{tracks}");
    for invalid in [
        json!({"channels":{},"options":{}}),
        json!({"channels":{"CAN":1},"options":{}}),
        json!({"channels":{"can_rx":0},"options":{}}),
        json!({"channels":{"CAN":0},"options":{"Bit Rate (Bits/s)":"/host/file"}}),
        json!({"channels":{"CAN":0},"options":{"Bit Rate (Bits/s)":2.5}}),
        json!({"channels":{"CAN":0},"options":{"python":"custom.py"}}),
        json!({"channels":{"CAN":0},"options":{},"decoder_id":"/host/plugin.so"}),
    ] {
        let mut request = request.clone();
        request["analyzers"][0]["settings"] = invalid;
        assert_eq!(fixture.call(path, &browser, Some(request)).await.0, 400);
    }

    let settings = json!({"protocol":"Native","settings":{
        "decoder_id":"can","protocol_name":"CAN","primary_channel":0,
        "channels":{"can_rx":0},"options":{"bitrate":100_000,"sample_point":70,"inverted":false}
    }});
    let edit_path = "/api/v1/sessions/native-can/analysis/configuration";
    let edit = json!({
        "capture":context.capture,"expected_config_revision":context.config_revision,"request_id":"desktop-can",
        "analyzers":[{"type":"CAN","name":"CAN","decoder_backend":"saleae_native",
            "color":"#7EA0F8","display_radix":"Hexadecimal","show_in_data_table":true,"stream_to_terminal":false,
            "decode_settings":settings,"saleae_metadata":{"uiAnalyzerId":"desktop-can"}}]
    });
    for (option, value) in [("bitrate", json!("/host/file")), ("sample_point", json!(101)), ("manifest_path", json!("/host/file"))] {
        let mut invalid = edit.clone();
        invalid["analyzers"][0]["decode_settings"]["settings"]["options"][option] = value;
        assert_eq!(fixture.call(edit_path, &browser, Some(invalid)).await.0, 400, "{option}");
    }
    let (status, body) = fixture.call(edit_path, &browser, Some(edit)).await;
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    let (status, body) = fixture.call("/api/v1/sessions/native-can/snapshot", &browser, None).await;
    assert_eq!(status, 200);
    let snapshot: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(snapshot["analyzers"][0]["metadata"]["decode_settings"], settings);
    let (status, body) = fixture.call("/api/v1/sessions/native-can/analysis/query", &browser, Some(json!({
        "capture":context.capture,"query":{"kind":"table","query":"","start":0,"end":50,
            "requests":[{"analyzer_id":"desktop-can","analyzer_name":"CAN","backend":"saleae_native","settings":settings,"display_radix":"Hexadecimal"}]}
    }))).await;
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&body));
    let table: Value = serde_json::from_slice(&body).unwrap();
    assert!(table["rows"].as_array().unwrap().iter().any(|row| {
        row["frame"]["channel_values"].as_array().unwrap().iter().any(|value| value["role"] == "Identifier" && value["value"] == 0x123)
    }), "{table}");
}

#[tokio::test]
async fn shared_markers_independent_views_and_file_roundtrip() {
    let f = Fixture::new(true, true).await;
    let a = f.login("Alice").await;
    let snapshot = f.snapshot(&a).await;
    assert_eq!(snapshot["context"]["sample_rate_hz"], "1000000");
    assert_eq!(snapshot["context"]["sample_count"], "10048");
    let view = f
        .demo
        .workbench
        .session("demo")
        .unwrap()
        .graph
        .session_view();
    for start in [0, 4000] {
        let (code,bytes)=f.call("/api/v1/sessions/demo/frame",&a,Some(json!({"capture":capture(&snapshot),"request":{"frame_id":1,"waveform":{"start_sample":start,"sample_count":1000,"pixels":100,"channels":[0,1]},"analyzers":[]}}))).await;
        assert_eq!(code, 200);
        assert_eq!(&bytes[..5], b"PXGF1");
        let header_size = u32::from_le_bytes(bytes[5..9].try_into().unwrap()) as usize;
        let header: Value = serde_json::from_slice(&bytes[13..13 + header_size]).unwrap();
        assert_eq!(header["tile"]["start_sample"], start);
        assert!(!bytes.is_empty());
    }
    let set_view = json!({"capture":capture(&snapshot),"action":{"kind":"gesture","intent":{"kind":"set","start_sample":2000.25,"samples":900.0}}});
    let (status, bytes) = f.call("/api/v1/sessions/demo/view", &a, Some(set_view)).await;
    assert_eq!(status, 200);
    assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap()["start_sample"], 2000.25);
    let (status, bytes) = f.call("/api/v1/sessions/demo/frame", &a, Some(json!({"capture":capture(&snapshot),"request": {
        "frame_id":2,"waveform":{"start_sample":0,"sample_count":1,"pixels":500,"channels":[0]},"view":{"kind":"keep_current"},
        "analyzers":[{"analyzer_id":"uart","backend":"legacy_rust","settings":support::Demo::uart(),"tracks":[{"channel":0,"role":"Input"}]}]
    }}))).await;
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&bytes));
    let size = u64::from_le_bytes(bytes[5..13].try_into().unwrap()) as usize;
    let data: Value = serde_json::from_slice(&bytes[13..13+size]).unwrap();
    assert_eq!(data["view"]["start_sample"], 2000.25);
    assert_eq!(data["analyzers"][0]["tracks"][0]["channel"], 0);
    assert_eq!(
        f.demo
            .workbench
            .session("demo")
            .unwrap()
            .graph
            .session_view(),
        view
    );
    let body = annotation(&snapshot, "mark-5");
    let (code, bytes) = f
        .call("/api/v1/sessions/demo/annotations", &a, Some(body.clone()))
        .await;
    assert_eq!(code, 200, "{}", String::from_utf8_lossy(&bytes));
    let result: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(result["upserts"][0]["sample"], "5");
    assert_eq!(
        f.call("/api/v1/sessions/demo/annotations", &a, Some(body))
            .await
            .1,
        bytes
    ); // idempotent retry
    let shared = f.snapshot(&a).await;
    assert_eq!(shared["annotations"][0]["sample"], "5");
    assert_ne!(result["actor_id"], "gui");
    let (code, bytes) = f
        .call(
            "/api/v1/sessions/demo/annotations",
            &a,
            Some(annotation(&snapshot, "stale")),
        )
        .await;
    assert_eq!(code, 409, "{}", String::from_utf8_lossy(&bytes));
    let undo = json!({"capture":capture(&shared),"expected_annotation_revision":shared["context"]["annotation_revision"],"batch_id":result["batch_id"],"request_id":"undo-other"});
    assert_eq!(shared["undo_batch_id"], result["batch_id"]);
    let desktop = f.demo.workbench.gui_snapshot("demo").unwrap();
    assert_eq!(desktop.annotations[0].value.sample.0, 5);
    assert_eq!(desktop.undo_batch_id, None);
    let (status, file) = f.call("/api/v1/sessions/demo/download", &a, None).await;
    assert_eq!(status, 200);
    let response = f
        .http
        .post(format!("{}/api/v1/sessions/import", f.url))
        .header("origin", &f.url)
        .header("x-sigpilot-remote", "1")
        .header("cookie", &a)
        .body(file)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let imported: Value = serde_json::from_slice(&response.bytes().await.unwrap()).unwrap();
    let (status, bytes) = f
        .call(
            &format!(
                "/api/v1/sessions/{}/snapshot",
                imported["session_id"].as_str().unwrap()
            ),
            &a,
            None,
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(
        serde_json::from_slice::<Value>(&bytes).unwrap()["annotations"][0]["sample"],
        "5"
    );
    let mut own_undo = undo;
    own_undo["request_id"] = json!("undo-own");
    assert_eq!(
        f.call("/api/v1/sessions/demo/undo", &a, Some(own_undo))
            .await
            .0,
        200
    );
    let (status,rows)=f.call("/api/v1/sessions/demo/decode",&a,Some(json!({"capture":capture(&shared),"settings":support::Demo::uart(),"query":"","start":0,"end":50}))).await;
    assert_eq!(status, 200, "{}", String::from_utf8_lossy(&rows));
    assert!(
        serde_json::from_slice::<Value>(&rows).unwrap()["row_count"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert_eq!(
        f.call(
            "/api/v1/sessions/demo/measurement",
            &a,
            Some(json!({"capture":capture(&shared),"request":{"channel":0,"sample":"5"}}))
        )
        .await
        .0,
        200
    );
    let imported_id = imported["session_id"].as_str().unwrap();
    let imported_snapshot: Value = serde_json::from_slice(
        &f.call(
            &format!("/api/v1/sessions/{imported_id}/snapshot"),
            &a,
            None,
        )
        .await
        .1,
    )
    .unwrap();
    let close = json!({"capture":capture(&imported_snapshot)});
    assert_eq!(
        f.call(
            "/api/v1/sessions/demo/release",
            &a,
            Some(json!({"capture":capture(&shared)}))
        )
        .await
        .0,
        403
    );
    assert_eq!(
        f.call(
            &format!("/api/v1/sessions/{imported_id}/release"),
            &a,
            Some(close)
        )
        .await
        .0,
        200
    );
    assert!(f.demo.workbench.existing_session(imported_id).is_err());
}

#[tokio::test]
async fn authorization_permissions_origin_and_resource_budgets() {
    let f = Fixture::new(false, false).await;
    assert_eq!(f.call("/api/v1/sessions", "", None).await.0, 401);
    let a = f.login("reader").await;
    let snapshot = f.snapshot(&a).await;
    assert_eq!(
        f.call(
            "/api/v1/sessions/demo/annotations",
            &a,
            Some(annotation(&snapshot, "read-only"))
        )
        .await
        .0,
        403
    );
    assert_eq!(
        f.call("/api/v1/sessions/import", &a, Some(json!({})))
            .await
            .0,
        403
    );
    assert_eq!(
        f.call(
            "/api/v1/captures",
            &a,
            Some(json!({"settings":support::Demo::settings()}))
        )
        .await
        .0,
        403
    );
    let response = f
        .http
        .post(format!("{}/api/v1/events", f.url))
        .header("cookie", &a)
        .body("{}")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 403);
    for (header, value) in [("origin", "http://evil.invalid"), ("host", "evil.invalid")] {
        let response = f
            .http
            .get(format!("{}/api/v1/sessions", f.url))
            .header("cookie", &a)
            .header(header, value)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 403);
    }
    for pixels in [0, 4097] {
        assert_eq!(f.call("/api/v1/sessions/demo/frame",&a,Some(json!({"capture":capture(&snapshot),"request":{"frame_id":1,"waveform":{"start_sample":0,"sample_count":1000,"pixels":pixels,"channels":[0]},"analyzers":[]}}))).await.0,400);
    }
    assert_eq!(f.call("/api/v1/sessions/demo/frame",&a,Some(json!({"capture":capture(&snapshot),"request":{"frame_id":1,"waveform":{"start_sample":0,"sample_count":1000,"pixels":100,"channels":[0]},"view":{"kind":"unknown"},"analyzers":[]}}))).await.0,400);
    assert_eq!(f.call("/api/v1/sessions/demo/decode",&a,Some(json!({"capture":capture(&snapshot),"settings":support::Demo::uart(),"query":"","start":0,"end":101}))).await.0,400);
    assert_eq!(
        f.http
            .post(format!("{}/api/v1/login", f.url))
            .header("origin", &f.url)
            .header("x-sigpilot-remote", "1")
            .body(vec![b'a'; 256 * 1024 + 1])
            .send()
            .await
            .unwrap()
            .status(),
        413
    );
    let (_, bytes) = f.call("/api/v1/connection", &a, None).await;
    let connection: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(connection.get("access_code").is_none());
    f.server
        .revoke(connection["client"]["id"].as_str().unwrap());
    assert_eq!(f.call("/api/v1/sessions", &a, None).await.0, 401);
}

#[tokio::test]
async fn multi_browser_session_control_handoff_viewports_and_independent_capture() {
    let f = Fixture::new(true, true).await;
    let a = f.login("Alice").await;
    let b = f.login("Bob").await;

    // Alice lists sessions first and automatically becomes controller of host session "demo".
    let (status, body) = f.call("/api/v1/sessions", &a, None).await;
    assert_eq!(status, 200);
    let sessions_a: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(sessions_a["sessions"][0]["id"], "demo");
    assert_eq!(sessions_a["sessions"][0]["controlled_by_me"], true);
    assert_eq!(sessions_a["sessions"][0]["controller"]["name"], "Alice");
    assert_eq!(sessions_a["clients"].as_array().unwrap().len(), 2);

    // Bob lists sessions and sees Alice controls "demo".
    let (status, body) = f.call("/api/v1/sessions", &b, None).await;
    assert_eq!(status, 200);
    let sessions_b: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(sessions_b["sessions"][0]["controlled_by_me"], false);
    assert_eq!(sessions_b["sessions"][0]["controller"]["name"], "Alice");

    let (_, conn_a_bytes) = f.call("/api/v1/connection", &a, None).await;
    let conn_a: Value = serde_json::from_slice(&conn_a_bytes).unwrap();
    let a_id = conn_a["client"]["id"].as_str().unwrap().to_string();
    let (_, conn_b_bytes) = f.call("/api/v1/connection", &b, None).await;
    let conn_b: Value = serde_json::from_slice(&conn_b_bytes).unwrap();
    let b_id = conn_b["client"]["id"].as_str().unwrap().to_string();

    // Independent viewports: Alice zooms/pans without affecting Bob's viewport.
    let snap_a = f.snapshot(&a).await;
    let snap_b = f.snapshot(&b).await;
    let (s, view_a) = f
        .call(
            "/api/v1/sessions/demo/view",
            &a,
            Some(json!({"capture": capture(&snap_a), "action": {"kind": "gesture", "intent": {"kind": "set", "start_sample": 100.0, "samples": 400.0}}})),
        )
        .await;
    assert_eq!(s, 200, "{}", String::from_utf8_lossy(&view_a));
    let (s, view_b) = f
        .call(
            "/api/v1/sessions/demo/view",
            &b,
            Some(json!({"capture": capture(&snap_b), "action": {"kind": "gesture", "intent": {"kind": "set", "start_sample": 2000.0, "samples": 900.0}}})),
        )
        .await;
    assert_eq!(s, 200, "{}", String::from_utf8_lossy(&view_b));
    let view_a_val: Value = serde_json::from_slice(&view_a).unwrap();
    let view_b_val: Value = serde_json::from_slice(&view_b).unwrap();
    assert_ne!(view_a_val["start_sample"], view_b_val["start_sample"]);

    // Non-controller Bob is rejected (403) on shared writes (annotations, presentation, analyzers).
    assert_eq!(
        f.call("/api/v1/sessions/demo/annotations", &b, Some(annotation(&snap_b, "bob-blocked")))
            .await
            .0,
        403
    );
    assert_eq!(
        f.call(
            "/api/v1/sessions/demo/presentation",
            &b,
            Some(json!({
                "capture": capture(&snap_b),
                "expected_presentation_revision": snap_b["context"]["presentation_revision"],
                "presentation": { "name": "Bob Blocked", "notes": "", "channel_order": [], "hidden_channels": [], "channel_labels": {}, "channel_heights": {} }
            }))
        )
        .await
        .0,
        403
    );
    assert_eq!(
        f.call(
            "/api/v1/sessions/demo/analysis/configuration",
            &b,
            Some(json!({
                "capture": capture(&snap_b),
                "expected_analyzer_revision": snap_b["context"]["analyzer_revision"],
                "analyzers": []
            }))
        )
        .await
        .0,
        403
    );

    // Controller Alice can write annotations normally.
    assert_eq!(
        f.call("/api/v1/sessions/demo/annotations", &a, Some(annotation(&snap_a, "alice-ok")))
            .await
            .0,
        200
    );

    // Bob cannot directly claim while Alice is online (409).
    assert_eq!(f.call("/api/v1/sessions/demo/control/claim", &b, Some(json!({}))).await.0, 409);

    // Bob requests control -> Alice denies -> Alice retains control.
    let (s, req_body) = f.call("/api/v1/sessions/demo/control/request", &b, Some(json!({}))).await;
    assert_eq!(s, 200);
    let req_val: Value = serde_json::from_slice(&req_body).unwrap();
    assert_eq!(req_val["granted"], false);
    assert_eq!(req_val["control"]["pending_request"]["requester_id"], b_id);

    let (s, deny_body) = f
        .call("/api/v1/sessions/demo/control/respond", &a, Some(json!({"approve": false, "requester_id": b_id})))
        .await;
    assert_eq!(s, 200, "{}", String::from_utf8_lossy(&deny_body));
    let deny_val: Value = serde_json::from_slice(&deny_body).unwrap();
    assert_eq!(deny_val["approved"], false);
    assert_eq!(deny_val["control"]["controller_id"], a_id);

    // Bob requests again -> Alice approves -> Bob now controls "demo", Alice is blocked (403).
    assert_eq!(f.call("/api/v1/sessions/demo/control/request", &b, Some(json!({}))).await.0, 200);
    let (s, approve_body) = f
        .call("/api/v1/sessions/demo/control/respond", &a, Some(json!({"approve": true})))
        .await;
    assert_eq!(s, 200, "{}", String::from_utf8_lossy(&approve_body));
    let approve_val: Value = serde_json::from_slice(&approve_body).unwrap();
    assert_eq!(approve_val["approved"], true);
    assert_eq!(approve_val["control"]["controller_id"], b_id);

    let snap_b2 = f.snapshot(&b).await;
    assert_eq!(
        f.call(
            "/api/v1/sessions/demo/annotations",
            &a,
            Some(json!({"capture": capture(&snap_b2), "expected_annotation_revision": snap_b2["context"]["annotation_revision"], "request_id": "alice-blocked-now", "operations": [{"op": "create", "id": "at-six", "annotation": {"kind": "timing_point", "sample": "6", "title": "blocked", "color": "#e6b35a"}}]}))
        )
        .await
        .0,
        403
    );
    assert_eq!(
        f.call(
            "/api/v1/sessions/demo/annotations",
            &b,
            Some(json!({"capture": capture(&snap_b2), "expected_annotation_revision": snap_b2["context"]["annotation_revision"], "request_id": "bob-now-controller", "operations": [{"op": "create", "id": "at-six", "annotation": {"kind": "timing_point", "sample": "6", "title": "bob synced", "color": "#e6b35a"}}]}))
        )
        .await
        .0,
        200
    );

    // Bob renames himself; controller name updates immediately.
    let (s, rename_body) = f.call("/api/v1/client/name", &b, Some(json!({"name": "Bob-Lab"}))).await;
    assert_eq!(s, 200);
    assert_eq!(serde_json::from_slice::<Value>(&rename_body).unwrap()["client"]["name"], "Bob-Lab");
    let (_, sessions_after_rename) = f.call("/api/v1/sessions", &a, None).await;
    assert_eq!(
        serde_json::from_slice::<Value>(&sessions_after_rename).unwrap()["sessions"][0]["controller"]["name"],
        "Bob-Lab"
    );

    // Push-transfer back to Alice, then Alice releases control, then Bob claims directly.
    assert_eq!(
        f.call("/api/v1/sessions/demo/control/transfer", &b, Some(json!({"target_client_id": a_id}))).await.0,
        200
    );
    assert_eq!(f.call("/api/v1/sessions/demo/control/release", &a, Some(json!({}))).await.0, 200);
    assert_eq!(f.call("/api/v1/sessions/demo/control/claim", &b, Some(json!({}))).await.0, 200);

    // Host arbitration transfers control back to Alice.
    f.server.transfer_session_control("demo", Some(&a_id)).unwrap();
    let (_, sessions_after_host) = f.call("/api/v1/sessions", &a, None).await;
    assert_eq!(
        serde_json::from_slice::<Value>(&sessions_after_host).unwrap()["sessions"][0]["controlled_by_me"],
        true
    );

    // While Alice controls "demo", Bob can still start a NEW independent capture session on idle hardware.
    let (s, start_body) = f
        .call(
            "/api/v1/captures",
            &b,
            Some(json!({"settings": support::Demo::settings()})),
        )
        .await;
    assert_eq!(s, 202, "{}", String::from_utf8_lossy(&start_body));
    let job: Value = serde_json::from_slice(&start_body).unwrap();
    let bob_session = job["session_id"].as_str().unwrap().to_string();

    // Wait for Bob's capture to finish and verify Bob controls his new session while Alice still controls "demo".
    for _ in 0..50 {
        let (_, body) = f.call("/api/v1/sessions", &b, None).await;
        let state: Value = serde_json::from_slice(&body).unwrap();
        let done = state["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["id"] == bob_session && s["finalized"] == true);
        if done {
            let demo_s = state["sessions"].as_array().unwrap().iter().find(|s| s["id"] == "demo").unwrap();
            let bob_s = state["sessions"].as_array().unwrap().iter().find(|s| s["id"] == bob_session).unwrap();
            assert_eq!(demo_s["controlled_by_me"], false);
            assert_eq!(demo_s["controller"]["id"], a_id);
            assert_eq!(bob_s["controlled_by_me"], true);
            assert_eq!(bob_s["owned"], true);
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
    }

    // Logging out Alice auto-releases her control on "demo" so Bob can claim it immediately.
    assert_eq!(f.call("/api/v1/logout", &a, Some(json!({}))).await.0, 200);
    assert_eq!(f.call("/api/v1/sessions/demo/control/claim", &b, Some(json!({}))).await.0, 200);
}

#[tokio::test]
async fn captures_outlive_requests_and_only_owner_can_cancel() {
    let f = Fixture::new(true, true).await;
    let a = f.login("operator").await;
    let oversized = sigpilot_core::CaptureSettings {
        sample_rate_hz: 500_000_000,
        duration_ms: 1000,
        ..support::Demo::settings()
    };
    assert_eq!(
        f.call("/api/v1/captures", &a, Some(json!({"settings":oversized})))
            .await
            .0,
        400
    );
    let response = f
        .http
        .post(format!("{}/api/v1/captures", f.url))
        .header("origin", &f.url)
        .header("x-sigpilot-remote", "1")
        .header("cookie", &a)
        .body(
            json!({"settings":support::Demo::settings(),"analyzers":[support::Demo::uart()]})
                .to_string(),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 202);
    let job: Value = serde_json::from_slice(&response.bytes().await.unwrap()).unwrap();
    let connection: Value =
        serde_json::from_slice(&f.call("/api/v1/connection", &a, None).await.1).unwrap();
    f.server
        .revoke(connection["client"]["id"].as_str().unwrap());
    let b = f.login("observer").await;
    assert_eq!(
        f.call(
            &format!("/api/v1/captures/{}/cancel", job["id"].as_str().unwrap()),
            &b,
            Some(json!({}))
        )
        .await
        .0,
        404
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    let listing: Value =
        serde_json::from_slice(&f.call("/api/v1/sessions", &b, None).await.1).unwrap();
    assert_eq!(listing["captures"][0]["state"], "completed");
    assert_eq!(listing["captures"][0]["owned"], false);
    assert!(listing["captures"][0].get("settings").is_none());
    assert!(
        f.demo
            .workbench
            .context(job["session_id"].as_str().unwrap())
            .unwrap()
            .finalized
    );
    assert_eq!(f.call("/api/v1/logout", &b, Some(json!({}))).await.0, 200);
    let a = f.login("operator-again").await;
    let (status, bytes) = f
        .call(
            "/api/v1/captures",
            &a,
            Some(json!({"settings":support::Demo::settings()})),
        )
        .await;
    assert_eq!(status, 202);
    let job: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        f.call(
            &format!("/api/v1/captures/{}/cancel", job["id"].as_str().unwrap()),
            &a,
            Some(json!({}))
        )
        .await
        .0,
        200
    );
    tokio::time::sleep(Duration::from_millis(250)).await;
    let listing: Value =
        serde_json::from_slice(&f.call("/api/v1/sessions", &a, None).await.1).unwrap();
    assert_eq!(listing["captures"][1]["state"], "cancelled");
    assert!(listing["captures"][1]["summary"].is_null());
    assert!(f.demo.workbench.existing_session(job["session_id"].as_str().unwrap()).is_err());
    let retry = json!({"session_id":job["session_id"],"settings":support::Demo::settings()});
    assert_eq!(f.call("/api/v1/captures", &a, Some(retry)).await.0, 202);
}

#[tokio::test]
async fn event_ring_recovers_from_a_slow_browser() {
    let events = sigpilot_remote::events::Events::default();
    for i in 0..80 {
        events.publish(json!({"i":i}));
    }
    let page = events.read(0).await;
    assert_eq!(page["resync"], true);
    assert_eq!(page["sequence"], "80");
    let page = events.read(79).await;
    assert_eq!(page["events"][0]["i"], 79);
}

#[tokio::test]
async fn multiple_origins_match_host_and_origin_pairs() {
    let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = socket.local_addr().unwrap().port();
    drop(socket);
    let url_ip = format!("http://127.0.0.1:{port}");
    let url_local = format!("http://localhost:{port}");
    let demo = support::Demo::new();
    let directory = std::env::temp_dir().join(format!(
        "sigpilot-remote-multi-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let server = RemoteServer::start(
        demo.workbench.clone(),
        demo.clone(),
        demo.events.clone(),
        Settings {
            port,
            public_url: url_ip.clone(),
            extra_public_urls: vec![url_local.clone()],
            share_mode: ShareMode::Public,
            can_edit: true,
            can_capture: true,
            ..Default::default()
        },
        directory.clone(),
        Arc::new(|path| {
            (path == "/web.html").then(|| Asset {
                bytes: b"<!doctype html>".to_vec(),
                mime: "text/html".into(),
            })
        }),
    )
    .await
    .unwrap();
    let http = reqwest::Client::builder().no_proxy().build().unwrap();

    // Primary IP origin works.
    let res = http
        .get(format!("{url_ip}/"))
        .header("host", format!("127.0.0.1:{port}"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);

    // Secondary localhost origin works with matching Host + Origin.
    let res = http
        .post(format!("{url_ip}/api/v1/connection"))
        .header("host", format!("localhost:{port}"))
        .header("origin", &url_local)
        .header("x-sigpilot-remote", "1")
        .body("{}")
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);

    // Cross-paired Host (localhost) + Origin (127.0.0.1) is rejected.
    let res = http
        .post(format!("{url_ip}/api/v1/connection"))
        .header("host", format!("localhost:{port}"))
        .header("origin", &url_ip)
        .header("x-sigpilot-remote", "1")
        .body("{}")
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 403);

    server.stop().await;
    let _ = std::fs::remove_dir_all(directory);
}
