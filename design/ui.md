# UI guidelines

How the user interface of this firmware is to look and behave, and in what order to build it.
This is a design, not a description of what the code does yet.

It lives here and not under `docs/`, because that folder describes the stock firmware and the hardware.
Where a hardware fact below disagrees with `docs/`, `docs/` wins: check `docs/display.md` and `docs/keys.md` before relying on a number here.

Coordinates are those of embedded-graphics and of `src/lcd.rs` as a `DrawTarget`: y from the top.
The stock firmware and `docs/display.md` count y from the bottom.

## Constraints

- Panel: 320 × 240, ST7789V or ILI9341, 16-bit 8080 bus on FSMC bank 1 (`docs/display.md`).
  RGB565.
- RAM: 64 KB in all.
  A full frame buffer is 320 × 240 × 2 = 153600 bytes (150 KB) and does not fit.
  Even 8 bits per pixel (75 KB) does not.
- No encoder.
  Keys (`docs/keys.md`): `F1`–`F4`, `Menu`, `AWG`, `DMM`, `Scope`, `Enter`, Up/Down/Left/Right, multi-function, `Auto`, `Trig`, `Run/Stop`, `Time`, `Channel`.
  Where `F1`–`F4` sit on the case relative to the screen (below or beside it) decides where their labels go:
  look at the device or a photo before drawing them, and keep the label strip's position a single constant.
  The stock firmware draws its four menu cells along the bottom edge, and its key code 1 (`F4`) acts on the rightmost cell (`docs/display.md`, `docs/keys.md`).

## Layout of the scope screen

    y 0..16     status bar
    y 16..216   waveform area: x 10..310 is the grid, 12 × 8 divisions
                of 25 px (square), x 0..10 and 310..320 for markers
    y 216..240  labels of F1–F4, four cells of 80 px

