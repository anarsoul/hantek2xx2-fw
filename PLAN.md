# Plan

What is in the code and was not run on a device, or not far enough to
say that it works, what was put off, and what is planned. Take an entry
out when it was seen on a device, and write what was seen where it
belongs in `docs/`; take a planned one out when it is in the code, and
put what of it was not tried under "Not tried on a device".

## Not tried on a device

`time::now`, `time::after`, and `Label::of` and `Scpi::answer` not
inlined (2026-12-17): 9.8 KB less of the image. Seen on the virtual
device only. To see on a device: the redraws a second of Y-T and of the
spectrum as before, and the stack of `tools/stack.py`.

The message of the remote mode after `AUT` and `CAL:ZERO` (2026-12-17):
it is back when their own message is gone. Seen on the virtual device
only.

The held capture drawn when the remote mode ends while the scope is
stopped (2026-12-17), in place of the traces of before the remote mode,
before the next command after `SYST:REM OFF`, and with its measurements.
Seen on the virtual device only, with the trace; not tried with the
spectrum, the scan of the slow time bases or the roll.

The split of the drivers from what uses them (2026-12-17: `link`,
`leds`, `flash`, `adc`, `matrix`, `cs7721`, `port`) was run on a 2C72
over SCPI: the test signal from 1 Hz to 1 MHz on CH1 with a
10X probe, both slopes, the normal and the single sweep, auto set, V/div
and coupling, both channels, `SYST:KEY`, seven functions of the
multimeter with nothing at its inputs, the saved settings and zero
calibration read at the start, the port closed in the middle of a
capture and opened anew. 48.5 frames a second at 10 us/div and 22.2 at
1 ms/div in the remote mode, as before; 5920 bytes of the stack never
used. A program that opens the port at once after another left a block
unread gets up to 128 bytes of it, two packets; 50 ms later none. The
settings were there again after turning off and on, and `*IDN?` gave the
model and the serial number 31 ms after the port appeared. By hand: the
keys and their beep, the relays with V/div, the red LED of `Run/Stop`
when stopped, and a NiMH cell on the multimeter, 1.291 V as expected.
Not tried: a D model.

The text in DejaVu Sans (2026-12-17): the large text of the generator
and the multimeter (`text_on` and `draw_unit` in `src/ui/large.rs`) and
all small text (`draw_small` in `src/ui/text.rs`), with the places of
the small text in pixels. Seen on a 2D42 over SCPI:

- the multimeter in all functions but AC and the `A` input, with `REL`
  and `AUTO`, the units V, mV, MΩ, Ω, nF, mA and A, and the window of
  the functions;
- the generator on all wave types, values of up to 19 characters
  ("1.234 V (2.468 Vpp)"), and a shorter name or value after a longer
  one, which left nothing behind;
- the status bar with 500 mV DC and GND, 500 us and 500 ms, the trigger
  at -600 mV, "AWG On" and "AWG Off"; the spectrum, linear and
  logarithmic; the cursors' letters and readout; the settings list with
  the whole serial number;
- a redraw of all strips, timed with a temporary query: 12.8 ms with the
  box of rise and fall and 15.3 ms with the cursors' readout, against
  14.2 and 18.4 ms with the font of 6 by 12; the spectrum 12.6 ms both
  ways; 5616 bytes of the stack never used after those screens.

Not seen yet: the units with k, µ, Hz and %; a message box over the
traces; "No FPGA"; the generator screen of a model
without a generator (2C42 and 2C72), with its note; and how long the
generator screen takes to draw. The screenshots of the README were taken
again on the 2D42: the scope with Vpp and frequency, the settings list,
the multimeter and the generator.

After a review of the widths in the small font: the lines of a message
box over the reading are centred by their width, not by their count of
characters; "No FPGA" takes the place of the CH1 field too, as "AWG
Off" does; the border between the time base and the trigger moves with
the spectrum, so that "500mHz" and "100 kHz" fit, and the trigger field
is 52 pixels with the scope, for "X-600mV"; a level of the spectrum
without the coupling if it does not fit ("-100 dBV" with GND); the box
of the cursors' readout wide enough for its widest line, "1/ΔT 1.234
MHz" (89 pixels), not 84 at the most. Seen on the 2D42: "X-600mV" and
"/-600 mV" whole; "500mHz", "200mHz", "50 mHz", "20 kHz" and "2 MHz"
whole, with "Normal" beside them; the fields clean after the spectrum
and back, twice; "-100 dBV" with GND and "-60dBVGND"; "1/ΔT 1.226 MHz"
whole in its box; "Remote control is active." in the middle of its box
over the reading and over the generator. Not seen: "No FPGA", and "100
kHz", which no time base that was tried gave.

The glyphs as tools/name-font.py places them: a box that one bit a
pixel leaves a whole column or more wider than the outline's side
bearings is that much narrower (W and w, the comma and the backtick in
the small font, the asterisk in the large one), and blank columns that
are all on one side are shared as those bearings are (F, b, p and w in
the large font), so that "AWG" no longer reads "AW G". Seen on the
2D42: "AWG On", "Test signal AWG" and "Waveform" without a gap at the
W; "Amplitude", "1.0 V (2.0 Vpp)" and "Freq. step" evenly spaced.

Smooth text (2026-12-17): both fonts have two bits a pixel, made with
full hinting, and are drawn in 4 colours from the background to that
of the text (`shades` in `src/ui/text.rs`); the strokes over a box are
given the colour of the box. "*", "K" and "k" of the large font and
"w" and "y" of the small one are a pixel wider than before. Seen on
the virtual device: the scope, the settings, the generator and the
multimeter. Not seen on a device: how the two colours between look on
the panel, and whether a redraw of all strips still takes 14 ms.

The fonts of embedded-graphics cut to their ink (2026-12-17): the small
text in the font of 6 by 12 and the large text of the generator and the
multimeter in that of 10 by 20, each character without the columns that
have no ink on either side and with one of space after it, the digits all
as wide, one bit a pixel (`tools/mono-font.py`); DejaVu Sans only with
the feature `dejavu`. The image is 4.4 KB smaller. Seen on the virtual
device: the scope, the settings, the multimeter with V, kΩ and nF, the
generator, the cursors' readout with Δ, the spectrum and the box of the
measurements. Not seen on a device. The screenshots of the README are
still those of DejaVu Sans: take them again on a device.

The box of the cursors' readout always 93 pixels wide (2026-12-17): as
wide as its longest line, it cut the "1 kHz" of the logarithmic spectrum
in two when a cursor was moved while stopped. Seen on the virtual device
only, not on a device.

Arbitrary waves (2026-12-17, `src/arbitrary.rs`): seen on a 2D42 with
the output to CH1: every command and its errors; uploads of 2, 256 and
1024 points, also while the wave plays; a byte 0x0a in a block; a form
feed between the header and the block; `F2` through all nine types; the
pictures; `ARB1` to `ARB4` as the stock firmware put them out; and every
block that is refused or whose line does not run (cut short, `#0`, two
blocks on a line, a line that is not UTF-8, the port opened anew, a
block past the 128 bytes of a line), each of which left no table and the
output at the offset. Not tried on a device: the start after a saved
`ARB`, or `ARB1` to `ARB4` whose slot is blank, which is a square wave
at 10 MHz at most with the rest kept (in a host test).

