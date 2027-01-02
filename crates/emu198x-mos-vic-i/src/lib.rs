//! MOS Technology 6560 (NTSC) / 6561 (PAL) — VIC chip ("VIC-I").
//!
//! The VIC chip handles both video AND audio for the VIC-20. Video output
//! is 22×23 characters in text mode (176×184 px active area surrounded by
//! a substantial border for a TV-visible 224×216 frame). The chip also
//! provides 3 tone generators and 1 noise generator.
//!
//! A stand-alone chip crate, so the wider workspace can reuse it.
//!
//! Video is text-mode. Audio is a full four-source model: three tone shift
//! registers (bass/alto/soprano, `$900A`-`$900C`) and a 16-bit-LFSR noise
//! source (`$900D`), each gated by its register bit 7 and clocked at the VIC
//! machine-cycle rate through a per-channel divider; the four outputs are mixed,
//! scaled by the master volume nibble (`$900E`), passed through the chip's
//! nonlinear output DAC and an RC high/low-pass network, and resampled to the
//! host rate. The model mirrors VICE 3.10 `vic20sound.c` (Rasanen & Heikkila).

/// Pixel clock of the 6560 (NTSC): **four** pixels per machine cycle.
///
/// This said eight, reasoning that the VIC fetches one character of eight
/// pixels per cycle, and checked itself against the line time — which the
/// eight cannot fail, because doubling the pixel count and the clock together
/// leaves the microseconds unchanged. VICE settles it in one comment:
///
/// ```text
/// #define VIC_NTSC_SCREEN_WIDTH  260   /* 65 cycles * 4 pixels */
/// #define VIC_PAL_SCREEN_WIDTH   284   /* 71 cycles * 4 pixels */
/// ```
///
/// A character therefore spans two machine cycles, not one, and 22 columns
/// occupy 44 of the 65 or 71 — which is the VIC-20's familiar wide border,
/// rather than the display filling barely a third of the line that the eight
/// implied.
///
/// The second check is the published pixel aspect. `vic_get_pixel_aspect` in
/// VICE's `vic20/vic.c` gives PAL 1.66574035 and NTSC 1.50411479, citing
/// codebase64 (it halves both for its own doubled rendering, which this
/// framebuffer does not do). Against
/// <https://github.com/emu198x/emu198x/blob/main/decisions/pixel-aspect-comes-from-the-raster.md>
/// these clocks
/// give 1.6656 and 1.5000; the old ones gave exactly half each.
///
/// The claim that the VIC-20 and the C64 share a pixel shape on NTSC went with
/// it. A VIC-20 pixel is twice as wide.
pub const NTSC_PIXEL_CLOCK_HZ: f64 = 4_090_908.0;

/// Pixel clock of the 6561 (PAL) — the 4.4336 MHz colour subcarrier, which is
/// the master oscillator divided by four. See [`NTSC_PIXEL_CLOCK_HZ`].
pub const PAL_PIXEL_CLOCK_HZ: f64 = 4_433_620.0;

/// The active display: 22 x 23 characters of 8 x 8 pixels.
/// The display a stock VIC-20 puts up: 22 columns by 23 rows of 8 x 8.
///
/// The *default*, not the model. Registers 2 and 3 set the column and row
/// counts and register 3's bit 0 doubles the character height, so a program
/// can make the display any size it likes up to the raster. These two survive
/// because the framebuffer is still defined as the stock display plus a border
/// either side; nothing is clipped to them. See [`Vic6560::tick`].
pub const ACTIVE_WIDTH: u32 = 176;
pub const ACTIVE_HEIGHT: u32 = 184;

/// Pixels the VIC emits per machine cycle.
///
/// The VIC generates the CPU's phi2, so a cycle is a unit of the raster as
/// well as of time: 71 of them make a PAL line and 65 an NTSC one, four pixels
/// each. Register 0's horizontal origin counts in cycles for the same reason —
/// MAME's `mos6560.cpp` has `XPOS (((int)m_reg[0] & 0x7f) * 4)`.
pub const PIXELS_PER_CYCLE: u32 = 4;

/// Scan lines a set displays, which is the framebuffer's height.
///
/// Per
/// <https://github.com/emu198x/emu198x/blob/main/decisions/the-framebuffer-is-the-sets-window.md>.
/// This used
/// to be a fixed 16 lines of border either side of the active 184, giving 216
/// — 75% of a PAL field, and the comment said where it came from: "VICE
/// typically render ~30-40 px of border each side... a clean approximation
/// that matches the period look".
#[must_use]
pub const fn framebuffer_height(pal: bool) -> u32 {
    if pal { 288 } else { 240 }
}

/// Pixels a set displays along a line, which is the framebuffer's width.
///
/// A PAL line is 71 cycles of 4 pixels — 284 in 64.06 µs — and a set shows
/// about 52 µs of it, so 230. NTSC is 65 cycles, 260 pixels in 63.55 µs, so
/// 213. Rounded to leave a whole border either side of the active 176.
#[must_use]
pub const fn framebuffer_width(pal: bool) -> u32 {
    ACTIVE_WIDTH + 2 * border_left(pal)
}

/// What the window has left over either side of a *stock* display.
///
/// A position the KERNAL's defaults happen to produce, not a boundary. The
/// display's real position comes from registers 0 and 1, so a program that
/// moves the screen moves it; this is kept because the window's width is
/// defined as the stock display plus a border either side.
#[must_use]
pub const fn border_left(pal: bool) -> u32 {
    if pal { 27 } else { 19 }
}

/// The same above and below, and the same caveat.
#[must_use]
pub const fn border_top(pal: bool) -> u32 {
    (framebuffer_height(pal) - ACTIVE_HEIGHT) / 2
}

/// The raster pixel the framebuffer's first pixel sits on.
///
/// The two parts number their lines from different points relative to sync, so
/// this is not derivable from the line length the way the vertical one is.
/// MAME's `mos6560.h` states both: the 6560's buffer is `(4+201)` with "4 left
/// not visible" and the 6561's `(20+229)` with "20 left not visible".
///
/// The check is that the KERNAL's own origin lands the display where a set
/// centres it. Register 0 defaults to 12 on PAL, so the display starts at
/// pixel 48 — 28 into a 230-pixel window, leaving 26 the other side. NTSC
/// defaults to 5, so pixel 20, 16 into a 214-pixel window.
#[must_use]
pub const fn window_first_pixel(pal: bool) -> u32 {
    if pal { 20 } else { 4 }
}

/// The scan line the framebuffer's first line sits on.
///
/// Unlike the horizontal case this needs no outside figure: the lines a set
/// hides are the ones the frame has over the field, and on this chip they fall
/// at the top, before the picture. 312 less 288 is 24 on PAL and 261 less 240
/// is 21 on NTSC.
///
/// The same check applies and passes. Register 1 defaults to 38, two scan
/// lines to the unit, so a PAL display starts on line 76 — 52 into the window,
/// which is exactly [`border_top`]. NTSC defaults to 25, line 50, 29 into the
/// window against a centred 28.
#[must_use]
pub const fn window_first_line(pal: bool) -> u32 {
    lines_per_frame(pal) - framebuffer_height(pal)
}

/// Scan lines in a whole frame, picture and blanking together.
#[must_use]
pub const fn lines_per_frame(pal: bool) -> u32 {
    if pal { 312 } else { 261 }
}

/// Cycles by which the 6560's reported raster line leads the line it draws.
///
/// tlr's `split-tests/timing` reads `$9003` and the open bus (`$9100`, which
/// returns what the VIC-I last fetched) at every cycle of a line, and its
/// `dumps/` hold the results from two NTSC and two PAL machines. On both
/// 6561s, `$9003` bit 7 changes 16 cycles before the fetch of the row's first
/// character, with register 0 at the KERNAL's 12. On both 6560s it changes 46
/// cycles before that fetch, with register 0 at 5: the CPU sees the new line
/// while the chip is still fetching the tenth column of the old one. Register
/// 0 moves the fetch and the picture together, so take it out: 16 - 12 leaves
/// 4 cycles on the 6561 and 46 - 5 leaves 41 on the 6560, the line changing 37
/// cycles earlier in the line. This chip draws the 6561's relationship, its
/// reported line changing with the drawn one, so the 6560 reports its line 37
/// cycles before the drawn line changes. The figure assumes the two parts take
/// equally long from the origin match to the first fetch, as one design with
/// different counts would.
///
/// tokra's photographs in VICE's `vic_line0` test agree: on a real 6560, a
/// write whole lines and 48 cycles after `$9004` first shows a new line lands
/// at the left edge of the display, not near its right edge where the drawn
/// line puts it. VICE has the same 37 (`VIC20_NTSC_CYCLE_OFFSET`, unexplained
/// since 2001). Why the 6560 steps its line counter there is not known; the
/// data sheet (Programmer's Reference Guide pp. 211-217) gives no timing.
const NTSC_RASTER_LEAD: u32 = 37;

/// Cycles for which the 6560 still reports the last line once line 0 begins.
///
/// tokra's `vic_line0` test, on a real NTSC VIC-20: a program that waits for
/// `$9004` to read 0 acts 33 cycles later in the line than for any other value,
/// "the reporting to `$9004` is delayed for 33 cycles when a new frame starts".
/// What register 3's bit 7 shows meanwhile is VICE's choice, not a measurement:
/// `vic_read_rasterline` reports line 261 ("confirm this"), so bit 7 is set.
const NTSC_LINE_0_DELAY: u32 = 33;

/// Cycles from the horizontal origin (register 0) to a row's first fetch.
///
/// Four, on both parts. tlr's `split-tests/timing` reads the open bus at
/// `$9100` and `$9200` at every cycle of a line on two PAL and two NTSC
/// machines. With the first character fetch four cycles after the origin and
/// character and glyph fetches alternating from there, all 1,340 samples that
/// land on a fetch hold the byte predicted. Three or five cycles miss
/// hundreds of them.
const FETCH_DELAY: u32 = 4;

/// Pixels between the raster position a cycle belongs to and the picture its
/// colour registers reach.
///
/// The colour registers act at the chip's output, after the character has been
/// fetched and loaded, so a colour written in cycle `n` of a line, counting
/// from the first in which the 6561 reports that line, first shows at raster
/// pixel `4 * n - 23`. In cycle `n` the chip has therefore painted up to
/// `4 * n - 24`.
///
/// tokra's photographs of a real NTSC VIC-20, in VICE's `vic_line0` test, show
/// it. The program writes the background whole lines and 48 cycles after
/// `$9004` changes, which [`NTSC_RASTER_LEAD`] makes cycle 11 of the drawn
/// line, and the earliest change lands on the display's left edge. That edge
/// is pixel 20, and the rule gives 21. Painting the very next pixels would put
/// it three and a half characters into the display. The photographs settle the
/// cycle but not the last pixel or two. That comes from the VIC-20 survey,
/// whose raster programs agree with VICE's pictures at 24 and at no other
/// value. The data sheet gives no timing.
const OUTPUT_DELAY: i32 = 24;

/// Pixels by which reverse video trails the other colours.
///
/// Register 15's bit 3 shows from raster pixel `4 * n - 21`, where the colours
/// in the same register show from `4 * n - 23`. The only evidence is VICE,
/// which has the same delay on both parts. No photograph or published
/// measurement of it is known.
const REVERSE_DELAY: i32 = 2;

/// Cells of a line that can reach the window, which ends before the 33rd even
/// with the display at the left edge of the raster.
const VISIBLE_CELLS: usize = 32;

use serde::{Deserialize, Serialize};

/// VIC-20 machine-cycle clock — the rate the sound oscillators are clocked at
/// (the VIC generates the CPU phi2, so they share this clock). NTSC 6560 and
/// PAL 6561 differ, which shifts every pitch slightly, exactly as on hardware.
const CPU_CLOCK_NTSC: f32 = 1_022_727.0;
const CPU_CLOCK_PAL: f32 = 1_108_405.0;

