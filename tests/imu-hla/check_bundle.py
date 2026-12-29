"""Check the packaged CLI and IMU resource tree without any user installation."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from waveforms import CASES, generate


def check(cli, resources, home):
    env = os.environ.copy()
    for key in ("HOME", "SIGPILOT_HOME", "XDG_DATA_HOME", "LOCALAPPDATA"):
        env[key] = str(home)
    for key in ("SIGPILOT_BUNDLED_HLAS", "SIGPILOT_HLA_HOST", "SIGPILOT_HLA_PYTHON"):
        env.pop(key, None)

    def run(*args):
        return json.loads(subprocess.check_output([cli, *args, "--json"], env=env, cwd=home, timeout=60))

    package, = [item for item in run("hla", "list") if item["name"] == "imu-registers"]
    root = resources / "hlas" / "imu-registers"
    assert (root / "extension.json").samefile(package["manifest_path"]), package
    assert sorted(e["title"] for e in package["entries"]) == sorted(CASES)
    source = Path(__file__).resolve().parents[2] / "resources" / "hlas" / "imu-registers"
    for file in source.rglob("*"):
        if file.is_file() and "__pycache__" not in file.parts:
            assert (root / file.relative_to(source)).read_bytes() == file.read_bytes(), file
    generate(home)
    result = run("decode", "QMI8658-i2c.vcd", "--protocol", "i2c", "--scl", "0", "--sda", "1", "--hla", "QMI8658")
    assert result["error_count"] == 0 and result["frames"][0]["data"]["Hex"] == "05", result
    print("PASS bundled IMU discovery and QMI8658 decode", root)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        check(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve(), Path(tmp))