On a 2C72, which has no generator (2026-12-17), with the test signal at
CH1: `SOUR:ARB:DATA` gives `-241` and loads nothing, as `SOUR:FUNC ARB`
and `ARB1` do; a line with `#0` before `;SOUR:FREQ 5000` gives `-161`
and leaves the frequency; two blocks on a line and a block cut short
give `-161`; with `SYST:AWG:FORC ON` tables of 4 and 1024 codes are
loaded, read back and selected, `ARB1` gives `-221` (its slot is blank
there) and a refused block empties the table; after `SYST:AWG:FORC OFF`
the test signal is as before, 1 kHz, 2 kHz and 10 kHz at 50 %, 30 % and
70 %, 0 V to 2 V. The screen of the test signal is as it was. Not seen
on a model with a generator: that a line with `#0` is not executed.

The flasher (`flasher/`, `hantek-flash` and `hantek-flash-gui`) was
run on Linux with a 2C72 (2026-12-15), the command line and the window:
`list`; `backup`, the same file as dfu-util's upload of the whole flash;
`flash` of Hantek's `HantekHTX2021090901.dfu` over this firmware (118
pages of 121 written) and of this firmware back over it (118 of 118),
50 s each, written and checked; both started after the write. Not
tried:

- A second write of the same firmware, which is to write nothing.
- `restore`, with and without `--calibration` (the box in the window);
  `leave` by itself and its refusal with no firmware.
- Windows with WinUSB put on by Zadig, and macOS; the builds of
  Windows and macOS in CI, and `Hantek Flasher.app`.
- The window on Windows with Direct3D 12, and the software adapter.
- `tools/flash.sh` with the flasher, `cargo run --release`: run with
  `check` in place of `flash` only.

The commands for zoyi_gui (`*ESE`, `SYST:CAP?`, `SYST:DMM:RES?`,
`SYST:DMM:STAT?`) were run on a 2C72 with nothing at the inputs of the
multimeter: every function, an open input, the hold, where the sequence
stands, the relative mode, 2.86 readings a second, and a count and a
mean that are those of the readings a program took itself. After
replies that were left unread, a frame in the middle of them, `*ESE`
brought a program back to the replies at the first try. A known
voltage and a known resistance were measured right. Not tried: a change
of the range in the statistics (tried on the computer only), a frame
without a number (14), a D model, and zoyi_gui itself.

The cursors (`src/cursors.rs`, `Overlay` in `src/ui/scope.rs`; the
multi-function key, `CURS:...`) were run on a 2C72 with `SYST:KEY` and
pictures of the screen: with the test signal of 1 kHz and cursors on
two rising edges and on the top and the base, the box says 1.000 ms,
1.000 kHz and 2.00 V, as the measurements do. Seen too: every key of
the focus, a step of a pixel, a held arrow up to the edge, A and B
together keeping their distance at the edge, `Enter`, the values after
another time base, probe and position, no cursors in the X-Y mode and
those of the voltage alone in the roll, the range errors of `CURS:...`.
A redraw of all strips takes 15.4 ms with all four cursors and 14.1 ms
without. `SYST:STAC?` said 3848 after these runs; what it said before
the cursors is not known. They were there again after the device was
off and on. A held arrow moves 84 pixels in 3 s where 114 were meant,
the redraws between the steps taking their time.

The RAM that was freed (`fpga::Picture`, `fpga::shown()`, the rows of
a screen picture in a strip) was run on a 2C72: the traces, the
measurements, the X-Y mode entered and left while running and while
stopped, the persistence, pictures of the scope, the settings list
and the multimeter, the auto set, and 2264 frames of `WAV:FRAM?` in
the remote mode without one repeated or left out. `SYST:STAC?` said
9008 after these runs, of 14876 bytes of stack. Not tried: the means
of the measurements with a signal that changes, and the zero
calibration.

The strings of the USB device descriptor (`usb::identify`): not tried
are a host with Windows or macOS, a scope without a serial number, a D
model, and an FPGA that does not answer, where USB is to come up after
5 s without the serial number.

The limit of 76.9 MS/s (`RateLimit::Grade40`, the third value of `Max
sample rate`, `ACQ:SRAT:MAX`), for the -40 grade of the AD9288, was run
on a 2D42, see "At 125 MS/s a half of the ADC leaves codes out" in
`docs/quirks.md`. Not tried: the setting being there again after the
device was off.

The limit of 142.9 MS/s (`RateLimit::Grade80`, `ACQ:SRAT:MAX`), for the
-80 grade, was run on a 2C72, see "At 125 MS/s a half of the ADC leaves
codes out" in `docs/quirks.md`, and was there again after the device
was turned off and on.

`ACQ:SRAT?` and `ACQ:SRAT:MAX?` with nine significant digits, rounded
(`Sci9` in `src/scpi.rs`: `7.14285714e+07` in place of `7.142857e+07`),
and the other replies rounded to seven in place of cut off, were run
on the virtual device only: the four limits, their replies sent back,
the replies of before (`1.428571e+08`, `7.692307e+07`) sent back,
`142.857e6`, which is a millionth below the limit, and the rates at
100 ns/div, 1 us/div and 500 s/div, all in `tools/test-sim.py`
(`sample_rates`). The reply stays with
an exponent and is not a plain decimal (`71428571.43`): it is shorter,
and a program reads either.

The limit of the sample rate (`Max sample rate` in the settings list,
`ACQ:SRAT:LIM`) was run with a PDM stream of 4 Mbit/s on CH1, see "At
125 MS/s a half of the ADC leaves codes out" in `docs/quirks.md`. The
row of the settings list was changed with `SYST:KEY`: `Left`, `Right`
and `Enter` each change it, and the row and `ACQ:SRAT?` follow. It
was there again after the device was off and on, and the zero
calibration was run with it on.

The multimeter (`src/dmm.rs`; `SYST:MODE DMM`, `CONF:...`, `MEAS?`,
`READ?`, `SYST:DMM:PACK?`) was run with nothing at its inputs: every
function comes up with its unit, AC and DC of the current functions as
asked, and the scope runs again after `SYST:MODE SCOP`. A voltage, a
resistance, continuity, a capacitance and a p-n junction in the diode
test were measured with the keys and the screen. Not tried: a current,
in A or mA, DC or AC; AC and DC mV with something known; whether frames
come without the pulse of bit 7 of register
A; what PB15 is at while the multimeter is off; a chip that stops
sending, which is started anew; a current with a factor other than 1,
which is drawn from its number and not from the segments of the frame.

The screen of the multimeter (`src/ui/meter.rs`; the `DMM` and `Scope`
keys) was seen in every function, with the settings list over it and
after that was closed. Not seen: the Ω and the µ a row lower, which
they were moved after the Ω was seen a row above the letters beside
it. Put off: the strip chart of the last
readings of `design/ui.md`; a manual range.

The window in which a function of the multimeter is chosen
(`src/ui/functions.rs`; `F1`, `Up` or `Down` on the screen of the
multimeter) was run on a 2C72 with `SYST:KEY` and pictures of the
screen: the frame at the edges and back in its column after a shorter
row, the labels of `F1` and `F4`, one function set by `Enter` and none
while the frame moved, `F4`, `DMM` and `Menu` closing it without a
change. Not seen: a message over it. Which input each function is
measured at (V/Ohm, mA, A, the rows of the window) is a guess from the
front panel, not seen.

