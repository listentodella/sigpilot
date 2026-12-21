#!/usr/bin/env python3
"""Decode a Logic 2 raw digital export as I3C SDR and report what the analyzer sees.

Logic 2's own `.sal` payload, the `digital-N.bin` entries inside the zip, is an
internal and undocumented format. Even this repository does not parse it: see
`runtime/scripts/export_sal_v4.py`, which launches Logic 2 through its
automation API and asks Logic to export instead. So to inspect a capture offline
it has to be exported first.

This script reads the *exported* form: a 44 byte header followed by one f64
timestamp in seconds per transition. Produce it with either

    runtime/scripts/export_sal_v4.py capture.sal out --logic "/Applications/Saleae Logic.app"

or Logic 2's own File > Export > Digital > binary export, which writes
`digital_N.bin` files (underscore) into the chosen directory.

It then replays the same SDR state machine the C++ analyzer uses, and reports
the things that matter when a capture does not start at a transfer boundary:

  * whether the byte phase was guessed before the first START or STOP,
  * every frame with its sample range, checked for the ordering and
    non-overlap rules the Saleae SDK requires,
  * CCC, IBI and Hot-Join candidates.

Usage:
    decode_sal_export.py <export-dir> --sample-rate 50000000 [--sda 1] [--scl 0]
"""

import argparse
import pathlib
import struct
import sys

HEADER_SIZE = 44
MAGIC = b"<SALEAE>"

SDR_DATA, SDR_TBIT = "data", "tbit"


def read_digital(path):
    """Return (initial_high, [sample_index, ...]) for an exported channel."""
    blob = path.read_bytes()
    if len(blob) < HEADER_SIZE:
        raise SystemExit(f"{path}: shorter than the {HEADER_SIZE} byte header")
    if blob[:8] != MAGIC:
        raise SystemExit(
            f"{path}: not a Logic 2 export (magic {blob[:8]!r}). If this is a "
            f"digital-N.bin taken straight out of a .sal, export it from Logic 2 first."
        )
    version = struct.unpack_from("<I", blob, 8)[0]
    duration = struct.unpack_from("<d", blob, 28)[0]
    count = struct.unpack_from("<Q", blob, 36)[0]
    expected = HEADER_SIZE + count * 8
    if len(blob) != expected:
        raise SystemExit(
            f"{path}: header claims {count} transitions ({expected} bytes) but the "
            f"file is {len(blob)} bytes; header version {version}"
        )
    initial_high = struct.unpack_from("<I", blob, 16)[0] != 0
    times = struct.unpack_from(f"<{count}d", blob, HEADER_SIZE)
    return initial_high, times, duration


def to_samples(times, sample_rate_hz):
    samples = []
    previous = -1
    for time in times:
        sample = round(time * sample_rate_hz)
        if sample <= previous:
            raise SystemExit(f"transition times are not increasing at sample {sample}")
        previous = sample
        samples.append(sample)
    return samples


def debounce(samples, min_gap_samples):
    """Remove bounce: pairs of edges closer together than min_gap_samples.

    Logic 2 records every edge, and this capture has edges one sample apart.
    Such a pair leaves the line at the level it already had, so both edges are
    dropped together; removing only one would invert the rest of the waveform.
    This mirrors Logic 2's own glitch filter, which the capture had switched off.
    """
    if min_gap_samples <= 1:
        return samples
    out = list(samples)
    changed = True
    while changed:
        changed = False
        result = []
        index = 0
        while index < len(out):
            if index + 1 < len(out) and out[index + 1] - out[index] < min_gap_samples:
                index += 2
                changed = True
            else:
                result.append(out[index])
                index += 1
        out = result
    return out


class Channel:
    """A digital line reconstructed as a state per sample interval."""

    def __init__(self, initial_high, samples):
        self.samples = samples
        self.initial_high = initial_high

    def state_at(self, index):
        """Bit state after the index-th transition."""
        return (self.initial_high != (index % 2 == 1))


def merged_events(scl, sda):
    """Yield (sample, scl_index, sda_index) in sample order."""
    i = j = 0
    while i < len(scl.samples) or j < len(sda.samples):
        next_scl = scl.samples[i] if i < len(scl.samples) else None
        next_sda = sda.samples[j] if j < len(sda.samples) else None
        if next_scl is None:
            sample = next_sda
        elif next_sda is None:
            sample = next_scl
        else:
            sample = min(next_scl, next_sda)
        if next_scl == sample:
            i += 1
        if next_sda == sample:
            j += 1
        yield sample, i, j


