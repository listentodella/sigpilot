#!/usr/bin/env python3
"""Extract verified Logic Pro resources from Saleae Logic 2.4.51 Linux x64.

Reads one explicitly supplied ELF library. Does not search directories, access
USB, load the library, or upload firmware. Uses only the Python standard library.
"""

import argparse
import hashlib
import json
from pathlib import Path
import re
import struct


LIBRARY_SHA256 = "8bcfaa6dd94fb718c0cd0fe2e72c136775d2cfaa8cbe64e69bc53c480e645407"
APPIMAGE_SHA256 = "7b70e349ed636146bd4877863e20ed9bc28c4d3c96b2e23d2ee55264ee379c4c"
SOURCE_URL = "https://downloads2.saleae.com/logic2/Logic-2.4.51-linux-x64.AppImage"

# Virtual addresses of {size, pointer} spans, not guessed blob boundaries.
# GetFirmwareForDeviceType dispatches DeviceType 6/7 to the FX3 spans, and
# Logic2FpgaDevice::DownloadBitstream selects the Pro 16 FPGA bitstream by
# EEPROM hardware major revision (REV<u8>).
RESOURCES = [
    ("saleae-logicpro8-fx3.img", 0x3CF0720, "fx3", "Logic Pro 8", None),
    ("saleae-logicpro16-fx3.img", 0x3CF0730, "fx3", "Logic Pro 16", None),
    (
        "saleae-logicpro16-fpga-xilinx-rev0.bitstream",
        0x3CF0800,
        "fpga_xilinx",
        "Logic Pro 16",
        {"revisions": [0], "adc": "HMCAD1100"},
    ),
    (
        "saleae-logicpro16-fpga-xilinx-rev1.bitstream",
        0x3CF0810,
        "fpga_xilinx",
        "Logic Pro 16",
        {"revisions": [1], "adc": "AD9637"},
    ),
    (
        "saleae-logicpro16-fpga-xilinx-rev3.bitstream",
        0x3CF0840,
        "fpga_xilinx",
        "Logic Pro 16",
        {"revisions": [3], "adc": "ADS528x"},
    ),
    (
        "saleae-logicpro16-fpga-00.bitstream",
        0x3CF0870,
        "fpga_lattice",
        "Logic Pro 16",
        {"revisions": [4], "adc": "ADS528x"},
    ),
    (
        "saleae-logicpro16-fpga-01.bitstream",
        0x3CF08A0,
        "fpga_lattice",
        "Logic Pro 16",
        {"revisions": [5, 6], "adc": "ADS528x"},
    ),
    (
        "saleae-logicpro16-fpga-02.bitstream",
        0x3CF08C0,
        "fpga_lattice",
        "Logic Pro 16",
        {"revisions": [10], "adc": "ADS528x"},
    ),
    (
        "saleae-logicpro16-fpga-03.bitstream",
        0x3CF0900,
        "fpga_lattice",
        "Logic Pro 16",
        {"revisions": [13], "adc": "ADS528x"},
    ),
    (
        "saleae-logicpro16-fpga-04.bitstream",
        0x3CF0910,
        "fpga_lattice",
        "Logic Pro 16",
        {"revisions": [14], "adc": "ADS528x"},
    ),
    (
        "saleae-logicpro16-fpga-05.bitstream",
        0x3CF0920,
        "fpga_lattice",
        "Logic Pro 16",
        {"revisions": [15], "adc": "ADS528x"},
    ),
]


class Elf:
    def __init__(self, data):
        self.data = data
        if data[:6] != b"\x7fELF\x02\x01":
            raise ValueError("expected a 64-bit little-endian ELF library")
        section_offset = struct.unpack_from("<Q", data, 40)[0]
        entry_size, count = struct.unpack_from("<HH", data, 58)
        if entry_size != 64 or section_offset + entry_size * count > len(data):
            raise ValueError("invalid ELF section table")
        self.sections = [
            struct.unpack_from("<IIQQQQIIQQ", data, section_offset + i * entry_size)
            for i in range(count)
        ]
        self.relocations = {}
        for section in self.sections:
            if section[1] != 4:  # SHT_RELA
                continue
            for at in range(section[4], section[4] + section[5], 24):
                address, info, addend = struct.unpack_from("<QQq", data, at)
                if info & 0xFFFFFFFF == 8:  # R_X86_64_RELATIVE
                    self.relocations[address] = addend

    def offset(self, address, size=1):
        for section in self.sections:
            if (
                section[1] != 8  # SHT_NOBITS has no file bytes.
                and section[3] <= address
                and address + size <= section[3] + section[5]
            ):
                offset = section[4] + address - section[3]
                if offset + size <= len(self.data):
                    return offset
        raise ValueError(f"unmapped ELF span: {address:#x} + {size}")

    def span(self, address):
        offset = self.offset(address, 16)
        size, pointer = struct.unpack_from("<QQ", self.data, offset)
        pointer = self.relocations.get(address + 8, pointer)
        offset = self.offset(pointer, size)
        if size == 0:
            raise ValueError("resource span is empty")
        return offset, self.data[offset : offset + size]