/// Default host audio sample rate the chip resamples its output down to.
pub const DEFAULT_SAMPLE_RATE: u32 = 48_000;

/// Per-channel counter-reload shift: bass `<<4`, alto `<<3`, soprano `<<2`,
/// noise `<<1` — the divider chain that puts the three tones an octave apart
/// and the noise at the top (VICE `"\4\3\2\1"`).
const CH_SPEED: [u8; 4] = [4, 3, 2, 1];

/// One VIC sound source: an 8-bit shift register clocked by a reloadable
/// counter. The tone channels feed back the inverted top bit; the noise channel
/// is additionally gated by the 16-bit noise LFSR.
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
struct SoundChannel {
    /// Current output level (0 or 1).
    out: u8,
    /// 8-bit waveform shift register.
    shift: u8,
    /// Signed reload counter; a byte is clocked out when it reaches zero.
    ctr: i16,
}

/// VIC 6560/6561 chip.
#[derive(Clone, Serialize, Deserialize)]
pub struct Vic6560 {
    /// ARGB32 framebuffer.
    framebuffer: Vec<u32>,
    /// Width of that framebuffer, which the region decides.
    fb_width: u32,
    /// VIC registers ($9000-$900F). Sound reads `$A`-`$E` from here directly.
    regs: [u8; 16],
    /// Whether a frame has completed.
    frame_complete: bool,
    /// Current scanline.
    scanline: u32,
    /// Current pixel position within the scanline.
    pixel_x: u32,
    /// Total lines per frame (PAL: 312, NTSC: 261).
    lines_per_frame: u32,
    /// Cycles per line (PAL: 71, NTSC: 65).
    cycles_per_line: u32,
    /// Register 3's text-row count as the chip read it at the top of this
    /// frame. See [`Vic6560::latch_counts`].
    rows: u32,
    /// Register 2's column count as the chip read it at the start of this
    /// line. See [`Vic6560::latch_counts`].
    columns: u32,
    /// Cycles since this line's display opened, or `None` if it has not. See
    /// [`RasterState`].
    fetch_cycle: Option<u32>,
    /// The character code the last matrix fetch read, which chooses the glyph
    /// the next cycle fetches.
    fetched_character: u8,
    /// The byte this cycle's fetch put on the video data bus.
    fetched_byte: Option<u8>,
    /// Where the chip is in the display. Not part of this struct's serialised
    /// form: see [`RasterState`].
    #[serde(skip)]
    raster: RasterState,

    // ---- sound ----
    /// The three tone channels (0-2) and the noise channel (3).
    sound_ch: [SoundChannel; 4],
    /// 16-bit noise LFSR and its previous LSB (for the noise clock's edge gate).
    noise_lfsr: u16,
    noise_lfsr0_old: u8,
    /// Output level summed over the current sample window, and the window's
    /// cycle count, for the `accum/accum_cycles` average the DAC is fed.
    accum: i32,
    accum_cycles: i32,
    /// Fractional machine-cycle position within the current output sample.
    cycle_in_sample: f32,
    /// Machine cycles per host output sample (`cpu_clock / sample_rate`).
    cycles_per_sample: f32,
    /// RC output-network filter state and coefficients (see `new`).
    lowpass: f32,
    highpass: f32,
    lowpass_beta: f32,
    highpass_beta: f32,
    /// Host sample rate the chip resamples to.
    sample_rate: u32,
    /// Produced host samples awaiting drain via [`Vic6560::take_audio`].
    audio_buffer: Vec<f32>,
}

/// Where the frame is with the rows of text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
enum Rows {
    /// The raster has not reached the vertical origin.
    #[default]
    Above,
    /// It has, but no line has met the horizontal origin yet.
    Waiting,
    /// Rows are being shown.
    Open,
    /// Every row has been shown. Nothing opens again until the next frame.
    Done,
}

/// The display's progress through the frame, and the line of characters the
/// chip has fetched.
///
/// The chip decides where its display is as the beam gets there, so a program
/// that writes registers 0, 1, 3 or 5 partway down the picture changes what
/// follows and not what came before. The vertical origin opens the rows, and
/// the horizontal origin opens each line, at most once.
///
/// [`Vic6560`]'s own serialised form leaves this out, so that saves made
/// before it existed still load. Save it beside the chip with
/// [`Vic6560::raster_state`], and give it back with
/// [`Vic6560::restore_raster_state`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RasterState {
    rows: Rows,
    /// Rows finished.
    row: u8,
    /// Scan line within the row.
    row_line: u8,
    /// Where the row's first character is in the screen matrix, in fetches:
    /// two to a character. See [`Vic6560::latch_row`].
    row_start: u16,
    /// The same for the line being fetched.
    line_start: u16,
    /// Glyph in the low byte and colour in the high byte of each character
    /// fetched for this line.
    cells: [u16; VISIBLE_CELLS],
    /// Reverse video as the last painted cycle left it. See [`REVERSE_DELAY`].
    reverse: bool,
}

/// The colours that apply while some pixels are painted.
///
/// A multicolour cell draws from four, and three of them are shared by the
/// whole line. Only the ink is per cell.
struct Colours {
    /// Register 15 bits 2-0. Also multicolour's `01`.
    border: u32,
    /// Register 15 bits 7-4.
    background: u32,
    /// Register 14 bits 7-4, and only multicolour uses it.
    auxiliary: u32,
    /// Register 15 bit 3 **clear**. The VIC-20 powers up with it set.
    reverse: bool,
}

impl Colours {
    /// `normal` under reverse video, `reversed` otherwise.
    ///
    /// Reverse swaps ink and paper, and in a multicolour cell it swaps the
    /// same pair: `00` and `10` trade places while the border and auxiliary
    /// colours stay put. MAME's `m_multiinverted` differs from `m_multi` in
    /// exactly those two entries.
    const fn reversible(reverse: bool, normal: u32, reversed: u32) -> u32 {
        if reverse { normal } else { reversed }
    }

    /// The colours a cell draws from, given its colour RAM and whether reverse
    /// video applies to it.
    const fn cell(&self, attribute: u8, reverse: bool) -> CellColours {
        let ink = VIC_PALETTE[(attribute & 0x07) as usize];
        // Colour RAM bit 3 puts the cell in multicolour: two bits a pixel,
        // four pixels a byte, each two dots wide, drawing from four colours
        // instead of two. Reading the bit as part of the colour index, which
        // is what this did until #1091, rendered every such cell as a solid
        // hi-res glyph somewhere in the bright half of the palette.
        if attribute & 0x08 != 0 {
            CellColours::Multicolour([
                Self::reversible(reverse, ink, self.background),
                self.border,
                Self::reversible(reverse, self.background, ink),
                self.auxiliary,
            ])
        } else {
            CellColours::Plain([
                Self::reversible(reverse, ink, self.background),
                Self::reversible(reverse, self.background, ink),
            ])
        }
    }
}

/// What the bits of a cell's glyph stand for.
enum CellColours {
    /// One bit a dot.
    Plain([u32; 2]),
    /// Two bits a pixel, each two dots wide.
    Multicolour([u32; 4]),
}

impl CellColours {
    /// The colour of dot `dot`, from the left, of the glyph row `bits`.
    const fn dot(&self, bits: u8, dot: u32) -> u32 {
        match self {
            Self::Plain(colours) => colours[(bits >> (7 - dot) & 1) as usize],
            Self::Multicolour(colours) => colours[(bits >> (6 - (dot / 2) * 2) & 3) as usize],
        }
    }
}

impl Vic6560 {
    /// Create a new VIC chip.
    ///
    /// `pal`: true for PAL (6561), false for NTSC (6560).
    #[must_use]
    pub fn new(pal: bool) -> Self {
        let (lines, cycles) = if pal { (312, 71) } else { (261, 65) };
        let cpu_clock = if pal { CPU_CLOCK_PAL } else { CPU_CLOCK_NTSC };
        let sample_rate = DEFAULT_SAMPLE_RATE;
        // VICE's output stage: a low-pass (R = 1k, C = 100nF, ~1591 Hz) followed
        // by a DC-blocking high-pass (R = 1k, C = 1uF, ~159 Hz). One-pole betas
        // derived from the per-sample timestep.
        let dt = 1.0 / sample_rate as f32;
        Self {
            framebuffer: vec![
                0xFF00_0000;
                (framebuffer_width(pal) * framebuffer_height(pal)) as usize
            ],
            fb_width: framebuffer_width(pal),
            regs: [0; 16],
            frame_complete: false,
            scanline: 0,
            pixel_x: 0,
            lines_per_frame: lines,
            cycles_per_line: cycles,
            rows: 0,
            columns: 0,
            fetch_cycle: None,
            fetched_character: 0,
            fetched_byte: None,
            raster: RasterState::default(),
            sound_ch: [SoundChannel::default(); 4],
            noise_lfsr: 0,
            noise_lfsr0_old: 0,
            accum: 0,
            accum_cycles: 0,
            cycle_in_sample: 0.0,
            cycles_per_sample: cpu_clock / sample_rate as f32,
            lowpass: 0.0,
            highpass: 0.0,
            lowpass_beta: dt / (dt + 1e-4),
            highpass_beta: dt / (dt + 1e-3),
            sample_rate,
            audio_buffer: Vec::new(),
        }
    }

    /// Read a VIC register.
    #[must_use]
    pub fn read(&self, addr: u8) -> u8 {
        let reg = (addr & 0x0F) as usize;
        match reg {
            // The raster counter is split across these two registers. VICE's
            // `vic_read` and the MiSTer m6561 core both expose bit 0 in
            // register 3 bit 7 and the remaining bits in register 4.
            0x03 => ((self.raster_line() as u8 & 1) << 7) | (self.regs[reg] & 0x7F),
            0x04 => (self.raster_line() >> 1) as u8,
            _ => self.regs[reg],
        }
    }

    /// The raster line registers 3 and 4 report, which on the 6560 is not
    /// the line being drawn.
    ///
    /// The 6561 changes its reported line where the drawn line changes. The
    /// 6560 changes it [`NTSC_RASTER_LEAD`] cycles earlier, in the middle of
    /// the line before, and holds line 0 back for [`NTSC_LINE_0_DELAY`] cycles,
    /// reporting line 261 meanwhile. See those constants for the evidence.
    #[must_use]
    fn raster_line(&self) -> u32 {
        if self.lines_per_frame == lines_per_frame(true) {
            return self.scanline;
        }
        let ahead = self.pixel_x + NTSC_RASTER_LEAD;
        let (line, cycle) = if ahead >= self.cycles_per_line {
            (
                (self.scanline + 1) % self.lines_per_frame,
                ahead - self.cycles_per_line,
            )
        } else {
            (self.scanline, ahead)
        };
        if line == 0 && cycle < NTSC_LINE_0_DELAY {
            self.lines_per_frame
        } else {
            line
        }
    }

    /// Write a VIC register.
    pub fn write(&mut self, addr: u8, value: u8) {
        let reg = (addr & 0x0F) as usize;
        self.regs[reg] = value;
    }

    /// Runs `cycles` cycles, exactly as that many calls to
    /// [`tick`](Self::tick) would while the memory behind the callbacks stays
    /// the same.
    pub fn run(
        &mut self,
        cycles: u32,
        read_screen: impl Fn(u16) -> u8,
        read_colour: impl Fn(u16) -> u8,
        read_char_rom: impl Fn(u16) -> u8,
    ) {
        self.run_sound(cycles);
        let mut left = cycles;
        while left != 0 {
            // The first cycles of a line latch the counts, and the last one
            // moves to the next, so those go one at a time.
            let same_line = self.cycles_per_line - 1 - self.pixel_x;
            if self.pixel_x < 2 || same_line == 0 {
                self.tick_video(&read_screen, &read_colour, &read_char_rom);
                left -= 1;
                continue;
            }
            let cycles = left.min(same_line);
            self.advance(cycles, &read_screen, &read_colour, &read_char_rom);
            left -= cycles;
        }
    }