- Status bar, left to right: Run/Stop (green RUN, red STOP, amber WAIT/TRIG'D in Normal/Single), CH1 scale and coupling, CH2 scale, time/div, trigger (source, slope, level), battery.
  The battery is an icon with four segments and a yellow plus over it while it is charged (and a USB mark when the host has control).
  The field the arrows act on has an outline.
- Grid: dotted lines for divisions, solid centre lines, a frame.
  Markers: each channel's ground level on the left edge in its colour, trigger level on the right edge, trigger position on the top edge.
- Measurements: one or two lines in a dark box at the bottom left inside the grid, the source channel's colour.
- Colours (RGB565 near these): CH1 yellow `#FFFF00`, CH2 blue `#4090FF`, trigger orange `#EF9F27`, grid `#3a3a3a` dotted and `#5e5e5e` solid, text `#D1D1D1`, bars `#1c1c1c`, cells `#2c2c2c`, background black.
  Keep them in one module of constants.
- Font: the fonts of 6 × 12 and 10 × 20 of embedded-graphics, each character cut to its ink with one column of space after it, so that each is as wide as its strokes and the digits are all as wide:
  6 × 12 for bars and labels, 10 × 20 for the names and values of the DMM and AWG screens, and the font of 10 × 20, doubled, for the unit of the DMM reading.
  With the feature `dejavu`: DejaVu Sans, hinted in full and smooth, a pixel in 4 steps from the background to the colour of the text, each character as wide as the font has it, less a column where one bit a pixel, which places the box, leaves one too many, as for W:
  11 px for bars and labels, 18 px for the DMM and AWG screens.
  Every text has a field of fixed place and width, drawn whole with its background, so a value that changes redraws only its own field;
  the digits of the large font are all as wide, so those of a value stay where they are.

## Interaction: focus, not nested menus

The stock firmware uses paged F-key tables (`docs/menus.md`, "1/5" to "5/5").
Replace them with one model:

| Key | Action |
| --- | --- |
| `Channel` | Focus on the channel. Pressed again while focused: CH1 ↔ CH2. |
| `Time` | Focus on the time base. |
| `Trig` | Focus on the trigger. |
| multi-function | Focus on the cursors and the measurements. Pressed again while focused: the next set of measurements. |
| Arrows | They move what the focus is about the way they point, and the other pair changes its scale, as in the stock firmware. Channel: Left / Right is V/div (Right the coarser), Up / Down the offset. Time base: Up / Down is time/div (Up the slower), Left / Right the trigger position. Trigger: Up / Down is the level. Cursors: Left / Right move the time cursors, Up / Down the voltage cursors. |
| Held arrow | Repeat with a growing step, as the stock firmware does. |
| `Enter` | Reset what the arrows move: offset to 0, trigger position to the centre, trigger level to half way up the signal, the cursors to two divisions either side of the middle. |
| `F1`–`F4` | Options of the focus (channel: coupling, probe, BW limit, invert; time: mode Y-T/Roll/X-Y, depth; trigger: slope, mode, force; cursors: which are on, which one moves, the channel, the set of measurements). A cell cycles its option on each press. "More…" in `F4` pages when there are more than four. |
| `Menu` | The settings list: three pages, the settings in groups, those that save the battery and what there is to know about the device, `F1` to turn the page, Up/Down to move, Left/Right or `Enter` to change, `Menu` to leave. |
| `Run/Stop`, `Auto` | As labelled. |
| `Scope` / `DMM` / `AWG` | Switch mode. |

Rules:

- A key always does the same thing within a mode.
  No hidden states: what the arrows change is always outlined on the screen.
- Every option an F-key changes shows its current value in its label ("DC", "Probe 10×", "BW full").
- Changes take effect at once; there is no "apply".
- The settings list holds what is changed rarely: sound, backlight and its timeout, auto power-off, measurement selection, language (if ever), system info.
  Not V/div, time/div or trigger: those have keys.

## Cursors

The multi-function key is a fourth focus, for the cursors and the measurements, since no key is free and the arrows are taken in the other three.

- `F1` `Cursors`: Off, Time, Voltage, Both.
  There is no choice of what the arrows move between time and voltage: Left / Right move the vertical lines and Up / Down the horizontal ones.
- `F2` `Move A`, `Move B`, `Move A+B`: which of the two the arrows move; with `A+B` both, as far apart as they are.
  The value of the label is where that cursor is (A for `A+B`): its time after the trigger or its voltage, with both kinds on the one the last arrow moved.
- `F3` `Source`: the channel the voltages and the measurements are of.
  It is the channel the keys act on, the one the `Channel` key chooses.
- `F4` `Measure`: the set of measurements, as the multi-function key pressed again.
- A step is a pixel, 1/25 of a division, and five pixels once the arrow was held for 2 s.
- The lines are dashed, A with long dashes and B with short ones, white for those the arrows move and grey for the others, each with its letter:
  at the top of a time cursor, at the left end of a voltage cursor.
- What is between them is in a box at the top right of the grid, in the colour of the source: ΔT and 1/ΔT, ΔV, from A to B.
- The box and the box of the measurements have an outline while the focus is here.
- A cursor is kept as a place on the screen, in pixels.
  It stays where it is when the time base, V/div or a position changes, and reads another value then.
- Not in the X-Y mode.
  In the roll only the voltage cursors: there is no trigger to count a time from.
- Saved with the settings: which are on and where they are.

Put off: cursors that follow the trace, where a time cursor also tells the voltage of the trace at its place.
With more than one sample to a column that is a least and a greatest one.

## Rendering

- Waveform area in vertical strips of 16 px: 16 × 200 × 2 = 6400 bytes.
  For each strip: fill the background, draw the grid, the traces, the markers and the parts of overlays that fall in it, then send it to the panel with a column/page address window.
  Two strip buffers (12.5 KB) so DMA can send one while the processor draws the next; start with one buffer and plain CPU writes, add DMA later.
- Traces are drawn per column: for each x, a vertical line from the previous sample's y to this one's, so steep edges stay connected.
- The panel never shows a half-drawn grid, so there is no flicker.
- Status bar and F-key labels: redraw a field only when its text changed.
  Keep the last drawn strings to compare.
- Persistence: one bit per point, 300 × 200 / 8 = 7500 bytes, OR-ed with each trace that is shown, cleared on a setting change, at a new run or after its time (1 s, 5 s, never).
  Drawn dimmer than the live trace and under it.
  One channel only, the one the keys act on: the stack was seen to leave 17 KB of the RAM unused, which two maps would take nearly all of.
  Not in the X-Y mode nor in the roll.
- Keep drawing out of the capture path: the UI takes a copy of the last capture and settings, draws, then waits for the next.
- Measure: the time of one full redraw, printed on the debug UART.
  Aim for at least 20 redraws a second on the waveform area.

## DMM and AWG screens

- DMM: the reading in large digits over the middle of the screen, the range and mode above it, min/max/hold below, and a strip chart of the last seconds of readings at the bottom.
  `F1`–`F4`: function, range (auto/manual), hold, relative.
  Built so far (`src/ui/meter.rs`): the reading in digits of seven segments with its unit, the function and `AUTO` above, the minimum and the maximum below;
  `F1`, `Up` or `Down` open a window with all functions in rows by their input (V/Ohm, mA, A), where the arrows move a frame, `Enter` or `F1` apply and `F4` cancels:
  a function is set once, not at every step, since every change switches the input path and takes 150 to 750 ms;
  `F2` AC or DC, `F3` relative, `F4` a new minimum and maximum, `Run/Stop` hold.
  No strip chart.
  The chip chooses the range; whether its RANGE key can be reached is not known, see `docs/dmm.md`.
- AWG: a list of parameters (type, frequency, amplitude, offset, duty and the trapezium's times where they apply).
  Up/Down choose a parameter, Left/Right change it.
  For digit entry: `Enter` enters edit mode on a number, Left/Right move the cursor between digits, Up/Down change the digit, `Enter` leaves.
  Output on/off on `F1`.
  Built so far (`src/ui/generator.rs`): the wave type and a picture of one period at the top, drawn from the samples that go to the FPGA, and a row for each number of that wave type under them;
  `Up` and `Down` choose a row, `Left` and `Right` change it, by 0.1 V and 1 % as in the stock firmware.
  No digit entry: the frequency changes by a step, 1 Hz to 1 MHz, that `F3` and `Enter` on its row choose.
  `F1` and `Run/Stop` the output, `F2` the wave type.
  On a model without a generator the screen is that of the test signal:
  `Test signal` for the wave type, the rows of the frequency and the duty cycle, which is all its output follows, `This model has no AWG.` under them, and `F3` alone.

## Order of work

The captures, the focus and the keys came before the screen did, so the order is not the one this file had at first.

1. Done: `src/ui/` in modules, the colours and places in `theme.rs`.
2. Done: the strip renderer (`strip.rs`, `scope.rs`) with the grid, the traces and the marks; the redraw time on the console.
3. Done: `SYST:KEY` and `DISP:DATA?` in the remote control: a key pressed and the screen read from the command line, so that what follows can be tried without anyone at the device.
4. Done: status bar and F-key label strip with change-only redraw.
   What the first screens printed (processor, FPGA version, serial number, counters) is to go to `Sys Info`.
5. Done: the cells of `F1`–`F4` from a table by focus, each with its value; held arrows repeat, faster the longer they are held.
6. Done: settings list behind `Menu`: backlight, sound, test signal, and under them what `Sys Info` has in the stock firmware.
   Backlight and sound have commands of the remote control.
   Later the list was put on two pages, which `F1` turns: the settings under headings on the first, the device's information on the second.
   With the backlight timer came a page `Power` between them, as the first was full, and the label of `F1` got the number of the page.
   The line of help was left out: there was no room for fourteen rows, a help line and space between them.
7. Done: the measurements, two lines in a box, three sets on the multi-function key.
   Done: messages in a box over the traces, for the auto set, the zero calibration and the empty battery.
8. Done: DMA and the second strip buffer.
   Done: the settings saved at power off.
   Done: `Auto`, which sets V/div, position, time base and trigger by the signal.
   Done: DMM and AWG screens.

11. Done: the X-Y mode, the third value of `Mode` on `F1` of the time base.

The offset of a channel (Up / Down in its focus) was done before the status bar, when it was asked for.

10. Done: the attenuation of the probe, 1X to 1000X, on `F3` of a channel.

9. Done, with the corrections in RAM: zero calibration, an item of the settings list.
   With the inputs shorted the firmware goes through every V/div with one channel on and with both, takes the mean of a capture and corrects the offset DAC value, whose step is 5 to 100 times finer than a count.
   Why: the zero of the calibration in the UFM is 1 to 3 counts high on the device it was measured on, and 5 at 10 mV/div, see "How it is applied" in `docs/calibration.md`.
   The corrections are kept apart from the record of the UFM, which is never written;
   in RAM at first, and in the processor's flash once there is a place for settings, which is a decision of its own.

Every step: try it on the device, say in the commit what was seen on the device and what was not, as the rest of the repository does.

12. Done: the cursors, a fourth focus on the multi-function key.

## Decided

- `Enter` puts the cursors back, as it puts back what the arrows move in the other focuses; which of A and B the arrows move is on `F2` alone.

- The arrows keep the roles of the stock firmware (the table above), not "Left / Right the main value" as this file had it:
  they were seen on a device that way, and an arrow that moves a mark moves it the way it points.
- `Enter` on the trigger puts the level half way up the signal; on the time base it puts the trigger back in the middle.
- The strips span x 0..320, 20 of them, so the marks left and right of the grid are in the first and the last.
- The grid is the 300 columns of a trace, x 10..310, with its frame on the first and the last of them, and 200 rows, y 16..216:
  a count of a sample is a pixel, and the samples 29 to 228 are on the screen.
