"""SigPilot native High-Level Analyzer API and Safe Markdown presentation helpers.

Core classes (`HighLevelAnalyzer`, `AnalyzerFrame`, settings descriptors, and
`GraphTime` / `GraphTimeDelta`) are shared identically with `saleae.analyzers`
so extensions using either namespace run seamlessly in SigPilot.
"""

from saleae.analyzers import (
    AnalyzerFrame,
    ChoicesSetting,
    GraphTime,
    GraphTimeDelta,
    HighLevelAnalyzer,
    NumberSetting,
    Setting,
    StringSetting,
    configured_instance,
    resolve_settings,
    settings_for,
)

__all__ = [
    "AnalyzerFrame",
    "ChoicesSetting",
    "GraphTime",
    "GraphTimeDelta",
    "HighLevelAnalyzer",
    "NumberSetting",
    "Setting",
    "Severity",
    "StringSetting",
    "callout",
    "code_block",
    "configured_instance",
    "hex_dump",
    "markdown_table",
    "resolve_settings",
    "settings_for",
]


class Severity:
    """Semantic severity levels for SigPilot HLA waveform pills and cards."""

    INFO = "info"
    SUCCESS = "success"
    WARNING = "warning"
    ERROR = "error"


_CALLOUT_TONES = {
    "note": "NOTE",
    "tip": "TIP",
    "warning": "WARNING",
    "warn": "WARNING",
    "error": "ERROR",
    "caution": "CAUTION",
}


def callout(tone, body):
    """Build a Safe Markdown callout block (`> [!NOTE|TIP|WARNING|ERROR|CAUTION]`)."""
    key = str(tone or "note").strip().lower()
    marker = _CALLOUT_TONES.get(key)
    if marker is None:
        raise ValueError(f"unsupported callout tone: {tone!r}")
    lines = str(body).splitlines() or [""]
    first = f"> [!{marker}] {lines[0]}".rstrip()
    rest = [f"> {line}".rstrip() for line in lines[1:]]
    return "\n".join([first, *rest])


def _escape_table_cell(value):
    return str(value).replace("\r\n", " ").replace("\n", " ").replace("|", r"\|")


def _alignment_token(align):
    key = str(align or "left").strip().lower()
    if key == "center":
        return ":---:"
    if key == "right":
        return "---:"
    return ":---"


def markdown_table(headers, rows, alignments=None):
    """Build an aligned GFM table for SigPilot Safe Markdown cards."""
    header_list = list(headers)
    if not header_list:
        raise ValueError("markdown_table requires at least one header column")
    col_count = len(header_list)
    align_list = list(alignments) if alignments is not None else ["left"] * col_count
    if len(align_list) < col_count:
        align_list.extend(["left"] * (col_count - len(align_list)))

    header_row = "| " + " | ".join(_escape_table_cell(h) for h in header_list) + " |"
    sep_row = "| " + " | ".join(_alignment_token(align_list[i]) for i in range(col_count)) + " |"
    body_rows = []
    for row in rows:
        cells = list(row)
        if len(cells) < col_count:
            cells.extend([""] * (col_count - len(cells)))
        body_rows.append(
            "| " + " | ".join(_escape_table_cell(cells[i]) for i in range(col_count)) + " |"
        )
    return "\n".join([header_row, sep_row, *body_rows])


def code_block(content, language="hex"):
    """Wrap text in a Safe Markdown fenced code block."""
    lang = str(language or "").strip()
    text = str(content)
    fence = "````" if "```" in text else "```"
    return f"{fence}{lang}\n{text}\n{fence}"


def hex_dump(payload, width=8):
    """Format raw bytes into an offset + hex + ASCII dump."""
    data = bytes(payload) if payload else b""
    if not data:
        return "(empty)"
    step = max(1, int(width))
    hex_width = step * 3 - 1
    lines = []
    for offset in range(0, len(data), step):
        chunk = data[offset : offset + step]
        hex_part = " ".join(f"{byte:02X}" for byte in chunk)
        ascii_part = "".join(chr(byte) if 32 <= byte <= 126 else "." for byte in chunk)
        lines.append(f"{offset:04X}: {hex_part:<{hex_width}}  |{ascii_part}|")
    return "\n".join(lines)