    /// How many cycles until [`take_frame_complete`](Self::take_frame_complete)
    /// next has a frame to report, counting the one that completes it.
    #[must_use]
    pub const fn cycles_to_frame_end(&self) -> u32 {
        (self.lines_per_frame - self.scanline) * self.cycles_per_line - self.pixel_x
    }

    /// Which 1 KiB blocks of the chip's 16 KiB can reach the picture with the
    /// registers as they are, one bit each from the bottom. A write to any
    /// other block does not matter to it.
    ///
    /// Colour RAM has its own bus and is not included.
    #[must_use]
    pub fn displayed_blocks(&self) -> u16 {
        // The counts latched for this line and frame can differ from the
        // registers, which the next ones will use.
        let columns = self.columns.max(u32::from(self.regs[2] & 0x7F));
        let rows = self.rows.max(u32::from((self.regs[3] & 0x7E) >> 1));
        // Rows cut short or with another column count move the ones below, so
        // count on from the row in hand. One more line can follow the last.
        let cells = u32::from(self.raster.row_start / 2) + columns * (rows + 2);
        let blocks = |base: u16, bytes: u32| {
            let first = u32::from(base) >> 10;
            let last = (u32::from(base) + bytes.max(1) - 1) >> 10;
            (first..=last).fold(0_u16, |blocks, block| blocks | 1 << (block & 15))
        };
        blocks(self.screen_base(), cells) | blocks(self.glyph_base(), 256 * self.char_height())
    }

    /// Tick one VIC cycle. Call with callbacks for reading screen RAM,
    /// colour RAM, and character ROM.
    pub fn tick(
        &mut self,
        read_screen: impl Fn(u16) -> u8,
        read_colour: impl Fn(u16) -> u8,
        read_char_rom: impl Fn(u16) -> u8,
    ) -> bool {
        // The VIC clocks its sound once per machine cycle, same clock as video.
        self.clock_sound();
        self.tick_video(&read_screen, &read_colour, &read_char_rom)
    }

    /// The video half of [`tick`](Self::tick).
    fn tick_video(
        &mut self,
        read_screen: &impl Fn(u16) -> u8,
        read_colour: &impl Fn(u16) -> u8,
        read_char_rom: &impl Fn(u16) -> u8,
    ) -> bool {
        if self.pixel_x + 1 < self.cycles_per_line {
            self.advance(1, read_screen, read_colour, read_char_rom);
            return false;
        }
        self.next_line(read_screen, read_colour, read_char_rom)
    }

    /// Take the counts the chip reads once rather than continuously.
    ///
    /// The number of columns is read once a line, in its cycle 1, so a write
    /// to register 2 partway along a line takes effect on the next. VICE's
    /// `vic_cycle_latch_columns` takes it in raster cycle 1 too. VICE's
    /// `vic6561/test36866-1` changes the count mid-line and prints that the
    /// screen "should display 22 columns in each line"; reading the register
    /// for every pixel cut its first two rows short.
    ///
    /// The number of text rows is read once a frame, near the start of line 0,
    /// so a frame keeps the row count it began with whatever register 3 says
    /// later. VICE's `vic_cycle_latch_rows` takes it in raster cycle 2 of line
    /// 0, and so does this chip. VICE's `vic6561/test36867-2` sets 7 rows only
    /// for a moment around line 0 and prints that "only 7 lines should be
    /// displayed"; reading the register for every line showed all 23.
    ///
    /// The survey against VICE (#362) pins both cycles with these
    /// VIA-timed programs. Rows: cycle 1 shows test36867-2 all 23 lines and
    /// cycle 3 shows test36867-1 ("all 23 lines") only 7. Columns: cycle 0
    /// cuts test36866-1's rows short and cycle 2 loses 716 pixels of
    /// test36866-2.
    ///
    /// The Programmer's Reference Guide gives the registers' meaning — bits
    /// 0-6 of 36866 are the number of columns and bits 1-6 of 36867 the number
    /// of rows (pp. 213-214) — but not when the chip reads them.
    fn latch_counts(&mut self) {
        if self.pixel_x == 1 {
            self.columns = u32::from(self.regs[2] & 0x7F);
        }
        if self.scanline == 0 && self.pixel_x == 2 {
            self.rows = u32::from((self.regs[3] & 0x7E) >> 1);
        }
    }

    /// The byte the chip fetched this cycle, or `None` when it fetched
    /// nothing.
    ///
    /// The chip drives the video data bus with this, so a machine whose CPU
    /// reads an address nothing answers can see it.
    #[must_use]
    pub const fn fetched_byte(&self) -> Option<u8> {
        self.fetched_byte
    }

    /// Run `cycles` cycles that all belong to the current line.
    fn advance(
        &mut self,
        cycles: u32,
        read_screen: &impl Fn(u16) -> u8,
        read_colour: &impl Fn(u16) -> u8,
        read_char_rom: &impl Fn(u16) -> u8,
    ) {
        self.open_rows();
        let first = self.pixel_x + 1;
        self.pixel_x += cycles;

        let origin = self.origin_x();
        if let Some(cycle) = &mut self.fetch_cycle {
            *cycle += cycles;
        } else if (first..=self.pixel_x).contains(&origin) && self.rows_showing() {
            self.raster.rows = Rows::Open;
            self.fetch_cycle = Some(self.pixel_x - origin);
        }

        self.latch_counts();
        self.fetch(cycles, read_screen, read_colour, read_char_rom);
        self.latch_row();
        self.paint(first);
    }

    /// Run the cycle that moves to the next line, and report whether it
    /// completes the frame.
    fn next_line(
        &mut self,
        read_screen: &impl Fn(u16) -> u8,
        read_colour: &impl Fn(u16) -> u8,
        read_char_rom: &impl Fn(u16) -> u8,
    ) -> bool {
        self.open_rows();
        self.pixel_x = 0;

        // A line that is still fetching gets this cycle too.
        if let Some(cycle) = &mut self.fetch_cycle {
            *cycle += 1;
        }
        self.fetch(1, read_screen, read_colour, read_char_rom);
        self.latch_row();
        self.fetch_cycle = None;

        self.scanline += 1;
        if self.scanline >= self.lines_per_frame {
            self.scanline = 0;
            self.frame_complete = true;
            self.raster = RasterState {
                reverse: self.raster.reverse,
                ..RasterState::default()
            };
            return true;
        }

        // An origin of 0 opens the line before the row count is looked at, so
        // one more line shows below the last row.
        let opens = self.origin_x() == 0 && self.rows_showing();
        if self.raster.rows == Rows::Open {
            if self.on_last_row_line() {
                self.raster.row_line = 0;
                self.raster.row += 1;
                if u32::from(self.raster.row) == self.rows {
                    self.raster.rows = Rows::Done;
                }
            } else {
                self.raster.row_line += 1;
            }
        }
        if opens {
            if self.raster.rows == Rows::Waiting {
                self.raster.rows = Rows::Open;
            }
            self.fetch_cycle = Some(0);
        }
        false
    }

    /// Open the rows if the raster is on the vertical origin.
    ///
    /// Any cycle of the origin's two lines will do, so a write to register 1
    /// partway through them still counts.
    fn open_rows(&mut self) {
        if self.raster.rows == Rows::Above && u32::from(self.regs[1]) == self.scanline >> 1 {
            self.raster.rows = if self.rows == 0 {
                Rows::Done
            } else {
                Rows::Waiting
            };
        }
    }

    /// Whether a line that meets the horizontal origin shows characters.
    const fn rows_showing(&self) -> bool {
        matches!(self.raster.rows, Rows::Waiting | Rows::Open)
    }

    /// Whether this is the last scan line of a row of text.
    const fn on_last_row_line(&self) -> bool {
        let last = self.char_height() - 1;
        self.raster.row_line as u32 & last == last
    }

    /// The fetches this line has made.
    fn fetches(&self) -> u32 {
        self.fetch_cycle
            .map_or(0, |cycle| (cycle + 1).saturating_sub(FETCH_DELAY))
            .min(self.columns * 2)
    }

    /// Make the last `cycles` cycles' fetches, if the line has any: a
    /// character code with its colour, then its glyph, for each column in
    /// turn. See [`FETCH_DELAY`].
    ///
    /// The registers that say where to fetch from are read for every fetch.
    /// VICE's `vic6561/testmemfetch` programs change register 5 along a line
    /// and print which columns should differ.
    ///
    /// Lines above and below the framebuffer's window fetch too, because the
    /// window is what a set shows and not what the chip does.
    fn fetch(
        &mut self,
        cycles: u32,
        read_screen: &impl Fn(u16) -> u8,
        read_colour: &impl Fn(u16) -> u8,
        read_char_rom: &impl Fn(u16) -> u8,
    ) {
        self.fetched_byte = None;
        let Some(now) = self.fetch_cycle else {
            return;
        };
        let end = self.fetches();
        let start = (now + 1).saturating_sub(cycles + FETCH_DELAY).min(end);
        if start == 0 && end != 0 {
            self.raster.line_start = self.raster.row_start;
        }
        let matrix = self
            .screen_base()
            .wrapping_add(self.raster.line_start.div_ceil(2));
        let glyph_line = u32::from(self.raster.row_line) & (self.char_height() - 1);
        for fetch in start..end {
            let column = fetch / 2;
            let address = matrix.wrapping_add(column as u16);
            let byte = if fetch % 2 == 0 {
                self.fetched_character = read_screen(address);
                self.fetched_character
            } else {
                let offset = u32::from(self.fetched_character) * self.char_height() + glyph_line;
                read_char_rom(self.glyph_base().wrapping_add(offset as u16))
            };
            if let Some(cell) = self.raster.cells.get_mut(column as usize) {
                *cell = if fetch % 2 == 0 {
                    *cell & 0x00FF | u16::from(read_colour(address)) << 8
                } else {
                    *cell & 0xFF00 | u16::from(byte)
                };
            }
            self.fetched_byte = Some(byte);
        }
        if now >= FETCH_DELAY + self.columns * 2 {
            self.fetched_byte = None;
        }
    }

    /// On a row's last line, remember how far the line has got, which is where
    /// the next row starts.
    ///
    /// So a row that the end of the line cuts short moves every row below it.
    /// tokra's `vic_9000test` photographs of a real 6561 show this for 19
    /// positions of the display. With register 0 at `x` from 25 up, each row
    /// advances by `68 - x` fetches, two to a character. That is one fetch more
    /// than the line has cycles for, so the last one falls in the next line's
    /// first cycle. An odd count carries its half character over: with register
    /// 0 at 27 the rows advance by 21, 20 and 21 characters, from 41 fetches
    /// each. A row that starts on a half shows the character after it.
    ///
    /// The photographs for 28, 36, 44 and 52 show a further jump after the
    /// first cut row, of 8 or 144 characters. Its cause isn't known and this
    /// does not model it. Lines that never meet the horizontal origin count
    /// towards a row's height but leave its start alone, as the photograph for
    /// 68 shows.
    fn latch_row(&mut self) {
        let fetches = self.fetches();
        if fetches != 0 && self.on_last_row_line() {
            self.raster.row_start = self.raster.line_start.wrapping_add(fetches as u16);
        }
    }

