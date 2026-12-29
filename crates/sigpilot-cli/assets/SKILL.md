---
name: sigpilot-cli
description: Drive multi-vendor logic analyzers (Saleae / Kingst / PXLogic / Demo) headlessly with `sigpilot` for automated signal capture (`.sigcap`), SPI/I2C/I3C/UART protocol decoding, Python HLA decoding, pulse/frequency/edge measurement, and `.sigcap` <-> `.sal`/`.vcd`/`.sr` conversion without launching a desktop GUI. Triggers - sigpilot, logic analyzer, 逻辑分析仪, 抓波形, 抓包, Saleae, Kingst, PXLogic, sigcap, sal, SPI decode, I2C decode, I3C decode, UART decode, HLA, protocol analysis, timing measurement.
---

# SigPilot Headless Logic Analyzer CLI

`sigpilot` is a standalone, headless multi-vendor logic analyzer CLI. Firmware, FPGA bitstreams, Saleae native LLA sidecars, Python HLA runtime, bundled and user-installed HLAs are resolved automatically from the CLI bundle directory or `~/.local/share/sigpilot/` (overridable via `SIGPILOT_HOME`). No desktop GUI or SigPilot source checkout is required.

## Standard Autonomous Workflow

### 1. Discover Attached Hardware & Capabilities
```sh
sigpilot devices --caps --json
```
- Lists attached analyzers (`saleae`, `kingst`, `pxlogic`, `demo`), channel limits, valid sample rates, and logic threshold voltages.
- When exactly 1 physical device is attached, `sigpilot capture` selects it automatically. With multiple devices, pass `--device <id|vendor|model>`. For offline dry-runs, pass `--device demo`.

### 2. Capture to Unified `.sigcap` and Verify Signal Health
```sh
sigpilot capture \
  --rate 50M --duration 500ms --channels 0-3 --threshold 3.3 \
  --label 0=SCLK,1=MOSI,2=MISO,3=CS \
  --out /tmp/capture.sigcap --json
```
- **Sample rate rule of thumb**: at least 4x–6x the target bus clock (e.g. >= 50 MHz for 8 MHz SPI).
- **Inspect `channels` and `warnings` first**:
  - `transitions == 0` on an expected active line: check probe wiring, common GND, or threshold voltage (1.8 V vs 3.3 V).
  - Unexpected random toggling on idle pins: check floating inputs / ground connection.
- `.sigcap` is a lossless sparse edge-transition archive shared across all supported analyzer brands.

### 3. Protocol Decoding (Saleae Native LLA + Optional Python HLA)
```sh
# SPI + bundled QMI8660 HLA
sigpilot decode /tmp/capture.sigcap \
  --protocol spi --sclk 0 --mosi 1 --miso 2 --cs 3 --mode 0 \
  --hla qmi8660 \
  --out-frames /tmp/frames.jsonl --limit 20 --json

# I2C
sigpilot decode /tmp/capture.sigcap --protocol i2c --sda 0 --scl 1 --json

# I3C (optional glitch filters in ns)
sigpilot decode /tmp/capture.sigcap --protocol i3c --sda 0 --scl 1 --scl-glitch-ns 0 --sda-glitch-ns 0 --json

# UART
sigpilot decode /tmp/capture.sigcap --protocol uart --rx 0 --baud 115200 --json
```
- Output is compact by default (`total_frames`, `by_type`, `error_count`, `burst_stats`, `top_patterns`, and the first `limit` frames) to stay context-friendly.
- For deep numeric analysis (ODR jitter, dropped packets, sensor math), export all frames with `--out-frames /tmp/frames.jsonl` and process with Python or `jq`.
- `decode`, `info`, `measure`, and `edges` accept `.sigcap`, `.sal`, `.sr`, `.vcd`, `.pxl`, and `.pxcap` directly.

### 4. Exact Timing, Frequency & Edge Queries
```sh
sigpilot info /tmp/capture.sigcap --json
sigpilot measure /tmp/capture.sigcap --channel 0 --json
sigpilot edges /tmp/capture.sigcap --channel 3 --direction falling --limit 30 --json
```
- `--from` and `--to` accept time values (`10ms`, `500us`, `1.2s`) or sample indices (`500000`).

