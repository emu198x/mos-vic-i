# mos-vic-i

The MOS 6560 and 6561 VIC video and sound chip of the Commodore VIC-20, as a
Rust crate you can use on its own.

| Crate | Registry |
|---|---|
| [`emu198x-mos-vic-i`](https://github.com/emu198x/mos-vic-i/tree/main/crates/emu198x-mos-vic-i) | [crates.io](https://crates.io/crates/emu198x-mos-vic-i) |

Part of [Emu198x](https://emu198x.github.io/), a family of cycle-accurate
retro-computing emulators. The Commodore VIC-20 uses it.

## What it models

- **Video:** text mode, 22 columns by 23 rows by default, with the display
  size and position set by the registers. Multicolour cells, reverse video,
  and the border, background and auxiliary colours. The chip renders four
  pixels per machine cycle into a framebuffer sized to a set's visible
  window.
- **Raster registers:** the raster line as registers 3 and 4 report it.
- **Sound:** three tone generators and one noise generator, mixed, passed
  through the output stage's non-linear DAC and filters, and resampled to
  the host rate.
- **Colour palette:** the 16 VIC colours, exported as `VIC_PALETTE`.

The chip is stepped one machine cycle at a time. The caller supplies
callbacks to read screen RAM, colour RAM and character ROM, and collects
audio with `take_audio`. The chip owns no bus.

`Vic6560::new(true)` is the PAL 6561 and `new(false)` is the NTSC 6560. The
two differ in line length, lines per frame, CPU clock, the horizontal origin
of the visible window, and how the 6560 reports its raster line.

## Using it

```rust
use emu198x_mos_vic_i::Vic6560;

let mut vic = Vic6560::new(true);
// One machine cycle, with empty screen RAM, colour RAM and character ROM.
let frame_done = vic.tick(|_| 0, |_| 0, |_| 0);
let samples = vic.take_audio();
```

The [API documentation](https://docs.rs/emu198x-mos-vic-i) is on docs.rs.

## How it is checked

The tests are in
[`src/lib.rs`](https://github.com/emu198x/mos-vic-i/blob/main/crates/emu198x-mos-vic-i/src/lib.rs).
Most carry no header comment. The sources below come from comments in the
code and tests. VICE and MAME are emulators, which are implementations and
not measurements of hardware.

| Area | Checked against |
|---|---|
| Display origin for each KERNAL | The *VIC-20 Programmer's Reference Guide* (p. 213) for NTSC; the 901486-07 KERNAL's own table for PAL |
| Register decode, window geometry | MAME's `mos6560.cpp` and `mos6560.h` |
| Pixels per cycle, pixel aspect | VICE's `vic.c` and screen-size definitions |
| When the column and row counts are read | A survey against VICE (emu198x#362, now closed) using VICE's `vic6561` test programs |
| Raster line reporting on the 6560 | Photographs and dumps from real machines, as the source describes them |
| Sound | VICE 3.10 `vic20sound.c`; tests check only that tones are audible, silent at volume zero, and rise in pitch with the register |
| Multicolour cells, reverse video, border colour | No source named in the tests, beyond MAME's `m_multiinverted` for reverse |

The raster-reporting figures rest on the `split-tests/timing` dumps from two
NTSC and two PAL machines and on photographs of a real 6560, as the source
cites them. I have not seen those files. No test here compares the crate
with a recording from a real VIC-20.

## Known accuracy bugs

Every Emu198x chip shares one issue tracker, in the
[emulator's repository](https://github.com/emu198x/emu198x/issues?q=is%3Aissue%20is%3Aopen%20label%3Achip%3Amos-vic-i),
where this chip's issues carry the `chip:mos-vic-i` label. This list was
last checked against it on 10 December 2026.

- **Mid-line register writes disagree with VICE.** A write to a colour
  register in a given cycle shows 27 pixels further right in VICE than here,
  and 25 for reverse video, because this chip applies it to the very next
  pixel. Writes to registers 0, 1, 3 and 5 mid-line, and column-count or
  character-height changes mid-frame, give different rows, row addresses or
  display edges. VICE fetches characters several cycles before it shows them
  and applies colour registers at the output. This chip re-reads every
  register for every pixel.
  ([emu198x#1644](https://github.com/emu198x/emu198x/issues/1644))
- **Fetch and raster timing only partly match VICE.** The survey against
  VICE's captures reproduced 9 cases exactly and 20 partly, out of 29 PAL
  and NTSC cases.
  ([emu198x#2528](https://github.com/emu198x/emu198x/issues/2528))

## Uncertainties

These are places where I don't know that the crate is right.

- **Sound against hardware.** The sound model mirrors VICE 3.10. The same
  issue lists comparing VIC audio output with a hardware-derived trace as
  remaining work.
  ([emu198x#2528](https://github.com/emu198x/emu198x/issues/2528))
- **Why the 6560 reports its raster line early.** The 6560 reports a line
  37 cycles before it draws it, and holds line 0 back for 33 cycles. The
  figures come from dumps and photographs of real machines, and VICE has the
  same 37. The source says why the chip does this is not known, and that the
  37 assumes the two chips take equally long from the origin match to the
  first fetch. The Programmer's Reference Guide gives no timing.
- **Register 3 bit 7 during the line 0 delay.** The crate reports line 261,
  so the bit is set. The source says that is VICE's choice, not a
  measurement, and VICE's own comment reads "confirm this".
- **When the chip reads the column and row counts.** The Programmer's
  Reference Guide gives the registers' meaning but not when the chip reads
  them. Columns are read in raster cycle 1 and rows in cycle 2 of line 0,
  which is where the VICE survey puts them.
- **Horizontal placement of the window.** The first visible pixel comes
  from MAME's buffer sizes, not from the frame's own arithmetic. With the
  stock KERNAL origins, PAL lands a pixel right of centre and NTSC three
  pixels left.

## Not modelled

- **Video other than text mode.** The crate documentation says "Video is
  text-mode".

## Reporting a difference from real hardware

Open an issue on
[emu198x/emu198x](https://github.com/emu198x/emu198x/issues/new/choose),
whether you use this crate on its own or inside the emulator. This
repository takes pull requests but not issues, so that every report is in
one place and nobody has to know which chip is at fault before filing.

The most useful reports name the VIC-20 model and chip revision, include the
program or register sequence, and say what real hardware does and how you
know: a manual page, a photograph, a recording, or a test from a suite such
as VICE's.

## Contributing

See the [contributing guide](https://github.com/emu198x/.github/blob/main/CONTRIBUTING.md).
A fix should cite the hardware source it follows and come with a test that
fails without it.

## Releases and licence

The crate is versioned on its own and bumps only when it changes; see the
[changelog](https://github.com/emu198x/mos-vic-i/blob/main/crates/emu198x-mos-vic-i/CHANGELOG.md). Releases go
through release-plz: merging its release pull request tags the crate and
publishes it.

Licensed GPL-2.0-or-later.