A message over the multimeter (`Meter::set_message`), which `The
battery is empty.` is for the 3 s before the device turns off: not
run. It needs a battery that is empty.

The hold (`Run/Stop`, `SYST:DMM:HOLD`), with `Hold` in the status bar
and the LED of the key red, green without it; the relative mode (`F3`,
`SYST:DMM:REL`) and the minimum and the maximum under the digits
(`F4`, `SYST:DMM:STAT?`) were run, over SCPI and with `SYST:KEY`. Seen
then: the digits stayed as they were when the relative mode came on
with the same frame; the screen is told of every change of the reading
since, which was not run. Not tried: the multimeter and its function
being there again after the device was off; `F3` right after a
function was set does nothing while there is no reading, which is not
told on the screen.

The generator (`src/awg.rs`, `Fpga::change_generator`; the `AWG` key,
`SYST:MODE GEN`, `SOUR:...`, `OUTP`) was not run on a device that has
one: no 2D42 or 2D72 was at hand. On a 2C72 the screen of the test
signal was seen, its keys were tried with `SYST:KEY`, and the output
was measured on channel 1: 2199.4 Hz and 47.0 % high for 2200 Hz and
47 %, 12345.7 Hz and 25.4 % for 12345 Hz and 25 %, 776.8 Hz and 80.2 %
for 777 Hz and 80 %; `F2` after `Time` goes through the four
frequencies and keeps the duty cycle; what the test signal does not
have gives `-241`; the screen, the frequency and the duty cycle were
there again after the device was off. Taken for one with a
generator (`SYST:AWG:FORC ON`) the screen was seen with every wave
type, the keys and the limits were tried over SCPI, and the frequency
and the duty cycle were measured at the output, see "The generator" in
`docs/fpga.md`. 6.6 KB of the stack were never used then, 9.5 KB
before. Not tried: that status bit 6 is set
there; any wave type but the square, every amplitude and offset but
1 V and 1 V, the factors of the calibration; the output off, which
writes an amplitude of 0 and clears bit 6 of register `02`; the LEDs of
`Run/Stop`; the screen of the generator being there again after the
device was off. Put off: digit entry for the frequency.

The vertical position of a channel (`Up` and `Down` after `Channel`,
`CHAN<n>:OFFS`):

- V/div other than 500 mV, 1 V and 2 V: the test signal of 2 V does
  not fit the finer ones and is a few counts at the coarser.
- A signal on CH2 moved; it was moved with nothing connected.
- A device without `bias_up` and `bias_dn`: `OFFSET_SPAN` is from one
  2C72, and its second half a guess.

The X-Y mode (`Mode` on `F1` after `Time`, `TIM:MODE XY`) was run with
two square waves, which is a rectangle with its diagonals, at
200 us/div and at 100 ms/div, and the mode was there again after the
device was off. Not tried: a figure of two sine waves.

The text of a message in the middle of the traces is drawn as that of
the measurements is since the redraw was made faster: the characters
that are in the strip, without their background. The measurements were
seen so; a message was not.

The persistence (`Persistence` in the settings list, `DISP:PERS`) was
run with a PDM stream on CH1 at 200 ns/div and at 10 us/div: the
earlier traces are there, dimmer, under the trace; a redraw of all
strips takes 14.2 ms to 14.4 ms with it, as without; 9.5 KB of the
stack were never used. Not tried: that it is there again after the
device was off, the row of the settings list changed with the keys,
channel 2 as the channel the keys act on, and the slow time bases from
100 ms/div on, where a trace is shown as it comes.
Seen on a device with CH1 on alone: the earlier traces are there with
the keys on CH1 and with the keys on CH2, which is off.

The auto set (`Auto`, `AUT`) was run with a PDM stream of 4 Mbit/s, 0
to 4.3 V, through a 10X probe on CH1, and with the test signal of 1 kHz
on CH1, alone and with CH2 on and nothing there: from 5 V/div and
1 us/div it set 500 mV/div, 500 us/div and the level half way up, and
with both on CH1 was in the upper half and CH2 as it was. With coupling
GND it changed nothing and gave `100`. Seen to do badly:

- The test signal of 1 Hz: it set 20 mV/div and 20 ms/div. Its
  captures are 61 ms long, so it saw one level and its noise, and took
  the noise for the signal. A signal that slow should be told as none,
  or be looked for with slower captures.
- The test signal of 100 kHz and of 1 MHz, before the levels were
  looked for at 49.77 kS/s (`AUTO_LEVELS_CLOCK`): it is in step with
  the sample clock, and at the 50 kS/s of 2 ms/div every sample was at
  the same place of its period, a flat line. Whether a signal was found
  then hung on single samples off that line, so it was found now and
  then, with V/div and the trigger level from the noise. A generator
  within a few Hz of a multiple of 50 kHz must have done the same: so
  on the virtual device, not seen on a device. At 49.77 kS/s, seen on a
  2C72 with the test signal at about 0.2 V on CH1: 1 MHz found five
  times of five (50 mV/div, 500 ns/div), 1 kHz five of five
  (500 us/div), 100 kHz four of five (5 us/div). And five of five
  each, at 50 mV/div with the level half way up: 50 kHz (5 us/div),
  100 kHz (5 us/div), 150 kHz (2 us/div). Not tried there: 10 MHz, and
  a generator from elsewhere at 1 MHz.
- A signal within a few Hz of a multiple of 49 766 Hz is the flat line
  now, and is not found: no round frequency is one, but a generator
  can be set to it. Seen on a 2C72 with the test signal at 49 766 Hz:
  `100` once of five, and four times V/div and a time base from the
  noise, 10 or 50 mV/div and 10 ns/div to 10 us/div.
- Once in those fifteen, the first capture after `CHAN1:SCAL 5` and
  `AUT` sent at once was at the top of the ADC from end to end, at
  10 V/div: clipped at the coarsest V/div, the search took that as
  settled and ended with `100`. It looks like the input not settled
  after the change of V/div; not looked into.

Not tried: a small signal, AC coupling with a signal that is found, a
signal on CH2 or on both channels.

The messages in a box over the traces. Seen on a device: `Searching
for a signal...`, `No signal was found.` and that it is gone after
3 s, `The zero calibration is done.`. Not tried:

- A key that takes a message away, and the messages of a zero
  calibration that runs or failed.
- `The battery is empty.` for 3 s before the device turns off, with
  the settings list open too, which it closes. It needs a battery
  that is empty.

The battery icon in the status bar. Seen on a device: the outline with
four segments at 4.15 V on external power, without a plus while PB7
was high (the battery was full), and with the plus, steady, once the
battery was used a little and the charger connected again. Not seen:

- Fewer segments, at the steps of 3.45, 3.52, 3.61 and 3.82 V taken
  from one discharge on kind 3 (`docs/power.md`).
- The red icon below 3.42 V, which needs a battery that is nearly
  empty.
- The icon on processors other than kind 3, which has steps of its own:
  3.4, 3.6, 3.75 and 3.9 V, red below 3.3 V (`STOCK_STEPS`). Their
  reading is the stock one and was not compared with a multimeter:
  "Measuring the battery of another device" in `docs/power.md` says how
  to take the numbers for them.
