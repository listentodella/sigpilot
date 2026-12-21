# I3C Basic protocol reference

Normative facts this analyzer depends on, extracted from **MIPI I3C Basic
v1.2 with Errata 01 (16-Dec-2024)**. Section and table numbers below refer to
that document. The specification itself is MIPI-copyrighted and is deliberately
not redistributed here; only the individual values and formulas the decoder
needs are recorded, so the code can be checked against the source of truth
without shipping it.

## 1. Common Command Codes (Table 16)

Table 16 divides the CCC byte space as follows:

| Range | Meaning |
| --- | --- |
| `0x00`–`0x7F` | Broadcast CCCs |
| `0x80`–`0xFE` | Direct CCCs |
| `0xFF` | Reserved |

### Broadcast CCCs

| Code | Name | Required / conditional |
| --- | --- | --- |
| `0x00` | ENEC | Required |
| `0x01` | DISEC | Required |
| `0x02` | ENTAS0 | Conditional |
| `0x03`–`0x05` | ENTAS1–ENTAS3 | Optional |
| `0x06` | RSTDAA | Required |
| `0x07` | ENTDAA | Conditional |
| `0x08` | DEFTGTS | Conditional |
| `0x09` | SETMWL | Required |
| `0x0A` | SETMRL | Required |
| `0x0B` | ENTTM | Optional |
| `0x0C` | SETBUSCON | Optional |
| `0x0D`–`0x11` | MIPI I3C WG reserved | — |
| `0x12` | ENDXFER | Conditional |
| `0x13`–`0x1E` | MIPI I3C WG reserved | — |
| `0x1F` | CCC dummy (HDR CCC flows only) | Conditional |
| `0x20`–`0x27` | ENTHDR0–ENTHDR7 | `0x20` and `0x23` conditional |
| `0x28` | SETXTIME | Conditional |
| `0x29` | SETAASA | Optional |
| `0x2A` | RSTACT | Required |
| `0x2B` | DEFGRPA | Conditional |
| `0x2C` | RSTGRPA | Conditional |
| `0x2D` | MLANE | Conditional |
| `0x2E`–`0x48` | MIPI I3C WG reserved | — |
| `0x49`–`0x4C` | MIPI Camera WG reserved | — |
| `0x4D`–`0x57` | Reserved for other MIPI WGs | — |
| `0x58`–`0x5B` | MIPI Debug WG reserved | — |
| `0x5C`–`0x60` | MIPI RIO WG reserved | — |
| `0x61`–`0x7F` | Vendor / standards extension | — |

### Direct CCCs

| Code | Name | Notes |
| --- | --- | --- |
| `0x80` | ENEC | Required |
| `0x81` | DISEC | Required |
| `0x82` | ENTAS0 | Conditional |
| `0x83`–`0x85` | ENTAS1–ENTAS3 | Optional |
| `0x86` | RSTDAA | Deprecated: v1.1 controllers shall not use it, v1.1 targets shall NACK |
| `0x87` | SETDASA | Optional |
| `0x88` | SETNEWDA | Conditional |
| `0x89` | SETMWL | Required |
| `0x8A` | SETMRL | Required |
| `0x8B` | GETMWL | Required |
| `0x8C` | GETMRL | Required |
| `0x8D` | GETPID | Conditional |
| `0x8E` | GETBCR | Conditional |
| `0x8F` | GETDCR | Conditional |
| `0x90` | GETSTATUS | Required, optional defining byte |
| `0x91` | GETACCCR | Conditional |
| `0x92` | ENDXFER | Conditional |
| `0x93` | SETBRGTGT | Optional |
| `0x94` | GETMXDS | Conditional, optional defining byte |
| `0x95` | GETCAPS | Conditional, optional defining byte (formerly GETHDRCAPS) |
| `0x96` | SETROUTE | Optional |
| `0x97` | D2DXFER | Not included in I3C Basic |
| `0x98` | SETXTIME | Conditional |
| `0x99` | GETXTIME | Conditional |
| `0x9A` | RSTACT | Required, optional defining byte |
| `0x9B` | SETGRPA | Conditional |
| `0x9C` | RSTGRPA | Conditional |
| `0x9D` | MLANE | Conditional |
| `0x9E`–`0xBF` | MIPI I3C WG reserved | — |
| `0xC0`–`0xC3` | MIPI Camera WG reserved | — |
| `0xC4`–`0xD6` | Reserved for other MIPI WGs | — |
| `0xD7`–`0xDA` | MIPI Debug WG reserved | — |
| `0xDB`–`0xDF` | MIPI RIO WG reserved | — |
| `0xE0`–`0xFE` | Vendor / standards extension | — |

