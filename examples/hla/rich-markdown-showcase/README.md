# SigPilot Rich Markdown Showcase HLA

A complete, zero-dependency reference **SigPilot High-Level Analyzer (HLA)** demonstrating the native `sigpilot.analyzers` SDK and every rich presentation feature (with automatic fallback compatibility for legacy Saleae Logic 2 extensions).

## Features Demonstrated

| Feature | How It Is Used in `HighLevelAnalyzer.py` |
| --- | --- |
| **SigPilot Native SDK** | `from sigpilot.analyzers import HighLevelAnalyzer, AnalyzerFrame, Severity, callout, markdown_table, code_block, hex_dump` |
| **Settings Descriptors** | `StringSetting`, `NumberSetting`, `ChoicesSetting` |
| **Static Markdown Templates** | `result_types["bus_info"]["detail_markdown"]` and `result_types["bus_ok"]["detail_markdown"]` with `{{type}}` and nested `{{data.stats.bytes}}` |
| **Dynamic Per-Frame Markdown** | `frame.data["_markdown"]` built with `markdown_table()`, `callout()`, `code_block()`, and `hex_dump()` |
| **Semantic Severity** | Static `Severity.INFO` / `SUCCESS` / `WARNING` / `ERROR` and dynamic `frame.data["_severity"]` |
| **Safe Markdown Subset** | Headings, bold/italic/strikethrough, inline code, fenced `hex` blocks, aligned GFM tables, lists, `---`, callouts (`[!NOTE]`, `[!TIP]`, `[!WARNING]`, `[!ERROR]`), and literal raw HTML escaping |
| **Structured Fields** | Public `frame.data` keys shown in the collapsible grid; `_`-prefixed keys (`_markdown`, `_severity`, `_seq`) hidden automatically |

## Quick Start

### SigPilot Desktop
1. Open the **Extensions** sidebar and choose **Load Existing Extension...**.
2. Select `examples/hla/rich-markdown-showcase/extension.json`.
3. Add an upstream **I2C**, **I3C**, **SPI**, or **UART** analyzer, then add **Rich Markdown Showcase** on top of it.
4. Hover or click any HLA pill on the waveform (or inspect the right-hand frame detail panel) to see the Safe Markdown card, semantic colors, and collapsible structured fields.

### SigPilot CLI
```sh
sigpilot hla install examples/hla/rich-markdown-showcase --name rich-showcase
sigpilot decode capture.sigcap --protocol i2c --sda 0 --scl 1 --hla rich-showcase --json
```

### Cross-Tool Compatibility
The optional `try / except ImportError` guard falls back to `saleae.analyzers` outside SigPilot, and optional keys (`detail_markdown`, `severity`, `_markdown`, `_severity`) are safely ignored by Saleae Logic 2.