- The corrected reading of kind 3 (`battery_mv`): the line is from the
  points of one device. Seen on that device with the scope running:
  within 0.01 V of a multimeter from 4.10 V down to 3.36 V, and the power
  off at 3.3 V; with the multimeter on the screen 0.08 V high at six
  voltages (`docs/power.md`). Not seen: the 0.08 V taken off with the
  multimeter (`METER_LESS_DROP_MV`), the power off at 3.35 V, and the
  scope stopped by `Run/Stop` or the generator's screen, taken as the
  scope running and not measured.
- The first reading after a start dropped, and a reading the screen did
  not take sent again.
- Without a battery the charger's status toggles, so the plus is
  expected to blink then.

Time base and trigger:

- The check of `bak` at the slow time bases (`Fpga::wrong_post`): a
  capture whose end is not `bak` after its trigger is dropped and `pre`
  and `bak` are written again. Move the trigger left and right a few
  times at 200 ms/div; the console says `written again` when it acts,
  and the capture after that has to have its edge at the mark.
- The second start, 20 ms after one that came after other writes: that
  it is heard is a guess.
- The normal sweep at 200 ms/div and slower with the trigger moved: the
  edge at the mark in every capture. Only the auto sweep was run there,
  which goes on without a trigger when the signal is slower than about
  2 Hz.
- `Enter` after `Time` (the trigger back in the middle) and after `Trig`
  (the level half way up the signal).
- The trigger nine divisions from the middle, and a move of it while
  the scope is stopped.
- The trigger on a signal on CH2; it was run with nothing connected
  there.
- Both channels in the scan and in the roll.
- Time bases slower than 1 s/div.
- How the two halves of the ADC differ on CH2 with the interleaved
  sampling, and its correction from the calibration and from the zero
  calibration (`CAL:ZERO:INT?`), which was run with CH1 alone.
- That a record of version 1 of the zero calibration is read.

The zero calibration (`Zero calibration` in the settings list,
`CAL:ZERO`):

- That it fails with a signal on an input, and what the settings list
  says then.
- Started with `Enter` in the settings list; it was started with
  `CAL:ZERO`.
- Started while the scope is stopped.

The settings and the zero calibration in the flash (`src/storage.rs`):

- The way back to the first page of a pair, which is the first time a
  page is erased. The change to the second page was seen for both pairs.
- That a build from before reads the zero calibration of 192 bytes.
- A page with something else in it, a record cut short, and a record
  that is shorter or longer than that of the build: on the computer
  only, with the tests of `src/record.rs`.
- The save by an empty battery.

The margin of the stack in `tools/size.sh` is from a run through the
settings list, both channels with cursors and persistence, the X-Y
mode, the roll, the auto set, the multimeter, the generator with
`SYST:AWG:FORC ON` and 523 frames of the remote mode: 6028 bytes of
14764 were used at the most. The zero calibration, run by itself, used
6204. With the interrupts on while `to_trace` runs (2026-12-15, on a
2C72, b66b855) the zero calibration still took 6204, and the run
through the screens after it 6500 of 13868, which is what the margin is
made of now; which step went deeper was not told apart then.
`tools/stack.py` does the run and prints the use after every step: run
it after power-on. The save at power off cannot be seen with
`SYST:STAC?`.

The screen (`src/ui/`):

- The measurements with both channels on, of CH2, at other time bases
  than 1 ms/div, and of a signal that is not the test signal. The three
  sets were seen of CH1 alone with the test signal at 1 kHz.

- The settings list: that `Backlight` changes the brightness and that
  `Sound` silences the keys. The values were read back, the panel and
  the buzzer not looked at and listened to.

- Right after `*RST` with a channel turned on, one capture was drawn
  with CH1 two divisions lower than it is and no CH2; the next ones
  were right. Not seen again in 15 tries, of which the first four
  frames were read with `WAV:FRAM?` each: CH1 was where it is in all.
  The first frame may still be of CH1 alone, taken before the channel
  was turned on, which is as it should be.

- How it looks to the eye: whether anything flickers, whether the dots
  of the grid can be seen and the two channels told apart. Only the
  memory of the panel was read, with `DISP:DATA?`.
- `DISP:DATA?` on a panel that is an ILI9341, and on a processor from
  ST.

Remote control (`docs/scpi.md`). What was run on a device is at the top
of that file. Not tried:

- A reply that comes whole, a frame with its 6144 bytes most of all,
  on the other kind of processor than the one it was seen on (a clone
  with `usb_driver.rs`, or one from ST).
- That what was set is seen on the screen: the values were read back,
  and the screen looked at for a few only.
- A program that does not set DTR, and one that opens the port while
  another's reply waits.
- That a program written for OpenOSC reads the preamble and a frame
  right: the forms are from its documents, not from a run against it.
- `CAL:ZERO` and `CAL:ZERO:CLE` in this run; they were run before.

The measurements (`src/measure.rs`; the multi-function key,
`WAV:MEAS?`, `MEAS:ITEM?`) were run with the test signal on CH1, 1 kHz
to 1 MHz, duty cycles of 25 %, 50 % and 80 %, DC and AC coupling, with
a position, with a part of the points, and with a signal that leaves
the range; the five sets were seen on the screen. Not tried:

- A signal that is not a square wave: the RMS and the rise time of a
  sine wave are in the tests on the computer only.
- A rise time that is not that of the samples: the edges of the test
  signal are faster than a sample at most time bases. At 5 us/div and
  faster it gave 280 ns to 350 ns, which nothing else confirmed.
- A signal on CH2, and the measurements of both channels on the screen.
- A probe other than 1X.

The bandwidth limit (`F4` after `Channel`, `CHAN<n>:BWL`) was run on
CH1 with the test signal at 10 MHz, which it made 8 % smaller, see
"Registers 00 and 01" in `docs/fpga.md`, and set with `F4` on CH2; it
was there again after the device was off, and the device started with
the record of the settings of before this change in its flash, which
is of another version. Not tried: a signal on CH2 and a signal above
20 MHz. The status bar does not tell that it is on.

`TFOR`, `*OPC?` ended by a line, the model in `*IDN?` and
`SYST:DMM:READ?` were run: one capture without a trigger in the normal
and in the single sweep, `0` from `*OPC?` 9 ms after a `STOP`, `2C72`
with a serial number that ends in `-70`, and the reading of eight
functions with nothing at the inputs. Not tried: a device with a
generator or without a serial number, a reading with a prefix other
than m and n, and one that is held with something at the inputs.

Frames and the remote mode (`WAV:FRAM?`, `WAV:SEQ?`, `WAV:SNAP`,
`SYST:REM`) were run with a script, see "Frames" in `docs/scpi.md` for
the rates. A host that stops reading for 0.8 s in the middle of the
first channel was tried on a 2C72, both channels at 100 us/div in the
remote mode, by leaving about 3.5 KB of replies to `*IDN?` unread before
`WAV:FRAM?`: in 12 frames out of 12 the second channel came as zeros
with `-230`, and the block could be parsed. A stall before the frame
gave a whole frame of a newer capture, and 200 frames before and after
had none repeated and no error. That was before both channels were read
into RAM ahead of the block (`Scpi::frame`). With that, on a 2C72 with
a 10X probe on CH1 and CH2 open: 77 frames with the same stall all
whole, without `-230`; 600 frames of `WAV:FRAM?` and `WAV:ENV? 500` with
`SYST:KEY Up` and `Down` changing the time base between 100 and
200 us/div at random moments, the channels of every frame of one time
base, no `NAN`, no error; the rates of the table in "Frames" of
`docs/scpi.md` (both channels at 200 ns/div with `SYST:REM ON`: 28.6).
Releasing the lease before the block was sent made that 14.8: the task
then read captures while the block went out. Not tried:

