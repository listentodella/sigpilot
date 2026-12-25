use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::{anyhow, bail, Context, Result};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sigpilot_core::{
    protocol_trigger::{validate_request as validate_protocol_trigger, ProtocolTriggerConfig},
    AnalyzerDecodeSettings, CaptureMetadata, CaptureMode, CaptureProgress, CaptureSettings,
    CaptureTriggerMetadata, DecoderBackendKind, DemoAnalyzerSettings, DeviceInfo, DeviceRegistry,
    DiagnosticEvent, DiagnosticLevel, FakeBackend, HardwareCaptureCapabilities, PwmSettings,
    RusbBackend,
};
use sigpilot_graph::protocol_trigger_capture::{ProtocolTriggerCapture, ProtocolTriggerReport};
use sigpilot_remote::{
    events::Events, Asset, Assets, CaptureController, CaptureFuture, RemoteServer, Settings,
    ShareMode,
};
use sigpilot_workbench::WorkbenchService;

include!(concat!(env!("OUT_DIR"), "/embedded_web.rs"));

const SYSTEMD_UNIT_NAME: &str = "sigpilot-remote.service";
#[cfg(target_os = "macos")]
const LAUNCHD_LABEL: &str = "dev.sigpilot.remote";

#[derive(Debug, Clone)]
pub struct ServeOptions {
    pub port: u16,
    pub lan: bool,
    pub urls: Vec<String>,
    pub public: bool,
    pub allow_edit: bool,
    pub allow_capture: bool,
    pub web_dir: Option<PathBuf>,
    pub no_replace: bool,
}

impl Default for ServeOptions {
    fn default() -> Self {
        Self {
            port: 10532,
            lan: false,
            urls: Vec::new(),
            public: false,
            allow_edit: false,
            allow_capture: false,
            web_dir: None,
            no_replace: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ServeStateFile {
    pid: u32,
    port: u16,
    urls: Vec<String>,
    share_mode: ShareMode,
    can_edit: bool,
    can_capture: bool,
    version: String,
    started_at_unix: u64,
    binary_path: Option<String>,
    #[serde(default)]
    systemd_unit: Option<String>,
}

#[derive(Debug, Serialize)]
struct ServeStatusReport {
    running: bool,
    pid: Option<u32>,
    port: Option<u16>,
    urls: Vec<String>,
    version: Option<String>,
    started_at_unix: Option<u64>,
    binary_path: Option<String>,
    systemd_unit: Option<String>,
    state_file: String,
    embedded_web_assets: bool,
}

pub fn cmd_serve(args: &[String]) -> Result<()> {
    if let Some(first) = args.first().map(String::as_str) {
        match first {
            "-h" | "--help" | "help" => {
                print_serve_help();
                return Ok(());
            }
            "status" => return cmd_serve_status(&args[1..]),
            "stop" => return cmd_serve_stop(&args[1..]),
            "install" => return cmd_serve_install(&args[1..]),
            "uninstall" => return cmd_serve_uninstall(&args[1..]),
            _ => {}
        }
    }
    let opts = parse_serve_options(args)?;
    run_serve(opts)
}

fn print_serve_help() {
    println!(
        "\
sigpilot serve — Run or manage the headless remote workbench HTTP server

USAGE:
  sigpilot serve [OPTIONS]
  sigpilot serve status [--json]
  sigpilot serve stop
  sigpilot serve install [OPTIONS]
  sigpilot serve uninstall

OPTIONS:
  --port <PORT>      TCP port to listen on (1024-65535, default: 10532)
  --lan              Bind 0.0.0.0 and auto-allow detected LAN + VPN/Tailscale IPs
  --url <URL>        Add an explicit allowed browser root URL (repeatable)
  --public           Allow direct browser access without an access code
  --allow-edit       Allow remote annotations, analyzer edits, and capture imports
  --allow-capture    Allow remote hardware control and live USB capture
  --full             Shorthand for --allow-edit --allow-capture
  --web-dir <DIR>    Serve web UI assets from disk instead of embedded bundle
  --no-replace       Fail instead of automatically stopping an existing server

BEHAVIOR:
  Running `sigpilot serve ...` again automatically stops any previously running
  `sigpilot serve` instance (including a user systemd unit) before starting the
  new binary, making upgrades a single command.

EXAMPLES:
  # Trusted LAN + Tailscale full control (no access code)
  sigpilot serve --lan --public --full

  # Access-code protected LAN server with capture enabled
  sigpilot serve --lan --full

  # Install as a persistent user background service (systemd on Linux / launchd on macOS)
  sigpilot serve install --lan --public --full"
    );
}

fn parse_serve_options(args: &[String]) -> Result<ServeOptions> {
    let mut opts = ServeOptions::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print_serve_help();
                std::process::exit(0);
            }
            "--port" => {
                i += 1;
                let raw = args
                    .get(i)
                    .ok_or_else(|| anyhow!("option '--port' requires a value"))?;
                opts.port = raw
                    .parse::<u16>()
                    .with_context(|| format!("invalid port '{raw}'"))?;
                if opts.port < 1024 {
                    bail!("--port must be between 1024 and 65535");
                }
            }
            "--lan" => opts.lan = true,
            "--url" => {
                i += 1;
                let raw = args
                    .get(i)
                    .ok_or_else(|| anyhow!("option '--url' requires a value"))?;
                opts.urls.push(raw.clone());
            }
            "--public" => opts.public = true,
            "--allow-edit" => opts.allow_edit = true,
            "--allow-capture" => opts.allow_capture = true,
            "--full" => {
                opts.allow_edit = true;
                opts.allow_capture = true;
            }
            "--web-dir" => {
                i += 1;
                let raw = args
                    .get(i)
                    .ok_or_else(|| anyhow!("option '--web-dir' requires a value"))?;
                opts.web_dir = Some(PathBuf::from(raw));
            }
            "--no-replace" => opts.no_replace = true,
            other => bail!("unknown `serve` option '{other}'; run `sigpilot serve --help`"),
        }
        i += 1;
    }
    Ok(opts)
}

