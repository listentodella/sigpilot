#!/usr/bin/env python3
"""Extract and categorize all verified hardware resources from Saleae Logic 2.4.51 Linux x64.

Reads one explicitly supplied ELF library (`libgraph_server_shared.so`). Does not
search directories, access USB, load the library, or upload firmware. Uses only
the Python standard library.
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

# Virtual addresses of all embedded firmware / FPGA bitstream descriptors in
# Logic 2.4.51 libgraph_server_shared.so, verified by disassembling:
#   - Saleae::GetFirmwareForDeviceType (0x3a337b0)
#   - Logic16Device::LoadBitstream (0x28b6c50)
#   - Logic2FpgaDevice::DownloadBitstream (0x28bec40)
#   - Saleae::GetFpgaImage(Saleae::MsoFpgaBitstreamType) (0x39644e0)
#   - Saleae::DetermineFpgaBitstreamType (0x395b730)
#   - MSO FX3 image getters (0x39aa6d0..0x39aa78d)
#   - Smart Cable STM32 firmware getters (0x399a840, 0x399a850)
#
# Tuple: (category_dir, filename, descriptor_vaddr, kind, model, extra)
RESOURCES = [
    # --- Original Logic (8-channel, Cypress FX2, no FPGA) ---
    (
        "logic-original",
        "saleae-logic-fx2.ihx",
        0x3D66BC0,
        "fx2_ihex",
        "Logic (Original)",
        {"device_type": 0, "usb_vid_pid": "0925:3881"},
    ),
    # --- Original Logic 16 (Cypress FX2 + Xilinx Spartan-3A) ---
    (
        "logic16",
        "saleae-logic16-fx2.ihx",
        0x3D66BC8,
        "fx2_ihex",
        "Logic 16",
        {"device_type": 1, "usb_vid_pid": "21a9:1001"},
    ),
    (
        "logic16",
        "saleae-logic16-fpga-1v8.bitstream",
        0x3CF07A0,
        "fpga_xilinx_s3",
        "Logic 16",
        {"voltage_mode": "low (1.8V)"},
    ),
    (
        "logic16",
        "saleae-logic16-fpga-3v3.bitstream",
        0x3CF07B0,
        "fpga_xilinx_s3",
        "Logic 16",
        {"voltage_mode": "high (3.3V)"},
    ),
    # --- Logic 4 / Logic Student (Cypress FX2, no FPGA) ---
    (
        "logic4",
        "saleae-logic4-fx2.ihx",
        0x3D66BD0,
        "fx2_ihex",
        "Logic 4",
        {"device_type": 4, "usb_vid_pid": "21a9:1003"},
    ),
    # --- Logic 8 / Logic Graduate (Cypress FX2 + Xilinx Spartan-6 / Lattice ECP5) ---
    (
        "logic8",
        "saleae-logic8-fx2.ihx",
        0x3D66BD8,
        "fx2_ihex",
        "Logic 8",
        {"device_type": 5, "usb_vid_pid": "21a9:1004"},
    ),
    (
        "logic8",
        "saleae-logic8-fpga-xilinx-rev0.bitstream",
        0x3CF07C0,
        "fpga_xilinx_s6",
        "Logic 8",
        {"revisions": [0], "adc": "HMCAD1100"},
    ),
    (
        "logic8",
        "saleae-logic8-fpga-xilinx-rev1-7.bitstream",
        0x3CF07D0,
        "fpga_xilinx_s6",
        "Logic 8",
        {"revisions": [1, 7], "adc": "AD9637"},
    ),
    (
        "logic8",
        "saleae-logic8-fpga-xilinx-rev3-8.bitstream",
        0x3CF0820,
        "fpga_xilinx_s6",
        "Logic 8",
        {"revisions": [3, 8], "adc": "ADS528x"},
    ),
    (
        "logic8",
        "saleae-logic8-fpga-lattice-rev4.bitstream",
        0x3CF0850,
        "fpga_lattice",
        "Logic 8",
        {"revisions": [4], "adc": "ADS528x", "design_prefix": "Logic8_Top"},
    ),
    (
        "logic8",
        "saleae-logic8-fpga-lattice-rev5-6.bitstream",
        0x3CF0880,
        "fpga_lattice",
        "Logic 8",
        {"revisions": [5, 6], "adc": "ADS528x", "design_prefix": "Logic8_Top"},
    ),
    (
        "logic8",
        "saleae-logic8-fpga-lattice-rev9-12.bitstream",
        0x3CF08B0,
        "fpga_lattice",
        "Logic 8",
        {"revisions": [9, 12], "adc": "ADS528x", "design_prefix": "Logic8_Top"},
    ),
    (
        "logic8",
        "saleae-logic8-fpga-lattice-rev11.bitstream",
        0x3CF08D0,
        "fpga_lattice",
        "Logic 8",
        {"revisions": [11], "adc": "ADS528x", "design_prefix": "Logic8_Top"},
    ),
    # --- Logic Pro 8 (Cypress FX3 + Xilinx Spartan-6 / Lattice ECP5) ---
    (
        "logic-pro-8",
        "saleae-logicpro8-fx3.img",
        0x3CF0720,
        "fx3",
        "Logic Pro 8",
        {"device_type": 6, "usb_vid_pid": "21a9:1005"},
    ),
    (
        "logic-pro-8",
        "saleae-logicpro8-fpga-xilinx-rev0.bitstream",
        0x3CF07E0,
        "fpga_xilinx_s6",
        "Logic Pro 8",
        {"revisions": [0], "adc": "HMCAD1100"},
    ),
    (
        "logic-pro-8",
        "saleae-logicpro8-fpga-xilinx-rev1-7.bitstream",
        0x3CF07F0,
        "fpga_xilinx_s6",
        "Logic Pro 8",
        {"revisions": [1, 7], "adc": "AD9637"},
    ),
    (
        "logic-pro-8",
        "saleae-logicpro8-fpga-xilinx-rev3.bitstream",
        0x3CF0830,
        "fpga_xilinx_s6",
        "Logic Pro 8",
        {"revisions": [3], "adc": "ADS528x"},
    ),
    (
        "logic-pro-8",
        "saleae-logicpro8-fpga-lattice-rev4.bitstream",
        0x3CF0860,
        "fpga_lattice",
        "Logic Pro 8",
        {"revisions": [4], "adc": "ADS528x", "design_prefix": "Logic_Pro_Top"},
    ),
    (
        "logic-pro-8",
        "saleae-logicpro8-fpga-lattice-rev5-6.bitstream",
        0x3CF0890,
        "fpga_lattice",
        "Logic Pro 8",
        {"revisions": [5, 6], "adc": "ADS528x", "design_prefix": "Logic_Pro_Top"},
    ),
    (
        "logic-pro-8",
        "saleae-logicpro8-fpga-lattice-rev11.bitstream",
        0x3CF08E0,
        "fpga_lattice",
        "Logic Pro 8",
        {"revisions": [11], "adc": "ADS528x", "design_prefix": "Logic_Pro_Top"},
    ),
    (
        "logic-pro-8",
        "saleae-logicpro8-fpga-lattice-rev12.bitstream",
        0x3CF08F0,
        "fpga_lattice",
        "Logic Pro 8",
        {"revisions": [12], "adc": "ADS528x", "design_prefix": "Logic_Pro_Top"},
    ),
    # --- Logic Pro 16 (Cypress FX3 + Xilinx Spartan-6 / Lattice ECP5) ---
    (
        "logic-pro-16",
        "saleae-logicpro16-fx3.img",
        0x3CF0730,
        "fx3",
        "Logic Pro 16",
        {"device_type": 7, "usb_vid_pid": "21a9:1006", "compat_symlink": True},
    ),
    (
        "logic-pro-16",
        "saleae-logicpro16-fpga-xilinx-rev0.bitstream",
        0x3CF0800,
        "fpga_xilinx_s6",
        "Logic Pro 16",
        {"revisions": [0], "adc": "HMCAD1100", "compat_symlink": True},
    ),
    (
        "logic-pro-16",
        "saleae-logicpro16-fpga-xilinx-rev1.bitstream",
        0x3CF0810,
        "fpga_xilinx_s6",
        "Logic Pro 16",
        {"revisions": [1], "adc": "AD9637", "compat_symlink": True},
    ),
    (
        "logic-pro-16",
        "saleae-logicpro16-fpga-xilinx-rev3.bitstream",
        0x3CF0840,
        "fpga_xilinx_s6",
        "Logic Pro 16",
        {"revisions": [3], "adc": "ADS528x", "compat_symlink": True},
    ),
    (
        "logic-pro-16",
        "saleae-logicpro16-fpga-00.bitstream",
        0x3CF0870,
        "fpga_lattice",
        "Logic Pro 16",
        {"revisions": [4], "adc": "ADS528x", "design_prefix": "Logic_Pro16_Top", "compat_symlink": True},
    ),
    (
        "logic-pro-16",
        "saleae-logicpro16-fpga-01.bitstream",
        0x3CF08A0,
        "fpga_lattice",
        "Logic Pro 16",
        {"revisions": [5, 6], "adc": "ADS528x", "design_prefix": "Logic_Pro16_Top", "compat_symlink": True},
    ),
    (
        "logic-pro-16",
        "saleae-logicpro16-fpga-02.bitstream",
        0x3CF08C0,
        "fpga_lattice",
        "Logic Pro 16",
        {"revisions": [10], "adc": "ADS528x", "design_prefix": "Logic_Pro16_Top", "compat_symlink": True},
    ),
    (
        "logic-pro-16",
        "saleae-logicpro16-fpga-03.bitstream",
        0x3CF0900,
        "fpga_lattice",
        "Logic Pro 16",
        {"revisions": [13], "adc": "ADS528x", "design_prefix": "Logic_Pro16_Top", "compat_symlink": True},
    ),
    (
        "logic-pro-16",
        "saleae-logicpro16-fpga-04.bitstream",
        0x3CF0910,
        "fpga_lattice",
        "Logic Pro 16",
        {"revisions": [14], "adc": "ADS528x", "design_prefix": "Logic_Pro16_Top", "compat_symlink": True},
    ),
    (
        "logic-pro-16",
        "saleae-logicpro16-fpga-05.bitstream",
        0x3CF0920,
        "fpga_lattice",
        "Logic Pro 16",
        {"revisions": [15], "adc": "ADS528x", "design_prefix": "Logic_Pro16_Top", "compat_symlink": True},
    ),
    # --- Saleae MSO (Mixed Signal Oscilloscope: FX3 + Xilinx FPGA) ---
    (
        "mso",
        "saleae-mso-boot-stub.bin",
        0x3CF0710,
        "fx3_b2_header",
        "MSO",
        {"firmware_version": "boot", "usb_vid_pid": "21a9:1007"},
    ),
    (
        "mso",
        "saleae-mso-fx3-1.1.0.img",
        0x3CF0930,
        "fx3",
        "MSO",
        {"firmware_version": "1.1.0", "role": "production"},
    ),
    (
        "mso",
        "saleae-mso-fx3-test-v0.0.0.img",
        0x3CF0950,
        "fx3",
        "MSO",
        {"firmware_version": "v0.0.0", "role": "test_image"},
    ),
    (
        "mso",
        "saleae-mso-fx3-test-v99.0.0.img",
        0x3CF0940,
        "fx3",
        "MSO",
        {"firmware_version": "v99.0.0", "role": "test_image"},
    ),
    (
        "mso",
        "saleae-mso-fpga-1g0.bitstream",
        0x3CF0760,
        "fpga_xilinx_mso",
        "MSO",
        {"bitstream_type": 0, "analog_sample_rate_hz": 1_000_000_000, "mainboard_rev": "standard"},
    ),
    (
        "mso",
        "saleae-mso-fpga-1g6.bitstream",
        0x3CF0770,
        "fpga_xilinx_mso",
        "MSO",
        {"bitstream_type": 1, "analog_sample_rate_hz": 1_600_000_000, "mainboard_rev": "standard"},
    ),
    (
        "mso",
        "saleae-mso-fpga-1g0-rev4.bitstream",
        0x3CF0780,
        "fpga_xilinx_mso",
        "MSO",
        {"bitstream_type": 2, "analog_sample_rate_hz": 1_000_000_000, "mainboard_rev": "rev4"},
    ),
    (
        "mso",
        "saleae-mso-fpga-1g6-rev4.bitstream",
        0x3CF0790,
        "fpga_xilinx_mso",
        "MSO",
        {"bitstream_type": 3, "analog_sample_rate_hz": 1_600_000_000, "mainboard_rev": "rev4"},
    ),
    # --- MSO Smart Cable (STM32 Cortex-M firmware) ---
    (
        "mso-smart-cable",
        "saleae-smart-cable-stm32-0.bin",
        0x3CF0740,
        "stm32_bin",
        "MSO Smart Cable",
        {"variant_index": 0},
    ),
    (
        "mso-smart-cable",
        "saleae-smart-cable-stm32-1.bin",
        0x3CF0750,
        "stm32_bin",
        "MSO Smart Cable",
        {"variant_index": 1},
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

    def cstring_ptr(self, address):
        offset = self.offset(address, 8)
        pointer = struct.unpack_from("<Q", self.data, offset)[0]
        pointer = self.relocations.get(address, pointer)
        start = self.offset(pointer, 1)
        end = self.data.index(b"\x00", start)
        return start, self.data[start:end]


def fx2_ihex_info(data, extra):
    text = data.decode("ascii")
    lines = [line.strip() for line in text.splitlines() if line.strip()]
    if not lines or lines[-1] != ":00000001FF":
        raise ValueError("expected Intel HEX firmware terminating with :00000001FF")
    mem = bytearray(65536)
    max_addr = 0
    data_records = 0
    for line in lines:
        if not line.startswith(":"):
            raise ValueError("invalid Intel HEX record prefix")
        raw = bytes.fromhex(line[1:])
        if sum(raw) & 0xFF != 0:
            raise ValueError("Intel HEX checksum mismatch")
        count = raw[0]
        addr = (raw[1] << 8) | raw[2]
        rec_type = raw[3]
        if rec_type == 0:
            payload = raw[4 : 4 + count]
            mem[addr : addr + count] = payload
            max_addr = max(max_addr, addr + count)
            data_records += 1
    vid, pid = (int(x, 16) for x in extra["usb_vid_pid"].split(":"))
    if struct.pack("<HH", vid, pid) not in mem[:max_addr]:
        raise ValueError(f"FX2 image does not contain expected VID:PID {extra['usb_vid_pid']}")
    return {
        "device_type": extra["device_type"],
        "usb_vid_pid": extra["usb_vid_pid"],
        "format": "intel_hex",
        "records": data_records,
        "ram_footprint_bytes": max_addr,
        "checksum_valid": True,
    }


def fx3_info(data, extra):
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
            info = {
                "entry_address": hex(address),
                "segments": segments,
                "checksum": hex(checksum),
                "checksum_valid": True,
            }
            for k in ("device_type", "usb_vid_pid", "firmware_version", "role"):
                if k in extra:
                    info[k] = extra[k]
            return info
        size = words * 4
        if size > len(data) - position:
            raise ValueError("truncated FX3 segment")
        checksum = (checksum + sum(struct.unpack_from(f"<{words}I", data, position))) & 0xFFFFFFFF
        segments.append({"address": hex(address), "bytes": size})
        position += size
    raise ValueError("FX3 terminal record is missing")


def fx3_b2_header_info(data, extra):
    if len(data) != 8 or data[:2] != b"CY" or data[3] != 0xB2:
        raise ValueError("expected an 8-byte Cypress FX3 B2 header")
    pid, vid = struct.unpack_from("<HH", data, 4)
    return {
        "firmware_version": extra["firmware_version"],
        "usb_vid_pid": f"{vid:04x}:{pid:04x}",
        "format": "cypress_b2_header",
    }


def stm32_bin_info(data, extra):
    sp, reset = struct.unpack_from("<II", data, 0)
    if not (0x20000000 <= sp <= 0x20080000 and 0x08000000 <= reset <= 0x08200000):
        raise ValueError(f"unexpected Cortex-M vector table: sp={sp:#x}, reset={reset:#x}")
    if b"Logic Analyzer Smart Cable" not in data:
        raise ValueError("expected Smart Cable marker string in STM32 firmware")
    return {
        "architecture": "arm_cortex_m",
        "initial_sp": hex(sp),
        "reset_vector": hex(reset),
        "variant_index": extra["variant_index"],
    }


def xilinx_s3_fpga_info(data, extra):
    if not data.startswith(b"\xff" * 32 + b"\xaa\x99"):
        raise ValueError("expected Xilinx Spartan-3A bitstream header with 0xAA99 sync")
    return {
        "fpga_family": "xilinx_spartan3a",
        "voltage_mode": extra["voltage_mode"],
        "selection_status": "verified_from_logic_2_4_51_dispatch",
    }


def xilinx_s6_fpga_info(data, extra):
    if not data.startswith(b"\xff" * 16 + b"\xaa\x99\x55\x66"):
        raise ValueError("expected a Xilinx Spartan-6 bitstream header with sync word 0xAA995566")
    return {
        "fpga_family": "xilinx_spartan6",
        "revisions": extra["revisions"],
        "adc": extra["adc"],
        "selection_status": "verified_from_logic_2_4_51_dispatch",
    }


def xilinx_mso_fpga_info(data, extra):
    sync = data.find(b"\xaa\x99\x55\x66", 0, 256)
    if sync == -1:
        raise ValueError("expected Xilinx sync word 0xAA995566 in MSO bitstream")
    id_idx = data.find(b"\x30\x01\x80\x01", sync, sync + 512)
    idcode = struct.unpack_from(">I", data, id_idx + 4)[0] if id_idx != -1 else None
    if idcode != 0x04AC2093:
        raise ValueError(f"unexpected MSO FPGA IDCODE: {idcode!r}")
    return {
        "fpga_family": "xilinx_7series_or_ultrascale",
        "idcode": hex(idcode),
        "bitstream_type": extra["bitstream_type"],
        "analog_sample_rate_hz": extra["analog_sample_rate_hz"],
        "mainboard_rev": extra["mainboard_rev"],
        "selection_status": "verified_from_logic_2_4_51_dispatch",
    }


def lattice_fpga_info(data, extra):
    if not data.startswith(b"\xff\x00Lattice Semiconductor Corporation Bitstream\x00"):
        raise ValueError("expected a Lattice bitstream header")
    if b"\xff\xff\xbd\xb3" not in data[:1024]:
        raise ValueError("Lattice configuration preamble is missing")
    fields = {"fpga_family": "lattice_ecp5"}
    for key in ("Design name", "Architecture", "Part", "Date", "Time"):
        match = re.search(re.escape(key.encode()) + rb":\s*([^\0\r\n]+)", data[:1024])
        if match:
            fields[key.lower().replace(" ", "_")] = match[1].decode("ascii")
    prefix = extra["design_prefix"]
    if prefix not in fields.get("design_name", ""):
        raise ValueError(f"FPGA resource design_name {fields.get('design_name')!r} missing {prefix!r}")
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
    categories = {}
    for category, filename, address, kind, model, extra in RESOURCES:
        if kind == "fx2_ihex":
            offset, payload = elf.cstring_ptr(address)
            details = fx2_ihex_info(payload, extra)
            manifest_kind = "fx2"
        else:
            offset, payload = elf.span(address)
            if kind == "fx3":
                details = fx3_info(payload, extra)
                manifest_kind = "fx3"
            elif kind == "fx3_b2_header":
                details = fx3_b2_header_info(payload, extra)
                manifest_kind = "fx3_boot_stub"
            elif kind == "stm32_bin":
                details = stm32_bin_info(payload, extra)
                manifest_kind = "mcu_firmware"
            elif kind == "fpga_xilinx_s3":
                details = xilinx_s3_fpga_info(payload, extra)
                manifest_kind = "fpga"
            elif kind == "fpga_xilinx_s6":
                details = xilinx_s6_fpga_info(payload, extra)
                manifest_kind = "fpga"
            elif kind == "fpga_xilinx_mso":
                details = xilinx_mso_fpga_info(payload, extra)
                manifest_kind = "fpga"
            elif kind == "fpga_lattice":
                details = lattice_fpga_info(payload, extra)
                manifest_kind = "fpga"
            else:
                raise ValueError(f"unknown resource kind: {kind}")

        rel_path = f"{category}/{filename}"
        entry = {
            "category": category,
            "file": rel_path,
            "filename": filename,
            "kind": manifest_kind,
            "model": model,
            "bytes": len(payload),
            "sha256": hashlib.sha256(payload).hexdigest(),
            "descriptor_virtual_address": hex(address),
            "source_file_offset": hex(offset),
            **details,
        }
        outputs.append((category, filename, payload, bool(extra.get("compat_symlink")), entry))
        categories.setdefault(category, []).append(rel_path)

    # Validate every resource before creating any output. Never overwrite files.
    args.out.mkdir(parents=True, exist_ok=False)
    for category, filename, payload, compat_symlink, _ in outputs:
        cat_dir = args.out / category
        cat_dir.mkdir(parents=True, exist_ok=True)
        (cat_dir / filename).write_bytes(payload)
        if compat_symlink:
            (args.out / filename).symlink_to(Path(category) / filename)

    manifest = {
        "logic_version": "2.4.51",
        "platform": "linux-x64",
        "source_url": SOURCE_URL,
        "appimage_sha256": APPIMAGE_SHA256,
        "library_sha256": digest,
        "total_resources": len(outputs),
        "total_bytes": sum(len(payload) for _, _, payload, _, _ in outputs),
        "categories": categories,
        "resources": [entry for _, _, _, _, entry in outputs],
        "usb_upload_performed": False,
    }
    (args.out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    print(json.dumps({
        "output": str(args.out),
        "categories": {k: len(v) for k, v in categories.items()},
        "resources": len(outputs),
        "bytes": manifest["total_bytes"],
    }, indent=2))


if __name__ == "__main__":
    main()
