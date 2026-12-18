# Saleae Logic series firmware and FPGA bitstreams

Vendor binaries for Saleae Logic analyzers (excluding MSO / MSO Smart Cable),
extracted from Saleae Logic 2.4.51 (`libgraph_server_shared.so`) using
`tools/saleae/extract_resources.py`.

## Layout

| Directory | Model | USB VID:PID | Contents |
| --- | --- | :---: | --- |
| `logic-original/` | Logic (Original, 8ch) | `0925:3881` | FX2 Intel HEX firmware (`saleae-logic-fx2.ihx`) |
| `logic16/` | Logic 16 (Original) | `21a9:1001` | FX2 firmware + 2× Xilinx Spartan-3A bitstreams (`1v8` / `3v3`) |
| `logic4/` | Logic 4 (Student) | `21a9:1003` | FX2 Intel HEX firmware (`saleae-logic4-fx2.ihx`) |
| `logic8/` | Logic 8 (Graduate) | `21a9:1004` | FX2 firmware + 7× FPGA bitstreams (3× Spartan-6, 4× Lattice ECP5) |
| `logic-pro-8/` | Logic Pro 8 | `21a9:1005` | FX3 B0 firmware + 7× FPGA bitstreams (3× Spartan-6, 4× Lattice ECP5) |
| `logic-pro-16/` | Logic Pro 16 | `21a9:1006` | FX3 B0 firmware + 9× FPGA bitstreams (3× Spartan-6, 6× Lattice ECP5) |

Full per-file SHA-256 checksums, hardware revision mappings, and source ELF offsets
are recorded in `manifest.json`.

## Where these came from

Extracted from `Logic-2.4.51-linux-x64.AppImage` (`usr/lib/logic/resources/linux-x64/libgraph_server_shared.so`,
SHA-256 `8bcfaa6dd94fb718c0cd0fe2e72c136775d2cfaa8cbe64e69bc53c480e645407`) via:

```sh
python3 tools/saleae/extract_resources.py /path/to/libgraph_server_shared.so --out /tmp/saleae-fw
```

## Licensing note

Like `resources/firmware/kingst/`, these are extracted vendor firmware and FPGA
bitstreams with no open-source redistribution license grant. Keep this in mind
before publishing or redistributing public bundles; the driver also supports
external user-extracted directories via `SIGPILOT_SALEAE_FIRMWARE_DIR` and
`.app-data/saleae/<version>/firmware/`.