def fx3_info(data):
    if data[:2] != b"CY" or data[3] != 0xB0:
        raise ValueError("expected a Cypress FX3 B0 image")
    position, checksum = 4, 0
    segments = []
    while position + 8 <= len(data):
        words, address = struct.unpack_from("<II", data, position)
        position += 8
        if words == 0:
            if position + 4 != len(data):
                raise ValueError("invalid FX3 terminal record")
            stored = struct.unpack_from("<I", data, position)[0]
            if checksum != stored:
                raise ValueError("FX3 checksum mismatch")
            return {
                "entry_address": hex(address),
                "segments": segments,
                "checksum": hex(checksum),
                "checksum_valid": True,
            }
        size = words * 4
        if size > len(data) - position:
            raise ValueError("truncated FX3 segment")
        checksum = (checksum + sum(struct.unpack_from(f"<{words}I", data, position))) & 0xFFFFFFFF
        segments.append({"address": hex(address), "bytes": size})
        position += size
    raise ValueError("FX3 terminal record is missing")


def xilinx_fpga_info(data, extra):
    if not data.startswith(b"\xff" * 16 + b"\xaa\x99\x55\x66"):
        raise ValueError("expected a Xilinx Spartan-6 bitstream header with sync word 0xAA995566")
    return {
        "fpga_family": "xilinx_spartan6",
        "revisions": extra["revisions"],
        "adc": extra["adc"],
        "selection_status": "verified_from_logic_2_4_51_dispatch",
    }


def fpga_info(data, extra):
    if not data.startswith(b"\xff\x00Lattice Semiconductor Corporation Bitstream\x00"):
        raise ValueError("expected a Lattice bitstream header")
    if b"\xff\xff\xbd\xb3" not in data[:1024]:
        raise ValueError("Lattice configuration preamble is missing")
    fields = {"fpga_family": "lattice_ecp5"}
    for key in ("Design name", "Architecture", "Part", "Date", "Time"):
        match = re.search(re.escape(key.encode()) + rb":\s*([^\0\r\n]+)", data[:1024])
        if match:
            fields[key.lower().replace(" ", "_")] = match[1].decode("ascii")
    if "Logic_Pro16_Top" not in fields.get("design_name", ""):
        raise ValueError("FPGA resource is not identified as Logic Pro 16")
    fields["revisions"] = extra["revisions"]
    fields["adc"] = extra["adc"]
    fields["selection_status"] = "verified_from_logic_2_4_51_dispatch"
    return fields


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("library", type=Path, help="explicit path to libgraph_server_shared.so")
    parser.add_argument("--out", type=Path, required=True, help="new output directory")
    args = parser.parse_args()
    data = args.library.read_bytes()
    digest = hashlib.sha256(data).hexdigest()
    if digest != LIBRARY_SHA256:
        parser.error(f"unsupported library SHA-256: {digest}; resource addresses must be revalidated")
    elf = Elf(data)
    outputs = []
    for filename, address, kind, model, extra in RESOURCES:
        offset, payload = elf.span(address)
        if kind == "fx3":
            details = fx3_info(payload)
            manifest_kind = "fx3"
        elif kind == "fpga_xilinx":
            details = xilinx_fpga_info(payload, extra)
            manifest_kind = "fpga"
        else:
            details = fpga_info(payload, extra)
            manifest_kind = "fpga"
        outputs.append((filename, payload, {
            "file": filename,
            "kind": manifest_kind,
            "model": model,
            "bytes": len(payload),
            "sha256": hashlib.sha256(payload).hexdigest(),
            "descriptor_virtual_address": hex(address),
            "source_file_offset": hex(offset),
            **details,
        }))
    # Validate every resource before creating any output. Never overwrite files.
    args.out.mkdir(parents=True, exist_ok=False)
    for filename, payload, _ in outputs:
        (args.out / filename).write_bytes(payload)
    manifest = {
        "logic_version": "2.4.51",
        "platform": "linux-x64",
        "source_url": SOURCE_URL,
        "appimage_sha256": APPIMAGE_SHA256,
        "library_sha256": digest,
        "resources": [entry for _, _, entry in outputs],
        "usb_upload_performed": False,
    }
    (args.out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    print(json.dumps({"output": str(args.out), "resources": len(outputs),
                      "bytes": sum(len(payload) for _, payload, _ in outputs)}))


if __name__ == "__main__":
    main()
