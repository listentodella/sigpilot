mod convert_ops;
mod decode_ops;
mod device_ops;
mod hla_ops;
mod measure_ops;
mod parse;
mod serve_ops;
mod skill_ops;
mod udev_ops;

use std::{
    collections::BTreeMap,
    path::PathBuf,
    process::ExitCode,
};

use anyhow::{anyhow, bail, Result};
use sigpilot_core::{
    AnalyzerDecodeSettings, DeviceRegistry, I2cDecodeSettings, NativeDecodeSettings,
    NativeOptionValue, SpiDecodeSettings, UartDecodeSettings, UartParity, UartStopBits,
};

use crate::{
    convert_ops::{convert_capture, OutputFormat},
    decode_ops::{run_decode, DecodeOptions},
    device_ops::{
        execute_capture, execute_pwm, list_all_devices, parse_trigger_spec, CaptureOptions,
        PwmOptions, RequestedMode,
    },
    hla_ops::{install_hla, list_installed_hlas, remove_hla},
    measure_ops::{inspect_file, measure_channel, query_edges},
    parse::{
        format_duration_s, format_hz, parse_channel, parse_channels, parse_duration_ms,
        parse_kv_setting, parse_labels, parse_rate_hz, parse_sample_or_time, parse_volts,
    },
    serve_ops::cmd_serve,
    skill_ops::{install_skill, skill_status, SkillTarget, EMBEDDED_SKILL_MD},
    udev_ops::{install_udev_rules, EMBEDDED_UDEV_RULES},
};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    if raw_args.is_empty() || matches!(raw_args[0].as_str(), "-h" | "--help" | "help") {
        print_root_help();
        return Ok(());
    }
    if matches!(raw_args[0].as_str(), "-V" | "--version") {
        println!("sigpilot {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    let cmd = raw_args[0].as_str();
    let rest = &raw_args[1..];
    match cmd {
        "devices" => cmd_devices(rest),
        "capture" => cmd_capture(rest),
        "pwm" => cmd_pwm(rest),
        "info" => cmd_info(rest),
        "decode" => cmd_decode(rest),
        "measure" => cmd_measure(rest),
        "edges" => cmd_edges(rest),
        "convert" => cmd_convert(rest),
        "hla" => cmd_hla(rest),
        "serve" => cmd_serve(rest),
        "skill" => cmd_skill(rest),
        "udev" => cmd_udev(rest),
        other => bail!("unknown command '{other}'; run `sigpilot --help`"),
    }
}

fn print_root_help() {
    println!(
        "\
sigpilot {} — Headless multi-vendor logic analyzer CLI

USAGE:
  sigpilot <COMMAND> [OPTIONS]

COMMANDS:
  devices   Enumerate attached logic analyzers (Saleae / Kingst / PXLogic / Demo) and capabilities
  capture   Capture digital signals to unified .sigcap (or .sal/.vcd/.sr) with signal health summary
  pwm       Configure hardware PWM output generator (PXLogic PWM0 / Kingst PWM1 & PWM2)
  info      Inspect metadata and per-channel activity of a .sigcap / .sal / .pxl / .pxcap file
  decode    Decode SPI / I2C / I3C / UART via Saleae native LLA and optional Python HLA
  measure   Measure exact pulse widths, duty cycle, and frequency on a channel
  edges     Query exact rising/falling edge timestamps on a channel
  convert   Convert between .sigcap, .sal (Saleae), .vcd, and .sr (sigrok)
  hla       List, install, or remove named Python High-Level Analyzers
  serve     Run or manage the headless remote workbench HTTP server (auto-replaces existing)
  skill     Print or install the embedded Agent skill (Claude Code / Codex / Cursor / Agents)
  udev      Print or install Linux USB udev permission rules (PXLogic / Saleae / Kingst)

GLOBAL OPTIONS:
  --json    Emit structured JSON output (supported by all commands)
  -h, --help
  -V, --version

Run `sigpilot <COMMAND> --help` for command-specific options.",
        env!("CARGO_PKG_VERSION")
    );
}

fn take_value(args: &[String], idx: &mut usize, flag: &str) -> Result<String> {
    *idx += 1;
    args.get(*idx)
        .cloned()
        .ok_or_else(|| anyhow!("option '{flag}' requires a value"))
}

// ---------------------------------------------------------------------------
// devices
// ---------------------------------------------------------------------------

fn cmd_devices(args: &[String]) -> Result<()> {
    let mut json_out = false;
    let mut show_caps = false;
    for arg in args {
        match arg.as_str() {
            "--json" => json_out = true,
            "--caps" | "--capabilities" | "-v" | "--verbose" => show_caps = true,
            "-h" | "--help" => {
                println!(
                    "\
USAGE: sigpilot devices [--caps] [--json]

Enumerate all attached logic analyzers across registered drivers."
                );
                return Ok(());
            }
            other => bail!("unknown option '{other}' for `sigpilot devices`"),
        }
    }

    let registry = DeviceRegistry::with_builtin_drivers();
    let entries = list_all_devices(&registry);
    if json_out {
        println!("{}", serde_json::to_string_pretty(&entries)?);
        return Ok(());
    }

    if entries.is_empty() {
        println!("No devices found.");
        return Ok(());
    }

    for e in &entries {
        let speed = e.device.usb_speed.as_deref().unwrap_or("-");
        let status = if let Some(err) = &e.device.probe_error {
            format!("probe_error: {err}")
        } else if e.device.ready {
            "ready".to_string()
        } else {
            "unprepared".to_string()
        };
        println!(
            "{:<28}  driver={:<10}  speed={:<12}  status={}  label={}",
            e.device.id, e.driver_id, speed, status, e.device.label
        );
        if show_caps {
            if let Some(c) = &e.capabilities {
                let rates = c
                    .sample_rates
                    .iter()
                    .map(|&r| format_hz(r))
                    .collect::<Vec<_>>()
                    .join(", ");
                let thresholds = if c.threshold_volts.is_empty() {
                    "continuous/fixed".to_string()
                } else {
                    c.threshold_volts
                        .iter()
                        .map(|v| format!("{v:.2}V"))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                println!(
                    "    max_ch={} default_ch={} default_rate={} thresholds=[{}]",
                    c.max_channels,
                    c.default_channel_count,
                    format_hz(c.default_sample_rate_hz),
                    thresholds
                );
                println!("    rates=[{rates}]");
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// capture
// ---------------------------------------------------------------------------

fn cmd_capture(args: &[String]) -> Result<()> {
    let mut device: Option<String> = None;
    let mut allow_demo = false;
    let mut sample_rate_hz: Option<u64> = None;
    let mut duration_ms: u64 = 100;
    let mut channels: Option<Vec<u8>> = None;
    let mut mode = RequestedMode::Auto;
    let mut threshold_volts: Option<f64> = None;
    let mut buffer_size_mb: u64 = 64;
    let mut trigger_spec: Option<String> = None;
    let mut trigger_pos: u8 = 50;
    let mut labels = BTreeMap::new();
    let mut name: Option<String> = None;
    let mut notes: Option<String> = None;
    let mut out_path: Option<PathBuf> = None;
    let mut verbose = false;
    let mut json_out = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!(
                    "\
USAGE: sigpilot capture [OPTIONS] --out <FILE.sigcap>

OPTIONS:
  -d, --device <SEL>       Device ID, vendor alias (saleae|kingst|pxlogic|demo), or model/serial substring
      --allow-demo         Fall back to Demo if no physical USB analyzer is attached
  -r, --rate <HZ>          Sample rate (e.g. 50M, 25MHz, 500k; default: device default)
  -t, --duration <TIME>    Capture duration (e.g. 500ms, 2s; default: 100ms)
  -c, --channels <SPEC>    Channels to capture (e.g. 0-3, D0,D1,D2,D3; default: device default)
  -m, --mode <MODE>        Capture mode: auto | buffer | stream (default: auto)
      --threshold <VOLTS>  Logic threshold voltage (e.g. 3.3, 1.8V)
      --buffer-mb <MB>     Maximum memory buffer in MiB (default: 64)
      --trigger <SPEC>     Hardware trigger (PXLogic / Kingst Buffer), e.g. 0:rising or D0:falling,D1:high
      --trigger-pos <PCT>  Pre-trigger capture ratio 0..100% (default: 50)
  -l, --label <CH=NAME>    Channel label mapping (e.g. 0=SCLK,1=MOSI,2=MISO,3=CS; repeatable)
      --name <TEXT>        Session name stored in capture metadata
      --notes <TEXT>       Notes stored in capture metadata
  -o, --out <PATH>         Output file path (default: capture.sigcap; supports .sigcap/.sal/.vcd/.sr/.pxcap)
  -v, --verbose            Print driver/prepare diagnostic events to stderr
      --json               Emit structured JSON summary"
                );
                return Ok(());
            }
            "-d" | "--device" => device = Some(take_value(args, &mut i, "--device")?),
            "--allow-demo" => allow_demo = true,
            "-r" | "--rate" => sample_rate_hz = Some(parse_rate_hz(&take_value(args, &mut i, "--rate")?)?),
            "-t" | "--duration" => {
                duration_ms = parse_duration_ms(&take_value(args, &mut i, "--duration")?)?
            }
            "-c" | "--channels" => {
                channels = Some(parse_channels(&take_value(args, &mut i, "--channels")?)?)
            }
            "-m" | "--mode" => mode = RequestedMode::parse(&take_value(args, &mut i, "--mode")?)?,
            "--threshold" => {
                threshold_volts = Some(parse_volts(&take_value(args, &mut i, "--threshold")?)?)
            }
            "--buffer-mb" => {
                buffer_size_mb = take_value(args, &mut i, "--buffer-mb")?.parse()?;
            }
            "--trigger" => {
                trigger_spec = Some(take_value(args, &mut i, "--trigger")?);
            }
            "--trigger-pos" => {
                trigger_pos = take_value(args, &mut i, "--trigger-pos")?.parse()?;
            }
            "-l" | "--label" | "--labels" => {
                parse_labels(&take_value(args, &mut i, "--label")?, &mut labels)?;
            }
            "--name" => name = Some(take_value(args, &mut i, "--name")?),
            "--notes" => notes = Some(take_value(args, &mut i, "--notes")?),
            "-o" | "--out" => out_path = Some(PathBuf::from(take_value(args, &mut i, "--out")?)),
            "-v" | "--verbose" => verbose = true,
            "--json" => json_out = true,
            other => bail!("unknown option '{other}' for `sigpilot capture`"),
        }
        i += 1;
    }

    let trigger = match trigger_spec {
        Some(spec) => Some(parse_trigger_spec(&spec, trigger_pos)?),
        None => None,
    };

    let opts = CaptureOptions {
        device,
        allow_demo,
        sample_rate_hz,
        duration_ms,
        channels,
        mode,
        threshold_volts,
        buffer_size_mb,
        trigger,
        labels,
        name,
        notes,
        out_path: out_path.unwrap_or_else(|| PathBuf::from("capture.sigcap")),
        verbose,
    };

    let registry = DeviceRegistry::with_builtin_drivers();
    let summary = execute_capture(&registry, &opts)?;

    if json_out {
        println!("{}", serde_json::to_string_pretty(&summary)?);
        return Ok(());
    }

    println!(
        "Captured {} samples ({:.3} ms @ {}) from {} [{}] in {} ms -> {} ({} bytes)",
        summary.sample_count,
        summary.duration_ms,
        format_hz(summary.sample_rate_hz),
        summary.source_device,
        summary.mode,
        summary.elapsed_ms,
        summary.out_path.display(),
        summary.out_bytes,
    );
    if let Some(trig) = &summary.trigger {
        let trig_ms = if summary.sample_rate_hz > 0 {
            trig.sample_index as f64 * 1_000.0 / summary.sample_rate_hz as f64
        } else {
            0.0
        };
        let kind_label = trig
            .kind
            .map(|k| format!("{k:?}"))
            .unwrap_or_else(|| "Trigger".to_string());
        println!(
            "Trigger: D{} ({kind_label}) @ sample {} ({:.6} ms)",
            trig.channel, trig.sample_index, trig_ms
        );
    }
    print_channel_table(&summary.channels);
    for w in &summary.warnings {
        eprintln!("warning: {w}");
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// pwm
// ---------------------------------------------------------------------------

fn cmd_pwm(args: &[String]) -> Result<()> {
    let mut device: Option<String> = None;
    let mut allow_demo = false;
    let mut channel: u8 = 0;
    let mut enabled = true;
    let mut frequency_hz: f64 = 1_000.0;
    let mut duty_percent: f64 = 50.0;
    let mut verbose = false;
    let mut json_out = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!(
                    "\
USAGE: sigpilot pwm [OPTIONS]

Configure hardware PWM generator (PXLogic PWM0 up to 1 MHz; Kingst PWM1/PWM2 up to 20 MHz).

OPTIONS:
  -d, --device <SEL>     Device ID, vendor alias (kingst|pxlogic|demo), or model substring
      --allow-demo       Fall back to Demo if no physical USB analyzer is attached
  -c, --channel <IDX>    PWM output channel index: 0 (PWM0/PWM1, default) or 1 (Kingst PWM2)
  -f, --freq <HZ>        Output frequency (e.g. 1k, 100k, 1M, 20M; default: 1k)
      --duty <PERCENT>   Duty cycle 0..100% (default: 50)
      --off | --disable  Disable the selected PWM output channel
  -v, --verbose          Print driver/prepare diagnostic events to stderr
      --json             Emit structured JSON configuration"
                );
                return Ok(());
            }
            "-d" | "--device" => device = Some(take_value(args, &mut i, "--device")?),
            "--allow-demo" => allow_demo = true,
            "-c" | "--channel" => {
                channel = take_value(args, &mut i, "--channel")?.parse()?;
            }
            "-f" | "--freq" | "--frequency" => {
                frequency_hz = parse_rate_hz(&take_value(args, &mut i, "--freq")?)? as f64;
            }
            "--duty" => {
                duty_percent = take_value(args, &mut i, "--duty")?.parse()?;
            }
            "--off" | "--disable" => enabled = false,
            "--on" | "--enable" => enabled = true,
            "-v" | "--verbose" => verbose = true,
            "--json" => json_out = true,
            other => bail!("unknown option '{other}' for `sigpilot pwm`"),
        }
        i += 1;
    }

    let opts = PwmOptions {
        device,
        allow_demo,
        channel,
        enabled,
        frequency_hz,
        duty_percent,
        verbose,
    };
    let registry = DeviceRegistry::with_builtin_drivers();
    let result = execute_pwm(&registry, &opts)?;

    if json_out {
        println!("{}", serde_json::to_string_pretty(&result)?);
        return Ok(());
    }

    let cfg = &result.configuration;
    if cfg.enabled {
        println!(
            "PWM{} enabled on {} ({}): {:.2} Hz, {:.2}% duty (period={} ticks, high={} ticks)",
            result.channel,
            result.label,
            result.device_id,
            cfg.effective_frequency_hz,
            cfg.effective_duty_percent,
            cfg.period_ticks,
            cfg.high_ticks,
        );
    } else {
        println!(
            "PWM{} disabled on {} ({})",
            result.channel, result.label, result.device_id
        );
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// info
// ---------------------------------------------------------------------------

fn cmd_info(args: &[String]) -> Result<()> {
    let mut input: Option<PathBuf> = None;
    let mut json_out = false;
    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => {
                println!(
                    "\
USAGE: sigpilot info <FILE> [--json]

Inspect metadata and per-channel edge activity of .sigcap, .sal, .pxl, or .pxcap."
                );
                return Ok(());
            }
            "--json" => json_out = true,
            other if other.starts_with('-') => bail!("unknown option '{other}' for `sigpilot info`"),
            path => input = Some(PathBuf::from(path)),
        }
    }
    let input = input.ok_or_else(|| anyhow!("`sigpilot info` requires a capture file path"))?;
    let info = inspect_file(&input)?;
    if json_out {
        println!("{}", serde_json::to_string_pretty(&info)?);
        return Ok(());
    }
    println!("File:        {}", info.path);
    println!("Source:      {}", info.source_device);
    if !info.session_name.is_empty() {
        println!("Session:     {}", info.session_name);
    }
    println!(
        "Sampling:    {} samples @ {} ({:.3} ms)",
        info.sample_count,
        format_hz(info.sample_rate_hz),
        info.duration_ms
    );
    print_channel_table(&info.channels);
    Ok(())
}

fn print_channel_table(channels: &[measure_ops::ChannelHealthSummary]) {
    println!(
        "  {:<4} {:<12} {:>4} {:>10} {:>8} {:>8} {:>8} {:>12}",
        "CH", "LABEL", "INIT", "EDGES", "RISING", "FALLING", "DUTY%", "AVG_RATE"
    );
    for ch in channels {
        println!(
            "  D{:<3} {:<12} {:>4} {:>10} {:>8} {:>8} {:>7.2}% {:>12}",
            ch.channel,
            ch.label,
            if ch.initial_high { "H" } else { "L" },
            ch.transitions,
            ch.rising,
            ch.falling,
            ch.high_duty_percent,
            format_hz(ch.avg_toggle_rate_hz.round() as u64),
        );
    }
}

// ---------------------------------------------------------------------------
// decode
// ---------------------------------------------------------------------------

fn cmd_decode(args: &[String]) -> Result<()> {
    let mut input: Option<PathBuf> = None;
    let mut protocol_str: Option<String> = None;

    // SPI options
    let mut sclk: Option<u8> = None;
    let mut mosi: Option<u8> = None;
    let mut miso: Option<u8> = None;
    let mut cs: Option<u8> = None;
    let mut spi_cpol = false;
    let mut spi_cpha = false;
    let mut spi_bits: u8 = 8;
    let mut spi_msb = true;
    let mut cs_active_low = true;

    // I2C / I3C options
    let mut sda: Option<u8> = None;
    let mut scl: Option<u8> = None;
    let mut scl_glitch_filter_ns: u32 = 0;
    let mut sda_glitch_filter_ns: u32 = 0;

    // UART options
    let mut uart_rx: Option<u8> = None;
    let mut uart_baud: u32 = 115_200;
    let mut uart_bits: u8 = 8;
    let mut uart_parity = UartParity::None;
    let mut uart_stop = UartStopBits::One;
    let mut uart_inverted = false;
    let mut uart_msb = false;

    // HLA options
    let mut hla: Option<String> = None;
    let mut hla_entry: Option<String> = None;
    let mut hla_settings = BTreeMap::new();

    // Output options
    let mut frames_out: Option<PathBuf> = None;
    let mut frame_type_filter: Option<String> = None;
    let mut offset: usize = 0;
    let mut limit: usize = 20;
    let mut json_out = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!(
                    "\
USAGE: sigpilot decode <FILE> --protocol <spi|i2c|i3c|uart> [PROTOCOL_OPTS] [HLA_OPTS] [OUT_OPTS]

PROTOCOL OPTIONS:
  -p, --protocol <NAME>    spi | i2c | i3c | uart

  SPI:
      --sclk <CH>          Clock channel (required)
      --mosi <CH>          MOSI channel (optional)
      --miso <CH>          MISO channel (optional)
      --cs <CH>            Chip-select / enable channel (optional)
      --mode <0|1|2|3>     SPI mode (sets CPOL/CPHA; default: 0)
      --cpol <0|1>         Clock polarity (0=idle low, 1=idle high)
      --cpha <0|1>         Clock phase (0=leading edge, 1=trailing edge)
      --bits <N>           Bits per transfer (default: 8)
      --lsb                LSB-first bit order (default: MSB-first)
      --cs-active-high     Active-high CS (default: active-low)

  I2C / I3C:
      --sda <CH>           SDA channel (required)
      --scl <CH>           SCL channel (required)
      --scl-glitch-ns <N>  I3C SCL glitch filter in ns (0..1000; default: 0)
      --sda-glitch-ns <N>  I3C SDA glitch filter in ns (0..1000; default: 0)

  UART:
      --rx, --channel <CH> RX/TX signal channel (required)
      --baud <RATE>        Baud rate (default: 115200)
      --bits <N>           Data bits (default: 8)
      --parity <P>         none | even | odd (default: none)
      --stop <S>           1 | 1.5 | 2 (default: 1)
      --inverted           Inverted signal polarity
      --msb                MSB-first (default: LSB-first)

HLA OPTIONS:
      --hla <NAME|PATH>    Bundled or installed HLA name (from `sigpilot hla list`) or path to extension dir/extension.json
      --hla-entry <ENTRY>  Explicit Module.Class entry point (auto-picked if extension has one HLA)
      --hla-setting <K=V>  HLA setting override (repeatable)

OUTPUT OPTIONS:
      --out-frames <FILE>  Write all decoded frames as JSONL to file
      --type <FRAME_TYPE>  Filter displayed frames by type
      --offset <N>         Skip first N matching frames in display slice (default: 0)
      --limit <N>          Max frames included in stdout summary (default: 20)
      --json               Emit structured JSON summary"
                );
                return Ok(());
            }
            "-p" | "--protocol" => protocol_str = Some(take_value(args, &mut i, "--protocol")?),
            "--sclk" | "--clk" => sclk = Some(parse_channel(&take_value(args, &mut i, "--sclk")?)?),
            "--mosi" => mosi = Some(parse_channel(&take_value(args, &mut i, "--mosi")?)?),
            "--miso" => miso = Some(parse_channel(&take_value(args, &mut i, "--miso")?)?),
            "--cs" | "--enable" => cs = Some(parse_channel(&take_value(args, &mut i, "--cs")?)?),
            "--mode" => match take_value(args, &mut i, "--mode")?.as_str() {
                "0" => {
                    spi_cpol = false;
                    spi_cpha = false;
                }
                "1" => {
                    spi_cpol = false;
                    spi_cpha = true;
                }
                "2" => {
                    spi_cpol = true;
                    spi_cpha = false;
                }
                "3" => {
                    spi_cpol = true;
                    spi_cpha = true;
                }
                other => bail!("invalid SPI --mode '{other}'; expected 0, 1, 2, or 3"),
            },
            "--cpol" => spi_cpol = take_value(args, &mut i, "--cpol")? != "0",
            "--cpha" => spi_cpha = take_value(args, &mut i, "--cpha")? != "0",
            "--bits" => {
                let b: u8 = take_value(args, &mut i, "--bits")?.parse()?;
                spi_bits = b;
                uart_bits = b;
            }
            "--lsb" => spi_msb = false,
            "--msb" => {
                spi_msb = true;
                uart_msb = true;
            }
            "--cs-active-high" => cs_active_low = false,
            "--sda" => sda = Some(parse_channel(&take_value(args, &mut i, "--sda")?)?),
            "--scl" => scl = Some(parse_channel(&take_value(args, &mut i, "--scl")?)?),
            "--scl-glitch-ns" => {
                scl_glitch_filter_ns = take_value(args, &mut i, "--scl-glitch-ns")?.parse()?;
            }
            "--sda-glitch-ns" => {
                sda_glitch_filter_ns = take_value(args, &mut i, "--sda-glitch-ns")?.parse()?;
            }
            "--rx" | "--channel" => {
                uart_rx = Some(parse_channel(&take_value(args, &mut i, "--rx")?)?)
            }
            "--baud" => uart_baud = take_value(args, &mut i, "--baud")?.parse()?,
            "--parity" => {
                uart_parity = match take_value(args, &mut i, "--parity")?
                    .to_ascii_lowercase()
                    .as_str()
                {
                    "none" | "n" => UartParity::None,
                    "even" | "e" => UartParity::Even,
                    "odd" | "o" => UartParity::Odd,
                    other => bail!("invalid parity '{other}'; expected none, even, or odd"),
                }
            }
            "--stop" => {
                let val: f64 = take_value(args, &mut i, "--stop")?.parse()?;
                uart_stop = UartStopBits::from_f64(val)
                    .ok_or_else(|| anyhow!("invalid stop bits '{val}'; expected 1, 1.5, or 2"))?;
            }
            "--inverted" => uart_inverted = true,
            "--hla" => hla = Some(take_value(args, &mut i, "--hla")?),
            "--hla-entry" => hla_entry = Some(take_value(args, &mut i, "--hla-entry")?),
            "--hla-setting" => {
                let (k, v) = parse_kv_setting(&take_value(args, &mut i, "--hla-setting")?)?;
                hla_settings.insert(k, v);
            }
            "--out-frames" => {
                frames_out = Some(PathBuf::from(take_value(args, &mut i, "--out-frames")?))
            }
            "--type" => frame_type_filter = Some(take_value(args, &mut i, "--type")?),
            "--offset" => offset = take_value(args, &mut i, "--offset")?.parse()?,
            "--limit" => limit = take_value(args, &mut i, "--limit")?.parse()?,
            "--summary" => {}
            "--json" => json_out = true,
            other if other.starts_with('-') => {
                bail!("unknown option '{other}' for `sigpilot decode`")
            }
            path => input = Some(PathBuf::from(path)),
        }
        i += 1;
    }

    let input = input.ok_or_else(|| anyhow!("`sigpilot decode` requires an input capture file"))?;
    let protocol_name = protocol_str
        .ok_or_else(|| anyhow!("`sigpilot decode` requires --protocol spi|i2c|i3c|uart"))?
        .to_ascii_lowercase();

    let protocol = match protocol_name.as_str() {
        "spi" => {
            let clock_channel = sclk.ok_or_else(|| anyhow!("SPI decode requires --sclk <CH>"))?;
            if mosi.is_none() && miso.is_none() {
                bail!("SPI decode requires at least one of --mosi or --miso");
            }
            AnalyzerDecodeSettings::Spi(SpiDecodeSettings {
                mosi_channel: mosi,
                miso_channel: miso,
                clock_channel,
                enable_channel: cs,
                enable_active_low: cs_active_low,
                clock_polarity: spi_cpol,
                clock_phase: spi_cpha,
                bits_per_transfer: spi_bits,
                msb_first: spi_msb,
            })
        }
        "i2c" => AnalyzerDecodeSettings::I2c(I2cDecodeSettings {
            sda_channel: sda.ok_or_else(|| anyhow!("I2C decode requires --sda <CH>"))?,
            scl_channel: scl.ok_or_else(|| anyhow!("I2C decode requires --scl <CH>"))?,
        }),
        "i3c" => {
            let sda_ch = sda.ok_or_else(|| anyhow!("I3C decode requires --sda <CH>"))?;
            let scl_ch = scl.ok_or_else(|| anyhow!("I3C decode requires --scl <CH>"))?;
            if sda_ch == scl_ch {
                bail!("I3C SDA and SCL cannot use the same channel (D{sda_ch})");
            }
            let mut channels = BTreeMap::new();
            channels.insert("SDA".to_string(), Some(sda_ch));
            channels.insert("SCL".to_string(), Some(scl_ch));
            let mut options = BTreeMap::new();
            options.insert(
                "SCL glitch filter (ns)".to_string(),
                NativeOptionValue::Integer(scl_glitch_filter_ns as i64),
            );
            options.insert(
                "SDA glitch filter (ns)".to_string(),
                NativeOptionValue::Integer(sda_glitch_filter_ns as i64),
            );
            AnalyzerDecodeSettings::Native(NativeDecodeSettings {
                decoder_id: "i3c".to_string(),
                protocol_name: "I3C".to_string(),
                channels,
                options,
                primary_channel: sda_ch,
            })
        }
        "uart" => AnalyzerDecodeSettings::Uart(UartDecodeSettings {
            channel: uart_rx.ok_or_else(|| anyhow!("UART decode requires --rx <CH>"))?,
            baud_rate: uart_baud,
            inverted: uart_inverted,
            data_bits: uart_bits,
            stop_bits: uart_stop,
            parity: uart_parity,
            msb_first: uart_msb,
        }),
        other => bail!("unsupported protocol '{other}'; expected spi, i2c, i3c, or uart"),
    };

    let summary = run_decode(&DecodeOptions {
        input,
        protocol,
        protocol_name,
        hla,
        hla_entry,
        hla_settings,
        frames_out,
        frame_type_filter,
        offset,
        limit,
    })?;

    if json_out {
        println!("{}", serde_json::to_string_pretty(&summary)?);
        return Ok(());
    }

    println!(
        "Decoded {} ({:.3} ms @ {}): protocol={} lla_frames={} output_frames={} errors={}",
        summary.input.display(),
        summary.duration_ms,
        format_hz(summary.sample_rate_hz),
        summary.protocol,
        summary.lla_frame_count,
        summary.total_frames,
        summary.error_count,
    );
    if let Some(ep) = &summary.hla_entry_point {
        println!("HLA:         {ep}");
    }
    if let Some(burst) = &summary.burst_stats {
        println!(
            "Bursts:      {} clusters, mean period={:.3} ms ({:.2} Hz), range=[{:.3}, {:.3}] ms",
            burst.cluster_count,
            burst.mean_period_ms.unwrap_or(0.0),
            burst.mean_freq_hz.unwrap_or(0.0),
            burst.min_period_ms.unwrap_or(0.0),
            burst.max_period_ms.unwrap_or(0.0),
        );
    }
    if !summary.by_type.is_empty() {
        let counts = summary
            .by_type
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(", ");
        println!("Frame types: {counts}");
    }
    if let Some(path) = &summary.frames_out {
        println!("Frames JSONL: {}", path.display());
    }
    for hint in &summary.hints {
        println!("Hint:        {hint}");
    }
    if !summary.frames.is_empty() {
        println!(
            "\nShowing {} of {} frame(s) (offset={}):",
            summary.frames.len(),
            summary.filtered_frames,
            summary.offset
        );
        for f in &summary.frames {
            let text = f.text.as_deref().unwrap_or("");
            println!(
                "  #{:<5} {:>10.6}s..{:>10.6}s  [{:<12}] {}",
                f.index, f.start_s, f.end_s, f.frame_type, text
            );
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// measure & edges
// ---------------------------------------------------------------------------

fn cmd_measure(args: &[String]) -> Result<()> {
    let mut input: Option<PathBuf> = None;
    let mut channel: Option<u8> = None;
    let mut from_raw: Option<String> = None;
    let mut to_raw: Option<String> = None;
    let mut json_out = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!(
                    "\
USAGE: sigpilot measure <FILE> --channel <CH> [--from <TIME|SAMPLE>] [--to <TIME|SAMPLE>] [--json]"
                );
                return Ok(());
            }
            "-c" | "--channel" => {
                channel = Some(parse_channel(&take_value(args, &mut i, "--channel")?)?)
            }
            "--from" => from_raw = Some(take_value(args, &mut i, "--from")?),
            "--to" => to_raw = Some(take_value(args, &mut i, "--to")?),
            "--json" => json_out = true,
            other if other.starts_with('-') => {
                bail!("unknown option '{other}' for `sigpilot measure`")
            }
            path => input = Some(PathBuf::from(path)),
        }
        i += 1;
    }

    let input = input.ok_or_else(|| anyhow!("`sigpilot measure` requires an input file"))?;
    let channel = channel.ok_or_else(|| anyhow!("`sigpilot measure` requires --channel <CH>"))?;
    let rate = inspect_file(&input)?.sample_rate_hz;
    let start = from_raw
        .as_deref()
        .map(|v| parse_sample_or_time(v, rate))
        .transpose()?;
    let end = to_raw
        .as_deref()
        .map(|v| parse_sample_or_time(v, rate))
        .transpose()?;

    let out = measure_channel(&input, channel, start, end)?;
    if json_out {
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(());
    }

    println!(
        "Channel D{} ({}) [{}, {}) ({}):",
        out.channel,
        out.label,
        out.start_sample,
        out.end_sample,
        format_duration_s(out.duration_s),
    );
    println!(
        "  Edges:      rising={} falling={} (high_pulses={}, low_pulses={})",
        out.rising_edges, out.falling_edges, out.complete_high_pulses, out.complete_low_pulses
    );
    println!("  Duty:       {:.3}% high", out.high_duty_percent);
    if let (Some(min_p), Some(max_p)) = (out.min_pulse_s, out.max_pulse_s) {
        println!(
            "  Pulse:      min={} max={}",
            format_duration_s(min_p),
            format_duration_s(max_p)
        );
    }
    if let (Some(med_p), Some(med_f)) = (out.median_period_s, out.median_freq_hz) {
        println!(
            "  Median clk: {} (period={})",
            format_hz(med_f.round() as u64),
            format_duration_s(med_p)
        );
    }
    if let (Some(avg_p), Some(avg_f)) = (out.active_period_avg_s, out.active_freq_avg_hz) {
        println!(
            "  Mean rate:  {} (period={})",
            format_hz(avg_f.round() as u64),
            format_duration_s(avg_p)
        );
    }
    Ok(())
}