    /// Paint what the chip puts out in every cycle from `first` to the current
    /// one. See [`OUTPUT_DELAY`].
    ///
    /// Every pixel of the window is written every line: border outside the
    /// display and characters inside.
    ///
    /// The window starts and ends far enough inside the line that none of the
    /// pixels left over for the next line's first cycles are in it. A
    /// character is always fetched before its first pixel is due, so painting
    /// many cycles after fetching for all of them changes nothing.
    fn paint(&mut self, first: u32) {
        let colours = self.colours();
        let trailing = std::mem::replace(&mut self.raster.reverse, colours.reverse);
        let pal = self.lines_per_frame == lines_per_frame(true);
        let Some(fb_y) = self
            .scanline
            .checked_sub(window_first_line(pal))
            .filter(|y| *y < framebuffer_height(pal))
        else {
            return;
        };
        let window = window_first_pixel(pal) as i32;
        let pixel = |cycle: u32| (cycle * PIXELS_PER_CYCLE) as i32 - OUTPUT_DELAY;
        let output = pixel(first) - 3;
        let from = output.max(window);
        let to = (pixel(self.pixel_x) + 1).min(window + self.fb_width as i32);
        if from >= to {
            return;
        }
        let cells = (self.fetches() / 2).min(VISIBLE_CELLS as u32) as i32;
        let row = (fb_y * self.fb_width) as i32 - window;
        let pixels = &mut self.framebuffer[(row + from) as usize..(row + to) as usize];
        pixels.fill(colours.border);

        let Some(cycle) = self.fetch_cycle else {
            return;
        };
        let left = ((self.pixel_x - cycle) * PIXELS_PER_CYCLE) as i32;
        let end = to.min(left + cells * 8);
        let changes = if trailing == colours.reverse {
            from
        } else {
            output + REVERSE_DELAY
        };
        let mut x = from.max(left);
        while x < end {
            let cell = self.raster.cells[((x - left) / 8) as usize];
            let bits = cell as u8;
            let mut stop = end.min(x + 8 - (x - left) % 8);
            let mut reverse = colours.reverse;
            if x < changes {
                stop = stop.min(changes);
                reverse = trailing;
            }
            let cell_colours = colours.cell((cell >> 8) as u8, reverse);
            for x in x..stop {
                let dot = (x - left) as u32 % 8;
                pixels[(x - from) as usize] = cell_colours.dot(bits, dot);
            }
            x = stop;
        }
    }

    /// Register 0's horizontal origin, in cycles.
    fn origin_x(&self) -> u32 {
        u32::from(self.regs[0] & 0x7F)
    }

    /// Scan lines in a row of text, from register 3.
    const fn char_height(&self) -> u32 {
        if self.regs[3] & 0x01 == 0 { 8 } else { 16 }
    }

    /// Where registers 2 and 5 put the screen matrix.
    fn screen_base(&self) -> u16 {
        (u16::from(self.regs[5]) & 0xF0) << 6 | (u16::from(self.regs[2]) & 0x80) << 2
    }

    /// Where register 5 puts the character glyphs.
    fn glyph_base(&self) -> u16 {
        (u16::from(self.regs[5]) & 0x0F) << 10
    }

    /// The colours the registers say.
    ///
    /// The border is register 15's low **three** bits. Bit 3 is the
    /// reverse-video flag, and reading four bits made a program that toggled
    /// reverse change the border colour with it.
    fn colours(&self) -> Colours {
        let register = self.regs[0x0F];
        Colours {
            border: VIC_PALETTE[(register & 0x07) as usize],
            background: VIC_PALETTE[(register >> 4) as usize],
            auxiliary: VIC_PALETTE[(self.regs[0x0E] >> 4) as usize],
            reverse: register & 0x08 == 0,
        }
    }

    /// The display's progress, to save beside the chip.
    #[must_use]
    pub const fn raster_state(&self) -> &RasterState {
        &self.raster
    }

    /// Put back the display's progress after loading the chip, or, with
    /// `None`, work it out for a save made before it was recorded.
    ///
    /// Working it out assumes the registers have held still since the top of
    /// the frame, which is how the chip used to be modelled. It is exact at a
    /// frame's start. Part of the way along a line, the characters already
    /// fetched are lost, and any not yet painted show as paper.
    pub fn restore_raster_state(&mut self, state: Option<RasterState>) {
        self.raster = state.unwrap_or_else(|| self.resumed_raster_state());
    }

    fn resumed_raster_state(&self) -> RasterState {
        let mut state = RasterState::default();
        let origin = u32::from(self.regs[1]) * 2;
        if let Some(line) = self.scanline.checked_sub(origin)
            && self.rows != 0
        {
            let row = (line / self.char_height()).min(self.rows);
            state.rows = if row == self.rows {
                Rows::Done
            } else {
                Rows::Open
            };
            state.row = row as u8;
            state.row_line = (line % self.char_height()) as u8;
            state.row_start = (row * self.columns * 2) as u16;
            state.line_start = state.row_start;
        }
        state.reverse = self.colours().reverse;
        state
    }

    /// Take the frame-complete flag.
    pub fn take_frame_complete(&mut self) -> bool {
        let result = self.frame_complete;
        self.frame_complete = false;
        result
    }

    /// Reference to the framebuffer.
    #[must_use]
    pub fn framebuffer(&self) -> &[u32] {
        &self.framebuffer
    }

    /// Framebuffer width — the window this chip's region displays.
    #[must_use]
    pub fn framebuffer_width(&self) -> u32 {
        self.fb_width
    }

    /// Framebuffer height, read off the buffer so it cannot disagree with it.
    #[must_use]
    pub fn framebuffer_height(&self) -> u32 {
        self.framebuffer.len() as u32 / self.fb_width
    }

    /// Border either side of the active area.
    #[must_use]
    pub fn border_left(&self) -> u32 {
        (self.fb_width - ACTIVE_WIDTH) / 2
    }

    /// Border above the active area.
    #[must_use]
    pub fn border_top(&self) -> u32 {
        (self.framebuffer_height() - ACTIVE_HEIGHT) / 2
    }

    /// Current registers (for observation).
    #[must_use]
    pub fn regs(&self) -> &[u8; 16] {
        &self.regs
    }

    /// The host sample rate the chip's audio is resampled to.
    #[must_use]
    pub const fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Drains the host-rate audio samples produced since the last call
    /// (mono, f32 in `[-1.0, 1.0]`). The runtime pumps these into the sink.
    #[must_use]
    pub fn take_audio(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.audio_buffer)
    }

    /// Clock the sound `cycles` times. Between the cycles that move a voice or
    /// finish a sample, the level only accumulates.
    fn run_sound(&mut self, cycles: u32) {
        let mut left = cycles;
        while left != 0 {
            let voices = self.sound_ch.iter().map(|voice| i32::from(voice.ctr) - 1);
            let sample = (self.cycles_per_sample - self.cycle_in_sample).ceil() as i32 - 1;
            let quiet = voices
                .fold(sample, i32::min)
                .max(0)
                .unsigned_abs()
                .min(left);
            if quiet == 0 {
                self.clock_sound();
                left -= 1;
                continue;
            }
            for voice in &mut self.sound_ch {
                voice.ctr -= quiet as i16;
                self.accum += i32::from(voice.out) * quiet as i32;
            }
            self.accum_cycles += quiet as i32;
            // Exact: the count stays below 32, and is a multiple of 2^-19.
            self.cycle_in_sample += quiet as f32;
            left -= quiet;
        }
    }

    /// Advances the four sound sources by one machine cycle and, when a host
    /// sample period has elapsed, mixes and emits one output sample. Mirrors
    /// VICE 3.10 `vic20sound.c::vic_sound_clock` (per-cycle path).
    fn clock_sound(&mut self) {
        for (j, &chspeed) in CH_SPEED.iter().enumerate() {
            let reg = self.regs[0x0A + j];
            self.sound_ch[j].ctr -= 1;
            if self.sound_ch[j].ctr <= 0 {
                // Reload from the inverted low 7 bits (zero folds to 128),
                // shifted by the channel's divider.
                let inv = (!reg) & 0x7F;
                let reload = if inv != 0 { inv } else { 128 };
                self.sound_ch[j].ctr += i16::from(reload) << chspeed;

                let enabled = (reg & 0x80) >> 7; // 0 or 1
                // The noise channel only clocks its shift register on a rising
                // edge of the noise LFSR's LSB; the tone channels clock always.
                let noise_edge = (self.noise_lfsr & 1) != 0 && self.noise_lfsr0_old == 0;
                if j != 3 || noise_edge {
                    let shift = self.sound_ch[j].shift;
                    let feedback = (((shift & 0x80) >> 7) ^ 1) & enabled;
                    self.sound_ch[j].shift = (shift << 1) | feedback;
                }

                if j == 3 {
                    // 16-bit noise LFSR (VICE taps 3/12/14/15, gated by enable).
                    let l = self.noise_lfsr;
                    let gate1 = ((l >> 3) & 1) ^ ((l >> 12) & 1);
                    let gate2 = ((l >> 14) & 1) ^ ((l >> 15) & 1);
                    let gate3 = (gate1 ^ gate2) ^ 1;
                    let gate4 = (gate3 & u16::from(enabled)) ^ 1;
                    self.noise_lfsr0_old = (l & 1) as u8;
                    self.noise_lfsr = (l << 1) | gate4;
                }

                let mask = if j == 3 { enabled } else { 1 };
                self.sound_ch[j].out = self.sound_ch[j].shift & mask;
            }
            self.accum += i32::from(self.sound_ch[j].out);
        }
        self.accum_cycles += 1;

        self.cycle_in_sample += 1.0;
        if self.cycle_in_sample >= self.cycles_per_sample {
            self.cycle_in_sample -= self.cycles_per_sample;
            self.emit_sample();
        }
    }

    /// Mixes the accumulated output over the elapsed sample window through the
    /// master volume, the nonlinear DAC table, and the RC filter network, and
    /// pushes one host sample.
    fn emit_sample(&mut self) {
        let volume = i32::from(self.regs[0x0E] & 0x0F);
        // Average output level over the window, scaled to 0..=28 (four sources
        // times seven), as VICE feeds the DAC.
        let level = if self.accum_cycles > 0 {
            (self.accum * 7) / self.accum_cycles
        } else {
            0
        };
        let index = ((level + 1) * volume) as usize;
        let voltage = VOLTAGE_FUNCTION[index.min(VOLTAGE_FUNCTION.len() - 1)];

        // VICE order: read the filtered output, then advance both poles.
        let output = self.lowpass - self.highpass;
        self.highpass += self.highpass_beta * (self.lowpass - self.highpass);
        self.lowpass += self.lowpass_beta * (voltage - self.lowpass);

        self.audio_buffer.push((output / 32768.0).clamp(-1.0, 1.0));
        self.accum = 0;
        self.accum_cycles = 0;
    }
}

impl Default for Vic6560 {
    fn default() -> Self {
        Self::new(true)
    }
}

/// VIC-20 colour palette (ARGB32), indexed by the VIC-I's 4-bit colour
/// number. Public so that a comparison can classify a framebuffer pixel back
/// to the colour the chip chose (the VICE survey, #362) rather than compare
/// RGB values between emulators with different palettes.
pub static VIC_PALETTE: [u32; 16] = [
    0xFF00_0000, // 0  Black
    0xFFFF_FFFF, // 1  White
    0xFF78_2922, // 2  Red
    0xFF87_D6DD, // 3  Cyan
    0xFFAA_5FB6, // 4  Purple
    0xFF55_A049, // 5  Green
    0xFF40_31A2, // 6  Blue
    0xFFBF_CE72, // 7  Yellow
    0xFFAA_7449, // 8  Orange
    0xFFEA_B489, // 9  Light Orange
    0xFFB8_6962, // 10 Light Red
    0xFFC7_FFFF, // 11 Light Cyan
    0xFFEA_9FF6, // 12 Light Purple
    0xFF94_E089, // 13 Light Green
    0xFF87_71F2, // 14 Light Blue
    0xFFFF_FFB2, // 15 Light Yellow
];