- The keys in the remote mode with a finger: that they do nothing while
  a program has the port open, that the power key still turns the
  device off, and that a key ends the mode when nobody has the port
  open. `SYST:KEY` was seen to act, and the port being closed to end
  the mode.
- Whether a key ever came between the reads of the two channels of a
  frame in the runs above, so that the next capture was read
  (`FRAME_TRIES`): nothing tells it from the host.
- A packet that the host never takes: `put` in `src/usb.rs` gives up
  the write after `REPLY_PATIENCE`, but the packet that was put into the
  endpoint before stays VALID, and every packet after it waits for it.
  Seen when IN stopped for good (the hang of the SCPI task, see
  "Seen on a device" in `docs/clones.md`, since fixed). Putting the
  endpoint to NAK when a packet is given up would let the next ones
  through; not done, nothing makes it happen now.
- A read of the roll or of a slow acquisition that is dropped
  (`capture_to` gives `None`) leaves no capture held, since `samples`
  were written over; before, the one of before stayed held over them.
- A signal on CH2 in a frame; it had the noise of an open input.
- Frames for hours: the number of the capture going round, the stack.
  5.1 KB of the stack were never used after these runs, 5.5 KB at
  start. Before a release, with the signal at the input
  changed meanwhile: on a 2C72 (2026-12-17) the stack in use went from
  6588 to 6796 bytes with the scope running, no key and no command,
  while the probe was moved from a short to the test signal, and what
  used them is not known (`least` in `tools/size.sh`).

From the review of 2026-12-15, built and not run:

- `console::flush` giving up after about 250 ms: what was printed
  before the power off still comes out whole on the console.

