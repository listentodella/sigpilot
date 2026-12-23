"""SigPilot Rich Markdown Showcase High-Level Analyzer.

Demonstrates the SigPilot native HLA SDK (`sigpilot.analyzers`) including:
  - Semantic pill & card severities (`Severity.INFO`, `SUCCESS`, `WARNING`, `ERROR`)
  - Safe Markdown helpers (`markdown_table`, `callout`, `code_block`, `hex_dump`)
  - Static `detail_markdown` templates and per-frame dynamic `_markdown` / `_severity`
  - Collapsible structured key-value fields (`frame.data` excluding `_`-prefixed keys)

The `try / except ImportError` guard at the top keeps this exact file runnable
in legacy Saleae Logic 2 environments as well.

Attach this HLA on top of any I2C, I3C, SPI, or UART analyzer.
"""

try:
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
except ImportError:
    from saleae.analyzers import (
        AnalyzerFrame,
        ChoicesSetting,
        HighLevelAnalyzer,
        NumberSetting,
        StringSetting,
    )

    class Severity:
        INFO = "info"
        SUCCESS = "success"
        WARNING = "warning"
        ERROR = "error"

    def callout(tone, body):
        return f"> [!{str(tone).upper()}] {body}"

    def markdown_table(headers, rows, alignments=None):
        sep = ["---"] * len(headers)
        lines = [
            "| " + " | ".join(str(h) for h in headers) + " |",
            "| " + " | ".join(sep) + " |",
        ]
        lines.extend("| " + " | ".join(str(c) for c in row) + " |" for row in rows)
        return "\n".join(lines)

    def code_block(content, language="hex"):
        return f"```{language}\n{content}\n```"

    def hex_dump(payload, width=8):
        data = bytes(payload) if payload else b""
        return " ".join(f"{b:02X}" for b in data) if data else "(empty)"


def _to_bytes(value):
    if isinstance(value, (bytes, bytearray)):
        return bytes(value)
    if isinstance(value, int):
        return bytes([value & 0xFF])
    return b""


def _checksum16(payload):
    acc = 0xFFFF
    for byte in payload:
        acc = (acc + byte) & 0xFFFF
    return f"0x{acc:04X}"