Name changes to watch for when reading older material: `DEFTGTS` was formerly
`DEFSLVS`, `GETACCCR` was formerly `GETACCMST`, and `GETCAPS` was formerly
`GETHDRCAPS`.

### Consequences for the decoder

I3C frames a Direct CCC write identically to a private write, so the CCC byte
value is the only signal available. A private write may legitimately begin with
any byte, which makes CCC recognition inherently a heuristic:

- Every CCC that Table 16 names individually falls inside Broadcast
  `0x00`–`0x2D` and Direct `0x80`–`0x9D`.
- The analyzer classifies Broadcast CCCs as `value <= 0x2F` and Direct CCCs as
  `0x80`–`0x9F`, which covers all of the above.
- The vendor / standards extension space (Broadcast `0x61`–`0x7F`, Direct
  `0xE0`–`0xFE`) is **not** classified as CCC, so private writes there are not
  mislabelled. Supporting vendor CCCs would require accepting those false
  positives, or a user-supplied vendor CCC list.

## 2. SDR ninth bit (T-Bit)

### Controller-written data: odd parity

The ninth bit of each SDR data word written by the controller is the parity of
the preceding eight bits, computed as **odd** parity:

```
T = XOR( Data[7:0], 1 )
```

The target shall not drive SDA for controller-written data in SDR. Reference
values: `0xFF` → `1`, `0x00` → `1`, `0xFE` → `0`, `0x01` → `0`. The parity bit
shall remain valid through the SCL high period.

Because the bit is held through the SCL high period, the analyzer samples it at
the SCL rising edge. This applies to every controller-written word, including
the CCC command byte, and the check is implemented for both. It does **not**
apply to the address header, whose ninth bit is ACK/NACK, nor to target-returned
read data, whose ninth bit is End-of-Data.

Note that the existing ENTDAA and ENTHDR detection already depended on this
rule without naming it: it requires the T-bit to be low for `0x07` and `0x20`,
and both codes have odd bit counts, so their correct parity bit is `0`.

### Target-returned data: End-of-Data

The ninth bit of target-returned (read) data is End-of-Data, not an ACK:

| T-bit | Meaning | Target behaviour |
| --- | --- | --- |
| `0` | End the message | SDA low on SCL falling edge, then high-Z on SCL rising edge; controller drives SDA low on the rising edge and issues STOP or repeated START |
| `1` | Continue, controller may abort | SDA high on SCL falling edge, then high-Z on SCL rising edge; controller either does nothing or drives SDA low after SCL rises to abort |

## 3. HDR-DDR CRC-5 (Section 6.2.3.6)

- Initial value: `0x1F`
- Polynomial: `CRC5 = X^5 + X^2 + X^0` (the CRC-5 used by USB)
- Coverage: the complete message — the command word plus every data word
  transmitted for that command.
- For the command word the CRC is computed over the 16-bit payload, which
  includes the read/write bit, the command value, the target address, and the
  lowest-order bit used for parity adjustment.
- For data words the CRC is computed over all 16-bit data values.

Two equivalent reference implementations are given in the specification: a
one-bit-at-a-time form using the registered `SDA_r`, and a two-bit-at-a-time
form that consumes `d_rise_r` and the live `d_fall` on each SCL falling edge.

## 4. In-Band Interrupt (Section 4.3.6)

### Sequence

1. After the Bus Available Condition, a target that wants to interrupt pulls SDA
   low to issue a START, then waits for the controller to pull SCL low.
2. The target drives its **own dynamic address** followed by **RnW = 1'b1** into
   the arbitrated address header.
3. The controller either accepts the request by ACKing, or refuses it by NACKing
   passively. If accepted, the available actions depend on the target's BCR[2].
4. With BCR[2] = 1 the controller must read the **Mandatory Data Byte**, which
   follows immediately. The controller cannot decline it because it is sent
   push-pull. The target may then send further IBI payload bytes, ending with
   T = 0. With BCR[2] = 0 the controller terminates after the ACK.

### What the waveform can and cannot show

Three rules combine to make a winning IBI identifiable:

- **An address header following a plain START is arbitrable** (4.3.2.2.1). Both
  the controller and any target may drive an address, using open drain, and a
  device that loses stops driving.
- **An address header following a repeated START is push-pull**, and targets are
  forbidden from emitting into it (4.3.2.2.4). A repeated START therefore rules
  an IBI out completely — and repeated-START reads are how most register reads
  are framed.
- **The controller normally starts a frame with 7'h7E** (4.3.2.2.3). So a
  different address in an arbitrable header means a target won it.

Together: a plain START followed by a read-addressed header for anything other
than 7'h7E is reported as an IBI. The residual ambiguity is a controller private
read that itself began with a plain START.