/// The VIC-I output stage's nonlinear DAC voltage table, ported verbatim
/// from VICE 3.10 `vic20sound.c` (`voltagefunction[]`, by Rasanen &
/// Heikkila, GPL-2.0-or-later). Indexed by `(mixed_level + 1) * volume`; it
/// models the RC/op-amp output network's non-linearity so loudness tracks the
/// hardware rather than rising linearly.
///
/// The literals are copied verbatim from VICE's `float` table; the extra digits
/// round to the same `f32`, so precision-trimming them would only risk drifting
/// from the reference — hence the `excessive_precision` allow.
#[rustfmt::skip]
#[allow(clippy::excessive_precision)]
static VOLTAGE_FUNCTION: [f32; 436] = [
    0.00, 148.28, 296.55, 735.97, 914.88, 1126.89, 1321.86, 1503.07, 1603.50, 1758.00, 1913.98, 2070.94,
    2220.36, 2342.91, 2488.07, 3188.98, 3285.76, 3382.53, 3479.31, 3576.08, 3672.86, 3769.63, 3866.41, 3963.18,
    4059.96, 4248.10, 4436.24, 4624.38, 4812.53, 5000.67, 5188.81, 5192.91, 5197.00, 5338.52, 5480.04, 5621.56,
    5763.07, 5904.59, 6046.11, 6187.62, 6329.14, 6609.31, 6889.47, 7169.64, 7449.80, 7729.97, 7809.36, 7888.75,
    7968.13, 8047.52, 8126.91, 8206.30, 8285.69, 8365.07, 8444.46, 8523.85, 8603.24, 8905.93, 9208.63, 9511.32,
    9814.02, 9832.86, 9851.70, 9870.54, 9889.38, 9908.22, 9927.07, 9945.91, 9964.75, 9983.59, 10002.43, 10021.27,
    10040.12, 10787.23, 11534.34, 12281.45, 12284.98, 12288.50, 12292.03, 12295.56, 12299.09, 12302.62, 12306.15, 12309.68,
    12313.21, 12316.74, 12320.26, 12323.79, 12327.32, 13113.05, 13898.78, 13910.58, 13922.39, 13934.19, 13945.99, 13957.80,
    13969.60, 13981.40, 13993.21, 14005.01, 14016.81, 14028.62, 14040.42, 14052.22, 14064.03, 16926.31, 16987.04, 17047.77,
    17108.50, 17169.23, 17229.96, 17290.69, 17351.42, 17412.15, 17472.88, 17533.61, 17594.34, 17655.07, 17715.80, 17776.53,
    17837.26, 18041.51, 18245.77, 18450.02, 18654.28, 18858.53, 19062.78, 19267.04, 19471.29, 19675.55, 19879.80, 20084.05,
    20288.31, 20417.74, 20547.17, 20676.61, 20774.26, 20871.91, 20969.55, 21067.20, 21164.85, 21262.50, 21360.15, 21457.80,
    21555.45, 21653.09, 21750.74, 21848.39, 21946.04, 22043.69, 22141.34, 22212.33, 22283.33, 22354.33, 22425.33, 22496.32,
    22567.32, 22638.32, 22709.32, 22780.31, 22851.31, 22922.31, 22993.31, 23064.30, 23135.30, 23206.30, 23255.45, 23304.60,
    23353.75, 23402.91, 23452.06, 23501.21, 23550.36, 23599.51, 23648.67, 23768.81, 23888.96, 24009.11, 24129.26, 24249.41,
    24369.56, 24451.92, 24534.28, 24616.63, 24698.99, 24781.35, 24863.70, 24946.06, 25028.42, 25110.77, 25193.13, 25275.49,
    25357.84, 25440.20, 25522.56, 25604.92, 25658.87, 25712.83, 25766.79, 25820.75, 25874.71, 25928.66, 25982.62, 26036.58,
    26090.54, 26144.49, 26198.45, 26252.41, 26306.37, 26360.33, 26414.28, 26501.23, 26588.17, 26675.12, 26762.06, 26849.01,
    26935.95, 27022.90, 27109.84, 27196.78, 27283.73, 27370.67, 27457.62, 27544.56, 27631.51, 27718.45, 27726.89, 27735.33,
    27743.78, 27752.22, 27760.66, 27769.10, 27777.54, 27785.98, 27794.43, 27802.87, 27811.31, 27819.75, 27828.19, 27836.63,
    27845.08, 27853.52, 27861.96, 27870.40, 27878.84, 27887.28, 27895.73, 27904.17, 27912.61, 27921.05, 27929.49, 27937.93,
    27946.38, 27954.82, 27963.26, 27971.70, 27980.14, 27988.58, 27997.03, 28005.47, 28013.91, 28022.35, 28030.79, 28039.23,
    28047.68, 28056.12, 28064.56, 28073.00, 28081.44, 28089.88, 28098.33, 28106.77, 28115.21, 28123.65, 28132.09, 28140.53,
    28148.98, 28157.42, 28165.86, 28174.30, 28182.74, 28191.18, 28199.63, 28208.07, 28216.51, 28224.95, 28233.39, 28241.83,
    28250.28, 28258.72, 28267.16, 28275.60, 28284.04, 28292.48, 28300.93, 28309.37, 28317.81, 28326.25, 28334.69, 28343.13,
    28351.58, 28360.02, 28368.46, 28376.90, 28385.34, 28393.78, 28402.23, 28410.67, 28419.11, 28427.55, 28435.99, 28444.43,
    28452.88, 28461.32, 28469.76, 28478.20, 28486.64, 28495.08, 28503.53, 28511.97, 28520.41, 28528.85, 28537.29, 28545.73,
    28554.18, 28562.62, 28571.06, 28579.50, 28587.94, 28596.38, 28604.83, 28613.27, 28621.71, 28630.15, 28638.59, 28647.03,
    28655.48, 28663.92, 28672.36, 28680.80, 28689.24, 28697.68, 28706.13, 28714.57, 28723.01, 28731.45, 28739.89, 28748.33,
    28756.78, 28765.22, 28773.66, 28782.10, 28790.54, 28798.98, 28807.43, 28815.87, 28824.31, 28832.75, 28841.19, 28849.63,
    28858.08, 28866.52, 28874.96, 28883.40, 28891.84, 28900.28, 28908.73, 28917.17, 28925.61, 28934.05, 28942.49, 28950.93,
    28959.38, 28967.82, 28976.26, 28984.70, 28993.14, 29001.58, 29010.03, 29018.47, 29026.91, 29035.35, 29043.79, 29052.23,
    29060.68, 29069.12, 29077.56, 29086.00, 29094.44, 29102.88, 29111.33, 29119.77, 29128.21, 29136.65, 29145.09, 29153.53,
    29161.98, 29170.42, 29178.86, 29187.30, 29195.74, 29204.18, 29212.63, 29221.07, 29229.51, 29237.95, 29246.39, 29254.83,
    29263.28, 29271.72, 29280.16, 29288.60, 29297.04, 29305.48, 29313.93, 29322.37, 29330.81, 29339.25, 29347.69, 29356.13,
    29364.58, 29373.02, 29381.46, 29389.90, 29398.34, 29406.78, 29415.23, 29423.67, 29432.11, 29440.55, 29448.99, 29457.43,
    29465.88, 29474.32, 29482.76, 29491.20,
];

#[cfg(test)]
mod sound_tests {
    use super::*;

    /// ~0.1 s of NTSC machine cycles — enough audio for a stable pitch measure.
    const TENTH_SEC: usize = 102_272;

    /// Clocks the chip `cycles` machine cycles (via `tick`, which clocks sound)
    /// with inert video callbacks, and drains the produced host samples.
    fn render_audio(vic: &mut Vic6560, cycles: usize) -> Vec<f32> {
        for _ in 0..cycles {
            vic.tick(|_| 0, |_| 0, |_| 0);
        }
        vic.take_audio()
    }

    fn peak_to_peak(samples: &[f32]) -> f32 {
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for &s in samples {
            lo = lo.min(s);
            hi = hi.max(s);
        }
        if samples.is_empty() { 0.0 } else { hi - lo }
    }

    fn zero_crossings(samples: &[f32]) -> usize {
        samples
            .windows(2)
            .filter(|w| (w[0] <= 0.0) != (w[1] <= 0.0))
            .count()
    }

    #[test]
    fn silent_at_power_on() {
        let mut vic = Vic6560::new(false);
        let out = render_audio(&mut vic, TENTH_SEC);
        assert!(
            !out.is_empty(),
            "the chip should still emit samples when silent"
        );
        assert!(
            peak_to_peak(&out) < 1e-3,
            "no enabled voice should be silent, got p2p {}",
            peak_to_peak(&out)
        );
    }

    #[test]
    fn volume_zero_mutes_an_enabled_tone() {
        let mut vic = Vic6560::new(false);
        vic.write(0x0A, 0xE0); // bass voice enabled, mid pitch
        vic.write(0x0E, 0x00); // master volume 0
        let out = render_audio(&mut vic, TENTH_SEC);
        assert!(
            peak_to_peak(&out) < 1e-3,
            "volume 0 must mute an enabled voice, got p2p {}",
            peak_to_peak(&out)
        );
    }

    #[test]
    fn enabled_tone_is_audible_and_oscillates() {
        let mut vic = Vic6560::new(false);
        vic.write(0x0A, 0xE0); // bass voice enabled
        vic.write(0x0E, 0x0F); // full volume
        let out = render_audio(&mut vic, TENTH_SEC);
        assert!(
            peak_to_peak(&out) > 0.01,
            "an enabled tone should be audible, got p2p {}",
            peak_to_peak(&out)
        );
        assert!(
            zero_crossings(&out) > 10,
            "a tone should oscillate, got {} zero-crossings",
            zero_crossings(&out)
        );
    }

    #[test]
    fn higher_frequency_register_raises_pitch() {
        // reload = (~reg) & 127, so a larger register value → smaller reload →
        // the voice clocks faster → higher pitch. Compare zero-crossing rates.
        let mut low = Vic6560::new(false);
        low.write(0x0C, 0x90);
        low.write(0x0E, 0x0F);
        let low_x = zero_crossings(&render_audio(&mut low, TENTH_SEC));

        let mut high = Vic6560::new(false);
        high.write(0x0C, 0xF0);
        high.write(0x0E, 0x0F);
        let high_x = zero_crossings(&render_audio(&mut high, TENTH_SEC));

        assert!(
            high_x > low_x,
            "raising the frequency register must raise pitch: low={low_x} high={high_x}"
        );
    }