fn cmd_edges(args: &[String]) -> Result<()> {
    let mut input: Option<PathBuf> = None;
    let mut channel: Option<u8> = None;
    let mut from_raw: Option<String> = None;
    let mut to_raw: Option<String> = None;
    let mut direction: Option<String> = None;
    let mut limit: usize = 50;
    let mut json_out = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!(
                    "\
USAGE: sigpilot edges <FILE> --channel <CH> [--direction rising|falling|both] [--from <T>] [--to <T>] [--limit N] [--json]"
                );
                return Ok(());
            }
            "-c" | "--channel" => {
                channel = Some(parse_channel(&take_value(args, &mut i, "--channel")?)?)
            }
            "--from" => from_raw = Some(take_value(args, &mut i, "--from")?),
            "--to" => to_raw = Some(take_value(args, &mut i, "--to")?),
            "--direction" => direction = Some(take_value(args, &mut i, "--direction")?),
            "--limit" => limit = take_value(args, &mut i, "--limit")?.parse()?,
            "--json" => json_out = true,
            other if other.starts_with('-') => {
                bail!("unknown option '{other}' for `sigpilot edges`")
            }
            path => input = Some(PathBuf::from(path)),
        }
        i += 1;
    }

    let input = input.ok_or_else(|| anyhow!("`sigpilot edges` requires an input file"))?;
    let channel = channel.ok_or_else(|| anyhow!("`sigpilot edges` requires --channel <CH>"))?;
    let rate = inspect_file(&input)?.sample_rate_hz;
    let start = from_raw
        .as_deref()
        .map(|v| parse_sample_or_time(v, rate))
        .transpose()?;
    let end = to_raw
        .as_deref()
        .map(|v| parse_sample_or_time(v, rate))
        .transpose()?;

    let out = query_edges(&input, channel, start, end, direction.as_deref(), limit)?;
    if json_out {
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(());
    }

    println!(
        "Channel D{} ({}): showing {} of {} matching edge(s)",
        out.channel, out.label, out.returned, out.total_matching_edges
    );
    for e in &out.edges {
        let dt = e
            .delta_prev_s
            .map(format_duration_s)
            .unwrap_or_else(|| "-".to_string());
        println!(
            "  #{:<4} sample={:<12} t={:>11.6}s  dt={:<12} {}",
            e.index, e.sample, e.time_s, dt, e.direction
        );
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// convert
// ---------------------------------------------------------------------------

fn cmd_convert(args: &[String]) -> Result<()> {
    let mut positional = Vec::new();
    let mut format_override: Option<OutputFormat> = None;
    let mut json_out = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                println!(
                    "\
USAGE: sigpilot convert <INPUT> <OUTPUT> [--to sigcap|sal|vcd|sr] [--json]

Reads .sigcap, .sal, .pxl, or .pxcap and writes .sigcap, .sal (Saleae Logic 2), .vcd, or .sr (sigrok)."
                );
                return Ok(());
            }
            "--to" | "-f" | "--format" => {
                format_override = Some(OutputFormat::parse(&take_value(args, &mut i, "--to")?)?);
            }
            "--json" => json_out = true,
            other if other.starts_with('-') => {
                bail!("unknown option '{other}' for `sigpilot convert`")
            }
            p => positional.push(PathBuf::from(p)),
        }
        i += 1;
    }

    if positional.len() != 2 {
        bail!("`sigpilot convert` requires <INPUT> and <OUTPUT> paths");
    }
    let result = convert_capture(&positional[0], &positional[1], format_override)?;
    if json_out {
        println!("{}", serde_json::to_string_pretty(&result)?);
        return Ok(());
    }
    println!(
        "Converted {} -> {} ({:?}, {} transitions, {} bytes)",
        result.input.display(),
        result.output.display(),
        result.format,
        result.total_transitions,
        result.output_bytes
    );
    Ok(())
}

