use crate::CommandResult;
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use reqwest::{header, redirect::Policy, Client, Method, Url};
use serde::Serialize;
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::State;

static HOST_COUNTER: AtomicU64 = AtomicU64::new(1);

struct RemoteHostEntry {
    origin: String,
    host_header: String,
    cookie: Mutex<Option<String>>,
    client: Client,
}

#[derive(Default)]
pub struct RemoteClientProxyState(Mutex<HashMap<String, std::sync::Arc<RemoteHostEntry>>>);

#[derive(Debug, Clone, Serialize)]
pub struct RemoteClientOpenResult {
    pub host_id: String,
    pub origin: String,
    pub host_label: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RemoteProxyResponse {
    pub status: u16,
    pub content_type: String,
    pub body_base64: String,
}

fn normalize_remote_origin(raw: &str) -> Result<(String, String, String), String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("Enter a remote workbench URL (e.g. http://192.168.1.50:10532)".into());
    }
    let with_scheme = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("http://{trimmed}")
    };
    let parsed = Url::parse(&with_scheme).map_err(|e| format!("Invalid remote URL: {e}"))?;
    let scheme = parsed.scheme();
    if scheme != "http" && scheme != "https" {
        return Err("Remote URL must use http:// or https://".into());
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| "Remote URL is missing a hostname or IP address".to_string())?;
    let host_header = match parsed.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_string(),
    };
    let origin = format!("{scheme}://{host_header}");
    Ok((origin, host_header.clone(), host_header))
}

fn extract_cookie_pair(header_value: &str) -> Option<String> {
    let first = header_value.split(';').next()?.trim();
    if first.contains('=') {
        Some(first.to_string())
    } else {
        None
    }
}

impl RemoteClientProxyState {
    pub fn open_host(&self, url: &str) -> Result<RemoteClientOpenResult, String> {
        let (origin, host_header, host_label) = normalize_remote_origin(url)?;
        let client = Client::builder()
            .redirect(Policy::none())
            .timeout(Duration::from_secs(35))
            .build()
            .map_err(|e| format!("Failed to initialize remote HTTP client: {e}"))?;
        let epoch_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let seq = HOST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let host_id = format!("rh-{epoch_ms:x}-{seq}");
        let entry = std::sync::Arc::new(RemoteHostEntry {
            origin: origin.clone(),
            host_header,
            cookie: Mutex::new(None),
            client,
        });
        self.0.lock().unwrap().insert(host_id.clone(), entry);
        Ok(RemoteClientOpenResult {
            host_id,
            origin,
            host_label,
        })
    }

    pub fn close_host(&self, host_id: &str) {
        self.0.lock().unwrap().remove(host_id);
    }

    pub async fn send_request(
        &self,
        host_id: &str,
        method: &str,
        path: &str,
        body_base64: Option<String>,
        content_type: Option<String>,
    ) -> Result<RemoteProxyResponse, String> {
        let entry = self
            .0
            .lock()
            .unwrap()
            .get(host_id)
            .cloned()
            .ok_or_else(|| "Remote host connection is closed".to_string())?;

        if !path.starts_with('/') {
            return Err("Remote API path must start with '/'".into());
        }
        let full_url = format!("{}/api/v1{}", entry.origin, path);
        let http_method = match method {
            "GET" => Method::GET,
            "POST" => Method::POST,
            other => return Err(format!("Unsupported HTTP method: {other}")),
        };
        let mut req = entry
            .client
            .request(http_method.clone(), &full_url)
            .header(header::ORIGIN, &entry.origin)
            .header(header::HOST, &entry.host_header);

        if http_method != Method::GET {
            req = req.header("x-sigpilot-remote", "1");
        }
        if let Some(cookie) = entry.cookie.lock().unwrap().clone() {
            req = req.header(header::COOKIE, cookie);
        }
        if let Some(encoded) = body_base64 {
            let bytes = BASE64
                .decode(encoded.as_bytes())
                .map_err(|e| format!("Invalid base64 request body: {e}"))?;
            let ct = content_type.unwrap_or_else(|| "application/json".to_string());
            req = req.header(header::CONTENT_TYPE, ct).body(bytes);
        }

        let resp = req.send().await.map_err(|e| {
            let msg = e.to_string();
            if entry.origin.starts_with("https://") {
                format!("Failed to connect to {}: {msg} (Note: desktop direct client supports http:// LAN/VPN endpoints directly)", entry.origin)
            } else {
                format!("Failed to connect to {}: {msg}", entry.origin)
            }
        })?;

        for value in resp.headers().get_all(header::SET_COOKIE) {
            if let Ok(text) = value.to_str() {
                if let Some(pair) = extract_cookie_pair(text) {
                    *entry.cookie.lock().unwrap() = Some(pair);
                }
            }
        }

        let status = resp.status().as_u16();
        let response_content_type = resp
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("application/octet-stream")
            .to_string();
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("Failed reading remote response body: {e}"))?;

