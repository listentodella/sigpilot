"""Chip-specific IBI evidence. Routing, payload groups and status are independent."""

# Bits are listed least significant first. A dash marks an unrelated/reserved bit.
Q0 = "ACC_DRDY GYR_DRDY - - CMD_DONE FIFO_OVERFLOW FIFO_WATERMARK FIFO_FULL"
Q1 = "MOTION_A MOTION_B TAP1 TAP2 TAP3 STEP_THRESHOLD STEP_DETECT ORIENTATION"
B0 = "NO_MOTION ANY_MOTION FLAT ORIENTATION STEP_DETECT STEP_COUNTER SIG_MOTION TILT"
B1 = "TAP I3C ERROR TEMP_DRDY GYR_DRDY ACC_DRDY FIFO_WATERMARK FIFO_FULL"
T0 = "AGC_READY FIFO_FULL FIFO_THRESHOLD DATA_READY PLL_READY FSYNC"
T2 = "TAP SLEEP WAKE TILT STEP_OVERFLOW STEP_DETECT"
U0 = "FIFO_FULL FIFO_THRESHOLD DATA_READY AUX_DRDY FSYNC AGC_READY AUX_AGC_READY RESET_DONE"
U1 = "PLL_READY WOM_X WOM_Y WOM_Z I3C_ERROR I2CM_DONE APEX_EVENT"

# Routed sources are candidates only. ICM-45608 INT1/2 pins are not an IBI mask.
ROUTES = {
    "QMI8660": {("UI", 0x4C): Q0, ("UI", 0x4D): Q1},
    "BMI323": {("UI", 0x3A): B0, ("UI", 0x3B): B1},
    "ICM-42688-P": {
        ("BANK4", 0x4F): T0,
        ("BANK4", 0x50): "- WOM_X WOM_Y WOM_Z SMD - - I3C_ERROR",
        ("BANK4", 0x51): T2,
    },
    "LSM6DSV": {("UI", 0x0D): "ACC_DRDY GYR_DRDY - FIFO_THRESHOLD FIFO_OVERFLOW FIFO_FULL"},
}
STATUS = {
    "QMI8660": {("UI", 0x58): Q0, ("UI", 0x59): Q1},
    "BMI323": {("UI", 0x0F): B0 + " " + B1},
    "ICM-42688-P": {
        ("BANK0", 0x2D): "AGC_READY FIFO_FULL FIFO_THRESHOLD DATA_READY RESET_DONE PLL_READY FSYNC",
        ("BANK0", 0x37): "WOM_X WOM_Y WOM_Z SMD",
        ("BANK0", 0x38): T2,
    },
    "ICM-45608": {("BANK0", 0x19): U0, ("BANK0", 0x1A): U1, ("BANK0", 0x59): U0, ("BANK0", 0x5A): U1},
    "LSM6DSV": {
        ("UI", 0x1C): "- - - FIFO_OVERFLOW_LATCHED COUNTER_BDR FIFO_FULL FIFO_OVERFLOW FIFO_THRESHOLD",
        ("UI", 0x1D): "FREE_FALL WAKE TAP - ORIENTATION SLEEP_CHANGE SENSOR_HUB EMBEDDED",
        ("UI", 0x1E): "ACC_DRDY GYR_DRDY TEMP_DRDY",
    },
}


def active(names, value, width=1):
    mask = (1 << width) - 1
    return [
        name
        for bit, name in enumerate(names.split())
        if name != "-" and (value >> (width * bit)) & mask == mask
    ]


class Interrupts:
    def __init__(self, sensor):
        self.sensor = sensor
        self.routes = {}
        self.payload = {"QMI8660": False, "BMI323": True, "LSM6DSV": True}.get(sensor)
        self.enabled = None
        self.pending = None
        self.status_seen = set()

    def observe(self, rows, read, result):
        """Associate consecutive status reads with the last accepted request on this target."""
        statuses, events = [], []
        for row in rows:
            key = row["page"], row["address"]
            value = row["value"]
            if row.get("partial"):
                continue
            names = ROUTES.get(self.sensor, {}).get(key)
            if names:
                self.routes[key] = active(names, value, 2 if self.sensor == "BMI323" else 1)
            if self.sensor == "LSM6DSV" and key == ("UI", 0x13):
                self.routes[key] = ["TEMP_DRDY"] if value & 0x14 == 0x14 else []
            if self.sensor == "ICM-42688-P" and key == ("BANK1", 0x7C):
                self.payload, self.enabled = bool(value & 8), bool(value & 4)
            desc = STATUS.get(self.sensor, {}).get(key)
            if read and desc:
                statuses.append(key)
                events.extend(active(desc, value))
        if self.pending is None:
            return
        if not statuses or self.status_seen.intersection(statuses):
            self.pending = None
            return
        self.status_seen.update(statuses)
        result["after_ibi"] = self.pending
        result["status_events"] = sorted(set(events))
        candidates = sorted(set(events).intersection(self.candidates()))
        if candidates:
            result["routed_status_events"] = candidates
        detail = "IBI #%d 后的状态 · %s" % (self.pending, ", ".join(result["status_events"]) or "未置位")
        result["summary"] += " · " + detail
        result["_markdown"] = "**" + detail + "**\n\n" + result.get("_markdown", "")

    def candidates(self):
        return sorted({name for names in self.routes.values() for name in names})

    def request(self, number, accepted, payload, enint, bcr):
        result = dict(
            ibi_number=number,
            accepted=accepted,
            ibi_candidate=True,
            payload=list(payload),
            configured_sources=self.candidates(),
        )
        warnings = []
        self.pending = None
        self.status_seen.clear()
        text = "IBI #%d %s" % (number, "ACK" if accepted else "NACK")
        if enint is not None:
            result["enint"] = enint
        if self.sensor == "QMI8658":
            warnings.append("QMI8658BJ 不支持 IBI，核对目标或普通 START 读")
        elif accepted:
            self.pending = number
        if not accepted:
            if payload:
                warnings.append("拒绝后出现载荷")
        else:
            if enint is False or self.enabled is False or (bcr is not None and not bcr & 2):
                warnings.append("IBI 与已观察的使能或 BCR 不符")
            expected = (
                self.payload if self.payload is not None else (bool(bcr & 4) if bcr is not None else None)
            )
            if expected is not None:
                result["expects_mdb"] = expected
                if expected != bool(payload):
                    warnings.append("缺少 MDB" if expected else "该配置不应有载荷")
            if payload:
                mdb = payload[0]
                group = mdb >> 5
                result.update(mdb=mdb, group=group, interrupt_id=mdb & 31, extra_bytes=list(payload[1:]))
                text += " MDB=0x%02X" % mdb
                if self.sensor == "BMI323":
                    # BST-BMI323-DS000-11 Table 48. These are OR groups, not individual sources.
                    if mdb & 0x78 or len(payload) != 1:
                        warnings.append("BMI323 MDB 保留位或长度异常")
                    else:
                        names = active("FIFO_WATERMARK_OR_FULL DATA_READY FEATURE", mdb)
                        result["event_groups"] = names
                        if names:
                            text += " · " + ", ".join(names)
                elif group == 5:
                    text += " · Pending Read Notification"
                elif group == 1:
                    text += " · I3C WG"
                else:
                    text += " · group=%d id=%d" % (group, mdb & 31)
            elif self.sensor == "QMI8660":
                text += " · 无 MDB，读 INT_STATUS0/1"
        if warnings:
            result["issues"] = warnings
        result["summary"] = text
        result["_severity"] = "warning" if warnings or not accepted else "info"
        return result
