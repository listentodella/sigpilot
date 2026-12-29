"""Run native SigPilot analyzers + the Python sidecar over sixteen generated VCDs."""

import argparse
import json
from pathlib import Path
import subprocess
import tempfile

from waveforms import CASES, generate

SENSOR_ID = {"BMI323": 0x43, "ICM-42688-P": 0x47, "ICM-45608": 0x81, "LSM6DSV": 0x70}
PINOUT = {"i2c": "--scl 0 --sda 1", "spi": "--sclk 0 --mosi 1 --miso 2 --cs 3 --mode 0"}
ROOT = Path(__file__).resolve().parents[2]


def check(folder, name, bus, ext):
    file = folder / (name + "-" + bus + ".vcd")
    hla = ["--hla", ext, "--hla-entry", name] if ext else ["--hla", name]
    cmd = ["sigpilot", "decode", file, "--protocol", bus, *PINOUT[bus].split(), *hla, "--json"]
    result = json.loads(subprocess.check_output(cmd))
    frames = result["frames"]
    rows = [f["data"] for f in frames]
    assert result["error_count"] == 0 and len(rows) == len(CASES[name])
    if name.startswith("Q"):
        assert all(r["Bus"] == bus.upper() and r["Status"] == "OK" for r in rows), rows
        assert (
            rows[0]["Hex"] == {"QMI8660": "06", "QMI8658": "05", "QMA6100P": "90", "QMA6101T": "A1"}[name]
        )
        expected = {
            "QMI8660": "ax=8192 (4.0000 g)",
            "QMI8658": "A=[1.0000, -0.5000, 0.2500] g",
            "QMA6100P": "A=[1.0000, -0.5000, 0.2500] g",
            "QMA6101T": "Araw14=[1024, -512, 256]",
        }
        assert any(expected[name] in r["Detail"] for r in rows), rows
        return dict(
            file=file.name,
            native_frames=result["lla_frame_count"],
            frames=len(rows),
            error_count=result["error_count"],
            summaries=[f["text"] for f in frames],
        )
    assert rows[0]["id"] == SENSOR_ID[name] and rows[0]["id_match"]
    for f, d, (op, addr, _) in zip(frames, rows, CASES[name]):
        assert f["start_sample"] < f["end_sample"]
        assert d["sensor"] == name and d["bus"] == bus.upper()
        assert d["operation"][0] == op and d["register_address"] == addr
        assert d["_severity"] in ("info", "success") and d["_markdown"].startswith("### "), d
    samples = [f["data"] for f in frames if f["type"] == "sample"]
    assert len(samples) == (2 if name.startswith("ICM") else 1)
    for s in samples:
        assert [s["accel_" + axis + "_raw"] for axis in "xyz"] == [4096, -2048, 1024]
        assert [s["gyro_" + axis + "_raw"] for axis in "xyz"] == [8192, -4096, 0]
        assert s["accel_x_g"] == (0.999424 if name == "LSM6DSV" else 1)
        assert s["gyro_y_dps"] == (-71.68 if name == "LSM6DSV" else -62.5)
        assert s["gyro_scale_source"] == "write" and s["accel_scale_source"] == "write"
    if name == "BMI323":
        assert rows[0]["dummy_bytes"] == (2 if bus == "i2c" else 1)
        assert rows[1]["fields"]["acc_odr"]["label"] == "ODR = 100Hz"
        assert rows[2]["temp_c"] == 24
        assert [r["name"] for r in rows[4]["registers"]] == ["GEN_SET_1", "AXIS_MAP_1"]
    elif name == "ICM-42688-P":
        assert [s["byte_order"] for s in samples] == ["big", "little"]
        assert rows[4]["page"] == "BANK1" and rows[4]["register"] == "SENSOR_CONFIG0"
        assert "ACCEL_DATA_X[7:0]" in rows[7]["fields"]
    elif name == "ICM-45608":
        assert [s["byte_order"] for s in samples] == ["little", "big"]
        assert "ACCEL_DATA_X_UI[7:0]" in rows[2]["fields"]
        assert rows[6]["register"] == "SREG_CTRL" and rows[6]["ireg_address"] == 0xA267
    else:
        assert rows[5]["page"] == "EMBEDDED" and rows[5]["register"] == "EMB_FUNC_EN_A"
        assert [p["tag"] for p in rows[7]["fifo_packets"]] == [2, 1]
        assert rows[7]["fifo_packets"][1]["xyz"] == [8192, -4096, 0]
    return dict(
        file=file.name,
        native_frames=result["lla_frame_count"],
        frames=len(rows),
        error_count=result["error_count"],
        summaries=[r["summary"] for r in rows],
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--installed", action="store_true", help="Resolve by installed name")
    parser.add_argument("--extension", type=Path, default=ROOT / "resources" / "hlas" / "imu-registers")
    parser.add_argument("--report", type=Path)
    args = parser.parse_args()
    results = []
    with tempfile.TemporaryDirectory() as temp:
        folder = Path(temp)
        generate(folder)
        for name in CASES:
            for bus in PINOUT:
                result = check(folder, name, bus, None if args.installed else args.extension.resolve())
                results.append(result)
                print("PASS", result["file"], result["frames"])
    if args.report:
        args.report.write_text(json.dumps(results, indent=2, ensure_ascii=False) + "\n", encoding="utf8")