// ---------------------------------------------------------------------------
// hla
// ---------------------------------------------------------------------------

fn cmd_hla(args: &[String]) -> Result<()> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        println!(
            "\
USAGE:
  sigpilot hla list [--json]
  sigpilot hla install <EXTENSION_DIR|extension.json> [--name <ALIAS>] [--json]
  sigpilot hla remove <ALIAS> [--json]"
        );
        return Ok(());
    }

    let sub = args[0].as_str();
    let rest = &args[1..];
    match sub {
        "list" | "ls" => {
            let json_out = rest.iter().any(|a| a == "--json");
            let items = list_installed_hlas();
            if json_out {
                println!("{}", serde_json::to_string_pretty(&items)?);
                return Ok(());
            }
            if items.is_empty() {
                println!("No installed HLAs. Use `sigpilot hla install <dir> --name <alias>`.");
                return Ok(());
            }
            for h in items {
                let entries = h
                    .entries
                    .iter()
                    .map(|e| format!("{} ({})", e.entry_point, e.title))
                    .collect::<Vec<_>>()
                    .join(", ");
                println!(
                    "  {:<16}  {} {}  entries=[{}]",
                    h.name,
                    h.extension_name,
                    h.version.as_deref().unwrap_or(""),
                    entries
                );
            }
            Ok(())
        }
        "install" => {
            let mut src: Option<PathBuf> = None;
            let mut alias: Option<String> = None;
            let mut json_out = false;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "--name" | "-n" => alias = Some(take_value(rest, &mut i, "--name")?),
                    "--json" => json_out = true,
                    other if other.starts_with('-') => {
                        bail!("unknown option '{other}' for `sigpilot hla install`")
                    }
                    p => src = Some(PathBuf::from(p)),
                }
                i += 1;
            }
            let src = src.ok_or_else(|| anyhow!("`sigpilot hla install` requires a path"))?;
            let installed = install_hla(&src, alias.as_deref())?;
            if json_out {
                println!("{}", serde_json::to_string_pretty(&installed)?);
            } else {
                println!(
                    "Installed HLA '{}' ({}) -> {}",
                    installed.name,
                    installed.extension_name,
                    installed.manifest_path.display()
                );
            }
            Ok(())
        }
        "remove" | "rm" => {
            let mut alias: Option<String> = None;
            let mut json_out = false;
            for a in rest {
                match a.as_str() {
                    "--json" => json_out = true,
                    other if other.starts_with('-') => {
                        bail!("unknown option '{other}' for `sigpilot hla remove`")
                    }
                    v => alias = Some(v.to_string()),
                }
            }
            let alias = alias.ok_or_else(|| anyhow!("`sigpilot hla remove` requires an alias"))?;
            let removed = remove_hla(&alias)?;
            if json_out {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "removed": alias,
                        "path": removed,
                    }))?
                );
            } else {
                println!("Removed HLA '{alias}' ({})", removed.display());
            }
            Ok(())
        }
        other => bail!("unknown `sigpilot hla` subcommand '{other}'; expected list, install, or remove"),
    }
}

