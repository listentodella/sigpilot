"""End-to-end I3C assertions."""

import argparse
import json
from pathlib import Path
import subprocess
import tempfile

from i3c_waveforms import SDR, VECTORS, generate

ROOT = Path(__file__).resolve().parents[2]
EVENTS = {
    "BMI323": "FIFO_WATERMARK",
    "QMI8660": "FIFO_WATERMARK",
    "LSM6DSV": "FIFO_THRESHOLD",
    "ICM-42688-P": "FIFO_THRESHOLD",
    "ICM-45608": "DATA_READY",
}


def decode(path, name, args, *settings):
    hla = ["--hla", name] if args.installed else ["--hla", args.extension.resolve(), "--hla-entry", name]
    for option in settings:
        hla.extend(["--hla-setting", option])
    result = json.loads(
        subprocess.check_output(
            [
                "sigpilot",
                "decode",
                path,
                "--protocol",
                "i3c",
                "--scl",
                "0",
                "--sda",
                "1",
                *hla,
                "--json",
                "--limit",
                "250",
            ]
        )
    )
    assert result["total_frames"] == len(result["frames"])
    previous = -1
    for f in result["frames"]:
        assert previous <= f["start_sample"] < f["end_sample"], f
        previous = f["end_sample"]
        assert f["data"]["bus"] == "I3C"
    return result