**An IBI can also leave no trace at all.** Section 4.3.2.2.3 item 1 describes
the case where the controller and a target drive the same address and the
difference is resolved on the RnW bit: the controller sends RnW = 0 for a private
write while the target sends RnW = 1 for an IBI. Because 0 wins in open drain,
**the controller wins and the IBI loses**, and the target must stop driving. The
waveform then shows an ordinary private write. No analyzer can recover that
request, because the protocol requires the loser to disappear.

### Hot-Join is unambiguous

Section 4.3.5 step 1 has a joining target issue an In-Band Interrupt using the
reserved target address **7'h02 driven with W** after a START. Section 4.3.2.2.5
forbids the controller from using 7'h02, so this address can only come from a
target. Unlike an IBI, Hot-Join detection carries no ambiguity, and the analyzer
reports it as a `hot_join` frame.

### Mandatory Data Byte (Section 4.3.6.2.1, Table 13 and Table 14)

The MDB splits into a three bit Interrupt Group Identifier, MDB[7:5], and a five
bit Specific Interrupt Identifier, MDB[4:0].

| MDB[7:5] | MDB[4:0] | Meaning |
| --- | --- | --- |
| `3'b000` | `5'h00`–`5'h1F` | User defined / vendor reserved |
| `3'b001` | `5'h00`–`5'h0C` | MIPI I3C WG reserved |
| `3'b001` | `5'h0D` | Error with additional data bytes in IBI payload |
| `3'b001` | `5'h0E` | Generic error, no additional data bytes in IBI payload |
| `3'b001` | `5'h0F`–`5'h11` | MIPI I3C WG reserved |
| `3'b001` | `5'h12` | Monitoring Devices Interrupt Enabling |
| `3'b001` | `5'h13`–`5'h16` | MIPI I3C WG reserved |
| `3'b001` | `5'h17` | D2DT Identifier |
| `3'b001` | `5'h18`–`5'h1F` | MIPI I3C WG reserved |
| `3'b101` | any | Pending Read Notification (Section 4.3.6.2.2) |

MIPI maintains a registry of assigned MDB values. Values not in the table above
are reported as reserved rather than guessed.

## 5. Display conventions

These are the rules the analyzer follows so that I3C traffic is legible without
being mistaken for I2C:

- **`AddResultString` is always called shortest first.** Logic 2 shows the
  longest string that fits the available bubble width, so the narrowest entry is
  the one seen when zoomed out. Every branch is ordered this way; the CCC and
  ENTDAA branches used to be inverted, which collapsed them to a bare
  hexadecimal byte.
- **CCC, ENTDAA and HDR frames carry a bracketed tag** in their narrowest form:
  `[C]`, `[DAA]`, `[H]`. A bare byte at low zoom is then unambiguously I2C-like
  data rather than an I3C-specific construct.
- **`DISPLAY_AS_ERROR_FLAG`** marks a parity mismatch and a Target Reset.
  **`DISPLAY_AS_WARNING_FLAG`** marks a CCC that Table 16 does not name and an
  `ENTHDR1`–`ENTHDR7` mode this analyzer cannot decode. These two bits are
  reserved by the SDK and are the only way to change bubble colour.
- **Markers** on the SDA channel: `Start`/`Square` for START and repeated START,
  `Stop` for STOP, `X` for HDR entry and for a Hot-Join request, `Start`/`Stop`
  for HDR restart and exit, `ErrorX` for Target Reset and `ErrorDot` at a parity
  mismatch. SCL carries `UpArrow`/`DownArrow` for clock edges.
- **The IBI outcome uses `One` and `Zero`**, the two largest glyphs Logic 2
  offers at 13 by 13 against 6 by 6 for `X`, so the arbitration result is
  readable without opening the bubble. `One` means the controller accepted the
  request and `Zero` means it refused it. This is a status reading rather than a
  bit reading, and it is deliberately inverted against the wire: an ACK is SDA
  driven low, which as a bit value would be `Zero`.
- **`One`/`Zero` therefore carry two meanings**, depending on bus mode: in
  HDR-DDR they mark individual SDA bit values, and in SDR they mark the IBI
  outcome. The two never overlap because the analyzer is in one mode or the
  other, but the distinction is worth remembering when reading a capture.
- **The IBI bubble's narrowest form carries the outcome as well**, `[IBI]` for
  accepted against `[!IBI]` for refused, so a collapsed bubble still shows it.
- **IBI, its payload and Hot-Join use dedicated frame types** so they can be
  filtered in the data table: `ibi` for the header, `ibi_payload` for the
  Mandatory Data Byte and any further payload bytes, and `hot_join` for a
  Hot-Join Request. The MDB bubble names the interrupt group from Table 14. A
  refused IBI is shown as a warning.

### Marker vocabulary