class Frame:
    def __init__(self, kind, start, end, value=0, flags=None):
        self.kind = kind
        self.start = start
        self.end = end
        self.value = value
        self.flags = flags or set()

    def __repr__(self):
        extra = f" value=0x{self.value:02X}" if self.value else ""
        marks = f" {sorted(self.flags)}" if self.flags else ""
        return f"{self.kind}[{self.start}..{self.end}]{extra}{marks}"


def decode(scl, sda):
    """Replay the analyzer's SDR state machine. Mirrors src/I3CAnalyzer.cpp."""
    frames = []
    synced = False
    first_byte = True
    repeated_start = False
    read_transfer = False
    current_address = 0
    sdr_state = SDR_DATA
    sdr_byte = 0
    bit_count = 0
    byte_start = 0
    ack_rising = False
    ccc_active = False
    daa_stage = 0
    ibi_active = False
    ibi_index = 0

    def partial(sample):
        if bit_count != 0 or sdr_state == SDR_TBIT:
            start = byte_start if byte_start < sample else max(sample - 1, 0)
            flags = {"desync"} if not synced else {"error"}
            frames.append(Frame("partial", start, max(sample, start + 1), sdr_byte, flags))
        return bit_count != 0 or sdr_state == SDR_TBIT

    def reset_transfer():
        nonlocal first_byte, read_transfer, current_address, ccc_active
        nonlocal sdr_state, sdr_byte, bit_count, byte_start, ack_rising
        nonlocal ibi_active, ibi_index
        first_byte = True
        read_transfer = False
        current_address = 0
        ccc_active = False
        sdr_state = SDR_DATA
        sdr_byte = 0
        bit_count = 0
        byte_start = 0
        ack_rising = False
        ibi_active = False
        ibi_index = 0

    old_scl = scl.state_at(0)
    old_sda = sda.state_at(0)

    for sample, scl_index, sda_index in merged_events(scl, sda):
        new_scl = scl.state_at(scl_index)
        new_sda = sda.state_at(sda_index)
        scl_rising = not old_scl and new_scl
        scl_falling = old_scl and not new_scl
        sda_falling = old_sda and not new_sda
        sda_rising = not old_sda and new_sda

        start = not scl_rising and not scl_falling and new_scl and sda_falling
        stop = not scl_rising and not scl_falling and new_scl and sda_rising

        # Advance the previous-state trackers before any branch can skip the
        # rest of the iteration, exactly as the analyzer's loop does.
        old_scl, old_sda = new_scl, new_sda

        if start:
            after_partial = partial(sample)
            frame_start = sample + 1 if after_partial else sample
            # A START is a repeated one when a byte has already been decoded
            # since the previous START or STOP. Read that before resetting.
            repeated = not first_byte
            synced = True
            frames.append(Frame("restart" if repeated else "start", frame_start, frame_start + 1))
            reset_transfer()
            repeated_start = repeated
            continue

        if stop:
            after_partial = partial(sample)
            frame_start = sample + 1 if after_partial else sample
            synced = True
            frames.append(Frame("stop", frame_start, frame_start + 1))
            reset_transfer()
            repeated_start = False
            continue

        if scl_rising:
            if sdr_state == SDR_TBIT:
                ack_rising = new_sda
                continue
            if bit_count == 0:
                byte_start = sample
            sdr_byte = ((sdr_byte << 1) | (1 if new_sda else 0)) & 0xFF
            bit_count += 1
            continue

        if scl_falling:
            if sdr_state == SDR_DATA and bit_count == 8:
                sdr_state = SDR_TBIT
                continue
            if sdr_state == SDR_TBIT:
                value = sdr_byte
                if first_byte:
                    address = value >> 1
                    current_address = address
                    read_transfer = bool(value & 1)
                    flags = set()
                    if not synced:
                        flags.add("desync")
                    if not repeated_start and not read_transfer and address == 0x02:
                        frames.append(Frame("hot_join", byte_start, sample, address, flags))
                    elif not repeated_start and read_transfer and address != 0x7E:
                        flags.add("ibi_refused" if ack_rising else "ibi")
                        frames.append(Frame("ibi", byte_start, sample, address, flags))
                        ibi_active = not ack_rising
                        ibi_index = 0
                    else:
                        frames.append(Frame("address", byte_start, sample, address, flags))
                    if daa_stage == 1 and value == 0x07 and not ack_rising:
                        daa_stage = 2
                    ccc_active = not read_transfer and not ack_rising
                    first_byte = False
                else:
                    is_ccc = (
                        ccc_active
                        and not read_transfer
                        and (
                            (current_address == 0x7E and value <= 0x2F)
                            or ((value & 0x80) and (value & 0x7F) <= 0x1F)
                        )
                    )
                    flags = set()
                    if not synced:
                        flags.add("desync")
                    if is_ccc:
                        frames.append(Frame("ccc", byte_start, sample, value, flags))
                    elif ibi_active:
                        frames.append(Frame("mdb" if ibi_index == 0 else "ibi_payload",
                                            byte_start, sample, value, flags))
                        ibi_index += 1
                    else:
                        frames.append(Frame("data", byte_start, sample, value, flags))
                    ccc_active = False
                sdr_state = SDR_DATA
                sdr_byte = 0
                bit_count = 0
                byte_start = 0
                ack_rising = False
                continue

    partial(scl.samples[-1] if scl.samples else 0)
    return frames


