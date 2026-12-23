# SigPilot HLA Authoring Guide & Rich Presentation Specification

This guide explains how to author custom Python **High-Level Analyzers (HLAs)** for **SigPilot** — using the native `sigpilot.analyzers` SDK and SigPilot's **Safe Markdown**, **Semantic Severity**, and **Structured Fields** design language.

> **Complete runnable reference sample:** [`examples/hla/rich-markdown-showcase/`](../examples/hla/rich-markdown-showcase/)  
> Attach it on top of any **I2C**, **I3C**, **SPI**, or **UART** analyzer to see every supported feature in action.

---

## 1. Directory Layout & Manifest

Every HLA extension lives in a folder containing `extension.json`, a Python module, and an optional `README.md`:

```text
my-protocol-hla/
├── extension.json
├── HighLevelAnalyzer.py
└── README.md
```

Minimal `extension.json`:

```json
{
  "name": "My Protocol HLA",
  "apiVersion": "1.0.0",
  "author": "Your Name",
  "version": "1.0.0",
  "description": "Decodes custom register and packet traffic.",
  "extensions": {
    "My Protocol": {
      "type": "HighLevelAnalyzer",
      "entryPoint": "HighLevelAnalyzer.MyProtocolHla"
    }
  }
}
```

- `entryPoint` must be `Module.Class` resolving to a `.py` file (or package) inside the extension directory.
- Pure Python standard library only (no third-party `pip` packages or C extensions).

---

## 2. SigPilot Python SDK (`sigpilot.analyzers` & `sigpilot.data`)

For new SigPilot extensions, import directly from **`sigpilot.analyzers`** (and optionally **`sigpilot.data`**):

```python
from sigpilot.analyzers import (
    AnalyzerFrame,
    ChoicesSetting,
    HighLevelAnalyzer,
    NumberSetting,
    Severity,
    StringSetting,
    callout,
    code_block,
    hex_dump,
    markdown_table,
)
```

Built-in SigPilot rich presentation helpers:
- `Severity.INFO` (`"info"`), `Severity.SUCCESS` (`"success"`), `Severity.WARNING` (`"warning"`), `Severity.ERROR` (`"error"`)
- `callout(tone, body)` — builds `> [!NOTE|TIP|WARNING|ERROR|CAUTION]` blocks
- `markdown_table(headers, rows, alignments=None)` — builds aligned GFM pipe tables (`"left" | "center" | "right"`) with automatic `|` escaping
- `code_block(content, language="hex")` — wraps text in fenced code blocks
- `hex_dump(payload, width=8)` — formats bytes into offset + hex + ASCII rows

Supported class-level settings descriptors:
- `StringSetting(label="...")`
- `NumberSetting(min_value=0, max_value=255, label="...")`
- `ChoicesSetting(choices=["Option A", "Option B"], label="...")`

Supported lifecycle conventions:
- Standard `def __init__(self): ...` (settings are populated on `self` before `__init__`)
- Legacy `def __new__(cls, settings, *args, **kwargs): ...`
- `def decode(self, frame: AnalyzerFrame)` returning `None`, a single `AnalyzerFrame`, or a `list[AnalyzerFrame]`.

Output timestamps (`start_time`, `end_time`) must lie on the upstream capture's sample grid — reuse `frame.start_time` / `frame.end_time` from upstream frames directly.

### Cross-Tool Compatibility (`saleae.analyzers`)
SigPilot also maintains a full `saleae.analyzers` / `saleae.data` compatibility namespace sharing the exact same runtime classes. Existing Saleae Logic 2 HLAs load with zero modifications, and if you want one extension file to run in both SigPilot and Saleae Logic 2, wrap the import with `try: from sigpilot.analyzers import ... except ImportError: from saleae.analyzers import ...` (as shown in `examples/hla/rich-markdown-showcase/HighLevelAnalyzer.py`).

---

## 3. SigPilot Rich Presentation Contract

### 3.1 Static Declaration in `result_types`