// ---------------------------------------------------------------------------
// skill
// ---------------------------------------------------------------------------

fn cmd_skill(args: &[String]) -> Result<()> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        println!(
            "\
USAGE:
  sigpilot skill print
  sigpilot skill status [--json]
  sigpilot skill install [--target <auto|all|claude|codex|cursor|agents|DIR>] [--force] [--json]

Manage the version-matched AI Agent skill embedded inside this sigpilot binary."
        );
        return Ok(());
    }

    let sub = args[0].as_str();
    let rest = &args[1..];
    match sub {
        "print" | "show" => {
            print!("{EMBEDDED_SKILL_MD}");
            Ok(())
        }
        "status" => {
            let mut json_out = false;
            for a in rest {
                match a.as_str() {
                    "--json" => json_out = true,
                    "-h" | "--help" => {
                        println!("USAGE: sigpilot skill status [--json]");
                        return Ok(());
                    }
                    other => bail!("unknown option '{other}' for `sigpilot skill status`"),
                }
            }
            let report = skill_status()?;
            if json_out {
                println!("{}", serde_json::to_string_pretty(&report)?);
                return Ok(());
            }
            println!("Skill {} (CLI v{}):", report.skill_name, report.cli_version);
            for e in &report.entries {
                let state = if e.installed {
                    if e.is_symlink {
                        "linked"
                    } else if e.matches_embedded {
                        "installed (current)"
                    } else {
                        "installed (outdated/custom)"
                    }
                } else if e.base_exists {
                    "not installed (agent detected)"
                } else {
                    "not installed"
                };
                println!(
                    "  {:<8}  {:<28}  {}",
                    e.agent,
                    state,
                    e.skill_file.display()
                );
            }
            Ok(())
        }
        "install" => {
            let mut targets = Vec::new();
            let mut force = false;
            let mut json_out = false;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "-h" | "--help" => {
                        println!(
                            "\
USAGE: sigpilot skill install [--target <auto|all|claude|codex|cursor|agents|DIR>] [--force] [--json]

OPTIONS:
  -t, --target <SPEC>  Target agent or custom skills directory (repeatable; default: auto)
      --force          Replace existing symlinks when installing
      --json           Emit structured JSON output"
                        );
                        return Ok(());
                    }
                    "-t" | "--target" => {
                        let raw = take_value(rest, &mut i, "--target")?;
                        for part in raw.split(',').filter(|s| !s.trim().is_empty()) {
                            targets.push(SkillTarget::parse(part));
                        }
                    }
                    "--force" => force = true,
                    "--json" => json_out = true,
                    other => bail!("unknown option '{other}' for `sigpilot skill install`"),
                }
                i += 1;
            }
            let report = install_skill(&targets, force)?;
            if json_out {
                println!("{}", serde_json::to_string_pretty(&report)?);
                return Ok(());
            }
            for e in &report.entries {
                if let Some(note) = &e.note {
                    println!(
                        "  [{:<15}] {:<8} {} ({})",
                        e.status,
                        e.agent,
                        e.skill_file.display(),
                        note
                    );
                } else {
                    println!(
                        "  [{:<15}] {:<8} {}",
                        e.status,
                        e.agent,
                        e.skill_file.display()
                    );
                }
            }
            Ok(())
        }
        other => bail!(
            "unknown `sigpilot skill` subcommand '{other}'; expected print, status, or install"
        ),
    }
}