The spectrum (`TIM:MODE FFT`, `F1` after `Time`). Seen on a device
(2026-12-16, a 2C72, CH1 with a 10X probe on a PDM signal of about
3 MHz): it is drawn at 200 ns/div, 5 us/div, 50 us/div and 1 ms/div,
with the peak and the status bar; at the slow time bases the stream
is folded into a flat floor, since the FPGA leaves samples out
("Register 0f and `c8 07`" in `docs/fpga.md`). With the test signal
of 1 kHz (10X probe, 500 mV/div, 1 ms/div; the capture had 0 V to
1.94 V and a duty cycle of 50.0 %, so -1.18 dBV for the fundamental of
a perfect square wave): the peak box said 1.002 kHz and -1.3 dBV, and
the tops of the columns at 1, 3 and 5 kHz on the screen were at
-1.6, -11.2 and -15.2 dBV, where a DFT of 1024 samples of the same
capture in f64 on the computer gave -1.64, -11.27 and -15.47 dBV in
the bins nearest to them: within a pixel, 0.4 dB. The stack: 6412 bytes
at the most since power-on after a session of spectra at many time
bases and `tools/stack.py`, which now has a step for the spectrum;
below the 6500 that `least` in `tools/size.sh` is made of. The image
that the gains of the two halves of the ADC make with the interleaved
sampling, seen with the test signal at 7.3 MHz: -40 dBc at 200 MS/s and
500 mV/div, -54 dBc at 1 V/div, -30.5 dBc at 250 MS/s ("7. The
interleaved samples do not match" in `docs/quirks.md`). The cursors
in the spectrum, with the test signal at 1 ms/div: `F4` put cursor A
on 1.002 kHz at -1.3 dBV, then on 2.960 kHz at -11.4 dBV and 4.960 kHz
at -15.5 dBV, as the peak box and the columns had them before; once
on 800 Hz, an alias of the samples the FPGA leaves out, which comes and
goes from one capture to the next. `CURS:XA 3kHz` put A on 2.96 kHz,
`CURS:YB -41.3` on -41.2 dBV, values off the screen gave -222, and the
box had both differences. The stack after that: 3800 bytes never used,
6308 used. The logarithmic frequency scale (`DISP:FFT:FREQ LOG`), from
bin 1 to half the sample rate: at 1 ms/div from 97.7 Hz to 50 kHz with
the lines of 100 Hz, 1 kHz and 10 kHz, at 200 ns/div from 195 kHz to
100 MHz; `F4` found 1 kHz, 3.019 kHz at -11.2 dBV and 4.972 kHz at
-15.4 dBV. A spectrum took 13.2 to 13.7 ms on it and 12.6 to 13.2 ms
on the linear scale. The stack after that: 6572 bytes, which is the
`least` of `tools/size.sh` now. The scale was kept over a power off.
The window (`F3` after `Time`, `DISP:FFT:WIND`), with the test signal
at 1 ms/div, where the fundamental is 0.24 of a bin from the middle of
one: `F4` put cursor A on 986 Hz at -2.0 dBV with the rectangular
window, on 1.001 kHz at -1.1 dBV with Hann and on 1.014 kHz at
-1.2 dBV with the flat top. The FFT took 10.4 to 10.6 ms, 10.7 to
11.0 ms and 11.9 to 12.1 ms. A change of the window while stopped drew
the same capture anew with it, by the key and by `DISP:FFT:WIND`; the
window was kept over a power off; 6516 bytes of stack used after that.
The average of the spectra (`F4` after `Time`, `DISP:FFT:AVER`), with
the test signal at 1 ms/div and the Hann window: with 64 the noise
floor was a smooth line in which the even harmonics showed, and `F4`
of the cursors put A on 1.001 kHz at -1.1 dBV, as without it. A change
from 500 mV/div to 1 V/div started it again: the noise was rough at
first and smooth after 4 s. While stopped, 20 moves of the trigger drew
the held capture anew without adding it: the trace was the same to the
pixel. `OFF`, `4`, `16` and `64` by the key and by SCPI, others -224,
and the setting kept over a power off. A spectrum took 13.4 to 13.6 ms
in all, 0.5 ms more than without the average. The stack: 6652 bytes,
for which `least` in `tools/size.sh` is raised; `tools/stack.py`
after a power on, 6392. `F4` of the cursors after `CURS:XA 0`, on a
stopped capture: before, 5 times in 12 on another peak than the
highest (4.64 to 19.2 kHz), where a peak of the noise in column 1 was
next to cursor A in column 0 and taken for the one it was on; since
`F4` goes on from a peak only where it put A itself, 12 times in 12
on 1 kHz. Pressed again it went to 3, 5, 7, 9, 11 and 13 kHz, stopped
and running, and after `Right` moved A it went to 1 kHz again.
Max hold (`F4` after `Time` after `64`, `DISP:FFT:AVER MAX`), with the
test signal stepped from 1 kHz to 1.5, 2.3 and 3.7 kHz and the Hann
window: the four fundamentals stayed on the screen at the same level,
that of one alone; from 3.7 kHz to 1 kHz the held peak at 3.7 kHz
stayed to the pixel; at one frequency the peaks were those without it
and the noise floor higher. While stopped, 10 moves of the trigger drew
the held capture anew without adding it, the same to the pixel. A
change of V/div started it again. The label `Max hold` and the cycle of
`F4`, `MAX` and `maximum` by SCPI, `0` and `5` -224, `MAX` kept over a
power off. 6524 bytes of stack used.
The keys after `Channel` with the spectrum (2026-12-16), with the test
signal of 1 kHz and a 10X probe: the top of the grid was 10 dBV after
the update from a build without it, and `Enter` put it at 30 dBV at
500 mV/div; `Up` and `Down` moved it by 2, 1 and 1 dB at 10, 5 and
2 dB/div, the offset of the channel staying 0. From 0.5 to 2 V/div the
fundamental stayed at -1.3 to -1.7 dBV (`WAV:SPEC?`) and in its place
on the screen; at 0.2 V/div, 10 divisions of the signal, it was
clipped: -6.9 dBV, and nothing on the screen said so. Cursor A of the
level at -10 dBV read -4 dBV at 2 dB/div and -20 dBV at 10 dB/div;
`DISP:FFT:SCAL 7`, `DISP:FFT:REF 130` and `-161` were refused. `F2`
showed the spectrum of CH2, still in FFT, with the keys and the outline
on CH2; while stopped it turned CH1 on, the held capture of CH2 drawn
with the new top of the grid until the run. `-105dBV AC` in the status
bar. The top of the grid and dB/div kept over a power off; 4536 bytes
of stack used after it.
The sign of a clipped spectrum (2026-12-16), with the test signal of
1 kHz and a 10X probe: the field of CH1 said `Clipped DC` in red at
200 mV/div and 50 mV/div (cursor A on the fundamental at -12.7 dBV in
place of -1.1 dBV), `0 dBV DC` at 500 mV/div and 1 V/div, the same on
three screens taken one after the other; it did not blink at the
border. `F2` (Source) to CH2, with nothing on it, while clipped: the
sign went and CH2 showed `0 dBV DC`; `F2` back to CH1 brought it back.
The status bar with the spectrum (2026-12-16), with the test signal of
1 kHz on CH1: the field of CH2 said `10 dB/div` in white, and
`5 dB/div` after `DISP:FFT:SCAL 5`; the field of the trigger `Normal`
and `Single` after `TRIG:SWE`, in yellow; after `Trig` the label of
`F1` said `Level 940 mV`, and `1.14 V` after `Up` twice. `F2` (Source)
after `Channel` to CH2: the dB/div in the field of CH1, the field of
the trigger in blue, and `Level 200 mV`. Back in Y-T: `Off` for CH2,
`/ 1.14 V` and `Source CH1` as before.
`Auto` with the spectrum (2026-12-16), with the test signal of 1 kHz
and a 10X probe: from 5 V/div and the top of the grid at -20 dBV, and
from 50 mV/div and -40 dBV by the key, it set 500 mV/div and 10 dBV,
which `Enter` sets too, and the spectrum stayed. A capture of both
channels held while stopped, then `TIM:MODE FFT`: an empty grid, and
`WAV:SPEC?` answered `-230`, after `WAV:SNAP` too; after `RUN` the
spectrum of CH1. The noise floor, CH2 with nothing on its input:
-68.6 dBFS (a full-scale sine of 128 counts being 0) at 10 mV/div and
-71.7 dBFS at 100 mV/div and 1 V/div with the Hann window, the median
of the bins, 0.8 and 0.55 counts RMS of noise; a DFT in f64 of the same
samples gave the same to 0.1 dB, so the ADC's noise is above that of
the FFT. The scan at 100 ms/div (1 kSa/s), with the test signal of
100 Hz: before the fix the screen was blank at the start of each scan,
and with `DISP:FFT:AVER 64` the spectra of the parts were shown, not
averaged, between the averaged ones. After it the spectrum is shown and
averaged once a capture, when 1140 to 1390 samples of it had come, and
not again when it was complete: `averaged` of `WAV:SPEC?` went up by 1
every 3 s; nine pictures in a row were all averaged. The level of the
floor between the harmonics changed from capture to capture, from -44
to -62 dB below the peak, in the samples too: the edges of the square
wave fall on the samples in some places of a capture, 10 samples a
period, and its harmonics fold back without an anti-aliasing filter.
4620 bytes of stack used after that.
Not seen yet:

- How long a spectrum takes. Seen on a device: 20 ms in all at first,
  when the columns took divisions of 64 bits, which the processor does
  in software; with shifts in their place 12.2 to 12.9 ms, of which the
  FFT is 10.6 to 11.2 ms (at 200 ns/div and at 1 ms/div), against about
  6 ms by the disassembly. Ten a second are 12 % of the processor. To
  make it faster if needed: the largest value of a stage found in the
  butterflies of the stage before and not in a pass of its own, loads of
  the 24-bit values by halfword and byte, radix 4.
- `WAV:SPEC?` (2026-12-16), seen on a 2C72 with the test signal of
  1 kHz: the header (bin width 195.3 Hz at 200 kSa/s, peak 1001.8 Hz,
  2 mV a count at 50 mV/div), a level the same as cursor A on the
  screen (-21.38 dBV against -21.4 dBV), `averaged` 1, counting up to
  64, and `MAX`, `FLAT`, `-221` in Y-T, and 6 ms a reply; zoyi_gui
  shows it.
- `WAV:SPEC?` in the remote mode (2026-12-16), seen on a 2C72 with
  the test signal at 1 ms/div: before the fix the spectrum stayed as it
  was at `SYST:REM ON` (zoyi_gui); after it, with `DISP:FFT:AVER OFF`,
  6 replies of 6 differed, with and without `SYST:REM`, `averaged`
  counted up to 16 with `16`, and `WAV:SNAP` then `WAV:SPEC?` took 47
  to 53 ms. `WAV:FRAM?` of one channel in the remote mode, FFT against
  Y-T: 22.2 against 22.8 frames a second at 1 ms/div, 38.6 against 50.0
  at 10 us/div. The spectrum after `WAV:SNAP` was seen to be of a newer
  capture on a 2D42 (2026-12-18), outside the remote mode: it had the new
  frequency after each change of the generator. Not seen: the same in
  the remote mode, and the scan and the roll in the remote mode.
- A change of the generator while the scope runs starts a new
  acquisition (`ask_generator`): seen on a 2D42 over SCPI in Y-T at
  1 ms/div only. Not seen: the same in the roll and in the scan (100 ms/div
  and slower), where the trace begins anew, and with the test signal of
  a C model from the settings list, the one change of the generator
  that the keys make while the scope runs.

The fixes after the review of the spectrum, run on a 2C72 (2026-12-16,
`9a8bbba`) with the test signal on CH1, over SCPI and with pictures of
the screen:

- The other frequency scale while a single sweep waited for its trigger
  (1 Hz), both ways, and during a scan at 1 s/div to its end: the trace,
  the grid and the cursors had the same scale.
- Another probe attenuation while stopped: 1X for 10X took the trace,
  the cursors and `WAV:SPEC?` down by 20.00 dB; in Y-T `WAV:PRE?` and
  `MEAS:ITEM?` followed it.
- `STOP` in Y-T, then `TIM:MODE FFT`: `WAV:SPEC?` sent the spectrum, the
  cursor on the peak read 1.001 kHz, and `Clipped` was there at
  200 mV/div.
- Max hold at 3.7 kHz, Y-T, 1 kHz, the spectrum: the bin of 3.7 kHz was
  at -55.6 dBV after -1.4. The average of 16 was the same after `STOP`,
  Y-T and back.
- 1 s/div with 658 to 708 samples of a scan in: dB/div and the top of
  the grid were changed and the spectrum stayed. In the remote mode
  `WAV:SPEC?` went on with the scan at 100 ms/div.
- 1 ms/div, `STOP`, 500 us/div: the cursors stayed at 1.002 and
  2.960 kHz, Hz/div was `5 kHz`, dim, and after `RUN` all were of the new
  time base.
- `STOP` 0.12 s after another test signal, three times: the levels at
  the cursors were those of `WAV:SPEC?`.
- `F4` with a square wave of 10 kHz at 10 us/div went to the column of
  bin 1 on both scales, and with 200 Hz at 500 us/div to column 0.
- `SYST:STAC?` said 5912 after these runs, of 12276.

Not tried: the roll with the spectrum, and another window during a scan
before its samples are there, which is to leave the screen empty.

## Before the first release

- USB IDs of our own in place of the test number `1209:0001`, which
  is not to be given out: a PID of pid.codes, asked for with a pull
  request to `pidcodes/pidcodes.github.com` (`org/<name>/index.md` and
  `1209/<PID>/index.md`; any free PID but `0xxx` and `1xxx`).
  `tools/scpi.py`, `tools/flash.sh` and the programs on the host find
  the scope by them.
- Worth doing, not needed: the auto power off and the backlight timer
  of the stock firmware; an empty battery seen once at the stock
  threshold of 3.1 V (`docs/power.md`); kind 3 turned off at 3.3 V on the
  corrected reading, seen; now 3.35 V, not seen.

## Found in the review of 2026-12-15

Read from the code, none of it seen on a device. In the order to be done.

- The power off for an empty battery is in `battery::task`, in the
  main executor: with that one hung, the battery is drained. It no
  longer waits for the screen to take the notice, and `console::flush`
  gives up after about 250 ms. Whether the check belongs to the
  executor of the power key is to be weighed against its ADC.
- Priority: medium. A query on a line that is not executed gets no
  reply: a line longer than 128 bytes (`-223`) or with bytes that are
  not UTF-8 (`-101`) only puts the error into the queue
  (`scpi::task`), so the program waits for its timeout. "Syntax" in
  `docs/scpi.md` says that a query that fails answers `NAN`. To do:
  answer `NAN` for every query of such a line, or one `NAN` if its
  queries cannot be counted; then take this out. Rare with the
  commands of `docs/scpi.md`, and a program finds its way back with
  `*ESE`, hence not higher.

## Found in the second review of 2026-12-15

Read from the code at `c3266a2`, none of it seen on a device. What the
first review had already found is left out. In the order to be done.

- The window of the flasher writes to the device that is chosen when
  the write is confirmed, not to the one it was asked for: when the
  chosen device goes away, `receive` (`flasher/gui/src/app.rs`) chooses
  the first of the others. With two devices in DFU mode, a restore can
  go to the other one. To do: keep the device in `Asking`, and refuse
  if it is no longer there.
- `CLEAR_FEATURE(ENDPOINT_HALT)` leaves the data toggle as it was:
  `endpoint_set_stalled` in `src/usb_driver.rs` sets the endpoint back
  to `NAK` or `VALID` and keeps `DTOG`. The USB specification (9.4.5)
  has it set back to DATA0, which the host does too, so the next packet
  after a halt is cleared can be lost or taken twice. A host clears a
  halt rarely (`libusb_clear_halt`). To do: clear `DTOG_RX` or `DTOG_TX`
  when a halt is cleared, also of an endpoint that was not stalled; try
  it on a device with `libusb_clear_halt`.
- What is left of a line after another program opened the port is
  still executed: `Scpi::line` checks the session for the replies only.
  `SYST:KEY Time,10000;OUTP ON` turns the output on 10 s later for a
  program that has just opened the port. To do: stop at the next
  command, and at the next line of the same packet, when
  `usb::session()` is not the one the line came in.
- `TRIG:LEV?` answers whole mV: `Settings::trigger_level_mv` cuts the
  level off to a mV, and one count is 0.4 mV at 10 mV/div, so a level
  of one count reads `0`, and the label on the screen is no better. To
  do: the level in µV, for SCPI and for the label.
- `tools/scpi.py`, `csv`: the two channels, and the preamble and the
  data of each, are read by separate queries, which can be of different
  captures while the scope runs (see "Frames" in `docs/scpi.md`), and
  the times are those of the first channel only. To do: read both with
  `WAV:FRAM?`, or stop the scope first.
- `Lcd::blit` starts the DMA with a volatile write, which the compiler
  may put before the plain writes of the pixels that come before it.
  Not seen, and unlikely with the strip handed over by reference, but
  nothing keeps it so. To do: a `compiler_fence(SeqCst)` before the DMA
  is enabled, and one after `wait` has seen it end.

## Known and not done

- Not to be done, since it costs too much for what it gives (decided on
  2026-12-15): captures that are aligned, with the trigger at the same
  point of every one, as a program for OpenOSC may expect. Here the
  trigger is at the same point within a few samples, and the x origin of
  the preamble tells where. With both channels on a capture fills the
  memory of the FPGA, so there are no spare samples to shift it by: every
  capture would lose points at its ends, for all programs, and
  hantek2xx2-gui takes one of less than 3072 points for one that is not
  complete. A program can do it for nothing with the x origin; zoyi_gui,
  which clears its persistence when the x origin changes, has to. The
  place between two samples where the signal crossed the level
  (`WAV:TOFF?` was the idea) is not told for the same reason: a program
  finds it in the samples, as zoyi_gui does.
- A capture that is read while the scope runs and is not good
  (`dropped`) leaves none to read. A `STOP` right after it has
  `WAV:FRAM?` answer `NAN` until the next run.
- What zoyi_gui still needs to know of this firmware, seen with its code
  for it turned off (2026-12-15, on a 2C72 and with hantek2xx2_sim):
  it connects, and draws both channels, the overview and a stopped
  capture as it should. With the trigger away from the middle a part of
  the screen is empty, since it looks for the trigger at `TRIG:POS`
  percent of the capture (`TRIGREC=FIXED` tells otherwise). At 100 ms/div
  the parts of a capture are drawn from where the whole one would begin,
  and `WAV:STAR` is beyond the first of them. After `TIM:SCAL` and `SING`
  in one go it kept the old time base on the screen.
- The measurements take the least and the greatest sample for the
  levels of the signal: there is no top and base of a histogram, so an
  overshoot or a spike makes the rise time shorter and moves the middle
  the edges are counted at. The RMS and the mean are of the whole
  capture, not of whole periods. No frequency counter.
- `SING` and `*OPC?` at 100 ms/div with the test signal of 1 Hz did not
  come back within 60 s, twice in some 250 runs; 4 s is usual. Not
  caught: 240 runs after that, with the console on and without, all
  ended. A line ends `*OPC?` now; `*OPC` and `*WAI` still have no way
  out but the port being opened anew.
- What the session of the desktop program asked for and is not done
  (`comments.md` and `responses.md` of 2026-12-14, not in the
  repository): a counter of the settings changed with the keys.
- The settings are saved by the power key and by an empty battery
  only: not when the supply goes away, and not by a hold of 3 s with a
  main executor that hangs.

- A start that is not heard, without other writes before it, below
  1 ms/div, where a capture is shorter than the 20 ms after which it is
  looked for: the capture of before would be read once more. Not seen.
  After other writes the status is not believed until the start was
  written again, since a single sweep started while stopped gave the
  capture of before at 200 us/div; 72 such sweeps were right after
  that.
- Every write to the FPGA is sent twice, see "A write may not be heard
  either" in `docs/quirks.md`. That it helps was not measured for the
  input stages and for the amplitude, the offset and the table of the
  generator, which need a D model.
- The line of the console once a second still has `first edge` and
  `even less odd`, which were for finding out the interleaved sampling.
- OpenOSC Panel (https://fyfar.github.io/openosc-panel/) does not find
  the scope: "No compatible devices found". Read from its source
  (`Fyfar/openosc-panel`), not tried further:
  - It asks the browser for ports of vendor `0483` and takes only
    `0483:572a` (`src/io/index.ts`, `src/link.ts`); this firmware is
    `1209:0001`.
  - It waits for an `*IDN?` reply that begins with `OpenOSC`
    (`src/link.ts`).
  - It takes the model from `SYST:CAP?` (`MODEL=`) and turns functions
    on by the version of OpenOSC.
  - It sends what is not here: `*ESE` as a mark, `CHAN<n>:FCNT?`,
    `ACQ:STAT?`, `ACQ:SETT?`.
  - It reads `WAV:PRE?` as the ten fields this firmware sends, in the
    same order (`src/io/scope.ts`).

  The way meant: more commands here first, then a change of the panel
  (a fork or a pull request) that knows these IDs and this `*IDN?`. Not
  the IDs and the name of OpenOSC in this firmware.
- More frames a second than `WAV:FRAM?` gives now, see "Frames" in
  `docs/scpi.md`: 45 of one channel and 26 of both in the remote mode,
  20 and 17 with the traces drawn. The patched stock firmware sends 26
  to 36 captures of 1200 bytes a second and 15 to 18 of 6000 bytes.
  What takes the time: a capture is read for the screen every 33 ms at
  the most and a redraw is 14 ms, which the remote mode does away
  with; then the read of a capture from the FPGA, 10 ms with both
  channels by an earlier measurement, and the bytes on the USB port,
  about 5 ms for 3072 (seen on a device), one after the other. A second buffer, so that the
  next capture is read while the frame is sent, would take 3 KB of the
  5 KB of RAM that are left. On the host, `hanteker_lib` talks the
  vendor protocol of the stock firmware; the program that reads frames
  is `hantek2xx2-gui`.
- Linux says "not running at top speed; connect to a high speed hub"
  when the scope is plugged in (seen on a device). The kernel asks for
  the device qualifier of a full-speed device whose `bcdUSB` is 2.0 or
  more, and takes an answer as a sign that it can do high speed.
  embassy-usb 0.6 sends `bcdUSB` 2.1 by default (`UsbVersion::TwoOne`)
  and answers `GET_DESCRIPTOR(DEVICE_QUALIFIER)` whatever the speed
  (`lib.rs`), where a full-speed-only device must stall it (USB 2.0,
  9.6.2). Nothing else is wrong: the port works. The fix meant:
  `config.bcd_usb = UsbVersion::OneOne` in `src/usb.rs`, since there is
  no BOS descriptor to need 2.1; check that Windows still takes the
  CDC ACM port. Better also, a change of embassy-usb that stalls the
  request when the driver cannot do high speed.

## Planned

### The spectrum (FFT)

Planned on 2026-12-16. The spectrum of one channel is in the code, see
"Not tried on a device". Later:

- Welch's method
  over the three blocks of 1024 of a capture, put off: three to five
  FFTs a capture. The average in power and not in dB, if the level of
  noise matters: the scale of each spectrum (its halvings) would have
  to be the same first.
- A correction of the gain of each half of the ADC with the interleaved
  sampling, put off (2026-12-16): the gain differs by about 1.3 % at
  low frequencies and by 3 to 8 % at 7.3 MHz, so one number for each
  sample rate takes the image from -45 to -55 dBc below a few MHz only
  ("7. The interleaved samples do not match" in `docs/quirks.md`).
  `Interleaved sampling` (`ACQ:INT OFF`) leaves the image out at half
  the rate. A correction that follows the frequency, a short filter on
  one half, would need a measurement over the band.

### A virtual device on the computer

Planned on 2026-12-16, to start on 2026-12-17. The firmware running on
the computer: the screen in a window, the keys from the keyboard, SCPI
on a TCP port, and a model of the FPGA in place of the scope.
For trying the UI and SCPI without flashing, pictures for the README,
and SCPI tests in CI.

Where the cut is: the SPI frames of the FPGA link, not the captures.
Most of `src/fpga.rs` is logic (`impl Fpga`: registers, start and
status, roll, auto set, zero calibration, `to_trace`, `to_spectrum`),
and a model below it runs all of that. Only the frames and the pins
are hardware. The model is our reading of `docs/` and has its guesses
(G in the tables): the virtual device shows that the firmware agrees
with the model, not with a scope.

How the code is split, decided on 2026-12-17: one crate, two targets,
and modules that are swapped. The drivers are modules of their own,
without the logic above them, and each has one of the same name and
the same functions in `src/sim/`, taken by `target_os`. No traits: a
build has one screen and one link. Everything else is built as it is.
The computer gets none of the code for PB4 (`ufm`), the flash writes
(`flash::address`), PE1 and the panic and fault handlers. The firmware
must not grow: check `tools/size.sh` after each step.

On a device USB and the keys run above the main executor; on the
computer everything is in one. So the virtual device does not show a
race between them, nor a stack that is too small.

Steps, each one commit, the firmware's steps tried on a device:

1. Done: the drivers by themselves (`link`, `leds`, `flash`, `adc`,
   `matrix`, `cs7721`, `port`), see "Not tried on a device".
2. Done: the start of the firmware in `board.rs`, the build for the
   computer, SCPI on TCP, the models of the FPGA and the multimeter, the
   flash in a file, CI. "The virtual device" in `ARCHITECTURE.md`. Not
   in it: a frame the FPGA does not hear (1 in 214), an FPGA that does
   not answer.
3. Done: the window (`src/sim/window.rs`). Tried under X11 only, not
   under Wayland, Windows or macOS. The same goes for the folders of the
   saved settings on Windows and macOS (`src/sim/files.rs`), which are
   from the documentation of these systems. The CI builds the program for
   all of them and runs the tests and `tools/test-sim.py`, but opens no
   window; `Hantek Virtual Scope.app` was not opened either.
4. In hantek2xx2-gui, once the GUI was seen working with the virtual
   device: take out its own simulation, `hantek2xx2_sim`, `--virtual`
   and `hantek2xx2_lib/src/scpi/virtual_scope.rs`, and point its README
   to the virtual device here. A commit of that repository, not of
   this one.

Put off: one runner for both architectures of macOS in the job `programs`
of the CI. They have one each, and on 2026-12-17 two runs failed because
GitHub found no macOS runner for the one of Intel within 15 minutes. One
runner that builds both would ask for half as many, but take longer.