class RichMarkdownShowcaseHla(HighLevelAnalyzer):
    """Reference SigPilot HLA exercising every Safe Markdown & severity feature."""

    # Settings descriptors (all three built-in kinds)
    device_label = StringSetting(label="Device Label (optional)")
    warn_payload_bytes = NumberSetting(
        min_value=1,
        max_value=256,
        label="Warn when payload length >= N bytes",
    )
    presentation_mode = ChoicesSetting(
        choices=["Full Showcase", "Compact Summary"],
        label="Markdown Presentation Mode",
    )

    result_types = {
        "bus_info": {
            "format": "{{data.device}} · {{data.summary}}",
            "severity": Severity.INFO,
            "detail_markdown": (
                "### {{data.device}} — Bus Overview\n"
                "- **Protocol**: `{{data.bus}}` · **Direction**: `{{data.direction}}`\n"
                "- **Summary**: {{data.summary}} *(template `detail_markdown`)*\n"
                "- **Bytes**: `{{data.stats.bytes}}` · **Checksum**: `{{data.crc16}}`\n\n"
                "---\n\n"
                "> [!NOTE] Rendered via static `result_types[type]['detail_markdown']` "
                "using `{{type}}` and nested `{{data.stats.bytes}}` interpolation."
            ),
        },
        "bus_ok": {
            "format": "{{data.device}} OK · {{data.summary}}",
            "severity": Severity.SUCCESS,
            "detail_markdown": (
                "### {{data.device}} — Verified Transaction\n"
                "| Field | Value | Notes |\n"
                "| :--- | :---: | ---: |\n"
                "| **Bus** | `{{data.bus}}` | {{data.direction}} |\n"
                "| **Target** | `{{data.address}}` | `{{data.byte_count}}` B |\n"
                "| **Checksum** | `{{data.crc16}}` | ~~Pending~~ **Verified** |\n\n"
                "> [!TIP] Static `severity: \"success\"` styles both the waveform pill "
                "and floating inspection card in semantic green."
            ),
        },
        "bus_warn": {
            "format": "{{data.device}} WARN · {{data.summary}}",
            "severity": Severity.WARNING,
        },
        "bus_error": {
            "format": "{{data.device}} ERR · {{data.summary}}",
            "severity": Severity.ERROR,
        },
    }

    def __init__(self):
        self._tx_seq = 0
        self._i2c_active = None

    def _device_name(self):
        label = (self.device_label or "").strip()
        return label if label else "Demo Bus"

    def _warn_threshold(self):
        threshold = self.warn_payload_bytes
        return int(threshold) if threshold and threshold > 1 else 4

    def _emit_transaction(self, bus, direction, address, payload, start_time, end_time, nack=False):
        self._tx_seq += 1
        device = self._device_name()
        byte_count = len(payload)
        crc16 = _checksum16(payload)
        preview = " ".join(f"0x{b:02X}" for b in payload[:4])
        if byte_count > 4:
            preview += f" (+{byte_count - 4})"
        summary = f"{direction} {address} [{byte_count}B] {preview}".strip()

        # Public fields appear in SigPilot's collapsible "Fields (N)" grid.
        # Keys prefixed with `_` (`_markdown`, `_severity`, `_seq`) are internal
        # metadata and stay hidden from the field grid.
        base_data = {
            "device": device,
            "bus": bus,
            "direction": direction,
            "address": address,
            "byte_count": byte_count,
            "crc16": crc16,
            "summary": summary,
            "stats": {"bytes": byte_count, "seq": self._tx_seq},
            "_seq": self._tx_seq,
        }

        compact = self.presentation_mode == "Compact Summary"

        # 1) Error path: NACK or sentinel 0xFF payload -> dynamic `_markdown` + `_severity`
        if nack or (byte_count > 0 and payload[0] == 0xFF):
            reason = "Target NACK detected" if nack else "Sentinel 0xFF fault payload"
            base_data["status"] = "ERROR"
            base_data["_severity"] = Severity.ERROR
            if not compact:
                base_data["_markdown"] = "\n\n".join([
                    f"### {device} — Transaction Fault (`#{self._tx_seq}`)",
                    callout("error", f"**{reason}** on `{bus}` target `{address}`."),
                    code_block(hex_dump(payload), "hex"),
                    (
                        "1. Verify pull-up resistors and bus timing margin.\n"
                        "2. Confirm target power rail and device address.\n"
                        "3. Raw HTML safety check: `<script>alert('blocked')</script>` stays literal text."
                    ),
                ])
            return AnalyzerFrame("bus_error", start_time, end_time, base_data)

        # 2) Warning path: payload length meets threshold -> dynamic GFM table + WARNING callout
        if byte_count >= self._warn_threshold():
            base_data["status"] = "WARNING"
            rows = [
                [f"`+{idx}`", f"`0x{b:02X}`", f"`{b:08b}`", f"`{b}`"]
                for idx, b in enumerate(payload[:8])
            ]
            if byte_count > 8:
                rows.append(["`...`", f"*{byte_count - 8} more*", "`—`", "`—`"])
            table = markdown_table(
                ["Offset", "Hex", "Binary", "Dec"],
                rows,
                alignments=["left", "center", "center", "right"],
            )
            if not compact:
                base_data["_markdown"] = "\n\n".join([
                    f"### {device} — Burst Length Warning (`{byte_count} B`)",
                    callout("warning", f"Payload reached configured threshold (`>= {self._warn_threshold()} B`)."),
                    table,
                    code_block(hex_dump(payload), "hex"),
                ])
            return AnalyzerFrame("bus_warn", start_time, end_time, base_data)

        # 3) Rotate between `bus_info` (static NOTE template) and `bus_ok` (static TIP + table template)
        if self._tx_seq % 2 == 1:
            base_data["status"] = "INFO"
            return AnalyzerFrame("bus_info", start_time, end_time, base_data)

        base_data["status"] = "OK"
        return AnalyzerFrame("bus_ok", start_time, end_time, base_data)

    def _decode_i2c(self, frame):
        ftype = frame.type
        if ftype == "start":
            self._i2c_active = {
                "start": frame.start_time,
                "end": frame.end_time,
                "address": "?",
                "direction": "WRITE",
                "payload": bytearray(),
                "nack": False,
            }
            return None

        if ftype == "address":
            if self._i2c_active is None:
                self._i2c_active = {
                    "start": frame.start_time,
                    "end": frame.end_time,
                    "address": "?",
                    "direction": "WRITE",
                    "payload": bytearray(),
                    "nack": False,
                }
            addr_bytes = _to_bytes(frame.data.get("address"))
            if addr_bytes:
                self._i2c_active["address"] = f"0x{addr_bytes[0]:02X}"
            self._i2c_active["direction"] = "READ" if frame.data.get("read") else "WRITE"
            if frame.data.get("ack") is False:
                self._i2c_active["nack"] = True
            self._i2c_active["end"] = frame.end_time
            return None

        if ftype == "data" and self._i2c_active is not None:
            self._i2c_active["payload"].extend(_to_bytes(frame.data.get("data")))
            if frame.data.get("ack") is False:
                self._i2c_active["nack"] = True
            self._i2c_active["end"] = frame.end_time
            return None

        if ftype == "stop" and self._i2c_active is not None:
            tx = self._i2c_active
            self._i2c_active = None
            return self._emit_transaction(
                bus="I2C",
                direction=tx["direction"],
                address=tx["address"],
                payload=bytes(tx["payload"]),
                start_time=tx["start"],
                end_time=frame.end_time,
                nack=tx["nack"],
            )

        return None

    def _decode_spi(self, frame):
        mosi = _to_bytes(frame.data.get("mosi"))
        miso = _to_bytes(frame.data.get("miso"))
        payload = mosi if mosi else miso
        direction = "TX/RX" if (mosi and miso) else ("MOSI" if mosi else "MISO")
        addr = f"0x{payload[0]:02X}" if payload else "SPI"
        return self._emit_transaction(
            bus="SPI",
            direction=direction,
            address=addr,
            payload=payload,
            start_time=frame.start_time,
            end_time=frame.end_time,
            nack=False,
        )

    def decode(self, frame: AnalyzerFrame):
        # I2C / I3C style frames
        if frame.type in ("start", "address", "stop") or (
            frame.type == "data" and self._i2c_active is not None
        ):
            return self._decode_i2c(frame)

        # SPI style frames
        if frame.type == "result" and ("mosi" in frame.data or "miso" in frame.data):
            return self._decode_spi(frame)

        # UART or generic fallback frames
        raw = _to_bytes(frame.data.get("data"))
        if not raw and "value" in frame.data:
            raw = _to_bytes(frame.data.get("value"))
        return self._emit_transaction(
            bus="UART" if frame.type == "data" else frame.type.upper(),
            direction="RX",
            address="CH",
            payload=raw,
            start_time=frame.start_time,
            end_time=frame.end_time,
            nack=bool(frame.data.get("error")),
        )
