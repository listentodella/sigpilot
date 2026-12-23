//! Instabox verification fixture. No production debug endpoint or stored secrets.
#[path = "../tests/support/mod.rs"]
mod support;
use sigpilot_remote::{RemoteServer, Settings, ShareMode};
use sigpilot_workbench::presentation::{
    CapturePresentation, PresentationLayout, SetPresentationRequest,
};
use std::{path::PathBuf, sync::atomic::AtomicBool};
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if !std::env::consts::OS.eq("linux") {
        return Err("Use Instabox".into());
    }
    let mut args = std::env::args().skip(1);
    let port = args.next().ok_or("port")?.parse::<u16>()?;
    let directory = PathBuf::from(args.next().ok_or("private directory")?);
    let address: std::net::Ipv4Addr = args.next().unwrap_or_else(|| "127.0.0.1".into()).parse()?;
    if !address.is_loopback() && !address.is_private() {
        return Err("Use a private IPv4 address for the LAN fixture".into());
    }
    let (share_mode, can_edit, can_capture) = match args.next().as_deref() {
        Some("--public-view") => (ShareMode::Public, false, false),
        Some("--public-edit") => (ShareMode::Public, true, false),
        Some("--public-control") => (ShareMode::Public, true, true),
        _ => (ShareMode::Protected, true, true),
    };
    let demo = support::Demo::new();
    let settings = support::Demo::settings();
    demo.record(
        "demo",
        &settings,
        &[support::Demo::uart()],
        &AtomicBool::new(false),
    )?;
    demo.can_fixture()?;
    demo.workbench.set_gui_attached("demo", true)?;
    let snapshot = demo.workbench.gui_snapshot("demo")?;
    let channel_count = usize::from(settings.channel_count);
    demo.workbench.set_presentation(SetPresentationRequest {
        capture: snapshot.context.capture,
        expected_revision: 0.into(),
        value: CapturePresentation {
            name: "Demo capture".into(),
            notes: String::new(),
            layout: PresentationLayout {
                labels: (0..settings.channel_count)
                    .map(|channel| format!("D{channel}"))
                    .collect(),
                order: (0..settings.channel_count).collect(),
                heights: vec![80.0; channel_count],
                hidden: vec![false; channel_count],
                manual: false,
                analog_channels: Vec::new(),
                analog_sample_rate_hz: 0,
            },
        },
    })?;
    demo.workbench
        .session("demo")?
        .graph
        .set_session_view(500.0, 1000.0);
    let server = RemoteServer::start(
        demo.workbench.clone(),
        demo.clone(),
        demo.events.clone(),
        Settings {
            port,
            public_url: format!("http://{address}:{port}"),
            listen_on_lan: !address.is_loopback(),
            share_mode,
            can_edit,
            can_capture,
            ..Default::default()
        },
        directory.clone(),
        support::assets(
            std::env::var_os("SIGPILOT_REMOTE_DIST")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("dist")),
        ),
    )
    .await?;
    // The runner reads this private file; the browser API never exposes the code.
    std::fs::create_dir_all(&directory)?;
    std::fs::write(
        directory.join("setup.json"),
        serde_json::to_vec(&server.status())?,
    )?;
    loop {
        if directory.join("revoke-all").exists() {
            for client in server.status().clients {
                server.revoke(&client.id);
            }
            std::fs::remove_file(directory.join("revoke-all"))?;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}