Saleae's own documentation lists the `MarkerType` enum but shows no pictures of
the symbols. The shapes and colours below were read out of the Logic 2
application bundle (`Contents/Resources/app.asar`), where each marker is a React
SVG component. Twelve marker types share only nine icons, and are told apart by
a colour class.

| MarkerType | Icon | viewBox | Shape | Colour | Follows channel colour |
| --- | --- | --- | --- | --- | --- |
| `Dot` | marker-dot | `0 0 4 4` | filled circle r=2 | foreground | yes |
| `ErrorDot` | marker-dot | `0 0 4 4` | filled circle | red | no |
| `Square` | marker-square | `0 0 5 5` | filled square | foreground | yes |
| `ErrorSquare` | marker-square | `0 0 5 5` | filled square | red | no |
| `UpArrow` | marker-up-arrow | `0 0 9 6` | chevron, path clipped by the viewBox | foreground | yes |
| `DownArrow` | marker-down-arrow | `0 0 9 6` | chevron | foreground | yes |
| `X` | marker-cross | `0 0 6 6` | cross, two strokes | foreground | no |
| `ErrorX` | marker-cross | `0 0 6 6` | cross | red | no |
| `Start` | marker-start | `0 0 7 7` | filled circle r=3.5 | green | no |
| `Stop` | marker-stop | `0 0 7 7` | filled square | orange | no |
| `One` | marker-one | `0 0 13 13` | rounded box plus the digit 1 | foreground | yes |
| `Zero` | marker-zero | `0 0 13 13` | rounded box plus the digit 0 | foreground | yes |

Colours come from `MarkerIcon.module.css`: default is `var(--on-background-0)`,
error is `hsl(0, 100%, 50%)`, Start is `hsl(150, 100%, 30%)` and Stop is
`hsl(30, 100%, 50%)`.

Two consequences matter when choosing a marker:

- When Logic 2 is set to tint markers with the channel colour, only the six
  types marked "yes" above are affected. `X`, `ErrorX`, `Start` and `Stop` keep
  a fixed colour. That is why IBI uses `X`: it stays distinct even with colour
  matching enabled.
- The `UpArrow`/`DownArrow` markers this analyzer places on every SCL edge are
  tintable, so enabling colour matching makes them blend into the SCL channel
  colour. Turn that option off when reading I3C structure off the waveform.

`One` and `Zero` are the largest glyphs (13 by 13 against 4 to 7 for the rest),
but they read as bit values, so they are not appropriate for event markers. The
set is fixed at these twelve; an analyzer cannot supply its own marker artwork.
- **`GenerateFrameTabularText`** feeds protocol search, so it emits the CCC name
  and frame kind alongside the byte value.

## 6. Capture start and resynchronisation

The decoder derives byte boundaries from the bus itself: a START restarts the
bit count and a STOP ends the transfer. Nothing else re-establishes the phase.
A capture that begins part way through a transfer therefore hands the analyzer
no byte boundary to work from, and it guesses one from the first clock edge it
sees. The consequences:

- Frames emitted **before the first START or STOP** are decoded against a
  guessed phase and are not trustworthy. They carry `DISPLAY_AS_WARNING_FLAG`,
  the address bubble gains a `[?]` prefix, and the incomplete byte that ends the
  guess says so explicitly.
- The guess ends at the first START or STOP, after which decoding is correct.
- An incomplete byte **after** that point is a genuine anomaly, a STOP or
  repeated START that really did land mid-byte, and is shown as an error rather
  than a warning.

Frames must also be added in order and must not share a sample. The SDK states
that when one frame ends and another begins on the same clock edge, the second
frame's start must be one sample later. The START and STOP frames follow that
rule whenever a partial byte was emitted at the same sample.

## 7. Not yet implemented

The analyzer decodes HDR-DDR preambles, parity bits and CRC words as observed
values. The following are not yet computed or validated:

- Expected HDR-DDR CRC-5 over the command word and data words. The CRC word is
  decoded and labelled, but it is reported as observed rather than checked,
  because validating it requires message-boundary and bit-order assumptions that
  cannot be confirmed without a known-good HDR-DDR capture.
- End-of-Data interpretation for SDR read data words. The ninth bit of read data
  is decoded and shown, but it is not yet turned into an explicit end/continue
  verdict.
- Controller Role Request detection. A secondary controller requesting the
  Active Controller role also wins an arbitrable header, with RnW = 0
  (Section 4.3.2.2.3), but it is not distinguished from a controller private
  write. IBI and Hot-Join are detected; see Section 4.
- CCC defining-byte sub-tables: `GETSTATUS`, `GETMXDS`, `GETCAPS`, `RSTACT`
  and `SETBUSCON` payload layouts (Section 5.3 and Section 5.4).