// ---------------------------------------------------------------------------
// udev
// ---------------------------------------------------------------------------

fn cmd_udev(args: &[String]) -> Result<()> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        println!(
            "\
USAGE:
  sigpilot udev print
  sigpilot udev install [--path <FILE>] [--no-reload] [--json]

Manage Linux USB udev permission rules for PXLogic, Saleae, and Kingst analyzers.
Typically run with sudo: `sudo sigpilot udev install`."
        );
        return Ok(());
    }

    let sub = args[0].as_str();
    let rest = &args[1..];
    match sub {
        "print" | "show" => {
            print!("{EMBEDDED_UDEV_RULES}");
            Ok(())
        }
        "install" => {
            let mut path: Option<PathBuf> = None;
            let mut skip_reload = false;
            let mut json_out = false;
            let mut i = 0;
            while i < rest.len() {
                match rest[i].as_str() {
                    "-h" | "--help" => {
                        println!(
                            "\
USAGE: sigpilot udev install [--path <FILE>] [--no-reload] [--json]

OPTIONS:
      --path <FILE>  Write rules to a custom path (default: /etc/udev/rules.d/70-sigpilot-usb.rules)
      --no-reload    Skip `udevadm control --reload-rules` and `udevadm trigger`
      --json         Emit structured JSON output"
                        );
                        return Ok(());
                    }
                    "--path" => path = Some(PathBuf::from(take_value(rest, &mut i, "--path")?)),
                    "--no-reload" => skip_reload = true,
                    "--json" => json_out = true,
                    other => bail!("unknown option '{other}' for `sigpilot udev install`"),
                }
                i += 1;
            }
            let report = install_udev_rules(path.as_deref(), skip_reload)?;
            if json_out {
                println!("{}", serde_json::to_string_pretty(&report)?);
                return Ok(());
            }
            println!("Installed Linux USB udev rules -> {}", report.path.display());
            if report.reloaded {
                println!("Reloaded udev rules (udevadm control --reload-rules).");
            }
            if report.triggered {
                println!("Triggered USB udev change events (attached analyzers are ready).");
            }
            for note in &report.notes {
                println!("Note: {note}");
            }
            Ok(())
        }
        other => bail!("unknown `sigpilot udev` subcommand '{other}'; expected print or install"),
    }
}