def report(frames, scl, sda, sample_rate_hz, duration):
    print(f"duration {duration:.6f} s, sample rate {sample_rate_hz} Hz")
    print(f"SCL transitions {len(scl.samples)}, SDA transitions {len(sda.samples)}")

    desync = [f for f in frames if "desync" in f.flags]
    if desync:
        print(f"\nDESYNCHRONISED: {len(desync)} frame(s) before the first START or STOP.")
        print("  The capture began part way through a transfer, so byte boundaries were")
        print("  guessed there and those frames are not trustworthy.")
    else:
        print("\nSynchronised from the first frame: no guessed byte phase.")

    violations = []
    for index in range(1, len(frames)):
        if frames[index].start <= frames[index - 1].end:
            violations.append((index - 1, index))
    for index, frame in enumerate(frames):
        if frame.start >= frame.end:
            violations.append((index, "zero-length"))
    if violations:
        print(f"\nFRAME RANGE VIOLATIONS: {violations}")
    else:
        print("Frame ranges: ordered, disjoint and non-empty.")

    print(f"\n{len(frames)} frames:")
    for frame in frames:
        print(f"  {frame}")


def main():
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("directory", type=pathlib.Path)
    parser.add_argument("--sample-rate", type=int, required=True)
    parser.add_argument("--sda", type=int, default=1)
    parser.add_argument("--scl", type=int, default=0)
    parser.add_argument(
        "--min-pulse-ns",
        type=float,
        default=0.0,
        help="drop pulses shorter than this before decoding, mirroring Logic 2's "
             "glitch filter; 0 disables it",
    )
    args = parser.parse_args()

    sda_path = args.directory / f"digital_{args.sda}.bin"
    scl_path = args.directory / f"digital_{args.scl}.bin"
    if not sda_path.exists():
        sda_path = args.directory / f"digital-{args.sda}.bin"
        scl_path = args.directory / f"digital-{args.scl}.bin"
    for path in (sda_path, scl_path):
        if not path.exists():
            raise SystemExit(f"missing {path}")

    sda_high, sda_times, sda_duration = read_digital(sda_path)
    scl_high, scl_times, duration = read_digital(scl_path)
    duration = max(duration, sda_duration)
    min_gap = max(1, round(args.min_pulse_ns * args.sample_rate / 1e9))

    if min_gap > 1:
        print(f"glitch filter: removing edge pairs closer than {args.min_pulse_ns} ns")

    sda = Channel(sda_high, debounce(to_samples(sda_times, args.sample_rate), min_gap))
    scl = Channel(scl_high, debounce(to_samples(scl_times, args.sample_rate), min_gap))

    frames = decode(scl, sda)
    report(frames, scl, sda, args.sample_rate, duration)
    return 0


if __name__ == "__main__":
    sys.exit(main())
