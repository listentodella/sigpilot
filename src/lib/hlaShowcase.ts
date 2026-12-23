import type { DecodedFrameField, HlaFrameSeverity } from "./api";

export const HLA_SHOWCASE_DIR_PATH = "examples/hla/rich-markdown-showcase";
export const HLA_GUIDE_DOC_PATH = "docs/hla-authoring-guide.md";
export const HLA_SHOWCASE_CLI_INSTALL_CMD =
  "sigpilot hla install examples/hla/rich-markdown-showcase --name rich-showcase";

export interface HlaShowcasePreviewCard {
  id: string;
  frameType: string;
  severity: HlaFrameSeverity;
  pillText: string;
  sourceKind: "template" | "dynamic";
  markdown: string;
  fields: DecodedFrameField[];
}

export const HLA_SHOWCASE_PREVIEW_CARDS: readonly HlaShowcasePreviewCard[] = [
  {
    id: "ok",
    frameType: "bus_ok",
    severity: "success",
    pillText: "Sensor Bus OK · READ 0x6A [1B] 0x05",
    sourceKind: "template",
    markdown: [
      "### Sensor Bus — Verified Transaction",
      "| Field | Value | Notes |",
      "| :--- | :---: | ---: |",
      "| **Bus** | `I2C` | READ |",
      "| **Target** | `0x6A` | `1` B |",
      "| **Checksum** | `0x0004` | ~~Pending~~ **Verified** |",
      "",
      '> [!TIP] Static `severity: "success"` styles both the waveform pill and floating inspection card in semantic green.',
    ].join("\n"),
    fields: [
      { name: "device", value: "Sensor Bus" },
      { name: "bus", value: "I2C" },
      { name: "direction", value: "READ" },
      { name: "address", value: "0x6A" },
      { name: "byte_count", value: "1" },
      { name: "crc16", value: "0x0004" },
      { name: "status", value: "OK" },
    ],
  },
  {
    id: "info",
    frameType: "bus_info",
    severity: "info",
    pillText: "Sensor Bus · WRITE 0x6A [1B] 0x12",
    sourceKind: "template",
    markdown: [
      "### Sensor Bus — Bus Overview",
      "- **Protocol**: `I2C` · **Direction**: `WRITE`",
      "- **Summary**: WRITE 0x6A [1B] 0x12 *(template `detail_markdown`)*",
      "- **Bytes**: `1` · **Checksum**: `0x0011`",
      "",
      "---",
      "",
      "> [!NOTE] Rendered via static `result_types[type]['detail_markdown']` using `{{type}}` and nested `{{data.stats.bytes}}` interpolation.",
    ].join("\n"),
    fields: [
      { name: "device", value: "Sensor Bus" },
      { name: "bus", value: "I2C" },
      { name: "direction", value: "WRITE" },
      { name: "address", value: "0x6A" },
      { name: "byte_count", value: "1" },
      { name: "status", value: "INFO" },
    ],
  },
  {
    id: "warn",
    frameType: "bus_warn",
    severity: "warning",
    pillText: "Sensor Bus WARN · READ 0x6A [4B] 0x01 0x02 0x03 0x04",
    sourceKind: "dynamic",
    markdown: [
      "### Sensor Bus — Burst Length Warning (`4 B`)",
      "",
      "> [!WARNING] Payload reached configured threshold (`>= 4 B`).",
      "",
      "| Offset | Hex | Binary | Dec |",
      "| :--- | :---: | :---: | ---: |",
      "| `+0` | `0x01` | `00000001` | `1` |",
      "| `+1` | `0x02` | `00000010` | `2` |",
      "| `+2` | `0x03` | `00000011` | `3` |",
      "| `+3` | `0x04` | `00000100` | `4` |",
      "",
      "```hex",
      "0000: 01 02 03 04              |....|",
      "```",
    ].join("\n"),
    fields: [
      { name: "device", value: "Sensor Bus" },
      { name: "bus", value: "I2C" },
      { name: "address", value: "0x6A" },
      { name: "byte_count", value: "4" },
      { name: "crc16", value: "0x0009" },
      { name: "status", value: "WARNING" },
    ],
  },
  {
    id: "error",
    frameType: "bus_error",
    severity: "error",
    pillText: "Sensor Bus ERR · WRITE 0x6B [0B]",
    sourceKind: "dynamic",
    markdown: [
      "### Sensor Bus — Transaction Fault (`#4`)",
      "",
      "> [!ERROR] **Target NACK detected** on `I2C` target `0x6B`.",
      "",
      "```hex",
      "(empty)",
      "```",
      "",
      "1. Verify pull-up resistors and bus timing margin.",
      "2. Confirm target power rail and device address.",
      "3. Raw HTML safety check: `<script>alert('blocked')</script>` stays literal text.",
    ].join("\n"),
    fields: [
      { name: "device", value: "Sensor Bus" },
      { name: "bus", value: "I2C" },
      { name: "address", value: "0x6B" },
      { name: "byte_count", value: "0" },
      { name: "status", value: "ERROR" },
    ],
  },
];