fn build_remote_settings(opts: &ServeOptions) -> Result<Settings> {
    let mut urls = Vec::<String>::new();
    let push_unique = |list: &mut Vec<String>, url: String| {
        let trimmed = url.trim().trim_end_matches('/').to_string();
        if !trimmed.is_empty() && !list.contains(&trimmed) {
            list.push(trimmed);
        }
    };

    for url in &opts.urls {
        push_unique(&mut urls, url.clone());
    }
    if opts.lan {
        for detected in sigpilot_remote::detect_lan_urls(opts.port) {
            push_unique(&mut urls, detected);
        }
    }
    push_unique(&mut urls, format!("http://127.0.0.1:{}", opts.port));
    push_unique(&mut urls, format!("http://localhost:{}", opts.port));

    let listen_on_lan = opts.lan
        || urls.iter().any(|u| {
            !u.contains("://127.0.0.1")
                && !u.contains("://localhost")
                && !u.contains("://[::1]")
        });

    let public_url = urls.remove(0);
    let settings = Settings {
        port: opts.port,
        listen_on_lan,
        public_url,
        extra_public_urls: urls,
        share_mode: if opts.public {
            ShareMode::Public
        } else {
            ShareMode::Protected
        },
        can_edit: opts.allow_edit,
        can_capture: opts.allow_capture,
    };
    settings
        .origins()
        .map_err(|e| anyhow!("invalid remote server URL configuration: {e}"))?;
    Ok(settings)
}

fn remote_data_dir() -> PathBuf {
    sigpilot_core::user_data_dirs()
        .into_iter()
        .next()
        .unwrap_or_else(|| std::env::temp_dir().join("sigpilot"))
        .join("remote-workbench")
}

fn state_file_path() -> PathBuf {
    #[cfg(unix)]
    if let Some(runtime_dir) = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(runtime_dir).join("sigpilot").join("serve.json");
    }
    remote_data_dir().join("serve.json")
}

fn read_state_file(path: &Path) -> Option<ServeStateFile> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn write_state_file(path: &Path, state: &ServeStateFile) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
    std::fs::write(&tmp, serde_json::to_vec_pretty(state)?)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

struct StateFileGuard {
    path: PathBuf,
    pid: u32,
}

impl Drop for StateFileGuard {
    fn drop(&mut self) {
        if let Some(current) = read_state_file(&self.path) {
            if current.pid == self.pid {
                let _ = std::fs::remove_file(&self.path);
            }
        }
    }
}

fn is_sigpilot_process(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(target_os = "linux")]
    {
        let proc_dir = PathBuf::from(format!("/proc/{pid}"));
        if !proc_dir.exists() {
            return false;
        }
        if let Ok(cmdline) = std::fs::read(proc_dir.join("cmdline")) {
            let text = String::from_utf8_lossy(&cmdline).to_ascii_lowercase();
            if text.contains("sigpilot") {
                return true;
            }
        }
        if let Ok(comm) = std::fs::read_to_string(proc_dir.join("comm")) {
            if comm.trim().to_ascii_lowercase().contains("sigpilot") {
                return true;
            }
        }
        false
    }
    #[cfg(target_os = "macos")]
    {
        if unsafe { libc::kill(pid as libc::pid_t, 0) } != 0 {
            return false;
        }
        let Ok(out) = Command::new("ps")
            .args(["-p", &pid.to_string(), "-o", "command="])
            .output()
        else {
            return false;
        };
        out.status.success()
            && String::from_utf8_lossy(&out.stdout)
                .to_ascii_lowercase()
                .contains("sigpilot")
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let Ok(out) = Command::new("tasklist")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
            .output()
        else {
            return false;
        };
        let text = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
        out.status.success() && text.contains(&format!("\"{pid}\"")) && text.contains("sigpilot")
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        let _ = pid;
        false
    }
}

fn is_pid_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        let ret = unsafe { libc::kill(pid as libc::pid_t, 0) };
        if ret == 0 {
            return true;
        }
        std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
    #[cfg(windows)]
    {
        is_sigpilot_process(pid)
    }
}

fn running_under_systemd() -> bool {
    std::env::var_os("INVOCATION_ID").is_some()
}

