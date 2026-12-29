"""I3C Basic SDR on SigPilot's Saleae Native FrameV2 stream."""

from saleae.analyzers import AnalyzerFrame, ChoicesSetting
from imu_ibi import Interrupts

I3C_RESULTS = {
    k: {"format": "{{data.summary}}"}
    for k in (
        "i3c_ccc",
        "i3c_daa",
        "i3c_hdr",
        "ibi",
        "i3c_fault",
        "i3c_register",
        "i3c_sample",
        "i3c_fifo",
    )
}
# I3C Basic reserves the broadcast address and its single-bit neighbours.
VALID = tuple(a for a in range(8, 0x7E) if bin(a ^ 0x7E).count("1") != 1)
STATIC = {
    "BMI323": (0x68, 0x69),
    "ICM-42688-P": (0x68, 0x69),
    "ICM-45608": (0x68, 0x69),
    "QMI8660": (0x6A, 0x6B),
    "QMI8658": (0x6A, 0x6B),
    "LSM6DSV": (0x6A, 0x6B),
}
IDENTITY = {
    "BMI323": (0, 0x43),
    "ICM-42688-P": (0x75, 0x47),
    "ICM-45608": (0x72, 0x81),
    "QMI8660": (2, 6),
    "QMI8658": (0, 5),
    "LSM6DSV": (0x0F, 0x70),
}
COMMANDS = {
    0: "ENEC",
    1: "DISEC",
    6: "RSTDAA",
    7: "ENTDAA",
    0x29: "SETAASA",
    0x80: "ENEC",
    0x81: "DISEC",
    0x86: "RSTDAA",
    0x87: "SETDASA",
    0x88: "SETNEWDA",
    0x8D: "GETPID",
    0x8E: "GETBCR",
    0x8F: "GETDCR",
    0x90: "GETSTATUS",
}


def pid_model(pid):
    if pid in ("077010430000", "077010431000"):
        return "BMI323"
    if pid in ("02080070120B", "02080070920B"):
        return "LSM6DSV"
    if pid == "086E00051000":
        return "QMI8658"
    if pid.startswith("086E06"):
        return "QMI8660"
    return None


def byte(value):
    if isinstance(value, (bytes, bytearray, tuple, list)) and len(value) == 1:
        value = value[0]
    return int(value) if isinstance(value, int) and 0 <= value <= 255 else None


def hexdump(values):
    return " ".join("%02X" % x for x in values)


def is_reset(sensor, rows):
    for row in rows:
        if row.get("partial"):
            continue
        reg = row["page"], row["address"]
        v = row["value"]
        if sensor == "QMI8660" and reg == ("UI", 0x7B) and v == 0x98:
            return True
        if sensor == "QMI8658" and reg == ("UI", 0x60) and v == 0xB0:
            return True
        if sensor == "BMI323" and reg == ("UI", 0x7E) and v == 0xDEAF:
            return True
        if sensor == "ICM-42688-P" and reg == ("BANK0", 0x11) and v & 1:
            return True
        if sensor == "ICM-45608" and reg == ("BANK0", 0x7F) and v & 2:
            return True
        if sensor == "LSM6DSV" and ((reg == ("UI", 0x12) and v & 1) or (reg == ("UI", 1) and v & 4)):
            return True
    return False


class Target:
    def __init__(self, sensor, binding=None):
        self.binding = binding
        self.pointer = None
        self.device = None
        self.irq = Interrupts(sensor)
        self.pid = self.bcr = self.dcr = self.enint = None
        self.foreign = False