export const HLA_SHOWCASE_MANIFEST_JSON = `{
  "name": "SigPilot Rich Markdown Showcase HLA",
  "apiVersion": "1.0.0",
  "author": "SigPilot",
  "version": "1.0.0",
  "description": "SigPilot reference High-Level Analyzer showcasing Safe Markdown, semantic severities (info/success/warning/error), GFM tables, hex dumps, callouts, and structured fields via sigpilot.analyzers (with automatic fallback compatibility for Saleae Logic 2).",
  "extensions": {
    "Rich Markdown Showcase": {
      "type": "HighLevelAnalyzer",
      "entryPoint": "HighLevelAnalyzer.RichMarkdownShowcaseHla"
    }
  }
}`;

export const HLA_SHOWCASE_PYTHON_SNIPPET = `from sigpilot.analyzers import (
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


class RichMarkdownShowcaseHla(HighLevelAnalyzer):
    device_label = StringSetting(label="Device Label (optional)")
    warn_payload_bytes = NumberSetting(min_value=1, max_value=256, label="Warn payload bytes")
    presentation_mode = ChoicesSetting(choices=["Full Showcase", "Compact Summary"])

    result_types = {
        "bus_ok": {
            "format": "{{data.device}} OK · {{data.summary}}",
            "severity": Severity.SUCCESS,
            "detail_markdown": (
                "### {{data.device}} — Verified Transaction\\n"
                "| Field | Value | Notes |\\n"
                "| :--- | :---: | ---: |\\n"
                "| **Bus** | \`{{data.bus}}\` | {{data.direction}} |\\n"
                "| **Target** | \`{{data.address}}\` | \`{{data.byte_count}}\` B |\\n"
                "| **Checksum** | \`{{data.crc16}}\` | ~~Pending~~ **Verified** |\\n\\n"
                "> [!TIP] Static \`severity: \\"success\\"\` colors both the pill and card."
            ),
        },
        "bus_error": {
            "format": "{{data.device}} ERR · {{data.summary}}",
            "severity": Severity.ERROR,
        },
    }

    def decode(self, frame: AnalyzerFrame):
        # Dynamic per-frame overrides via _markdown / _severity (hidden from Fields grid):
        return AnalyzerFrame("bus_error", frame.start_time, frame.end_time, {
            "device": self.device_label or "Demo Bus",
            "bus": "I2C",
            "summary": "NACK @ 0x6B",
            "_severity": Severity.ERROR,
            "_markdown": "\\n\\n".join([
                "### Transaction Fault",
                callout("error", "**Target NACK detected** on \`0x6B\`."),
                markdown_table(["Field", "Value"], [["Target", "\`0x6B\`"], ["Status", "NACK"]], ["left", "right"]),
                code_block(hex_dump(b"\\x6B\\xFF"), "hex"),
            ]),
        })`;

