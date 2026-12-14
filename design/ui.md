# UI guidelines

How the user interface of this firmware is to look and behave, and in
what order to build it. This is a design, not a description of what the
code does yet.

It lives here and not under `docs/`, because that folder describes the
stock firmware and the hardware. Where a hardware fact below disagrees
with `docs/`, `docs/` wins: check `docs/display.md` and `docs/keys.md`
before relying on a number here.

Coordinates are those of embedded-graphics and of `src/lcd.rs` as a
`DrawTarget`: y from the top. The stock firmware and `docs/display.md`
count y from the bottom.

## Constraints

- Panel: 320 × 240, ST7789V or ILI9341, 16-bit 8080 bus on FSMC bank 1
  (`docs/display.md`). RGB565.
- RAM: 64 KB in all. A full frame buffer is 320 × 240 × 2 = 153600
  bytes (150 KB) and does not fit. Even 8 bits per pixel (75 KB) does
  not.
- No encoder. Keys (`docs/keys.md`): `F1`–`F4`, `Menu`, `AWG`, `DMM`,
  `Scope`, `Enter`, Up/Down/Left/Right, multi-function, `Auto`, `Trig`,
  `Run/Stop`, `Time`, `Channel`. Where `F1`–`F4` sit on the case
  relative to the screen (below or beside it) decides where their labels
  go: look at the device or a photo before drawing them, and keep the
  label strip's position a single constant. The stock firmware draws its
  four menu cells along the bottom edge, and its key code 1 (`F4`) acts
  on the rightmost cell (`docs/display.md`, `docs/keys.md`).

## Layout of the scope screen

    y 0..16     status bar
    y 16..216   waveform area: x 10..310 is the grid, 12 × 8 divisions
                of 25 px (square), x 0..10 and 310..320 for markers
    y 216..240  labels of F1–F4, four cells of 80 px

- Status bar, left to right: Run/Stop (green RUN, red STOP, amber
  WAIT/TRIG'D in Normal/Single), CH1 scale and coupling, CH2 scale,
  time/div, trigger (source, slope, level), battery (and a USB mark when
  the host has control). The field the arrows act on has an outline.
- Grid: dotted lines for divisions, solid centre lines, a frame. Markers:
  each channel's ground level on the left edge in its colour, trigger
  level on the right edge, trigger position on the top edge.
- Measurements: one or two lines in a dark box at the bottom left inside
  the grid, the source channel's colour.
- Colours (RGB565 near these): CH1 amber `#FAC775`, CH2 light blue
  `#85B7EB`, trigger orange `#EF9F27`, grid `#3a3a3a` dotted and
  `#5e5e5e` solid, text `#D1D1D1`, bars `#1c1c1c`, cells `#2c2c2c`,
  background black. Keep them in one module of constants.
- Font: one monospace font for everything, about 6 × 11 px for bars and
  labels (embedded-graphics mono fonts or a u8g2 font through a crate),
  a large one only for the DMM reading. Monospace keeps fields at fixed
  places, so a value that changes redraws only its own cell.

## Interaction: focus, not nested menus

The stock firmware uses paged F-key tables (`docs/menus.md`, "1/5" to
"5/5"). Replace them with one model:

| Key | Action |
| --- | --- |
| `Channel` | Focus on the channel. Pressed again while focused: CH1 ↔ CH2. |
| `Time` | Focus on the time base. |
| `Trig` | Focus on the trigger. |
| Left / Right | The main value of the focus: V/div, time/div, trigger level. |
| Up / Down | The second value: channel offset, horizontal position, trigger position or holdoff. |
| Held arrow | Repeat with a growing step, as the stock firmware does. |
| `Enter` | Reset the second value: offset to 0, position to the centre, level to 50 %. |
| `F1`–`F4` | Options of the focus (channel: coupling, probe, BW limit, invert; time: mode Y-T/Roll/X-Y, depth; trigger: slope, mode, force). A cell cycles its option on each press. "More…" in `F4` pages when there are more than four. |
| `Menu` | One flat list of settings, Up/Down to move, `Enter` to change, `Menu` to leave. |
| multi-function | Cycle the set of measurements shown. |
| `Run/Stop`, `Auto` | As labelled. |
| `Scope` / `DMM` / `AWG` | Switch mode. |

Rules:

- A key always does the same thing within a mode. No hidden states: what
  the arrows change is always outlined on the screen.
- Every option an F-key changes shows its current value in its label
  ("DC", "Probe 10×", "BW full").
- Changes take effect at once; there is no "apply".
- The settings list holds what is changed rarely: sound, backlight and
  its timeout, auto power-off, measurement selection, language (if
  ever), system info. Not V/div, time/div or trigger: those have keys.

## Rendering

- Waveform area in vertical strips of 20 px: 20 × 200 × 2 = 8000 bytes.
  For each strip: fill the background, draw the grid, the traces, the
  markers and the parts of overlays that fall in it, then send it to the
  panel with a column/page address window. Two strip buffers (16 KB) so
  DMA can send one while the processor draws the next; start with one
  buffer and plain CPU writes, add DMA later.
- Traces are drawn per column: for each x, a vertical line from the
  previous sample's y to this one's, so steep edges stay connected.
- The panel never shows a half-drawn grid, so there is no flicker.
- Status bar and F-key labels: redraw a field only when its text
  changed. Keep the last drawn strings to compare.
- Persistence (later): one bit per point and channel, 300 × 200 / 8 =
  7500 bytes per channel, OR-ed with each capture, cleared on a setting
  change or after a timeout. Drawn dimmer than the live trace.
- Keep drawing out of the capture path: the UI takes a copy of the last
  capture and settings, draws, then waits for the next.
- Measure: the time of one full redraw, printed on the debug UART. Aim
  for at least 20 redraws a second on the waveform area.

## DMM and AWG screens

- DMM: the reading in large digits over the middle of the screen, the
  range and mode above it, min/max/hold below, and a strip chart of the
  last seconds of readings at the bottom. `F1`–`F4`: function, range
  (auto/manual), hold, relative.
- AWG: a list of parameters (type, frequency, amplitude, offset, duty
  and the trapezium's times where they apply). Up/Down choose a
  parameter, Left/Right change it. For digit entry: `Enter` enters edit
  mode on a number, Left/Right move the cursor between digits, Up/Down
  change the digit, `Enter` leaves. Output on/off on `F1`.

## Order of work

1. Strip renderer with the grid and a test sine and square in both
   colours; the redraw time on UART.
2. Status bar and F-key label strip with change-only redraw.
3. Focus model and keys, on settings in RAM, no FPGA yet: the screen
   should behave fully on fake data.
4. Settings list behind `Menu`.
5. Connect to real captures once the FPGA path works.
6. DMM screen, then AWG.
7. Persistence.

Every step: try it on the device, say in the commit what was seen on
the device and what was not, as the rest of the repository does.

## Open questions

- `Enter` resets "the second value", but the list names the trigger
  level, which is the main value of the trigger focus (Left / Right).
  Decide whether `Enter` on the trigger resets the level, the position
  or both.
- The stock firmware gives the arrows other roles than the table above:
  in `Timebase` Up/Down change the time base and Left/Right move the
  horizontal position; in `Trigger` Up and Right raise the level
  (`docs/keys.md`). The table is the intended design; it is a change for
  someone used to the stock firmware.
- The strip buffer of 20 px covers the waveform area only (y 16..216).
  The markers at x 0..10 and 310..320 are in the first and last strips
  if the strips span x 0..320 (16 strips).