class Segment:
    def __init__(self, frame):
        d = frame.data
        self.start = frame.start_time
        self.kind = frame.type.lower()
        self.address = byte(d.get("address"))
        self.ack = d.get("ack") is True
        self.read = bool(d.get("read"))
        self.values = []
        self.errors = []
        self.tbits = []
        self.ended = False
        self.daa = False
        self.name = ""
        if d.get("desynchronised") or self.address is None or self.address > 127:
            self.errors.append("无效地址帧")

    def append(self, kind, d):
        if kind == "error":
            self.errors.append("SDR 帧不完整")
            return
        value = byte(d.get("ccc" if kind == "ccc" else "data"))
        if value is None or d.get("desynchronised"):
            self.errors.append("字节缺失或未同步")
            return
        if d.get("parity_ok") is False:
            self.errors.append("SDR 奇校验错误")
        if kind == "entdaa":
            self.daa = True
            if d.get("payload_index", len(self.values)) != len(self.values):
                self.errors.append("ENTDAA 字节序号异常")
        if kind == "ibi_payload" and d.get("ibi_payload_index", len(self.values)) != len(self.values):
            self.errors.append("IBI 载荷序号异常")
        if kind == "ccc":
            self.name = d.get("name", "")
        if "ack_rising" in d:
            self.tbits.append(int(not d["ack_rising"]))
            if self.read and self.address != 0x7E and self.ended:
                self.errors.append("EOD 后存在额外数据")
            self.ended = d["ack_rising"] or d.get("ack_falling", False)
        self.values.append(value)


