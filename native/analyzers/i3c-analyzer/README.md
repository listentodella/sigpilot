# Saleae I3C Analyzer

This directory contains a C++ low-level analyzer for Saleae Logic 2. It uses
the public Saleae Analyzer SDK and can be installed through Logic 2's Custom
Low Level Analyzers preference.

## Supported protocol features

- I3C SDR transfers, including address and data bytes.
- The SDR two-edge T-bit (address ACK/CONT, read continuation and write
  parity indications).
- START, repeated START, STOP, HDR restart, HDR exit and target-reset
  conditions.
- Broadcast and direct CCC byte identification. Standard CCC names are shown
  in `FrameV2` data and in the CSV export. Names follow MIPI I3C Basic v1.2
  Table 16, including the `DEFTGTS`, `GETACCCR` and `GETCAPS` names that
  replaced `DEFSLVS`, `GETACCMST` and `GETHDRCAPS`. Codes that Table 16 leaves
  to a MIPI working group or to vendor / standards extension are reported by
  range rather than given an invented name. See
  [`SPEC-REFERENCE.md`](SPEC-REFERENCE.md).
- ENTDAA detection and its eight payload bytes (48-bit PID, BCR and DCR).
- ENTHDR0 through ENTHDR7 detection and HDR-DDR command/data words,
  preambles, parity bits and CRC words. Preamble and CRC are reported as
  observed values; the analyzer does not yet compute the expected HDR-DDR
  CRC-5.
- In-Band Interrupt and Hot-Join detection. An address header following a plain
  START is arbitrable, so a read-addressed header for anything other than 7'h7E
  is reported as an IBI, with the Mandatory Data Byte decoded into its interrupt
  group per Table 14. A Hot-Join Request (reserved address 7'h02 with W) is
  reported as its own frame type and is unambiguous. The controller's decision
  is marked on the waveform with `One` for an accepted request and `Zero` for a
  refused one, using the two largest marker glyphs so the outcome is readable
  without opening the bubble. Note that an IBI which loses arbitration on the
  RnW bit leaves no trace on the bus by design. See
  [`SPEC-REFERENCE.md`](SPEC-REFERENCE.md).
- SDR parity checking. The ninth bit of controller-written data, including the
  CCC command byte, is validated as odd parity per Section 4.3.2.3.3. A
  mismatch is shown as an error bubble and marked on the waveform.
- Per-line glitch filter settings. A cheap probe can bounce, and every bounce
  looks like a clock edge, which destroys byte framing. Each setting ignores
  edge pairs closer together than the given number of nanoseconds, the same way
  the official UNI/O analyzer suppresses 150 ns of spikes. Both default to 0,
  which leaves a clean capture decoded exactly as before.
  SCL and SDA are separate because their limits differ: SCL toggles twice per
  bit period while SDA changes at most once, so SDA can take about twice the
  window. Each must stay well below the shortest real pulse on its line.
- Capture-start handling. Byte boundaries come from the bus, so a capture that
  begins part way through a transfer leaves the analyzer guessing the phase
  until the first START or STOP. Frames from that stretch are flagged as
  warnings and labelled `[?]` rather than being presented as if they were
  trustworthy. See [`SPEC-REFERENCE.md`](SPEC-REFERENCE.md).
- Bubbles and markers that keep I3C-specific constructs distinguishable from
  ordinary data: CCC, ENTDAA, IBI and HDR frames carry `[C]`, `[DAA]`, `[IBI]`
  and `[H]` tags in their narrowest form, Target Reset and parity errors are
  shown as errors, and CCCs that Table 16 does not name or HDR modes the
  analyzer cannot decode are shown as warnings.

The analyzer intentionally remains a low-level analyzer. Device-specific CCC
payload interpretation belongs in a Logic 2 High Level Analyzer layered on top
of the emitted `address`, `data`, `ccc`, `entdaa`, `hdr_cmd`, `hdr_data` and
`hdr_crc` frames.

The simulation hook is deliberately empty for now: generating valid I3C
traffic would require modelling open-drain arbitration and target turn-around,
and synthetic traffic should not be presented as protocol validation.

## Build on macOS

The workspace contains an arm64 SDK checkout. From this directory:

```sh
cmake -S . -B build -DCMAKE_OSX_ARCHITECTURES=arm64
cmake --build build --config Release
```

For an Intel Mac use `-DCMAKE_OSX_ARCHITECTURES=x86_64`. A clean checkout can
instead provide `-DI3C_ANALYZER_SDK_DIR=/path/to/AnalyzerSDK`; when no local SDK
is supplied, CMake fetches the public SDK. The same project builds on 64-bit
Linux and Windows with the SDK's normal platform library selection.

The plugin is written in C++11 and does not use platform-specific APIs. The
SDK binary, not this source, determines the host architecture, so build one
architecture per Logic 2 installation.

## Protocol references

The implementation follows the public I3C terminology and encodings used by
the MIPI I3C Basic specification and the Linux I3C core's public CCC
definitions. The open-source I3C analyzer and Sigrok decoder were used as
independent cross-checks for SDR T-bit timing, ENTDAA and HDR-DDR framing.