### 5. HLA Management & Lossless Format Conversion
The bundled `imu-registers` extension supports I2C and SPI for BMI323, ICM-42688-P, ICM-45608, LSM6DSV, QMI8660, QMI8658, QMA6100P and QMA6101T. Use `--hla QMI8658` or another model name directly. The first six support I3C SDR. For IBI, exclude QMI8658BJ. If a trace starts after address assignment, set the known 7-bit address with `--hla-setting i3c_address=0x28`. User-installed entries take precedence. Check paths with `sigpilot hla list --json`.

```sh
# Manage local Saleae-compatible Python HLA extensions
sigpilot hla list --json
sigpilot hla install /path/to/extension-dir --name my-hla
sigpilot hla remove my-hla

# Pure-Rust format conversion
sigpilot convert /tmp/capture.sigcap /tmp/capture.sal   # Export for Saleae Logic 2
sigpilot convert /tmp/capture.sigcap /tmp/capture.vcd   # Export for GTKWave
sigpilot convert /tmp/capture.sigcap /tmp/capture.sr    # Export for PulseView / sigrok
sigpilot convert /tmp/external.sal   /tmp/imported.sigcap
```

### 6. Authoring Custom SigPilot HLAs (Native SDK, Safe Markdown & Severity)
When writing a custom Python HLA for a chip or protocol, prefer SigPilot's native SDK (`from sigpilot.analyzers import HighLevelAnalyzer, AnalyzerFrame, StringSetting, NumberSetting, ChoicesSetting, Severity, callout, markdown_table, code_block, hex_dump`, pure stdlib only; `saleae.analyzers` remains supported for cross-tool compatibility) and use SigPilot's rich presentation fields:
- `result_types[type]["format"]`: concise single-line summary (`{{type}}` and `{{data.field}}` dot paths only).
- `result_types[type]["severity"]` or per-frame `frame.data["_severity"]`: `Severity.INFO` / `SUCCESS` / `WARNING` / `ERROR` (colors waveform pills, MultiBubble clusters by `error > warning > success > info`, floating cards, and detail panel).
- `result_types[type]["detail_markdown"]` or per-frame `frame.data["_markdown"]`: Safe Markdown rendered without executing raw HTML — supports `#`-`####` headings, `**bold**`, `*italic*`, `~~strike~~`, `` `code` ``, fenced `hex` code blocks, aligned GFM tables, lists, `---`, and callouts (`> [!NOTE]`, `> [!TIP]`, `> [!WARNING]`, `> [!ERROR]`).
- Non-`_` keys in `frame.data` automatically populate the UI's collapsible structured fields grid; `_`-prefixed keys (`_markdown`, `_severity`, etc.) stay hidden.
- Full runnable showcase & authoring spec: `examples/hla/rich-markdown-showcase/` and `docs/hla-authoring-guide.md`.

### 7. Headless Remote Workbench Server (`sigpilot serve`)
```sh
# Start over LAN + Tailscale on port 10532 (re-running automatically stops the previous instance)
sigpilot serve --lan --public --full
sigpilot serve status --json
sigpilot serve stop

# Install or remove persistent user service (Linux systemd --user / macOS launchd)
sigpilot serve install --lan --public --full
sigpilot serve uninstall
```
- Standalone CLI releases embed the remote web UI (`dist/`) directly in the binary; pass `--web-dir <dir>` to override during development.
- Without `--public`, `sigpilot serve` requires a generated access code printed at startup.

## Operational Notes
- **USB permissions (Linux)**: `.deb`/`.rpm` packages and `install-sigpilot-cli.sh` install `/lib/udev/rules.d/70-sigpilot-usb.rules` (or `/etc/udev/rules.d/70-sigpilot-usb.rules`) automatically. On manual installs, run `sudo sigpilot udev install` (covers PXLogic `1a86:5237` & `16c0:05dc`, Saleae `21a9:*` & `0925:3881`, Kingst `77a1:*`).
- **Saleae cold start**: the first capture after USB plug-in uploads FX3 firmware and FPGA bitstream (~2–3 s); subsequent captures reuse the loaded FPGA (~25 ms overhead).
- **I3C glitch filter**: if `sigpilot decode --protocol i3c` reports narrow-glitch framing/parity errors (common on high-bandwidth probes or flying wires), check the emitted `hints` and retry with `--scl-glitch-ns 10` (or `20`).
- **Keep `.sigcap` paths**: report the saved `.sigcap` (or converted `.sal`/`.vcd`) path whenever anomalies are found so the user can open and visually verify the waveform in SigPilot or Saleae Logic 2.