        Ok(RemoteProxyResponse {
            status,
            content_type: response_content_type,
            body_base64: BASE64.encode(bytes),
        })
    }
}

#[tauri::command]
pub async fn remote_client_open(
    state: State<'_, RemoteClientProxyState>,
    url: String,
) -> CommandResult<RemoteClientOpenResult> {
    state.open_host(&url)
}

#[tauri::command]
pub async fn remote_client_request(
    state: State<'_, RemoteClientProxyState>,
    host_id: String,
    method: String,
    path: String,
    body_base64: Option<String>,
    content_type: Option<String>,
) -> CommandResult<RemoteProxyResponse> {
    state
        .send_request(&host_id, &method, &path, body_base64, content_type)
        .await
}

#[tauri::command]
pub async fn remote_client_close(
    state: State<'_, RemoteClientProxyState>,
    host_id: String,
) -> CommandResult<()> {
    state.close_host(&host_id);
    Ok(())
}

fn percent_encode_query(value: &str) -> String {
    let mut out = String::with_capacity(value.len() * 2);
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[tauri::command]
pub async fn open_remote_window(
    app: tauri::AppHandle,
    url: String,
) -> CommandResult<String> {
    let (origin, _, host_label) = normalize_remote_origin(&url)?;
    let seq = HOST_COUNTER.fetch_add(1, Ordering::Relaxed);
    let label = format!("remote-{seq}");
    let page = format!("index.html?remoteUrl={}", percent_encode_query(&origin));
    let window = tauri::WebviewWindowBuilder::new(&app, &label, tauri::WebviewUrl::App(page.into()))
        .title(format!("SigPilot Remote · {host_label}"))
        .inner_size(1400.0, 900.0)
        .min_inner_size(960.0, 640.0)
        .build()
        .map_err(|e| format!("Failed to open remote window: {e}"))?;
    #[cfg(not(target_os = "windows"))]
    {
        let icon = tauri::include_image!("icons/icon.png");
        let _ = window.set_icon(icon);
    }
    #[cfg(target_os = "windows")]
    let _ = window;
    Ok(label)
}

#[tauri::command]
pub async fn write_binary_file(path: String, data_base64: String) -> CommandResult<()> {
    let bytes = BASE64
        .decode(data_base64.as_bytes())
        .map_err(|e| format!("Invalid base64 payload: {e}"))?;
    std::fs::write(&path, bytes).map_err(|e| format!("Failed to write {path}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_remote_urls_with_and_without_scheme() {
        let (origin, host, label) = normalize_remote_origin("192.168.1.50:10532/").unwrap();
        assert_eq!(origin, "http://192.168.1.50:10532");
        assert_eq!(host, "192.168.1.50:10532");
        assert_eq!(label, "192.168.1.50:10532");

        let (origin2, host2, _) = normalize_remote_origin("http://100.64.0.9:10532/web.html").unwrap();
        assert_eq!(origin2, "http://100.64.0.9:10532");
        assert_eq!(host2, "100.64.0.9:10532");

        assert!(normalize_remote_origin("").is_err());
        assert!(normalize_remote_origin("ftp://192.168.1.50").is_err());
    }

    #[test]
    fn extracts_cookie_pair_from_set_cookie_header() {
        assert_eq!(
            extract_cookie_pair("sigpilot_remote=abc123; Path=/; HttpOnly; SameSite=Strict; Max-Age=28800"),
            Some("sigpilot_remote=abc123".into())
        );
    }

    struct DummyCaptureController;
    impl sigpilot_remote::CaptureController for DummyCaptureController {
        fn devices(&self) -> Result<Vec<sigpilot_core::DeviceInfo>, String> {
            Ok(vec![])
        }
        fn capabilities(&self, _id: &str) -> Result<sigpilot_core::HardwareCaptureCapabilities, String> {
            Err("unused".into())
        }
        fn start(
            &self,
            _session_id: String,
            _settings: sigpilot_core::CaptureSettings,
            _analyzers: Vec<sigpilot_core::AnalyzerDecodeSettings>,
            _protocol_trigger: Option<sigpilot_core::protocol_trigger::ProtocolTriggerConfig>,
        ) -> sigpilot_remote::CaptureFuture {
            Box::pin(async { Err("unused".into()) })
        }
        fn cancel(&self, _session_id: &str) -> Result<(), String> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn proxy_authenticates_persists_cookie_and_lists_sessions_against_live_server() {
        let workbench = std::sync::Arc::new(sigpilot_workbench::WorkbenchService::default());
        let events = std::sync::Arc::new(sigpilot_remote::events::Events::default());
        let dir = std::env::temp_dir().join(format!(
            "sigpilot-remote-client-test-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);

        let mut settings = sigpilot_remote::Settings::default();
        settings.port = port;
        settings.public_url = format!("http://127.0.0.1:{port}");
        settings.listen_on_lan = false;
        settings.share_mode = sigpilot_remote::ShareMode::Protected;
        let assets: sigpilot_remote::Assets = std::sync::Arc::new(|_| {
            Some(sigpilot_remote::Asset {
                bytes: b"<!doctype html>".to_vec(),
                mime: "text/html".into(),
            })
        });
        let server = sigpilot_remote::RemoteServer::start(
            workbench,
            std::sync::Arc::new(DummyCaptureController),
            events,
            settings,
            dir.clone(),
            assets,
        )
        .await
        .expect("start remote server");
        let access_code = server
            .status()
            .access_code
            .expect("protected server access code");

        let proxy = RemoteClientProxyState::default();
        let opened = proxy
            .open_host(&format!("127.0.0.1:{port}"))
            .expect("open host");

        // 1. Check connection state (protected server returns 401 before login)
        let probe = proxy
            .send_request(&opened.host_id, "GET", "/connection", None, None)
            .await
            .expect("get connection");
        assert_eq!(probe.status, 401);

        // 2. Login with correct access code and capture HttpOnly cookie
        let login_body = serde_json::json!({
            "code": access_code,
            "name": "Desktop Test"
        })
        .to_string();
        let login = proxy
            .send_request(
                &opened.host_id,
                "POST",
                "/login",
                Some(BASE64.encode(login_body.as_bytes())),
                Some("application/json".into()),
            )
            .await
            .expect("login");
        assert_eq!(login.status, 200);

        // 3. Subsequent authenticated request uses persisted cookie + matching Origin/Host
        let sessions = proxy
            .send_request(&opened.host_id, "GET", "/sessions", None, None)
            .await
            .expect("list sessions");
        assert_eq!(sessions.status, 200);
        let sessions_json: serde_json::Value =
            serde_json::from_slice(&BASE64.decode(sessions.body_base64.as_bytes()).unwrap())
                .unwrap();
        assert!(sessions_json["sessions"].is_array());

        // 4. Close cleans up proxy handle
        proxy.close_host(&opened.host_id);
        let after_close = proxy
            .send_request(&opened.host_id, "GET", "/connection", None, None)
            .await;
        assert!(after_close.is_err());

        server.stop().await;
        let _ = std::fs::remove_dir_all(dir);
    }
}