fn systemd_user_unit_active() -> bool {
    #[cfg(target_os = "linux")]
    {
        Command::new("systemctl")
            .args(["--user", "is-active", "--quiet", SYSTEMD_UNIT_NAME])
            .status()
            .is_ok_and(|s| s.success())
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

fn stop_systemd_user_unit() -> bool {
    #[cfg(target_os = "linux")]
    {
        if !systemd_user_unit_active() {
            return false;
        }
        let ok = Command::new("systemctl")
            .args(["--user", "stop", SYSTEMD_UNIT_NAME])
            .status()
            .is_ok_and(|s| s.success());
        if ok {
            let deadline = Instant::now() + Duration::from_secs(5);
            while Instant::now() < deadline && systemd_user_unit_active() {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        ok
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

fn terminate_pid_gracefully(pid: u32) -> Result<()> {
    #[cfg(unix)]
    {
        let raw = pid as libc::pid_t;
        if unsafe { libc::kill(raw, libc::SIGTERM) } != 0 {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() == Some(libc::ESRCH) {
                return Ok(());
            }
            return Err(anyhow!("failed to send SIGTERM to PID {pid}: {err}"));
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if !is_pid_alive(pid) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        // Escalate if the previous instance did not exit within 5 seconds.
        let _ = unsafe { libc::kill(raw, libc::SIGKILL) };
        let kill_deadline = Instant::now() + Duration::from_secs(1);
        while Instant::now() < kill_deadline {
            if !is_pid_alive(pid) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let _ = Command::new("taskkill")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["/PID", &pid.to_string(), "/F"])
            .status();
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline && is_sigpilot_process(pid) {
            std::thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    }
}

fn stop_existing_server(allow_replace: bool) -> Result<Option<u32>> {
    let state_path = state_file_path();
    let existing = read_state_file(&state_path);
    let self_pid = std::process::id();

    let mut stopped_pid = None;

    // If a systemd user service is active and we were NOT launched by systemd,
    // stop the unit first so Restart=on-failure/always does not immediately respawn it.
    if !running_under_systemd() && systemd_user_unit_active() {
        if !allow_replace {
            bail!(
                "systemd user service {SYSTEMD_UNIT_NAME} is already running (use `sigpilot serve stop` or omit --no-replace)"
            );
        }
        if stop_systemd_user_unit() {
            eprintln!("Stopped running systemd user service {SYSTEMD_UNIT_NAME}.");
            stopped_pid = existing.as_ref().map(|s| s.pid);
        }
    }

    if let Some(prev) = existing {
        if prev.pid != self_pid && is_sigpilot_process(prev.pid) {
            if !allow_replace {
                bail!(
                    "another `sigpilot serve` instance is already running (PID {}, port {}); run `sigpilot serve stop` or omit --no-replace",
                    prev.pid,
                    prev.port
                );
            }
            eprintln!(
                "Stopping previous `sigpilot serve` (PID {}, port {})...",
                prev.pid, prev.port
            );
            terminate_pid_gracefully(prev.pid)?;
            stopped_pid = Some(prev.pid);
        }
        if prev.pid != self_pid {
            let _ = std::fs::remove_file(&state_path);
        }
    }

    Ok(stopped_pid)
}

fn cmd_serve_stop(args: &[String]) -> Result<()> {
    if args.iter().any(|a| matches!(a.as_str(), "-h" | "--help")) {
        println!("Usage: sigpilot serve stop\n\nStop any running `sigpilot serve` instance (including a managed user service).");
        return Ok(());
    }
    if let Some(pid) = stop_existing_server(true)? {
        println!("Stopped sigpilot serve (PID {pid}).");
    } else {
        println!("No running sigpilot serve instance found.");
    }
    Ok(())
}

fn cmd_serve_status(args: &[String]) -> Result<()> {
    let mut json_out = false;
    for arg in args {
        match arg.as_str() {
            "--json" => json_out = true,
            "-h" | "--help" => {
                println!("Usage: sigpilot serve status [--json]");
                return Ok(());
            }
            other => bail!("unknown `serve status` option '{other}'"),
        }
    }
    let state_path = state_file_path();
    let state = read_state_file(&state_path).filter(|s| is_sigpilot_process(s.pid));
    let report = match state {
        Some(s) => ServeStatusReport {
            running: true,
            pid: Some(s.pid),
            port: Some(s.port),
            urls: s.urls,
            version: Some(s.version),
            started_at_unix: Some(s.started_at_unix),
            binary_path: s.binary_path,
            systemd_unit: s
                .systemd_unit
                .or_else(|| systemd_user_unit_active().then(|| SYSTEMD_UNIT_NAME.to_string())),
            state_file: state_path.display().to_string(),
            embedded_web_assets: HAS_EMBEDDED_WEB,
        },
        None => ServeStatusReport {
            running: false,
            pid: None,
            port: None,
            urls: vec![],
            version: None,
            started_at_unix: None,
            binary_path: None,
            systemd_unit: systemd_user_unit_active().then(|| SYSTEMD_UNIT_NAME.to_string()),
            state_file: state_path.display().to_string(),
            embedded_web_assets: HAS_EMBEDDED_WEB,
        },
    };
    if json_out {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else if report.running {
        println!(
            "sigpilot serve is RUNNING (PID {}, version {}, port {})",
            report.pid.unwrap_or(0),
            report.version.as_deref().unwrap_or("unknown"),
            report.port.unwrap_or(0),
        );
        for url in &report.urls {
            println!("  URL: {url}");
        }
        if let Some(unit) = &report.systemd_unit {
            println!("  Service: {unit}");
        }
    } else {
        println!("sigpilot serve is NOT running.");
        println!("  Embedded web UI: {}", if HAS_EMBEDDED_WEB { "yes" } else { "no (pass --web-dir)" });
    }
    Ok(())
}

fn serve_args_for_service(opts: &ServeOptions) -> Vec<String> {
    let mut args = vec!["serve".to_string(), "--port".to_string(), opts.port.to_string()];
    if opts.lan {
        args.push("--lan".to_string());
    }
    for url in &opts.urls {
        args.push("--url".to_string());
        args.push(url.clone());
    }
    if opts.public {
        args.push("--public".to_string());
    }
    if opts.allow_edit {
        args.push("--allow-edit".to_string());
    }
    if opts.allow_capture {
        args.push("--allow-capture".to_string());
    }
    if let Some(web_dir) = &opts.web_dir {
        args.push("--web-dir".to_string());
        args.push(web_dir.display().to_string());
    }
    args
}

#[cfg(target_os = "linux")]
fn systemd_unit_path() -> Result<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .ok_or_else(|| anyhow!("cannot determine ~/.config directory for systemd user unit"))?;
    Ok(base.join("systemd").join("user").join(SYSTEMD_UNIT_NAME))
}

#[cfg(target_os = "macos")]
fn launchd_plist_path() -> Result<PathBuf> {
    let home = std::env::var_os("HOME")
        .ok_or_else(|| anyhow!("cannot determine HOME directory for LaunchAgent"))?;
    Ok(PathBuf::from(home)
        .join("Library")
        .join("LaunchAgents")
        .join(format!("{LAUNCHD_LABEL}.plist")))
}

fn quote_systemd_arg(arg: &str) -> String {
    if arg
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-' | ':' | '='))
    {
        arg.to_string()
    } else {
        format!("\"{}\"", arg.replace('\\', "\\\\").replace('"', "\\\""))
    }
}

fn cmd_serve_install(args: &[String]) -> Result<()> {
    let opts = parse_serve_options(args)?;
    let _ = build_remote_settings(&opts)?;
    let exe = std::env::current_exe().context("resolve current sigpilot executable path")?;
    let exe = std::fs::canonicalize(&exe).unwrap_or(exe);
    let cli_args = serve_args_for_service(&opts);

    #[cfg(target_os = "linux")]
    {
        // Stop any ad-hoc foreground instance before handing off to systemd.
        let _ = stop_existing_server(true)?;
        let unit_path = systemd_unit_path()?;
        if let Some(parent) = unit_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let exec_start = std::iter::once(quote_systemd_arg(&exe.display().to_string()))
            .chain(cli_args.iter().map(|a| quote_systemd_arg(a)))
            .collect::<Vec<_>>()
            .join(" ");
        let unit_body = format!(
            "[Unit]\n\
             Description=SigPilot Remote Logic Analyzer Workbench\n\
             After=network-online.target\n\
             Wants=network-online.target\n\n\
             [Service]\n\
             Type=simple\n\
             ExecStart={exec_start}\n\
             Restart=on-failure\n\
             RestartSec=2\n\n\
             [Install]\n\
             WantedBy=default.target\n"
        );
        std::fs::write(&unit_path, unit_body)?;
        let status = Command::new("systemctl")
            .args(["--user", "daemon-reload"])
            .status()
            .context("failed to execute `systemctl --user daemon-reload`")?;
        if !status.success() {
            bail!("`systemctl --user daemon-reload` exited with {status}");
        }
        let status = Command::new("systemctl")
            .args(["--user", "enable", SYSTEMD_UNIT_NAME])
            .status()
            .context("failed to execute `systemctl --user enable`")?;
        if !status.success() {
            bail!("`systemctl --user enable` exited with {status}");
        }
        let status = Command::new("systemctl")
            .args(["--user", "restart", SYSTEMD_UNIT_NAME])
            .status()
            .context("failed to execute `systemctl --user restart`")?;
        if !status.success() {
            bail!("`systemctl --user restart` exited with {status}");
        }
        println!("Installed and started systemd user service: {}", unit_path.display());
        println!("  Check logs:   journalctl --user -u {SYSTEMD_UNIT_NAME} -f");
        println!("  Check status: sigpilot serve status");
        println!("  Boot without login (optional): loginctl enable-linger \"$USER\"");
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        let _ = stop_existing_server(true)?;
        let plist_path = launchd_plist_path()?;
        if let Some(parent) = plist_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let log_dir = remote_data_dir();
        std::fs::create_dir_all(&log_dir)?;
        let xml_escape = |s: &str| {
            s.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
        };
        let mut program_args = String::new();
        program_args.push_str(&format!(
            "    <string>{}</string>\n",
            xml_escape(&exe.display().to_string())
        ));
        for a in &cli_args {
            program_args.push_str(&format!("    <string>{}</string>\n", xml_escape(a)));
        }
        let plist = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\">\n\
             <dict>\n\
               <key>Label</key><string>{LAUNCHD_LABEL}</string>\n\
               <key>ProgramArguments</key>\n\
               <array>\n\
             {program_args}\
               </array>\n\
               <key>RunAtLoad</key><true/>\n\
               <key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>\n\
               <key>StandardOutPath</key><string>{}</string>\n\
               <key>StandardErrorPath</key><string>{}</string>\n\
             </dict>\n\
             </plist>\n",
            xml_escape(&log_dir.join("serve.stdout.log").display().to_string()),
            xml_escape(&log_dir.join("serve.stderr.log").display().to_string()),
        );
        let _ = Command::new("launchctl")
            .args(["unload", "-w", &plist_path.display().to_string()])
            .status();
        std::fs::write(&plist_path, plist)?;
        let status = Command::new("launchctl")
            .args(["load", "-w", &plist_path.display().to_string()])
            .status()
            .context("failed to execute `launchctl load`")?;
        if !status.success() {
            bail!("`launchctl load` exited with {status}");
        }
        println!("Installed and started macOS LaunchAgent: {}", plist_path.display());
        println!("  Check status: sigpilot serve status");
        Ok(())
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = (exe, cli_args);
        bail!("`sigpilot serve install` is currently supported on Linux (systemd --user) and macOS (launchd); run `sigpilot serve ...` directly on this platform")
    }
}

fn cmd_serve_uninstall(args: &[String]) -> Result<()> {
    if args.iter().any(|a| matches!(a.as_str(), "-h" | "--help")) {
        println!("Usage: sigpilot serve uninstall\n\nStop and remove the installed user service.");
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("systemctl")
            .args(["--user", "disable", "--now", SYSTEMD_UNIT_NAME])
            .status();
        let unit_path = systemd_unit_path()?;
        if unit_path.exists() {
            std::fs::remove_file(&unit_path)?;
            let _ = Command::new("systemctl")
                .args(["--user", "daemon-reload"])
                .status();
            println!("Removed systemd user service: {}", unit_path.display());
        } else {
            println!("No systemd user service installed at {}.", unit_path.display());
        }
        let _ = stop_existing_server(true)?;
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        let plist_path = launchd_plist_path()?;
        if plist_path.exists() {
            let _ = Command::new("launchctl")
                .args(["unload", "-w", &plist_path.display().to_string()])
                .status();
            std::fs::remove_file(&plist_path)?;
            println!("Removed macOS LaunchAgent: {}", plist_path.display());
        } else {
            println!("No macOS LaunchAgent installed at {}.", plist_path.display());
        }
        let _ = stop_existing_server(true)?;
        Ok(())
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = stop_existing_server(true)?;
        println!("Stopped any running sigpilot serve instance.");
        Ok(())
    }
}

fn disk_assets(root: PathBuf) -> Assets {
    Arc::new(move |request_path: &str| {
        let rel = request_path.trim_start_matches('/');
        if rel.is_empty() || rel.contains("..") {
            return None;
        }
        let full = root.join(rel);
        let bytes = std::fs::read(&full).ok()?;
        let mime = match Path::new(rel)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
        {
            "html" => "text/html; charset=utf-8",
            "js" | "mjs" => "application/javascript; charset=utf-8",
            "css" => "text/css; charset=utf-8",
            "svg" => "image/svg+xml",
            "png" => "image/png",
            "ttf" => "font/ttf",
            "woff2" => "font/woff2",
            "json" => "application/json",
            "wasm" => "application/wasm",
            _ => "application/octet-stream",
        };
        Some(Asset {
            bytes,
            mime: mime.to_string(),
        })
    })
}

fn resolve_web_assets(explicit_dir: Option<&Path>) -> Result<(Assets, String)> {
    if let Some(dir) = explicit_dir {
        if !dir.join("web.html").is_file() {
            bail!(
                "--web-dir '{}' does not contain web.html; run `npm run build` first",
                dir.display()
            );
        }
        let label = format!("disk ({})", dir.display());
        return Ok((disk_assets(dir.to_path_buf()), label));
    }
    if let Some(env_dir) = std::env::var_os("SIGPILOT_REMOTE_DIST").filter(|v| !v.is_empty()) {
        let dir = PathBuf::from(env_dir);
        if dir.join("web.html").is_file() {
            let label = format!("disk ({})", dir.display());
            return Ok((disk_assets(dir), label));
        }
    }
    if HAS_EMBEDDED_WEB {
        let assets: Assets = Arc::new(|path: &str| {
            embedded_asset(path).map(|(bytes, mime)| Asset {
                bytes: bytes.to_vec(),
                mime: mime.to_string(),
            })
        });
        return Ok((assets, "embedded".to_string()));
    }
    let mut fallbacks = vec![PathBuf::from("dist")];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            fallbacks.push(parent.join("dist"));
        }
    }
    for dir in fallbacks {
        if dir.join("web.html").is_file() {
            let label = format!("disk ({})", dir.display());
            return Ok((disk_assets(dir), label));
        }
    }
    bail!(
        "no remote web UI assets found (this binary was built without `dist/`); build the frontend (`npm run build`) or pass `--web-dir <dist>`"
    )
}

fn run_serve(opts: ServeOptions) -> Result<()> {
    let settings = build_remote_settings(&opts)?;
    let (assets, asset_source) = resolve_web_assets(opts.web_dir.as_deref())?;

    // Stop any previous `sigpilot serve` before binding the port.
    let _ = stop_existing_server(!opts.no_replace)?;

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("create tokio runtime")?;

    runtime.block_on(async move {
        let work_dir = remote_data_dir();
        std::fs::create_dir_all(&work_dir)?;

        let workbench = Arc::new(WorkbenchService::default());
        let events = Arc::new(Events::default());
        let controller = Arc::new(HardwareController::new(workbench.clone(), events.clone()));

        let detected = controller.devices().unwrap_or_default();
        let origins = settings.origins()?;
        let server = RemoteServer::start(
            workbench,
            controller.clone(),
            events,
            settings.clone(),
            work_dir,
            assets,
        )
        .await
        .map_err(|e| anyhow!("failed to start remote server on port {}: {e}", settings.port))?;

        let status = server.status();
        let state_path = state_file_path();
        let pid = std::process::id();
        let started_at_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let state = ServeStateFile {
            pid,
            port: settings.port,
            urls: origins.clone(),
            share_mode: settings.share_mode,
            can_edit: settings.can_edit,
            can_capture: settings.can_capture,
            version: env!("CARGO_PKG_VERSION").to_string(),
            started_at_unix,
            binary_path: std::env::current_exe()
                .ok()
                .map(|p| p.display().to_string()),
            systemd_unit: running_under_systemd().then(|| SYSTEMD_UNIT_NAME.to_string()),
        };
        write_state_file(&state_path, &state)?;
        let _state_guard = StateFileGuard {
            path: state_path,
            pid,
        };

        eprintln!(
            "SigPilot remote workbench v{} listening on {}:{} (assets: {})",
            env!("CARGO_PKG_VERSION"),
            if settings.listen_on_lan {
                "0.0.0.0"
            } else {
                "127.0.0.1"
            },
            settings.port,
            asset_source,
        );
        for url in &origins {
            eprintln!("  URL: {url}");
        }
        eprintln!(
            "  Mode: {} | edit={} | capture={}",
            match settings.share_mode {
                ShareMode::Public => "public (no access code)",
                ShareMode::Protected => "protected (access code required)",
            },
            settings.can_edit,
            settings.can_capture,
        );
        if let Some(code) = &status.access_code {
            eprintln!("  Access code: {code}");
        }
        eprintln!("  Devices ({}):", detected.len());
        for dev in &detected {
            eprintln!(
                "    - {} [{}] ready={}",
                dev.id, dev.label, dev.ready
            );
        }

        wait_for_shutdown_signal().await;
        eprintln!("Shutting down sigpilot serve...");
        controller.cancel_all();
        server.stop().await;
        Ok(())
    })
}

async fn wait_for_shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        let mut sigterm = signal(SignalKind::terminate()).ok();
        let mut sighup = signal(SignalKind::hangup()).ok();
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = async {
                if let Some(s) = sigterm.as_mut() {
                    s.recv().await;
                } else {
                    std::future::pending::<()>().await;
                }
            } => {}
            _ = async {
                if let Some(s) = sighup.as_mut() {
                    s.recv().await;
                } else {
                    std::future::pending::<()>().await;
                }
            } => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

// ---------------------------------------------------------------------------
// Hardware capture controller (PXLogic / Saleae / Kingst / Demo)
// ---------------------------------------------------------------------------

struct ProtocolTriggerWatchdog {
    stop: Option<mpsc::Sender<()>>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl ProtocolTriggerWatchdog {
    fn start(
        controller: Arc<Mutex<Option<ProtocolTriggerCapture>>>,
        cancel: Arc<AtomicBool>,
    ) -> Result<Self, String> {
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
                if controller
                    .lock()
                    .as_mut()
                    .is_some_and(|trigger| trigger.tick())
                {
                    cancel.store(true, Ordering::Release);
                    break;
                }
            })
            .map_err(|error| format!("Cannot start protocol trigger watchdog: {error}"))?;
        Ok(Self {
            stop: Some(stop),
            worker: Some(worker),
        })
    }
}

impl Drop for ProtocolTriggerWatchdog {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[derive(Clone)]
struct ActiveCapture {
    device_id: String,
    session_id: String,
}

impl ActiveCapture {
    fn uses_hardware(&self) -> bool {
        self.device_id != FakeBackend::DEVICE_ID
    }
}

#[derive(Default)]
struct DeviceInventory {
    devices: Vec<DeviceInfo>,
    capabilities: HashMap<String, HardwareCaptureCapabilities>,
}

#[derive(Debug, Clone, Serialize)]
struct RemoteCaptureSummary {
    metadata: CaptureMetadata,
    bytes: usize,
    protocol_trigger: Option<ProtocolTriggerReport>,
}

struct HardwareController {
    workbench: Arc<WorkbenchService>,
    events: Arc<Events>,
    devices: Arc<DeviceRegistry>,
    cancel: Arc<AtomicBool>,
    active_capture: Arc<Mutex<Option<ActiveCapture>>>,
    inventory: Arc<Mutex<DeviceInventory>>,
}

impl HardwareController {
    fn new(workbench: Arc<WorkbenchService>, events: Arc<Events>) -> Self {
        Self {
            workbench,
            events,
            devices: Arc::new(DeviceRegistry::with_builtin_drivers()),
            cancel: Arc::new(AtomicBool::new(false)),
            active_capture: Arc::new(Mutex::new(None)),
            inventory: Arc::new(Mutex::new(DeviceInventory::default())),
        }
    }

    fn cancel_all(&self) {
        self.cancel.store(true, Ordering::Release);
    }
}

impl CaptureController for HardwareController {
    fn devices(&self) -> Result<Vec<DeviceInfo>, String> {
        let active = self.active_capture.lock();
        let mut inventory = self.inventory.lock();
        if !active.as_ref().is_some_and(ActiveCapture::uses_hardware) {
            let devices = self.devices.list_devices();
            inventory
                .capabilities
                .retain(|id, _| devices.iter().any(|d| d.id == *id && d.ready));
            inventory.devices = devices;
        }
        Ok(inventory.devices.clone())
    }

    fn capabilities(&self, id: &str) -> Result<HardwareCaptureCapabilities, String> {
        let active = self.active_capture.lock();
        let mut inventory = self.inventory.lock();
        if active.as_ref().is_some_and(ActiveCapture::uses_hardware) && id != FakeBackend::DEVICE_ID
        {
            return inventory
                .capabilities
                .get(id)
                .cloned()
                .ok_or_else(|| "Refresh devices after the active capture finishes".to_string());
        }
        let caps = self
            .devices
            .capabilities(id)
            .map_err(|e| format!("device {id} is not currently connected ({e})"))?;
        inventory.capabilities.insert(id.to_string(), caps.clone());
        Ok(caps)
    }

    fn prepare(&self, device_id: String) -> CaptureFuture {
        let active_capture = self.active_capture.clone();
        let devices = self.devices.clone();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
                if let Some(capture) = active_capture.lock().as_ref() {
                    if capture.device_id == device_id {
                        return Ok(serde_json::Value::Null);
                    }
                    return Err("Cannot prepare a device while capture is active".into());
                }
                let mut sink = |event: DiagnosticEvent| {
                    eprintln!("[diag:{}] {}", event.phase, event.message);
                };
                if let Err(err) = devices.prepare(&device_id, &mut sink) {
                    devices.invalidate(&device_id);
                    return Err(err.to_string());
                }
                Ok(serde_json::Value::Null)
            })
            .await
            .map_err(|e| e.to_string())?
        })
    }

    fn pwm(&self, device_id: String, settings: PwmSettings) -> CaptureFuture {
        let active_capture = self.active_capture.clone();
        let devices = self.devices.clone();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || -> Result<serde_json::Value, String> {
                if let Some(active) = active_capture.lock().as_ref() {
                    return Err(format!(
                        "cannot configure PWM0 while session {} is capturing from {}",
                        active.session_id, active.device_id
                    ));
                }
                if device_id == FakeBackend::DEVICE_ID {
                    let (cfg, _) = sigpilot_core::build_pxview_pwm0_register_script(&settings)
                        .map_err(|e| e.to_string())?;
                    return serde_json::to_value(cfg).map_err(|e| e.to_string());
                }
                if sigpilot_core::saleae_logic_pro::owns(&device_id) {
                    return Err("PWM output is not supported for this device".into());
                }
                let mut sink = |event: DiagnosticEvent| {
                    eprintln!("[diag:{}] {}", event.phase, event.message);
                };
                if sigpilot_core::kingst_la2016::owns(&device_id) {
                    let cfg = sigpilot_core::kingst_la2016::configure_pwm(
                        &device_id, &settings, &mut sink,
                    )
                    .map_err(|e| e.to_string())?;
                    return serde_json::to_value(cfg).map_err(|e| e.to_string());
                }
                if let Err(err) = devices.prepare(&device_id, &mut sink) {
                    devices.invalidate(&device_id);
                    return Err(err.to_string());
                }
                let cfg = RusbBackend::default()
                    .configure_pwm0_with_trace(&device_id, &settings, &mut sink)
                    .map_err(|e| e.to_string())?;
                serde_json::to_value(cfg).map_err(|e| e.to_string())
            })
            .await
            .map_err(|e| e.to_string())?
        })
    }

    fn start(
        &self,
        session_id: String,
        settings: CaptureSettings,
        analyzers: Vec<AnalyzerDecodeSettings>,
        protocol_trigger: Option<ProtocolTriggerConfig>,
    ) -> CaptureFuture {
        let workbench = self.workbench.clone();
        let events = self.events.clone();
        let devices = self.devices.clone();
        let cancel = self.cancel.clone();
        let active_capture = self.active_capture.clone();
        Box::pin(async move {
            if let Some(config) = &protocol_trigger {
                validate_protocol_trigger(config, &settings).map_err(|e| e.to_string())?;
            }
            let session = workbench.session(&session_id).map_err(|e| e.to_string())?;
            let graph = session.graph.clone();
            {
                let mut active = active_capture.lock();
                if active.is_some() {
                    return Err("Another capture is already running".into());
                }
                *active = Some(ActiveCapture {
                    device_id: settings.device_id.clone(),
                    session_id: session_id.clone(),
                });
                cancel.store(false, Ordering::Release);
            }

            let demo_analyzers: Vec<DemoAnalyzerSettings> = analyzers
                .into_iter()
                .map(|settings| DemoAnalyzerSettings {
                    backend: DecoderBackendKind::Auto,
                    settings,
                })
                .collect();

            let summary =
                tokio::task::spawn_blocking(move || -> Result<RemoteCaptureSummary, String> {
                    struct CaptureGuard(Arc<Mutex<Option<ActiveCapture>>>);
                    impl Drop for CaptureGuard {
                        fn drop(&mut self) {
                            *self.0.lock() = None;
                        }
                    }
                    let _guard = CaptureGuard(active_capture.clone());

                    let buffer_bytes = settings.buffer_size_mb.saturating_mul(1024 * 1024);
                    let has_protocol_trigger = protocol_trigger.is_some();
                    let protocol_controller =
                        Arc::new(Mutex::new(protocol_trigger.map(ProtocolTriggerCapture::new)));
                    let watchdog = if has_protocol_trigger {
                        Some(
                            ProtocolTriggerWatchdog::start(
                                protocol_controller.clone(),
                                cancel.clone(),
                            )
                            .map_err(|e| e.to_string())?,
                        )
                    } else {
                        None
                    };
                    let buffer_limit = Arc::new(AtomicBool::new(false));
                    let progress_buffer_limit = buffer_limit.clone();
                    let progress_has_sample_limit =
                        !(sigpilot_core::kingst_la2016::owns(&settings.device_id)
                            && matches!(settings.mode, CaptureMode::Stream))
                            && !(sigpilot_core::saleae_logic_pro::owns(&settings.device_id)
                                && matches!(settings.mode, CaptureMode::Stream));

                    let progress_graph = graph.clone();
                    let progress_events = events.clone();
                    let progress_session_id = session_id.clone();
                    let progress_cancel = cancel.clone();
                    let mut last_progress = Instant::now()
                        .checked_sub(Duration::from_secs(1))
                        .unwrap_or_else(Instant::now);
                    let mut progress = |event: CaptureProgress| {
                        if progress_has_sample_limit
                            && event.bytes_expected > 0
                            && event.bytes_read >= event.bytes_expected
                        {
                            progress_buffer_limit.store(true, Ordering::Release);
                        }
                        let usage = progress_graph
                            .capture_memory_usage(buffer_bytes, Some(event.sample_memory_bytes));
                        if usage.total_bytes >= buffer_bytes {
                            progress_buffer_limit.store(true, Ordering::Release);
                            progress_cancel.store(true, Ordering::Release);
                        }
                        if last_progress.elapsed() < Duration::from_millis(200) {
                            return;
                        }
                        last_progress = Instant::now();
                        progress_events.publish(json!({
                            "kind": "capture_progress",
                            "session_id": progress_session_id,
                            "progress": event,
                            "usage": usage,
                        }));
                    };

                    let mut diagnostics = |event: DiagnosticEvent| {
                        eprintln!("[diag:{}] {}", event.phase, event.message);
                    };

                    let graph_error = Arc::new(Mutex::new(None::<String>));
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
                            if let Err(err) = controller.start(metadata) {
                                *started_error.lock() = Some(err);
                                started_cancel.store(true, Ordering::Release);
                                return;
                            }
                        }
                        if let Err(err) = started_graph.begin_capture(metadata.clone()) {
                            *started_error.lock() = Some(err.to_string());
                            started_cancel.store(true, Ordering::Release);
                        }
                    };

                    let samples_graph = graph.clone();
                    let samples_error = graph_error.clone();
                    let samples_events = events.clone();
                    let samples_session_id = session_id.clone();
                    let samples_controller = protocol_controller.clone();
                    let samples_cancel = cancel.clone();
                    let mut last_update = Instant::now()
                        .checked_sub(Duration::from_secs(1))
                        .unwrap_or_else(Instant::now);
                    let mut samples = move |chunk: &[u8]| {
                        if samples_error.lock().is_some() {
                            return;
                        }
                        if !use_packed_graph {
                            if let Err(err) = samples_graph.append_samples(chunk) {
                                *samples_error.lock() = Some(err.to_string());
                                samples_cancel.store(true, Ordering::Release);
                                return;
                            }
                        }
                        if has_protocol_trigger {
                            let mut ctrl = samples_controller.lock();
                            if let Some(ctrl) = ctrl.as_mut() {
                                match ctrl.feed(chunk) {
                                    Ok(Some(trigger)) => {
                                        let _ = samples_graph.set_trigger(trigger);
                                    }
                                    Ok(None) => {}
                                    Err(err) => {
                                        *samples_error.lock() = Some(err);
                                        samples_cancel.store(true, Ordering::Release);
                                        return;
                                    }
                                }
                                if ctrl.should_stop() {
                                    samples_cancel.store(true, Ordering::Release);
                                }
                            }
                        }
                        if last_update.elapsed() < Duration::from_millis(80) {
                            return;
                        }
                        last_update = Instant::now();
                        if let Some(metadata) = samples_graph.metadata() {
                            let bytes = usize::try_from(metadata.sample_count)
                                .unwrap_or(usize::MAX)
                                .saturating_mul(usize::from(metadata.unitsize));
                            samples_events.publish(json!({
                                "kind": "capture_updated",
                                "update": {
                                    "session_id": samples_session_id,
                                    "summary": {
                                        "metadata": metadata,
                                        "bytes": bytes,
                                        "protocol_trigger": null,
                                    }
                                }
                            }));
                        }
                    };

                    let cross_graph = graph.clone();
                    let cross_error = graph_error.clone();
                    let mut cross_lanes = move |enabled_channels: &[u8], chunk: &[u8]| {
                        if cross_error.lock().is_some() {
                            return;
                        }
                        if let Err(err) =
                            cross_graph.append_cross_lanes(enabled_channels, chunk, false)
                        {
                            *cross_error.lock() = Some(err.to_string());
                        }
                    };

                    let trigger_graph = graph.clone();
                    let trigger_error = graph_error.clone();
                    let trigger_events = events.clone();
                    let trigger_session_id = session_id.clone();
                    let mut triggered = move |trigger: &CaptureTriggerMetadata| {
                        if let Err(err) = trigger_graph.set_trigger(trigger.clone()) {
                            *trigger_error.lock() = Some(err.to_string());
                            return;
                        }
                        trigger_events.publish(json!({
                            "kind": "capture_triggered",
                            "session_id": trigger_session_id,
                            "trigger": trigger,
                        }));
                    };

                    let capture = if settings.device_id == FakeBackend::DEVICE_ID {
                        FakeBackend::default().capture_streaming_with_analyzers(
                            &settings,
                            &demo_analyzers,
                            &cancel,
                            &mut progress,
                            &mut started,
                            &mut samples,
                        )
                    } else if sigpilot_core::kingst_la2016::owns(&settings.device_id) {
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
                    } else if sigpilot_core::saleae_logic_pro::owns(&settings.device_id) {
                        sigpilot_core::saleae_logic_pro::capture(
                            &settings.device_id,
                            &settings,
                            &cancel,
                            &mut started,
                            &mut samples,
                            &mut diagnostics,
                            &mut progress,
                        )
                    } else {
                        diagnostics(DiagnosticEvent {
                            phase: "prepare".to_string(),
                            level: DiagnosticLevel::Info,
                            message: "auto prepare before capture".to_string(),
                        });
                        let prep = devices.prepare(&settings.device_id, &mut diagnostics);
                        if prep.is_err() {
                            devices.invalidate(&settings.device_id);
                        }
                        match prep {
                            Ok(()) => RusbBackend::default().capture_with_trace_streaming(
                                &settings,
                                &cancel,
                                &mut progress,
                                &mut diagnostics,
                                &mut started,
                                &mut samples,
                                &mut cross_lanes,
                                &mut triggered,
                            ),
                            Err(err) => Err(err),
                        }
                    };

                    drop(watchdog);
                    let capture = match capture {
                        Err(sigpilot_core::CoreError::Cancelled) => protocol_controller
                            .lock()
                            .as_ref()
                            .and_then(ProtocolTriggerCapture::empty_capture_if_timed_out)
                            .ok_or(sigpilot_core::CoreError::Cancelled),
                        other => other,
                    };
                    let capture = capture.map_err(|e| e.to_string())?;
                    if let Some(err) = graph_error.lock().take() {
                        return Err(err);
                    }
                    let summary = if let Some(ctrl) = protocol_controller.lock().as_mut() {
                        let (metadata, bytes, report) = ctrl
                            .finish(&graph, capture, buffer_limit.load(Ordering::Acquire))
                            .map_err(|e| e.to_string())?;
                        RemoteCaptureSummary {
                            metadata,
                            bytes,
                            protocol_trigger: Some(report),
                        }
                    } else {
                        let summary = RemoteCaptureSummary {
                            metadata: capture.metadata.clone(),
                            bytes: capture.samples.len(),
                            protocol_trigger: None,
                        };
                        graph.finish_capture(capture).map_err(|e| e.to_string())?;
                        summary
                    };
                    Ok(summary)
                })
                .await
                .map_err(|e| e.to_string())??;

            serde_json::to_value(summary).map_err(|e| e.to_string())
        })
    }

    fn cancel(&self, session_id: &str) -> Result<(), String> {
        let active = self.active_capture.lock();
        if !active.as_ref().is_some_and(|a| a.session_id == session_id) {
            return Err("This remote capture is not active; refresh its status".into());
        }
        self.cancel.store(true, Ordering::Release);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_serve_flags_full_and_multi_url() {
        let args: Vec<String> = [
            "--port",
            "10540",
            "--lan",
            "--public",
            "--full",
            "--url",
            "http://10.2.2.180:10540",
            "--url",
            "http://100.126.149.112:10540",
            "--no-replace",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let opts = parse_serve_options(&args).unwrap();
        assert_eq!(opts.port, 10540);
        assert!(opts.lan && opts.public && opts.allow_edit && opts.allow_capture && opts.no_replace);
        let settings = build_remote_settings(&opts).unwrap();
        let origins = settings.origins().unwrap();
        assert!(origins.contains(&"http://10.2.2.180:10540".to_string()));
        assert!(origins.contains(&"http://100.126.149.112:10540".to_string()));
        assert!(origins.contains(&"http://127.0.0.1:10540".to_string()));
        assert_eq!(settings.share_mode, ShareMode::Public);
    }

    #[test]
    fn quote_systemd_arg_escapes_spaces() {
        assert_eq!(quote_systemd_arg("/usr/local/bin/sigpilot"), "/usr/local/bin/sigpilot");
        assert_eq!(
            quote_systemd_arg("/opt/my dir/sigpilot"),
            "\"/opt/my dir/sigpilot\""
        );
    }
}