class I3cBus:
    def __init__(self, owner):
        self.owner = owner
        self.sensor = owner.i3c_sensor
        choice = str(owner.i3c_address)
        self.initial_pin = int(choice, 16) if choice.startswith("0x") else None
        self.pin = self.initial_pin
        self.any = choice == "Any"
        self.targets = {}
        self.retired = set()
        self.segment = self.direct = None
        self.in_daa = self.blocked = False
        self.count = 0
        self.broadcast_enint = None
        self.hdr = None

    def target(self, addr):
        if addr not in self.targets:
            how = "manual" if addr == self.pin or self.any else None
            self.targets[addr] = Target(self.sensor, how)
            self.targets[addr].enint = self.broadcast_enint
        return self.targets[addr]

    def selected(self, addr, state):
        return (
            addr in VALID
            and addr not in self.retired
            and not state.foreign
            and (self.pin is None or self.pin == addr)
            and bool(state.binding)
        )

    def emit(self, kind, segment, end, result):
        addr = segment.address
        result.update(bus="I3C", sensor=self.sensor, i3c_address=addr)
        result.setdefault("raw", hexdump(segment.values))
        result.setdefault("_severity", "info")
        if addr in self.targets:
            state = self.targets[addr]
            result["binding"] = state.binding or "unverified"
            if state.pid:
                result.setdefault("pid", state.pid)
        result.setdefault("_markdown", "### " + result["summary"] + "\n\n" + self.sensor + " · I3C SDR")
        if result.get("configured_sources"):
            result["_markdown"] += "\n\n已启用的候选来源 · " + ", ".join(result["configured_sources"])
        if result.get("issues") and kind in ("ibi", "i3c_fault"):
            result["_markdown"] += "\n\n> [!WARNING] " + " · ".join(result["issues"])
        return AnalyzerFrame(kind, segment.start, end, result)

    def fault(self, s, end, reason):
        return self.emit(
            "i3c_fault", s, end, dict(summary="I3C · " + reason, issues=[reason], _severity="error")
        )

    def bind_pid(self, state, values):
        state.pid = bytes(values[:6]).hex().upper()
        model = pid_model(state.pid)
        if model is not None:
            state.foreign = model != self.sensor
            state.binding = "PID" if not state.foreign else None
        return model

    def assignment(self, s, end, addr, parity, ack):
        self.segment = None
        if (
            len(s.values) != 8
            or s.errors
            or not s.ack
            or not ack
            or addr not in VALID
            or (bin(addr).count("1") + int(parity)) % 2 != 1
        ):
            return self.fault(s, end, "ENTDAA 载荷、地址奇校验或应答异常")
        if addr in self.targets and (
            self.targets[addr].pid or self.targets[addr].binding not in (None, "manual")
        ):
            return self.fault(s, end, "ENTDAA 地址冲突")
        self.retired.discard(addr)
        self.targets.pop(addr, None)
        state = self.target(addr)
        model = self.bind_pid(state, s.values)
        state.bcr, state.dcr = s.values[6:]
        result = dict(
            ccc=7,
            command="ENTDAA",
            assigned_address=addr,
            pid=state.pid,
            bcr=state.bcr,
            dcr=state.dcr,
            pid_model=model or "unknown",
            binding=state.binding or "unverified",
            summary="ENTDAA %s → 0x%02X · PID %s" % (model or "?", addr, state.pid),
        )
        return self.emit("i3c_daa", s, end, result)

    def retire(self, addr):
        self.targets.pop(addr, None)
        self.retired.add(addr)

    def command(self, s, end, code, values, direct):
        addr = s.address
        name = COMMANDS.get(code, s.name or "CCC")
        out = dict(ccc=code, command=name, direct=direct, payload=values, ack=s.ack)
        text = "%s %s" % (name, "0x%02X" % addr if direct else "broadcast")
        state = self.target(addr) if direct else None
        if direct and (s.read != (code in (0x8D, 0x8E, 0x8F, 0x90))) and code in COMMANDS:
            return self.fault(s, end, name + " 方向错误")
        if code in (0x87, 0x88):
            if len(values) != 1 or values[0] >> 1 not in VALID:
                return self.fault(s, end, name + " 动态地址无效")
            dest = values[0] >> 1
            if (
                dest != addr
                and dest in self.targets
                and (self.targets[dest].pid or self.targets[dest].binding not in (None, "manual"))
            ):
                return self.fault(s, end, name + " 地址冲突")
            if code == 0x87:
                state = Target(self.sensor, "SETDASA" if addr in STATIC[self.sensor] else None)
                state.enint = self.broadcast_enint
            if self.pin == addr and code == 0x88:
                self.pin = dest
            if dest == self.pin or self.any:
                state.binding = "manual"
            self.retire(addr)
            self.retired.discard(dest)
            self.targets[dest] = state
            out["assigned_address"] = dest
            text += " → 0x%02X" % dest
        elif code in (0, 1, 0x80, 0x81):
            if len(values) != 1:
                return self.fault(s, end, name + " 事件掩码无效")
            out["event_mask"] = values[0]
            if values[0] & 1:
                enabled = not bool(code & 1)
                if not direct:
                    self.broadcast_enint = enabled
                for target in [state] if direct else self.targets.values():
                    target.enint = enabled
                out["enint"] = enabled
                text += " · IBI " + ("ON" if enabled else "OFF")
        elif code in (0x06, 0x86):
            if values:
                return self.fault(s, end, "RSTDAA 长度异常")
            for a in [addr] if direct else list(self.targets):
                self.retire(a)
            if not direct:
                self.pin = self.initial_pin
                self.broadcast_enint = None
        elif code == 0x29:
            for a in STATIC[self.sensor]:
                self.retired.discard(a)
                self.target(a).binding = name
        elif code == 7:
            if values:
                self.blocked = True
                return self.fault(s, end, "ENTDAA 命令长度错误")
            self.in_daa = True
        elif code in (0x8D, 0x8E, 0x8F):
            if len(values) != (6 if code == 0x8D else 1):
                return self.fault(s, end, name + " 返回长度异常")
            if code == 0x8D:
                out["pid_model"] = self.bind_pid(state, values) or "unknown"
            elif code == 0x8E:
                state.bcr = out["bcr"] = values[0]
            else:
                state.dcr = out["dcr"] = values[0]
        out["summary"] = text + (" · " + hexdump(values) if values else "")
        return self.emit("i3c_ccc", s, end, out)

    def private(self, s, end):
        addr = s.address
        if addr not in VALID or addr in self.retired or (self.pin is not None and addr != self.pin):
            return None
        state = self.target(addr)
        if state.foreign:
            return None
        if not s.read:
            if not s.values:
                return None
            state.pointer = s.values[0]
            if len(s.values) == 1:
                return None
        data = s.values if s.read else s.values[1:]
        reg = state.pointer
        if not self.selected(addr, state):
            # A PID absent from the manuals (especially TDK) must not select a
            # random target on a multidrop bus. Wait for an actual ID read.
            who, expected = IDENTITY[self.sensor]
            offset = 2 if self.sensor == "BMI323" else 0
            if not (s.read and reg == who and len(data) > offset and data[offset] == expected):
                state.pointer = None
                return None
            state.binding = "WHO_AM_I"
        if reg is None or not data:
            return self.fault(s, end, "私有传输缺少寄存器指针或数据")
        kind, out, rows = self.owner.i3c_transfer(state, addr, reg, s.read, data)
        if out.get("id_match") is False and state.binding == "SETDASA":
            # Static addresses are shared across families.
            state.foreign = True
        if s.tbits:
            out["last_t_bit"] = s.tbits[-1]
        if not s.read and is_reset(self.sensor, rows):
            state.irq = Interrupts(self.sensor)
            state.pointer = None
            if self.sensor.startswith("QMI"):
                state.device = None
        state.irq.observe(rows, s.read, out)
        out["summary"] = "I3C @0x%02X " % addr + out["summary"]
        return self.emit("i3c_" + kind, s, end, out)

    def finish(self, s, end, stop):
        addr = s.address
        if s.errors:
            if addr in self.targets:
                self.targets[addr].irq.pending = None
                self.targets[addr].pointer = None
            if addr == 0x7E:
                self.blocked = True
            return self.fault(s, end, " · ".join(dict.fromkeys(s.errors)))
        if self.blocked:
            return None
        if s.kind == "hot_join":
            return self.emit(
                "i3c_ccc", s, end, dict(summary="Hot-Join " + ("ACK" if s.ack else "NACK"), ack=s.ack)
            )
        if s.kind == "ibi" and str(self.owner.plain_start_read) != "Private read":
            state = self.target(addr)
            if not self.selected(addr, state):
                if state.foreign or self.pin is not None or addr in self.retired or addr not in VALID:
                    return None
                # Preserve the raw candidate without applying this sensor's MDB rules.
                out = dict(
                    summary="IBI? @0x%02X · 未绑定地址" % addr,
                    accepted=s.ack,
                    ibi_candidate=True,
                    payload=s.values,
                    _severity="warning",
                )
            else:
                self.count += 1
                out = state.irq.request(self.count, s.ack, s.values, state.enint, state.bcr)
                out["summary"] = "@0x%02X " % addr + out["summary"]
            return self.emit("ibi", s, end, out)
        if not s.ack:
            if addr == 0x7E and s.read and self.in_daa:
                return None  # normal end of enumeration
            if addr in self.targets:
                self.targets[addr].pointer = None
            if addr == 0x7E:
                self.blocked = True
            return self.fault(s, end, "地址 0x%02X NACK" % addr)
        if addr == 0x7E:
            self.direct = None
            if s.read:
                return self.fault(s, end, "ENTDAA 缺少完整分配结果")
            if not s.values:
                return None  # optional arbitrable header before a private write/read
            code = s.values[0]
            if code & 0x80:
                if stop:
                    return self.fault(s, end, "直接 CCC 缺少目标")
                self.direct = code
                self.direct_name = s.name
                return None
            return self.command(s, end, code, s.values[1:], False)
        if self.in_daa:
            return self.fault(s, end, "ENTDAA 收到意外地址")
        if self.direct is not None:
            s.name = self.direct_name
            return self.command(s, end, self.direct, s.values, True)
        return self.private(s, end)

    def repeated_daa(self, s, frame):
        # Native v1.0.13 only names the first DAA response. Subsequent
        # 64 + 8 + 1 clock responses become 8 (byte + T) frames and one bit.
        # No guessed bits: require all 73 clocks, then verify parity and ACK.
        bits = "".join(format(v, "08b") + str(t) for v, t in zip(s.values, s.tbits))
        s.values = list(int(bits[:64], 2).to_bytes(8, "big"))
        address = int(bits[64:71], 2)
        return self.assignment(
            s, frame.end_time, address, int(bits[71]), byte(frame.data["partial"]) == 0
        )

    def hdr_frame(self, frame):
        # Preserve native word boundaries and the observed CRC symbol. The
        # sensor manuals do not define a mapping from DDR commands to registers.
        kind, d = frame.type, frame.data
        if kind == "hdr_preamble" and self.segment:
            s, self.segment = self.segment, None
            return self.finish(s, frame.start_time, False)
        if kind == "hdr_cmd":
            word = int(d["data"])
            self.hdr = (
                frame.start_time,
                dict(
                    bus="I3C",
                    sensor=self.sensor,
                    mode="HDR-DDR",
                    command_word=word,
                    read=bool(word & 0x8000),
                    command=(word >> 8) & 127,
                    i3c_address=(word >> 1) & 127,
                    words=[],
                    parity=[byte(d["parity"])],
                ),
            )
        elif kind == "hdr_data" and self.hdr:
            self.hdr[1]["words"].append(int(d["data"]))
            self.hdr[1]["parity"].append(byte(d["parity"]))
        elif kind in ("hdr_crc", "hdr_exit", "hdr_restart", "target_reset") and self.hdr:
            (start, out), self.hdr = self.hdr, None
            addr = out["i3c_address"]
            if (
                (self.pin is not None and self.pin != addr)
                or addr in self.retired
                or (addr in self.targets and self.targets[addr].foreign)
            ):
                return None
            if kind == "hdr_crc":
                out["crc_symbol"] = byte(d.get("crc"))
            else:
                out["_severity"] = "warning"
            out["summary"] = "HDR-DDR @0x%02X %s CMD 0x%02X · %d words" % (
                out["i3c_address"],
                "R" if out["read"] else "W",
                out["command"],
                len(out["words"]),
            )
            return AnalyzerFrame("i3c_hdr", start, frame.end_time, out)
        return None

    def feed(self, frame):
        kind, d = frame.type.lower(), frame.data
        s = self.segment
        if kind.startswith("hdr_") or kind == "target_reset":
            if kind == "target_reset":
                self.targets.clear()
                self.retired.clear()
                self.pin = self.initial_pin
                self.broadcast_enint = None
                self.segment = self.direct = None
                self.blocked = self.in_daa = False
            return self.hdr_frame(frame)
        if (
            kind == "error"
            and self.in_daa
            and s
            and s.address == 0x7E
            and s.read
            and not s.daa
            and len(s.values) == len(s.tbits) == 8
            and d.get("bits") == 1
            and byte(d.get("partial")) in (0, 1)
        ):
            return self.repeated_daa(s, frame)
        if kind in ("restart", "stop", "start"):
            self.segment = None
            result = (
                self.finish(s, frame.start_time if kind != "stop" else frame.end_time, kind == "stop")
                if s
                else None
            )
            if kind != "restart":
                self.blocked = self.in_daa = False
                self.direct = None
            return result
        if kind in ("address", "ibi", "hot_join"):
            if s and s.daa and s.address == 0x7E and self.in_daa:
                return self.assignment(
                    s, frame.end_time, byte(d.get("address")), d.get("read", False), d.get("ack") is True
                )
            self.segment = Segment(frame)
            return None
        if s and kind in ("data", "ccc", "ibi_payload", "entdaa", "error"):
            s.append(kind, d)
        return None


class I3cInput:
    i3c_address = ChoicesSetting(
        label="I3C dynamic address", choices=["Auto", "Any"] + ["0x%02X" % a for a in VALID]
    )
    plain_start_read = ChoicesSetting(
        label="I3C plain START + R", choices=["IBI candidate", "Private read"]
    )

    def is_i3c(self, frame):
        # Only I3C Native emits "continue" on address frames. A legacy I2C
        # start has no discriminator; its assembler holds no payload yet.
        if not hasattr(self, "_i3c") and (
            frame.type.startswith("hdr_")
            or frame.type in ("ibi", "hot_join", "ccc", "entdaa", "restart")
            or (frame.type == "address" and "continue" in frame.data)
        ):
            self._i3c = I3cBus(self)
        return hasattr(self, "_i3c")