export function buildHlaAiPrompt(locale: string): string {
  const isZh = locale.toLowerCase().startsWith("zh");
  if (isZh) {
    return [
      "请为我的芯片/协议编写一个 SigPilot Python High-Level Analyzer (HLA) 扩展。",
      "",
      "参考仓库内完整全特性样例与规范文档：",
      `- 完整示例目录：\`${HLA_SHOWCASE_DIR_PATH}/\``,
      `- 开发规范文档：\`${HLA_GUIDE_DOC_PATH}\``,
      "",
      "必须遵守以下 SigPilot HLA 开发与展示规范：",
      "1. 目录结构包含 `extension.json`、`HighLevelAnalyzer.py`、`README.md`，仅使用 Python 标准库。",
      "2. 优先从 SigPilot 原生 SDK 导入：`from sigpilot.analyzers import HighLevelAnalyzer, AnalyzerFrame, StringSetting, NumberSetting, ChoicesSetting, Severity, callout, markdown_table, code_block, hex_dump`（如需同时兼容 Saleae Logic 2，可加 `try/except ImportError` 回退至 `saleae.analyzers`）。输出帧直接复用上游帧的 `start_time` / `end_time`。",
      "3. `result_types[type][\"format\"]` 保持简洁单行（供波形胶囊显示，仅允许 `{{type}}` 与 `{{data.field}}` 点路径插值）。",
      "4. 使用 SigPilot 富文本与语义展示规范：",
      '   - 语义级别：`result_types[type]["severity"]` 或单帧 `frame.data["_severity"]`，取值为 `Severity.INFO` / `SUCCESS` / `WARNING` / `ERROR`（即 `"info" | "success" | "warning" | "error"`，同步着色波形胶囊、MultiBubble 聚合最高优先级与详情卡片）。',
      '   - 安全 Markdown：`result_types[type]["detail_markdown"]`（模板）或单帧 `frame.data["_markdown"]`（动态覆盖）。支持 `#`-`####` 标题、`**粗体**`、`*斜体*`、`~~删除线~~`、`` `行内代码` ``、围栏代码块（`code_block(hex_dump(...), "hex")`）、GFM 对齐表格（`markdown_table(...)`）、有序/无序列表、`---`、引用及告警块（`callout("note"|"tip"|"warning"|"error", ...)`）。不要依赖原始 HTML（原始 HTML 会被安全转义为纯文本）。',
      "   - 结构化字段：`frame.data` 中的普通公开字段会自动渲染在可折叠的“结构化字段”网格中；内部控制键（如 `_markdown`、`_severity`、`_seq`）请以 `_` 开头以便自动隐藏。",
      "5. 完成后提供 `sigpilot hla install <目录> --name <名称>` 与 `sigpilot decode ... --hla <名称>` 验证命令。",
    ].join("\n");
  }

  return [
    "Write a SigPilot Python High-Level Analyzer (HLA) extension for my chip/protocol.",
    "",
    "Reference sample & specification in the SigPilot repository:",
    `- Full showcase sample: \`${HLA_SHOWCASE_DIR_PATH}/\``,
    `- Authoring guide: \`${HLA_GUIDE_DOC_PATH}\``,
    "",
    "Requirements:",
    "1. Provide `extension.json`, `HighLevelAnalyzer.py`, and `README.md` using Python stdlib only.",
    "2. Prefer SigPilot's native SDK: `from sigpilot.analyzers import HighLevelAnalyzer, AnalyzerFrame, StringSetting, NumberSetting, ChoicesSetting, Severity, callout, markdown_table, code_block, hex_dump` (optionally wrap with `try / except ImportError` falling back to `saleae.analyzers` if cross-tool compatibility with Saleae Logic 2 is needed). Preserve exact upstream `start_time` / `end_time`.",
    "3. Keep `result_types[type][\"format\"]` concise and single-line for waveform pills (only `{{type}}` and `{{data.field}}` dot paths are supported).",
    "4. Use SigPilot's rich presentation contract:",
    '   - Semantic severity: `result_types[type]["severity"]` or per-frame `frame.data["_severity"]` (`Severity.INFO` / `SUCCESS` / `WARNING` / `ERROR`, i.e. `"info" | "success" | "warning" | "error"`). Colors waveform pills, MultiBubble clusters (`error > warning > success > info`), floating cards, and the detail panel.',
    '   - Safe Markdown: `result_types[type]["detail_markdown"]` or per-frame `frame.data["_markdown"]`. Supported subset: `#`-`####` headings, `**bold**`, `*italic*`, `~~strike~~`, `` `inline code` ``, fenced code blocks (`code_block(hex_dump(...), "hex")`), aligned GFM tables (`markdown_table(...)`), lists, `---`, blockquotes, and callouts (`callout("note"|"tip"|"warning"|"error", ...)`). Do not rely on raw HTML.',
    "   - Structured fields: public keys in `frame.data` appear in the collapsible Fields grid; prefix internal metadata keys (`_markdown`, `_severity`, `_seq`) with `_` to hide them.",
    "5. Include `sigpilot hla install <dir> --name <name>` and `sigpilot decode ... --hla <name>` verification commands.",
  ].join("\n");
}