def main(args, folder):
    generate(folder)
    reports = []
    for name, vector in VECTORS.items():
        path = folder / (name + "-i3c.vcd")
        r = decode(path, name, args)
        assert r["error_count"] == 0 and not r["by_type"].get("i3c_fault")
        rows = [f["data"] for f in r["frames"]]
        assert [d["id"] for d in rows if "id" in d] == [vector[4]] * 2
        assert [d["i3c_address"] for d in rows if "id" in d] == [0x28, 0x2A]
        assert rows[1]["pid"] == vector[0] and rows[1]["bcr"] == vector[1]
        assert rows[1]["dcr"] == vector[2] and rows[1]["assigned_address"] == 0x28
        assert rows[-1]["command"] == "RSTDAA"
        if name == "QMI8658":
            assert not r["by_type"].get("ibi")
            assert any("1.0000, -0.5000, 0.2500" in d["summary"] for d in rows)
        else:
            yes, no = [f["data"] for f in r["frames"] if f["type"] == "ibi"]
            assert yes["accepted"] and yes["enint"] and not no["accepted"]
            assert yes["payload"] == vector[5] and "issues" not in yes
            (status,) = [d for d in rows if "after_ibi" in d]
            assert status["after_ibi"] == yes["ibi_number"]
            assert status["status_events"] == [EVENTS[name]]
            if name != "ICM-45608":
                assert status["routed_status_events"] == [EVENTS[name]]
            else:
                assert yes["extra_bytes"] == [0x55]
            if name == "QMI8660":
                assert "mdb" not in yes and not yes["expects_mdb"]
            if name == "BMI323":
                assert yes["event_groups"] == ["FIFO_WATERMARK_OR_FULL"]
        reports.append(
            dict(
                file=path.name,
                native_frames=r["lla_frame_count"],
                frames=len(rows),
                error_count=r["error_count"],
                summaries=[f["text"] for f in r["frames"]],
            )
        )
        print("PASS", path.name, len(rows))

    for name, addr, event in [("QMI8660", 42, "FIFO_WATERMARK"), ("BMI323", 40, "ACC_DRDY")]:
        result = decode(folder / "multidrop-i3c.vcd", name, args)
        assert result["by_type"]["i3c_daa"] == 2
        assert not result["by_type"].get("i3c_fault")
        private = [f["data"] for f in result["frames"] if f["type"] in ("ibi", "i3c_register")]
        assert [d["i3c_address"] for d in private] == [addr, addr]
        assert private[1]["status_events"] == [event]
    print("PASS multidrop first and second responder")

    path = folder / "edge.vcd"

    def run(s, name="QMI8660", *options):
        s.save(path)
        return [f["data"] for f in decode(path, name, args, *options)["frames"]]

    s = SDR()
    s.ccc(0x87, [0x48], 0x6A)
    s.ccc(0x8D, bytes.fromhex("086E06020001"), 0x24, True)
    s.ccc(0x00, [1])
    s.private(0x24, 0x4C, [64], False)
    s.ccc(0x88, [0x56], 0x24)
    s.ibi(0x24)  # retired
    s.ibi(0x2B)
    s.private(0x2B, 0x58, [64])
    s.ccc(1, [1])
    s.ibi(0x2B, [0x34])
    s.ccc(6)
    s.ibi(0x2B)  # cleared
    rows = run(s)
    assert rows[0]["assigned_address"] == 0x24 and rows[1]["pid_model"] == "QMI8660"
    ack, unexpected = [d for d in rows if "accepted" in d]
    assert ack["i3c_address"] == 0x2B and ack["configured_sources"] == ["FIFO_WATERMARK"]
    assert unexpected["enint"] is False and len(unexpected["issues"]) == 2
    print("PASS SETDASA, GETPID, broadcast events, SETNEWDA, RSTDAA")

    s = SDR()
    s.first(0x28)
    s.put([0x4C])
    s.byte(0x40, 1)  # wrong parity
    s.end()
    s.ibi(0x28)
    s.ibi(0x29)
    rows = run(s, "QMI8660", "i3c_address=0x28")
    assert len(rows) == 2 and rows[0]["_severity"] == "error" and rows[1]["configured_sources"] == []
    s = SDR()
    s.first(0x28)
    s.put([2])
    s.end()
    s.ibi(0x28, [6])
    rows = run(s, "QMI8660", "i3c_address=0x28", "plain_start_read=Private read")
    assert rows[0]["id_match"]
    print("PASS parity, address filter, ambiguous plain START read")

    s = SDR()
    s.ccc(0x87, [0x50], 0x68)
    s.ibi(0x28)
    s.ibi(0x28, [7])
    rows = run(s, "BMI323")
    assert "issues" in rows[1] and len(rows[2]["event_groups"]) == 3
    s = SDR()
    s.ibi(0x28, [7])
    rows = run(s, "QMI8658", "i3c_address=0x28")
    assert "issues" in rows[0] and "event_groups" not in rows[0]
    print("PASS missing MDB and unsupported IBI")

    s = SDR()
    s.ccc(0x87, [0x50], 0x68)
    s.private(0x28, 0x76, [1], False)
    s.private(0x28, 0x7C, [0x57], False)
    s.private(0x28, 0x76, [0], False)
    s.ibi(0x28)
    s.private(0x28, 0x2D, [8])
    s.private(0x28, 0x2D, [0])
    rows = run(s, "ICM-42688-P")
    assert "issues" not in rows[-3] and not rows[-3]["expects_mdb"]
    assert rows[-2]["status_events"] == ["DATA_READY"] and "after_ibi" not in rows[-1]
    s = SDR()
    s.ccc(0x87, [0x50], 0x6A)
    s.private(0x28, 0x4C, [64], False)
    s.private(0x28, 0x7B, [0x98], False)
    s.ibi(0x28)
    assert run(s)[-1]["configured_sources"] == []
    print("PASS IBI payload control, status expiry and reset")

    s = SDR()
    s.first(0x7E)
    s.put([0x20])
    # Preserve wire symbols. These dummy values only exercise HDR framing.
    for bits in (
        "01" + format(0x8150, "016b") + "10",
        "11" + format(0x1234, "016b") + "10",
        "01" + format(0x57, "08b"),
    ):
        for i, bit in enumerate(map(int, bits)):
            s.levels(i % 2, bit)
            s.levels(1 - i % 2, bit)
    for _ in range(4):
        s.levels(0, 1)
        s.levels(0, 0)
    s.end()
    hdr = run(s, "ICM-45608")[-1]
    assert hdr["command_word"] == 0x8150 and hdr["words"] == [0x1234] and hdr["crc_symbol"] == 0x57
    print("PASS HDR-DDR framing")
    if args.report:
        args.report.write_text(json.dumps(reports, indent=2, ensure_ascii=False) + "\n", encoding="utf8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--extension", type=Path, default=ROOT / "resources" / "hlas" / "imu-registers")
    parser.add_argument("--installed", action="store_true")
    parser.add_argument("--report", type=Path)
    with tempfile.TemporaryDirectory() as tmp:
        main(parser.parse_args(), Path(tmp))