    #[test]
    fn noise_voice_is_audible() {
        let mut vic = Vic6560::new(false);
        vic.write(0x0D, 0xF0); // noise voice enabled
        vic.write(0x0E, 0x0F);
        let out = render_audio(&mut vic, TENTH_SEC);
        assert!(
            peak_to_peak(&out) > 0.01,
            "the noise voice should be audible, got p2p {}",
            peak_to_peak(&out)
        );
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    const PAL: bool = true;

    /// The KERNAL's own register values: origin 12/38, 22 columns of 23 rows,
    /// screen and character generator at zero, background 1, border 3.
    fn stock(vic: &mut Vic6560) {
        vic.write(0x00, 12);
        vic.write(0x01, 38);
        vic.write(0x02, 0x80 | 22);
        vic.write(0x03, 23 << 1);
        vic.write(0x05, 0xF0);
        vic.write(0x0F, 0x1B);
    }

    /// Every cell holds character 1 in colour 2, and character 1's glyph is
    /// solid at both character heights — so a display pixel is colour 2, paper
    /// is colour 1 and border is colour 3, all distinguishable.
    fn run_frame(vic: &mut Vic6560) {
        let cycles = 71 * lines_per_frame(PAL);
        for _ in 0..cycles {
            vic.tick(
                |_| 1,
                |_| 2,
                |addr| if (8..32).contains(&addr) { 0xFF } else { 0x00 },
            );
        }
    }

    /// The same, with the colour RAM and character generator supplied — the
    /// two the multicolour tests need to vary.
    fn run_frame_with(
        vic: &mut Vic6560,
        colour: impl Fn(u16) -> u8 + Copy,
        char_rom: impl Fn(u16) -> u8 + Copy,
    ) {
        for _ in 0..71 * lines_per_frame(PAL) {
            vic.tick(|_| 1, colour, char_rom);
        }
    }

    fn pixel(vic: &Vic6560, x: u32, y: u32) -> u32 {
        vic.framebuffer()[(y * vic.framebuffer_width() + x) as usize]
    }

    /// Where [`stock`] puts the display's top-left pixel, derived from the
    /// registers it writes rather than from the border constants.
    ///
    /// It is 28 across and 52 down on PAL. The vertical figure is exactly
    /// [`border_top`]; the horizontal one is a pixel right of [`border_left`],
    /// because the KERNAL's origin is where it is and the window's is where
    /// MAME says. A pixel is not worth fitting a constant to hide.
    fn stock_origin() -> (u32, u32) {
        (
            12 * PIXELS_PER_CYCLE - window_first_pixel(PAL),
            38 * 2 - window_first_line(PAL),
        )
    }

    /// #361: registers 3 and 4 expose the live raster counter, not the bytes
    /// last written to them. Register 4 advances once for every two lines.
    #[test]
    fn raster_registers_follow_the_live_scanline() {
        let mut vic = Vic6560::new(PAL);
        vic.write(0x03, 0x2F);
        vic.write(0x04, 0xFF);

        assert_eq!(vic.read(0x03), 0x2F, "line 0 is even");
        assert_eq!(vic.read(0x04), 0, "the stored register 4 byte is ignored");

        for _ in 0..vic.cycles_per_line {
            vic.tick(|_| 0, |_| 0, |_| 0);
        }
        assert_eq!(vic.read(0x03), 0xAF, "line 1 sets the raster low bit");
        assert_eq!(vic.read(0x04), 0, "the divided raster has not advanced");

        for _ in 0..vic.cycles_per_line {
            vic.tick(|_| 0, |_| 0, |_| 0);
        }
        assert_eq!(vic.read(0x03), 0x2F, "line 2 clears the raster low bit");
        assert_eq!(vic.read(0x04), 1, "the divided raster advances on line 2");
    }

    /// The full raster value registers 3 and 4 report.
    fn reported_line(vic: &Vic6560) -> u32 {
        u32::from(vic.read(0x04)) << 1 | u32::from(vic.read(0x03) >> 7)
    }

    /// #1643: the 6561 reports a new line in the cycle its drawn line
    /// changes, the 6560 37 cycles before, in cycle 28 of the line before.
    #[test]
    fn the_6560_reports_a_line_37_cycles_before_drawing_it() {
        let mut ntsc = Vic6560::new(!PAL);
        run_to(&mut ntsc, 10, 27);
        assert_eq!(reported_line(&ntsc), 10);
        run_to(&mut ntsc, 10, 28);
        assert_eq!(reported_line(&ntsc), 11, "65 - 37 cycles into line 10");

        let mut pal = Vic6560::new(PAL);
        run_to(&mut pal, 10, 70);
        assert_eq!(reported_line(&pal), 10);
        run_to(&mut pal, 11, 0);
        assert_eq!(reported_line(&pal), 11, "the 6561 has no lead");
    }

    /// #1643: on the 6560, `$9004` reads 0 only 33 cycles after the line
    /// count wraps; until then the chip reports line 261. Every other line
    /// lasts a whole line, so the frame the CPU sees is as long as the one
    /// drawn.
    #[test]
    fn the_6560_holds_line_0_back_for_33_cycles() {
        let mut vic = Vic6560::new(!PAL);
        run_to(&mut vic, 260, 27);
        assert_eq!(reported_line(&vic), 260);
        run_to(&mut vic, 260, 28);
        assert_eq!(reported_line(&vic), 261, "the line count wrapped");
        assert_eq!(vic.read(0x04), 130);
        run_to(&mut vic, 260, 60);
        assert_eq!(reported_line(&vic), 261);
        run_to(&mut vic, 260, 61);
        assert_eq!(reported_line(&vic), 0, "33 cycles after the wrap");

        let mut cycles = BTreeMap::new();
        for _ in 0..vic.cycles_per_line * vic.lines_per_frame {
            *cycles.entry(reported_line(&vic)).or_insert(0) += 1;
            vic.tick(|_| 0, |_| 0, |_| 0);
        }
        assert_eq!(cycles.len(), 262, "lines 0-261 are each reported");
        assert_eq!(cycles[&0], 32);
        assert_eq!(cycles[&261], 33);
        assert!(
            (1..=260).all(|line| cycles[&line] == 65),
            "every other line lasts a whole line"
        );
    }

    /// #1087: the display was drawn at a fixed border offset and the origin
    /// registers were never read, so a program could not move the screen.
    #[test]
    fn the_origin_registers_move_the_display() {
        let mut vic = Vic6560::new(PAL);
        stock(&mut vic);
        vic.write(0x00, 12 + 4); // four cycles right — sixteen pixels
        vic.write(0x01, 38 + 5); // five units down — ten scan lines
        run_frame(&mut vic);

        let (x0, y0) = stock_origin();
        let (x, y) = (x0 + 16, y0 + 10);
        assert_eq!(
            pixel(&vic, x, y),
            VIC_PALETTE[2],
            "the display moved with the registers"
        );
        assert_eq!(
            pixel(&vic, x - 1, y),
            VIC_PALETTE[3],
            "and the border followed it across"
        );
        assert_eq!(pixel(&vic, x, y - 1), VIC_PALETTE[3], "and down");
    }

    /// The check that the window's own origin is right: with the KERNAL's
    /// values the picture has to land where a set centres it, which is
    /// `border_left` and `border_top` by construction.
    #[test]
    fn the_stock_registers_land_the_display_on_the_stock_border() {
        let mut vic = Vic6560::new(PAL);
        stock(&mut vic);
        run_frame(&mut vic);

        let (x, y) = stock_origin();
        assert_eq!(pixel(&vic, x, y), VIC_PALETTE[2], "first display pixel");
        assert_eq!(pixel(&vic, x - 1, y), VIC_PALETTE[3], "border left of it");
        assert_eq!(
            pixel(&vic, x + ACTIVE_WIDTH - 1, y + ACTIVE_HEIGHT - 1),
            VIC_PALETTE[2],
            "last display pixel"
        );
        assert_eq!(
            pixel(&vic, x + ACTIVE_WIDTH, y + ACTIVE_HEIGHT - 1),
            VIC_PALETTE[3],
            "border right of it"
        );
    }

    #[test]
    fn registers_2_and_3_set_how_many_columns_and_rows_there_are() {
        let mut vic = Vic6560::new(PAL);
        stock(&mut vic);
        vic.write(0x02, 10); // ten columns — eighty pixels
        vic.write(0x03, 5 << 1); // five rows — forty scan lines
        run_frame(&mut vic);

        let (x, y) = stock_origin();
        assert_eq!(pixel(&vic, x + 79, y), VIC_PALETTE[2], "last column shows");
        assert_eq!(pixel(&vic, x + 80, y), VIC_PALETTE[3], "and stops there");
        assert_eq!(pixel(&vic, x, y + 39), VIC_PALETTE[2], "last row shows");
        assert_eq!(pixel(&vic, x, y + 40), VIC_PALETTE[3], "and stops there");
    }

    #[test]
    fn registers_2_and_5_select_the_screen_and_colour_offsets_together() {
        let mut vic = Vic6560::new(PAL);
        stock(&mut vic);
        run_frame(&mut vic);

        // The first character fetched on the top line, and its colour.
        let first_fetch = |vic: &mut Vic6560| {
            run_to(vic, 38 * 2, 12);
            let (screen, colour) = (std::cell::Cell::new(None), std::cell::Cell::new(None));
            while screen.get().is_none() {
                vic.tick(
                    |addr| {
                        screen.set(Some(addr));
                        1
                    },
                    |addr| {
                        colour.set(Some(addr & 0x03FF));
                        2
                    },
                    |_| 0xFF,
                );
            }
            (screen.get(), colour.get())
        };
        assert_eq!(first_fetch(&mut vic), (Some(0x3E00), Some(0x0200)), "$9600");

        vic.write(0x02, 22); // clear screen/colour bit 9
        vic.write(0x05, 0xC0); // screen matrix at VIC $3000 / CPU $1000
        run_frame(&mut vic);
        assert_eq!(first_fetch(&mut vic), (Some(0x3000), Some(0)), "$9400");
    }

    /// Run `vic` on the solid-glyph screen of [`run_frame`] until it reaches
    /// cycle `cycle` of line `line`.
    fn run_to(vic: &mut Vic6560, line: u32, cycle: u32) {
        while (vic.scanline, vic.pixel_x) != (line, cycle) {
            vic.tick(
                |_| 1,
                |_| 2,
                |addr| if (8..32).contains(&addr) { 0xFF } else { 0x00 },
            );
        }
    }

    /// #362: the row count is read once, at the top of the frame. A frame
    /// that starts with 23 rows keeps them when register 3 is cut to five
    /// partway down, and the next frame has five.
    #[test]
    fn a_row_fetches_character_then_glyph_from_four_cycles_after_the_origin() {
        for pal in [true, false] {
            let mut vic = Vic6560::new(pal);
            stock(&mut vic);
            // Character `n` sits in column `n`; its glyph byte is `$80 + n`.
            let tick = |vic: &mut Vic6560| {
                vic.tick(
                    |address| (address & 0x3F) as u8 % 22,
                    |_| 0,
                    |address| 0x80 + (address / 8 % 22) as u8,
                )
            };
            // One frame, so the row count is latched.
            while !tick(&mut vic) {}
            let origin = u32::from(vic.regs[0] & 0x7F);
            let first_line = u32::from(vic.regs[1]) * 2;
            let mut fetches = Vec::new();
            loop {
                let done = tick(&mut vic);
                if vic.scanline == first_line {
                    fetches.push((vic.pixel_x, vic.fetched_byte()));
                } else if vic.scanline < first_line {
                    assert_eq!(vic.fetched_byte(), None, "no fetch above the display");
                }
                if done {
                    break;
                }
            }
            assert_eq!(fetches.len() as u32, vic.cycles_per_line);
            for (cycle, byte) in fetches {
                let expected = cycle
                    .checked_sub(origin + 4)
                    .filter(|access| *access < 44)
                    .map(|access| (access / 2) as u8 + if access % 2 == 0 { 0 } else { 0x80 });
                assert_eq!(byte, expected, "pal {pal}, cycle {cycle}");
            }
        }
    }

    #[test]
    fn the_row_count_is_read_at_the_top_of_the_frame() {
        let mut vic = Vic6560::new(PAL);
        stock(&mut vic);
        run_frame(&mut vic); // a whole frame with 23 rows latched
        let (x, y) = stock_origin();

        run_to(&mut vic, 100, 0); // inside the display's third row
        vic.write(0x03, 5 << 1);
        run_to(&mut vic, 0, 0);
        assert_eq!(
            pixel(&vic, x, y + ACTIVE_HEIGHT - 1),
            VIC_PALETTE[2],
            "the frame that was under way keeps its 23 rows"
        );

        run_frame(&mut vic);
        assert_eq!(
            pixel(&vic, x, y + 39),
            VIC_PALETTE[2],
            "five rows next frame"
        );
        assert_eq!(pixel(&vic, x, y + 40), VIC_PALETTE[3], "and no more");
    }

    /// #362: the column count is read once, at the start of the line. A
    /// line that starts with 22 columns keeps them when register 2 is cut to
    /// ten partway along it, and the next line has ten.
    #[test]
    fn the_column_count_is_read_at_the_start_of_the_line() {
        let mut vic = Vic6560::new(PAL);
        stock(&mut vic);
        run_frame(&mut vic);
        let (x, _) = stock_origin();

        run_to(&mut vic, 100, 20); // a third of the way along a display line
        vic.write(0x02, 0x80 | 10);
        run_to(&mut vic, 102, 0);
        let line = 100 - window_first_line(PAL);
        assert_eq!(
            pixel(&vic, x + ACTIVE_WIDTH - 1, line),
            VIC_PALETTE[2],
            "the line under way keeps its 22 columns"
        );
        assert_eq!(
            pixel(&vic, x + 79, line + 1),
            VIC_PALETTE[2],
            "ten next line"
        );
        assert_eq!(pixel(&vic, x + 80, line + 1), VIC_PALETTE[3], "and no more");
    }

    #[test]
    fn register_3_bit_0_doubles_the_character_height() {
        // Character 1's glyph is solid over both an 8-byte and a 16-byte
        // stride, so only the row count separates the two: five rows of 16 is
        // eighty scan lines where five rows of 8 is forty.
        let mut vic = Vic6560::new(PAL);
        stock(&mut vic);
        vic.write(0x03, (5 << 1) | 1);
        run_frame(&mut vic);

        let (x, y) = stock_origin();
        assert_eq!(pixel(&vic, x, y + 79), VIC_PALETTE[2], "eighty lines tall");
        assert_eq!(pixel(&vic, x, y + 80), VIC_PALETTE[3], "and no taller");
    }

    /// Register 15 bit 3 is the reverse-video flag. Reading four bits for the
    /// border colour made toggling reverse change the border with it — MAME's
    /// `FRAMECOLOR` is `m_reg[0x0f] & 0x07`.
    #[test]
    fn reverse_video_does_not_change_the_border_colour() {
        let mut plain = Vic6560::new(PAL);
        stock(&mut plain);
        run_frame(&mut plain);

        let mut reversed = Vic6560::new(PAL);
        stock(&mut reversed);
        reversed.write(0x0F, 0x13); // same colours, bit 3 clear
        run_frame(&mut reversed);

        assert_eq!(
            pixel(&plain, 0, border_top(PAL)),
            pixel(&reversed, 0, border_top(PAL)),
            "the border is the low three bits, and reverse is not one of them"
        );
        let (x, y) = stock_origin();
        assert_eq!(
            pixel(&reversed, x, y),
            VIC_PALETTE[1],
            "a lit pixel takes the paper colour under reverse video"
        );
    }

    /// The border is composited with the picture rather than painted once a
    /// frame, so a colour written partway down lands on that frame — which is
    /// how a VIC-20 raster bar works.
    #[test]
    fn a_mid_frame_border_write_splits_the_border() {
        let mut vic = Vic6560::new(PAL);
        stock(&mut vic);
        let half = 71 * lines_per_frame(PAL) / 2;
        for _ in 0..half {
            vic.tick(|_| 1, |_| 2, |_| 0x00);
        }
        vic.write(0x0F, 0x14); // border 4 from here down
        for _ in 0..half {
            vic.tick(|_| 1, |_| 2, |_| 0x00);
        }

        assert_eq!(pixel(&vic, 0, 10), VIC_PALETTE[3], "above the write");
        assert_eq!(
            pixel(&vic, 0, framebuffer_height(PAL) - 10),
            VIC_PALETTE[4],
            "below the write"
        );
    }

    /// #1091: colour RAM bit 3 puts a cell in multicolour. Reading it as part
    /// of the colour index drew the cell as a solid hi-res glyph somewhere in
    /// the bright half of the palette instead.
    #[test]
    fn a_multicolour_cell_draws_from_four_colours() {
        // 0b00_01_10_11 walks the four bit-pairs across one byte, so the four
        // pixels of the cell take one colour each.
        let mut vic = Vic6560::new(PAL);
        stock(&mut vic);
        vic.write(0x0E, 0x50); // auxiliary colour 5
        run_frame_with(&mut vic, |_| 0x08 | 2, |_| 0b00_01_10_11);

        let (x, y) = stock_origin();
        for (dot, expected) in [(0, 1), (2, 3), (4, 2), (6, 5)] {
            assert_eq!(
                pixel(&vic, x + dot, y),
                VIC_PALETTE[expected],
                "pair {} should take colour {expected}",
                dot / 2
            );
        }
    }

    #[test]
    fn a_multicolour_pixel_is_two_dots_wide() {
        let mut vic = Vic6560::new(PAL);
        stock(&mut vic);
        vic.write(0x0E, 0x50);
        run_frame_with(&mut vic, |_| 0x08 | 2, |_| 0b00_01_10_11);

        let (x, y) = stock_origin();
        for dot in [0, 2, 4, 6] {
            assert_eq!(
                pixel(&vic, x + dot, y),
                pixel(&vic, x + dot + 1, y),
                "dots {dot} and {} belong to one pixel",
                dot + 1
            );
        }
    }

    /// Reverse video swaps ink and paper in a multicolour cell too, and only
    /// those two: MAME's `m_multiinverted` differs from `m_multi` in entries 0
    /// and 2 and leaves the border and auxiliary colours where they are.
    #[test]
    fn reverse_video_swaps_only_the_ink_and_paper_of_a_multicolour_cell() {
        let mut vic = Vic6560::new(PAL);
        stock(&mut vic);
        vic.write(0x0E, 0x50);
        vic.write(0x0F, 0x13); // same colours as stock, bit 3 clear
        run_frame_with(&mut vic, |_| 0x08 | 2, |_| 0b00_01_10_11);

        let (x, y) = stock_origin();
        for (dot, expected) in [(0, 2), (2, 3), (4, 1), (6, 5)] {
            assert_eq!(
                pixel(&vic, x + dot, y),
                VIC_PALETTE[expected],
                "pair {} should take colour {expected} under reverse video",
                dot / 2
            );
        }
    }

    /// The shape of the old bug, stated directly: a cell with bit 3 set and
    /// ink 2 used to index the palette with 10.
    #[test]
    fn colour_ram_bit_3_never_reaches_the_palette() {
        let mut vic = Vic6560::new(PAL);
        stock(&mut vic);
        vic.write(0x0E, 0x50);
        run_frame_with(&mut vic, |_| 0x08 | 2, |_| 0xFF);

        assert!(
            !vic.framebuffer().contains(&VIC_PALETTE[0x0A]),
            "an attribute of $0A is multicolour with ink 2, not colour 10"
        );
    }

    /// The display's bounding box in the framebuffer, as (left, top, right,
    /// bottom) inclusive, after one frame with `origin` in registers 0 and 1
    /// and the rest of the KERNAL's stock values.
    fn display_box(pal: bool, origin: (u8, u8)) -> (u32, u32, u32, u32) {
        let mut vic = Vic6560::new(pal);
        stock(&mut vic);
        vic.write(0x00, origin.0);
        vic.write(0x01, origin.1);
        for _ in 0..vic.cycles_per_line * lines_per_frame(pal) {
            vic.tick(
                |_| 1,
                |_| 2,
                |addr| if (8..32).contains(&addr) { 0xFF } else { 0x00 },
            );
        }

        let (width, height) = (vic.framebuffer_width(), vic.framebuffer_height());
        let (mut left, mut top, mut right, mut bottom) = (u32::MAX, u32::MAX, 0, 0);
        for y in 0..height {
            for x in 0..width {
                if pixel(&vic, x, y) == VIC_PALETTE[2] {
                    left = left.min(x);
                    top = top.min(y);
                    right = right.max(x);
                    bottom = bottom.max(y);
                }
            }
        }
        (left, top, right, bottom)
    }

    /// #1536: each chip, given its own KERNAL's screen origin, shows the whole
    /// 22×23 display with border on all four sides. NTSC's 5/25 is the
    /// Programmer's Reference Guide's "normal value" (p.213); PAL's 12/38 is
    /// what 901486-07 writes from its table at $EDE4.
    #[test]
    fn each_kernals_origin_frames_the_whole_display_in_border() {
        for (pal, origin) in [(false, (5, 25)), (true, (12, 38))] {
            let (width, height) = (framebuffer_width(pal), framebuffer_height(pal));
            let (left, top, right, bottom) = display_box(pal, origin);

            assert_eq!(
                (right - left + 1, bottom - top + 1),
                (ACTIVE_WIDTH, ACTIVE_HEIGHT),
                "pal={pal}: all 22 columns and 23 rows are in the frame"
            );
            let (border_l, border_r) = (left, width - 1 - right);
            let (border_t, border_b) = (top, height - 1 - bottom);
            assert!(
                border_l > 0 && border_r > 0 && border_t > 0 && border_b > 0,
                "pal={pal}: border on every side, got l{border_l} r{border_r} t{border_t} b{border_b}"
            );
            // Near centre, not exactly: the origin moves in steps of four
            // pixels and two lines, and the KERNAL's values were chosen for a
            // set, not for this window. PAL comes out 28/26 and 52/52; NTSC
            // 16/22 and 29/27, the six-pixel lean coming from MAME's window
            // start (`window_first_pixel`). A PAL KERNAL on NTSC is 44/-6.
            assert!(
                border_l.abs_diff(border_r) <= 8 && border_t.abs_diff(border_b) <= 4,
                "pal={pal}: off-centre, got l{border_l} r{border_r} t{border_t} b{border_b}"
            );
        }
    }

    /// The picture #1536 reported, for the record of what caused it: the PAL
    /// KERNAL's origin on a 6560 runs the display off the right of the frame.
    /// Not a fault of the chip — a real NTSC VIC-20 fitted with 901486-07 does
    /// the same — which is why the fix is in which KERNAL a model loads.
    #[test]
    fn the_pal_kernals_origin_clips_an_ntsc_display() {
        let (left, _, right, _) = display_box(false, (12, 38));
        assert_eq!(left, 44);
        assert_eq!(right, framebuffer_width(false) - 1, "cut by the frame edge");
        assert!(
            right - left + 1 < ACTIVE_WIDTH,
            "the 22nd column is clipped"
        );
    }

    #[test]
    fn the_window_holds_the_field_and_opens_where_blanking_ends() {
        for pal in [true, false] {
            assert_eq!(
                window_first_line(pal) + framebuffer_height(pal),
                lines_per_frame(pal),
                "the window and the blanking have to account for the whole frame"
            );
            // The KERNAL's vertical origin lands within a line of centred,
            // which is the check on `window_first_line`.
            let origin = if pal { 38 } else { 25 } * 2;
            let placed = origin - window_first_line(pal);
            assert!(
                placed.abs_diff(border_top(pal)) <= 1,
                "{pal} places the stock display at {placed}, not near {}",
                border_top(pal)
            );

            // Horizontally the check is weaker, because `window_first_pixel`
            // comes from MAME rather than from the frame's own arithmetic: the
            // stock display has to sit wholly inside the window with border
            // both sides. PAL lands a pixel right of centre, NTSC three left.
            let origin_x = if pal { 12 } else { 5 } * PIXELS_PER_CYCLE;
            let placed_x = origin_x - window_first_pixel(pal);
            assert!(
                placed_x > 0 && placed_x + ACTIVE_WIDTH < framebuffer_width(pal),
                "{pal} places the stock display at {placed_x}, not inside its window"
            );
        }
    }

    /// The first raster pixel and the last of colour `colour` on `line`, which
    /// must be one run.
    fn run_of(vic: &Vic6560, pal: bool, line: u32, colour: u8) -> (u32, u32) {
        let y = line - window_first_line(pal);
        let found: Vec<u32> = (0..vic.framebuffer_width())
            .filter(|x| pixel(vic, *x, y) == VIC_PALETTE[usize::from(colour)])
            .collect();
        let (first, last) = (found[0], found[found.len() - 1]);
        assert_eq!(found.len() as u32, last - first + 1, "one run");
        let window = window_first_pixel(pal);
        (window + first, window + last)
    }

    /// emu198x#1644: a colour written in cycle `n` of a line shows from raster
    /// pixel `4n - 23`, in the border and the paper alike. tokra's photographs
    /// of a real 6560 put a write in cycle 11 at the display's left edge.
    #[test]
    fn a_colour_write_shows_at_the_output() {
        for pal in [true, false] {
            for cycle in 13..50 {
                let mut vic = Vic6560::new(pal);
                stock(&mut vic);
                let tick = |vic: &mut Vic6560, line, cycle| {
                    while (vic.scanline, vic.pixel_x) != (line, cycle) {
                        vic.tick(|_| 1, |_| 2, |_| 0);
                    }
                };
                // A line of border, and a line of the display.
                for (line, colours, colour) in [(40, 0x1C, 4), (100, 0x6B, 6)] {
                    tick(&mut vic, line, cycle);
                    vic.write(0x0F, colours);
                    tick(&mut vic, line, cycle + 5);
                    vic.write(0x0F, 0x1B);
                    tick(&mut vic, line + 1, 0);
                    let left = 4 * cycle - 23;
                    let (from, to) = run_of(&vic, pal, line, colour);
                    let edge = if line == 100 {
                        4 * u32::from(vic.regs[0])
                    } else {
                        window_first_pixel(pal)
                    };
                    assert_eq!((from, to), (left.max(edge), left + 19), "pal {pal}");
                }
            }
        }
    }

    /// emu198x#1644: reverse video shows two pixels after a colour written to
    /// the same register, going on and coming off.
    #[test]
    fn reverse_video_trails_the_colours() {
        for pal in [true, false] {
            for cycle in 20..45 {
                let mut vic = Vic6560::new(pal);
                stock(&mut vic);
                run_frame(&mut vic);
                run_to(&mut vic, 100, cycle);
                vic.write(0x0F, 0x13);
                run_to(&mut vic, 100, cycle + 5);
                vic.write(0x0F, 0x1B);
                run_to(&mut vic, 101, 0);
                let left = 4 * cycle - 21;
                // The solid glyph's ink gives way to the paper.
                assert_eq!(run_of(&vic, pal, 100, 1), (left, left + 19), "pal {pal}");
            }
        }
    }

    /// Run `vic` to the end of `line`, which its first cycle may not have
    /// passed, writing `origin` to register 0 at a cycle of it. Returns the
    /// address and the cycle of each character it fetches.
    fn characters_fetched(
        vic: &mut Vic6560,
        line: u32,
        origin: Option<(u32, u8)>,
    ) -> Vec<(u16, u32)> {
        run_to(vic, line, 0);
        let mut fetched = Vec::new();
        while (vic.scanline, vic.pixel_x) != (line + 1, 0) {
            if let Some((cycle, origin)) = origin
                && cycle == vic.pixel_x
            {
                vic.write(0x00, origin);
            }
            let asked = std::cell::Cell::new(None);
            vic.tick(
                |address| {
                    asked.set(Some(address));
                    0
                },
                |_| 0,
                |_| 0,
            );
            fetched.extend(asked.get().map(|address| (address, vic.pixel_x)));
        }
        fetched
    }

    /// emu198x#1644: register 0 opens the line in the cycle it names. A write
    /// before that cycle moves this line, a write in it or after waits for the
    /// next, and a line that has opened does not open again.
    #[test]
    fn the_horizontal_origin_opens_a_line_once() {
        for (write_at, origin, opens_at) in [
            (11, 20, Some(20)),
            (12, 20, Some(12)),
            (11, 11, None),
            (30, 65, Some(12)),
        ] {
            let mut vic = Vic6560::new(PAL);
            stock(&mut vic);
            vic.write(0x00, 12);
            run_frame(&mut vic);
            let line = characters_fetched(&mut vic, 100, Some((write_at, origin)));
            assert_eq!(line.first().map(|(_, cycle)| cycle - 4), opens_at);
            assert_eq!(line.len(), if opens_at.is_some() { 22 } else { 0 });
        }
    }

    /// emu198x#1644: once the rows have opened, moving the vertical origin
    /// does not move them.
    #[test]
    fn the_vertical_origin_opens_the_rows_once() {
        let mut vic = Vic6560::new(PAL);
        stock(&mut vic);
        run_frame(&mut vic);
        run_to(&mut vic, 100, 0);
        vic.write(0x01, 80);
        let first_line = 38 * 2;
        let row = (109 - first_line) / 8;
        let line = characters_fetched(&mut vic, 109, None);
        assert_eq!(line[0].0 % 0x200, (row * 22) as u16);
        run_to(&mut vic, first_line + 23 * 8, 0);
        assert!(
            characters_fetched(&mut vic, 270, None).is_empty(),
            "below the last row"
        );
    }

    /// emu198x#1644: a row the end of the line cuts short moves the rows below.
    ///
    /// Where the three rows after the change start, from tokra's photographs
    /// of a real 6561 (VICE's `vic_9000test/references`), for each value of
    /// register 0. Row 4 starts at 88.
    #[test]
    fn rows_cut_short_continue_where_the_fetches_stopped() {
        for (origin, starts) in [
            (24, [110, 132, 154]),
            (25, [110, 131, 153]),
            (26, [109, 130, 151]),
            (27, [109, 129, 150]),
            (29, [108, 127, 147]),
            (30, [107, 126, 145]),
            (31, [107, 125, 144]),
            (32, [106, 124, 142]),
            (33, [106, 123, 141]),
            (34, [105, 122, 139]),
            (35, [105, 121, 138]),
            (37, [104, 119, 135]),
            (38, [103, 118, 133]),
            (39, [103, 117, 132]),
            (40, [102, 116, 130]),
            (41, [102, 115, 129]),
            (42, [101, 114, 127]),
            (43, [101, 113, 126]),
            (45, [100, 111, 123]),
            // Never meets the origin, so the row in hand waits.
            (72, [88, 88, 88]),
        ] {
            let mut vic = Vic6560::new(PAL);
            stock(&mut vic);
            vic.write(0x00, 12);
            vic.write(0x01, 38);
            run_frame(&mut vic);
            let base = vic.screen_base();
            run_to(&mut vic, 114, 30);
            vic.write(0x00, origin);
            let row = |vic: &mut Vic6560, line| {
                characters_fetched(vic, line, None)
                    .first()
                    .map(|(address, _)| address - base)
            };
            let drawn = (origin < 71).then_some(());
            assert_eq!(row(&mut vic, 116), drawn.map(|()| starts[0]), "{origin}");
            assert_eq!(row(&mut vic, 124), drawn.map(|()| starts[1]), "{origin}");
            run_to(&mut vic, 132, 0);
            // The line in hand still finishes in the next one's first cycle.
            vic.write(0x00, 12);
            assert_eq!(row(&mut vic, 133), Some(starts[2]), "{origin}");
        }
    }

    /// A save made before [`RasterState`] existed carries on with the same
    /// picture, from the top of a frame or from between two lines of it.
    #[test]
    fn a_chip_without_its_raster_state_resumes_the_picture() {
        for (line, cycle) in [(0, 0), (30, 20), (100, 0), (107, 0), (290, 40)] {
            let mut vic = Vic6560::new(PAL);
            stock(&mut vic);
            let finish = |mut vic: Vic6560| {
                while !vic.take_frame_complete() {
                    vic.tick(|a| a as u8, |a| a as u8 & 7, |a| (a ^ a >> 5) as u8);
                }
                vic
            };
            vic = finish(vic);
            run_to(&mut vic, line, cycle);
            let mut resumed = vic.clone();
            resumed.raster = RasterState::default();
            resumed.restore_raster_state(None);
            let mut exact = vic.clone();
            exact.restore_raster_state(Some(vic.raster_state().clone()));
            let expected = finish(vic).framebuffer;
            assert!(finish(resumed).framebuffer == expected, "line {line}");
            assert!(finish(exact).framebuffer == expected, "line {line}");
        }
    }

    /// Everything the chip saves apart from its picture.
    fn without_picture(vic: &mut Vic6560) -> Vec<u8> {
        let picture = std::mem::take(&mut vic.framebuffer);
        let saved = postcard::to_allocvec(vic).expect("saves");
        vic.framebuffer = picture;
        saved
    }

    #[test]
    fn running_matches_ticking() {
        let (mut frames, mut drawn, mut fetched, mut on_a_row) = (0, 0, 0, 0);
        let mut heard = 0;
        for seed in 1..=40_u64 {
            let mut state = 0x6560_6561 * seed;
            let mut rng = move |n: u64| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                (state >> 20) % n
            };
            let pal = seed % 2 == 0;
            let mut memory: Vec<u8> = (0..0x4000).map(|_| rng(256) as u8).collect();
            let mut colour: Vec<u8> = (0..0x400).map(|_| rng(16) as u8).collect();
            let mut ran = Vic6560::new(pal);
            for reg in 0..16 {
                ran.write(reg, rng(256) as u8);
            }
            // A display that usually meets the window.
            ran.write(0, rng(24) as u8);
            ran.write(1, rng(60) as u8);
            let mut ticked = ran.clone();

            for turn in 0..900 {
                let longest = if turn % 17 == 0 {
                    25_000
                } else {
                    [4, 90, 3_000][rng(3) as usize]
                };
                let cycles = rng(longest) as u32;
                let to_end = ticked.cycles_to_frame_end();
                let blocks = ticked.displayed_blocks();
                let read = |addr: u16| {
                    assert_ne!(
                        blocks >> (addr >> 10 & 15) & 1,
                        0,
                        "{addr:04X} not displayed"
                    );
                    memory[usize::from(addr & 0x3FFF)]
                };
                let paint = |addr: u16| colour[usize::from(addr & 0x3FF)];
                ran.run(cycles, read, paint, read);
                for cycle in 1..=cycles {
                    ticked.tick(read, paint, read);
                    if cycle < to_end {
                        assert!(!ticked.frame_complete, "ended early");
                    } else {
                        assert!(ticked.frame_complete, "ended late");
                    }
                }
                assert!(
                    ran.framebuffer == ticked.framebuffer
                        && ran.raster == ticked.raster
                        && without_picture(&mut ran) == without_picture(&mut ticked),
                    "seed {seed}, turn {turn}, {cycles} cycles"
                );
                fetched += u32::from(ticked.fetched_byte().is_some());
                frames += u32::from(ran.take_frame_complete());
                ticked.take_frame_complete();
                if rng(4) == 0 {
                    let sound = ticked.take_audio();
                    assert_eq!(ran.take_audio(), sound);
                    heard += sound.windows(2).filter(|pair| pair[0] != pair[1]).count();
                }
                match rng(4) {
                    0 => {
                        let reg = [rng(16), 3][rng(2) as usize] as u8;
                        let value = rng(256) as u8;
                        if reg > 1 || value < 60 {
                            ran.write(reg, value);
                            ticked.write(reg, value);
                        }
                    }
                    1 => memory[rng(0x4000) as usize] = rng(256) as u8,
                    2 => colour[rng(0x400) as usize] = rng(16) as u8,
                    _ => {}
                }
                on_a_row += usize::from(ticked.raster.rows == Rows::Open);
            }
            let first = ticked.framebuffer()[0];
            drawn += ticked.framebuffer().iter().filter(|p| **p != first).count();
        }
        assert!(
            frames > 900 && fetched > 2_000 && heard > 10_000,
            "too little: {frames} frames, {fetched} fetches, {heard} samples"
        );
        assert!(drawn > 500_000 && on_a_row > 5_000, "{drawn} {on_a_row}");
    }
}