```python
result_types = {
    "calibration": {
        # Concise single-line label (shown on waveform pill & Data Table)
        "format": "Calibration Commit · Bank #{{data.bank}} · CRC {{data.crc16}}",

        # Semantic severity: Severity.INFO | SUCCESS | WARNING | ERROR
        "severity": Severity.SUCCESS,

        # Safe Markdown template (supports {{type}} and {{data.field}} dot paths)
        "detail_markdown": (
            "### Calibration Commit (NVM)\n"
            "| Axis | Gyro Bias | Accel Offset |\n"
            "| :--- | ---: | ---: |\n"
            "| **X** | `{{data.gx}}` dps | `{{data.ax}}` mg |\n\n"
            "> [!TIP] Active Bank `#{{data.bank}}` verified (`{{data.crc16}}`)"
        ),
    }
}
```

### 3.2 Per-Frame Dynamic Overrides in `frame.data`

When the rich content or severity depends on decoded payload bytes (e.g., variable-length register dumps, dynamic GFM tables, or conditional CRC errors), set internal `_`-prefixed keys in `frame.data`:

| Key in `frame.data` | Purpose |
| --- | --- |
| `_markdown` (or `_detail_markdown`) | Overrides `result_types[type]["detail_markdown"]` for this frame |
| `_severity` | Overrides `result_types[type]["severity"]` (`"info"`, `"success"`, `"warning"`, `"error"`) |
| Any other `_`-prefixed key (e.g. `_seq`) | Kept as internal metadata and **excluded** from the UI's collapsible structured fields grid |
| All non-`_` keys | Automatically displayed in the collapsible **Fields (N)** key-value grid in both pinned cards and the right-hand frame detail panel |

### 3.3 Semantic Severity Behavior

| Value | Meaning | Waveform Pill / Card Color | MultiBubble Merge Priority |
| --- | --- | --- | --- |
| `Severity.ERROR` (`"error"`) | CRC failure, NACK, protocol fault | Red (`--red`) | 4 (highest) |
| `Severity.WARNING` (`"warning"`) | Margin drift, unexpected length, retry | Amber (`--yellow`) | 3 |
| `Severity.SUCCESS` (`"success"`) | Verified commit, ACKed transaction | Green (`--positive`) | 2 |
| `Severity.INFO` (`"info"`) | Configuration, metadata, status event | Blue (`--lightBlue`) | 1 |
| *(omitted)* | Default analyzer track color | Track accent color | 0 |

When multiple HLA frames cluster into a zoomed-out `MultiBubble`, SigPilot automatically propagates the highest-priority severity (`error > warning > success > info`) to the cluster pill so faults stay visible even when zoomed out.

---

## 4. Supported Safe Markdown Subset & Security Boundaries

SigPilot renders Markdown using a dependency-free AST parser directly into React nodes — **raw HTML is never executed** and renders literally as text, and no remote URLs/images are fetched.

| Construct | Syntax |
| --- | --- |
| Headings | `#` through `####` |
| Inline emphasis | `**bold**`, `*italic*`, `~~strikethrough~~`, `` `inline code` `` |
| Fenced code blocks | ```` ```hex ```` ... ```` ``` ```` (or `code_block(hex_dump(data), "hex")`) |
| GFM tables | Pipe tables with `:---` (left), `:---:` (center), `---:` (right) alignments (or `markdown_table(...)`) |
| Lists | Unordered (`- ` / `* `) and ordered (`1. `) |
| Horizontal rule | `---` |
| Blockquote | `> quoted text` |
| Callouts | `> [!NOTE]`, `> [!TIP]`, `> [!WARNING]`, `> [!ERROR]`, `> [!CAUTION]` (or `callout(...)`) |
| Limits | Input truncated safely at 32 KB; max blockquote nesting depth 3 |

### Authoring Tips for Clean Waveform UX
- Keep `format` concise (one scannable line) — SigPilot automatically spills HLA pills into adjacent idle waveform space with an exact physical duration underline bar, while hover / click reveals the full Safe Markdown card.
- Avoid duplicating the exact same raw key-value list inside `_markdown` if those keys are already clean public fields in `frame.data` — users can expand **Fields (N)** whenever needed.

---

## 5. Testing & Debugging Workflow

### Load in SigPilot Desktop
1. Open the **Extensions** panel → **Load Existing Extension...** → choose `extension.json`.
2. Add an upstream **I2C**, **I3C**, **SPI**, or **UART** analyzer, then attach your HLA on top.
3. After editing Python code, click the **Reload** icon on the local extension and re-run decode.

### Test Headlessly with SigPilot CLI
```sh
# Install or update a local HLA by name
sigpilot hla install ./my-protocol-hla --name my-proto

# Verify it appears in the registry
sigpilot hla list --json

# Decode a .sigcap / .sal capture with LLA + HLA
sigpilot decode capture.sigcap \
  --protocol i2c --sda 0 --scl 1 \
  --hla my-proto --limit 20 --json
```

### Validate Against the Reference Showcase
```sh
python3 -I -B native/hla-analyzer-sidecar/tests/test_host.py -v
```

---

## 6. AI Assistant Prompt Template

Copy the prompt below into Claude, Cursor, Codex, or any coding assistant when asking it to generate a custom HLA for your chip or protocol:

```text
Write a SigPilot Python High-Level Analyzer (HLA) extension for <CHIP_OR_PROTOCOL>
running over <I2C / I3C / SPI / UART>.

Requirements:
1. Deliver a folder with `extension.json`, `HighLevelAnalyzer.py`, and `README.md` using pure Python stdlib only.
2. Prefer SigPilot's native SDK:
   `from sigpilot.analyzers import HighLevelAnalyzer, AnalyzerFrame, StringSetting, NumberSetting, ChoicesSetting, Severity, callout, markdown_table, code_block, hex_dump`
   (optionally add a `try/except ImportError` fallback to `saleae.analyzers` if cross-tool compatibility is also desired).
3. Keep `result_types[type]["format"]` concise and single-line for waveform pills (only `{{type}}` and `{{data.field}}` dot paths are allowed).
4. Use SigPilot's rich presentation fields:
   - `result_types[type]["severity"]` or per-frame `data["_severity"]`: `Severity.INFO` / `SUCCESS` / `WARNING` / `ERROR`.
   - `result_types[type]["detail_markdown"]` or per-frame `data["_markdown"]` using Safe Markdown:
     headings (`#`-`####`), `**bold**`, `*italic*`, `~~strike~~`, `` `code` ``, fenced `hex` code blocks, aligned GFM tables, lists, `---`, and callouts (`> [!NOTE]`, `> [!TIP]`, `> [!WARNING]`, `> [!ERROR]`). Do NOT rely on raw HTML.
   - Put human-readable structured fields in `frame.data` (prefix internal keys like `_markdown`, `_severity`, `_seq` with `_` so they stay hidden from the UI's Fields grid).
5. Preserve exact upstream `frame.start_time` / `frame.end_time` on all emitted `AnalyzerFrame`s.
6. Refer to SigPilot's reference implementation at `examples/hla/rich-markdown-showcase/HighLevelAnalyzer.py`.
```
