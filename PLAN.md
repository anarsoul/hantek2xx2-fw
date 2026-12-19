# Plan

What is in the code and was not run on a device, or not far enough to
say that it works, what was put off, and what is planned. Take an entry
out when it was seen on a device, and write what was seen where it
belongs in `docs/`; take a planned one out when it is in the code, and
put what of it was not tried under "Not tried on a device".

## Not tried on a device

The new layout of the flash (2026-12-19): the settings at `0x0807c000`
and the zero calibration at `0x0807e000`, `flash::present`, which reads
the size of the flash at `0x1ffff7e0`, and `Arb 1` to `Arb 4` made by
formula. Seen on the computer only: the host tests, the flasher's tests
with its model of the flash, and `tools/test-sim.py`. Not seen: a save
and a read at the end of the flash on a scope, what a processor of
another make answers at `0x1ffff7e0` (below 512 KB nothing is saved),
the four shapes on the output of a D model, and an image past
`0x0804b000` written by the flasher.

The rows `Gain factors`, `Generator factors` and `Multimeter factors`
of the page `Info` (2026-12-18), how many of the factors the UFM has:
seen only in the virtual device, `UFM`, `None` and `None`, as its UFM
has them. Not seen: a 2C72 (`UFM` for the gains, its other factors not
known) and a D model, whose generator factors the UFM should have; `UFM,
n of m` and `Not read`.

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
On a 2D42 (2026-12-18, `76d651c`) over SCPI: the generator's sine at
CH1 measured, the settings list, the multimeter screen and
`SYST:DMM:READ?` with nothing at its inputs; a key by hand (`Menu` in
the remote mode), and the multimeter fed by the generator, see below.
Not tried on a D model: the other keys by hand.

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

Seen on a 2D42 (2026-12-18) with DejaVu Sans (e244bd5): the units with
k, Hz and %, and a message box over the traces. The small text writes
`us`; only the large text of the multimeter has µ. Not seen yet: "No
FPGA"; the generator screen of a model without a generator (2C42 and
2C72), with its note; and how long the generator screen takes to draw.
The screenshots of the README were taken again on the 2D42: the scope
with Vpp and frequency, the settings list, the multimeter and the
generator.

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
over the reading and over the generator. Not seen: "No FPGA". No time
base gives "100 kHz": Hz/div is the step of 1, 2 or 5 that puts 12
divisions within half the sample rate (`fft::division_mhz`), which for
100 kHz needs 2.4 to 4.8 MS/s, and the time bases give 2 MS/s at 50
us/div and 5 MS/s at 20 us/div. Seen on a 2D42 (2026-12-18): 20 kHz,
50 kHz, 200 kHz and 200 kHz at 100, 50, 20 and 10 us/div.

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

Arbitrary waves (2026-12-17, `src/arbitrary.rs`): seen on a 2D42 with
the output to CH1: every command and its errors; uploads of 2, 256 and
1024 points, also while the wave plays; a byte 0x0a in a block; a form
feed between the header and the block; `F2` through all nine types; the
pictures; `ARB1` to `ARB4` as the stock firmware put them out; and every
block that is refused or whose line does not run (cut short, `#0`, two
blocks on a line, a line that is not UTF-8, the port opened anew, a
block past the 128 bytes of a line), each of which left no table and the
output at the offset. The start after a saved `ARB`, seen on a 2D42
(2026-12-18, `76d651c`): saved at 15 MHz, 0.7 V and 0.3 V with the
output on, it started as a square wave at 10 MHz with the rest kept,
no table, on the generator screen. `ARB1` to `ARB4` whose slots are
blank, seen on the 2D42 with its four pages at `0x0805a000` erased with
`hantek-flash restore` and written back after: a saved `ARB2` started
as a square wave at 10 MHz with the rest kept; `ARB1` to `ARB4` give
`-221`; `F2` goes from `Trapezoid` to `Square`, and to `Arbitrary`
only with a table loaded.

On a 2C72, which has no generator (2026-12-17), with the test signal at
CH1: `SOUR:ARB:DATA` gives `-241` and loads nothing, as `SOUR:FUNC ARB`
and `ARB1` do; a line with `#0` before `;SOUR:FREQ 5000` gives `-161`
and leaves the frequency; two blocks on a line and a block cut short
give `-161`; with `SYST:AWG:FORC ON` tables of 4 and 1024 codes are
loaded, read back and selected, `ARB1` gives `-221` (its slot is blank
there) and a refused block empties the table; after `SYST:AWG:FORC OFF`
the test signal is as before, 1 kHz, 2 kHz and 10 kHz at 50 %, 30 % and
70 %, 0 V to 2 V. The screen of the test signal is as it was. On a
2D42, which has a generator (2026-12-18, `76d651c`), a line with
`#0;OUTP OFF` or `#3x1;OUTP OFF` gives `-161` and the output stays on;
every refused block of `tools/test-sim.py` empties the table and puts
the output at about 0 V.

The flasher (`flasher/`, `hantek-flash` and `hantek-flash-gui`) was
run on Linux with a 2C72 (2026-12-15), the command line and the window:
`list`; `backup`, the same file as dfu-util's upload of the whole flash;
`flash` of Hantek's `HantekHTX2021090901.dfu` over this firmware (118
pages of 121 written) and of this firmware back over it (118 of 118),
50 s each, written and checked; both started after the write. On
2026-12-18 `tools/flash.sh` (`cargo run --release`) wrote 132 of 132
pages over a build of another version, 66 of 132 over one that differed
in the version string, and nothing over the same build: "All 132 pages
already hold what is to be written", 0.6 s. `hantek-flash` built on
macOS on Apple silicon was run with a 2D42 (2026-12-15 to 2026-12-18):
`list`; `flash` many times, 131 to 136 pages in about 1 min 5 s;
`backup`; and `restore` without `--calibration`, with and without
`--no-leave`, which wrote only the pages that differed: 4 for the four
pages of `ARB1` to `ARB4` erased, 5 for them and the settings page put
back, after which a backup was the same as the first to the byte. Not
tried:

- `leave` by itself and its refusal with no firmware. (`restore` with
  `--calibration` was taken out with the layout of 2026-12-19.)
- `flash --erase-settings` (the box in the window's question before a
  write): that it erases `0x0807c000..0x08080000` and nothing else, and
  that the firmware then starts with the default settings.
- Windows with WinUSB put on by Zadig; the builds of Windows and macOS
  in CI, and `Hantek Flasher.app`.
- The window on Windows with Direct3D 12, and the software adapter.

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
9008 after these runs, of 14876 bytes of stack. Not tried: the zero
calibration. The means of the measurements with a signal that changes,
seen on a 2D42 (2026-12-18): after the amplitude went from 2 Vpp to
1 Vpp, the screen showed `Vpp 1.31 V` 0.25 s later, a mean of captures
of both, and `Vpp 1.04 V` 1.75 s later.

The strings of the USB device descriptor (`usb::identify`): not tried
are a host with Windows, a scope without a serial number, and an FPGA
that does not answer, where USB is to come up after 5 s without the
serial number.

The limit of 76.9 MS/s (`RateLimit::Grade40`, the third value of `Max
sample rate`, `ACQ:SRAT:MAX`), for the -40 grade of the AD9288, was run
on a 2D42, see "At 125 MS/s a half of the ADC leaves codes out" in
`docs/quirks.md`; on a 2C72 (2026-12-18) it was there again after the
device was off.

The limit of 142.9 MS/s (`RateLimit::Grade80`, `ACQ:SRAT:MAX`), for the
-80 grade, was run on a 2C72, see "At 125 MS/s a half of the ADC leaves
codes out" in `docs/quirks.md`, and was there again after the device
was turned off and on.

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
test were measured with the keys and the screen. On a 2D42
(2026-12-18, `76d651c`) fed by its own generator at V and COM, which
plays on in the multimeter mode: DC V of a flat `ARB` table at offsets
-2 V to 2 V within 5 mV (`1998,3,0,V,DC AUTO`), DC mV at -200 mV to
300 mV within 2 mV (`2019,1,-3,V,DC`), and AC V of a sine at 1 kHz,
1.401 V for 1.414 V down to 0.169 V for 0.177 V, 0.065 V for 0.071 V
at 0.2 Vpp, 8 % low at the bottom of the range; 0.702 V to 0.704 V at
50 Hz to 400 Hz. Not tried: a current, in A or mA, DC or AC; whether
frames come without the pulse of bit 7 of register A; what PB15 is at
while the multimeter is off; a chip that stops sending, which is
started anew; a current with a factor other than 1, which is drawn from
its number and not from the segments of the frame.

The screen of the multimeter (`src/ui/meter.rs`; the `DMM` and `Scope`
keys) was seen in every function, with the settings list over it and
after that was closed. The Ω a row lower, where it was moved after it
was seen a row above the letters beside it, was seen in "kΩ" on a 2C72
(2026-12-18), on the line of the k. Not seen: the µ there. Put off:
the strip chart of the last readings of `design/ui.md`; a manual
range.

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
since, which was not run. The multimeter with resistance was there
again after the device was off (2026-12-18, a 2C72). Not tried: `F3`
right after a function was set does nothing while there is no reading,
which is not told on the screen.

The generator (`src/awg.rs`, `Fpga::change_generator`; the `AWG` key,
`SYST:MODE GEN`, `SOUR:...`, `OUTP`) was run on a 2D42, see below. On
a 2C72, which has none, the screen of the test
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
before. Put off: digit entry for the frequency.

Seen on a 2D42 (2026-12-18, `76d651c`) with the output on CH1:
`SYST:AWG:PRES?` is 1 with `SYST:AWG:FORC` off, so status bit 6 is set.
At 1 kHz and 1 V, 1000 Hz and 1.98 to 2.04 Vpp each: the square at 20 %,
50 % and 80 % (20.1 %, 50.1 % and 79.9 % measured), the sine, the ramp
at 10 %, 50 % and 90 % (rise times of 78 us, 401 us and 716 us, the fall
times the other way) and the trapezoid of 20 %, 30 % and 20 %. The
amplitude from 0.1 V to 2.5 V gave twice it peak to peak, within 4 % at
0.1 V and 0.2 V and within 1 % from 0.5 V up, and 0 V gave 0.03 Vpp.
The offset from -2 V to 2 V with 0.5 V of amplitude was within 50 mV of
what was set, the reading with the output off taken off, at 1.01 to
1.03 Vpp. So the factors of the calibration are used. An amplitude of
2.6 V, or the amplitude and the offset above 2.5 V together, gives
`-222` and keeps the value of before. The frequency from 1 Hz to the
limit of each type, the square 10 MHz, the ramp 1 MHz, the sine 25 MHz
and the trapezoid 5 MHz, was within 1 %, 1 Hz as 0.99 Hz; 1 Hz above the
limit gives `-222`, and a type with a lower limit takes the frequency
down to it. At 1 MHz the square was 2.64 Vpp with the bandwidth limit,
at 10 MHz 3.22 Vpp without it; the sine 2.44 Vpp at 10 MHz and 2.38 Vpp
at 25 MHz. With `SYST:KEY` on the generator screen: `F2` goes through
the nine types, `F1` and `Run/Stop` turn the output off and on, `Right`
on `Frequency` adds 100 Hz and after `F3` 1 kHz, `Left` on `Amplitude`
takes 0.1 V off, `Right` on `Offset` adds 0.1 V, `Left` on `Duty cycle`
takes 1 % off, and `Scope` leaves the screen with the output on. The
LED of `Run/Stop` on the generator screen was green with the output on
and red with it off, and the screen of the generator, its settings and
the output on were there again after the device was off.

The vertical position of a channel (`Up` and `Down` after `Channel`,
`CHAN<n>:OFFS`):

- A device without `bias_up` and `bias_dn`: `OFFSET_SPAN` is from one
  2C72, and its second half a guess. The record's own are no better,
  see "What `bias_up` and `bias_dn` are worth" in `docs/calibration.md`.

Seen on a 2C72 (2026-12-18) with the test signal on CH2 alone, the
probe at 1X: its low and high levels stayed within 0.08 division (two
counts) of where they were at the middle, at 50 mV/div from -2 to +1
division, at 100 mV/div from -3 to +2, at 200 mV/div from -4 to +4, at
500 mV/div and 1 V/div at -4 and +4. At 50 mV/div and +2 divisions the
top of the signal is clipped at the top of the ADC, 5 divisions up.
On a 2D42 (2026-12-18) with the generator at CH1 at 100 mV, 200 mV and
5 V/div: 2 divisions up moved the samples by 50.2 to 50.5 counts, and
the mean in volts and Vpp stayed.

The X-Y mode (`Mode` on `F1` after `Time`, `TIM:MODE XY`) was run with
two square waves, which is a rectangle with its diagonals, at
200 us/div and at 100 ms/div, and the mode was there again after the
device was off. Not tried: a figure of two sine waves.

The persistence (`Persistence` in the settings list, `DISP:PERS`) was
run with a PDM stream on CH1 at 200 ns/div and at 10 us/div: the
earlier traces are there, dimmer, under the trace; a redraw of all
strips takes 14.2 ms to 14.4 ms with it, as without; 9.5 KB of the
stack were never used. Seen on a 2C72 (2026-12-18): the row of the
settings list changed with `Right`, `Left` and `Enter`, and infinite
persistence at 100 ms/div, where a trace is shown as it comes: the
earlier traces of 10 Hz stayed, dimmer, under the trace of 1 Hz while it
was drawn; persistence of 5 s was there again after the device was off.
With the keys on CH2, the earlier traces of CH2 (the test signal of
1 kHz under that of 2 kHz) were there too.
Seen on a device with CH1 on alone: the earlier traces are there with
the keys on CH1 and with the keys on CH2, which is off.

The auto set (`Auto`, `AUT`) was run with a PDM stream of 4 Mbit/s, 0
to 4.3 V, through a 10X probe on CH1, and with the test signal of 1 kHz
on CH1, alone and with CH2 on and nothing there: from 5 V/div and
1 us/div it set 500 mV/div, 500 us/div and the level half way up, and
with both on CH1 was in the upper half and CH2 as it was. With coupling
GND it changed nothing and gave `100`. Since the levels are looked for
at 49.77 kS/s (`AUTO_LEVELS_CLOCK`), seen on a 2C72 with the test
signal at about 0.2 V on CH1: 1 MHz found five times of five (50
mV/div, 500 ns/div), 1 kHz five of five (500 us/div), 100 kHz four of
five (5 us/div); and five of five each, at 50 mV/div with the level
half way up, 50 kHz (5 us/div), 100 kHz (5 us/div) and 150 kHz
(2 us/div). On a 2D42 (2026-12-18) with its generator, a sine of 0.2
Vpp on CH2 and CH1 open, from 5 V/div and 1 us/div, five of five each:
1 kHz (100 mV/div, 500 us/div), 1 MHz (100 mV/div, 500 ns/div) and
10 MHz without the bandwidth limit (200 mV/div, 50 ns/div), the trigger
on CH2, 2.6 s to 3.1 s each. Seen to do badly:

- The test signal of 1 Hz: it set 20 mV/div and 20 ms/div. Its
  captures are 61 ms long, so it saw one level and its noise, and took
  the noise for the signal. A signal that slow should be told as none,
  or be looked for with slower captures.
- The test signal of 100 kHz and of 1 MHz, before the levels were
  looked for at 49.77 kS/s: it is in step with the sample clock, and at
  the 50 kS/s of 2 ms/div every sample was at the same place of its
  period, a flat line. Whether a signal was found then hung on single
  samples off that line, so it was found now and then, with V/div and
  the trigger level from the noise. A generator within a few Hz of a
  multiple of 50 kHz must have done the same: so on the virtual device,
  not seen on a device.
- A signal within a few Hz of a multiple of 49 766 Hz is the flat line
  now, and is not found: no round frequency is one, but a generator
  can be set to it. Seen on a 2C72 with the test signal at 49 766 Hz:
  `100` once of five, and four times V/div and a time base from the
  noise, 10 or 50 mV/div and 10 ns/div to 10 us/div. On the 2D42 with
  its generator at 49 766 Hz on CH2: of 0.2 Vpp `100` three times of
  five, once found (50 mV/div, 10 us/div) and once 20 mV/div and
  1 us/div from the noise; of 2 Vpp `100` five times of five.
- Once in the fifteen runs of the 2C72 at 49.77 kS/s, the first
  capture after `CHAN1:SCAL 5` and
  `AUT` sent at once was at the top of the ADC from end to end, at
  10 V/div: clipped at the coarsest V/div, the search took that as
  settled and ended with `100`. It looks like the input not settled
  after the change of V/div; not looked into.
- With the generator's output off and the cable still at CH1, on a 2D42
  (2026-12-18), it once gave `No signal found` and once took the 30 to
  60 mVpp of noise for a signal, at 10 mV/div and 200 ns/div.

With AC coupling, the test signal through a 10X probe was found at
1 kHz (500 mV/div, 500 us/div) and at 100 kHz (500 mV/div, 5 us/div),
twice each, with the level at 0 V (2026-12-18, a 2C72). With the test
signal on CH2 and CH1 on and open, from 5 V/div and 1 us/div: 1 kHz,
100 kHz and 1 MHz found, CH2 at 1 V/div (2.1 Vpp at its input, where
CH1 had 2.0 and got 500 mV/div), the trigger on CH2, CH1 as it was.
On a 2D42 (2026-12-18): a sine of 100 mVpp gave 20 mV/div and 500
us/div; with AC coupling and an offset of 1 V the coupling stayed AC,
200 mV/div. With `AUT` over SCPI no message is shown: `100,"No signal
found"` goes into the error queue. Not tried: a signal on both
channels.

The messages in a box over the traces. Seen on a device: `Searching
for a signal...`, `No signal was found.` and that it is gone after
3 s, `The zero calibration is done.`. Seen on a 2C72 (2026-12-18): a
key takes a message away (`No signal was found.`, `Time`, which also
did its own job), and `The zero calibration failed.` comes with `Short
the inputs to ground first.`. Seen on a 2D42 (2026-12-18): `The zero
calibration is running.` while it runs. Not tried: `The battery is
empty.` for 3 s before the device turns off, with the settings list
open too, which it closes. It needs a battery that is empty.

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
  and the capture after that has to have its edge at the mark. On a
  2C72 (2026-12-18) 16 moves in the normal sweep at 200 ms/div, the test
  signal at 1 Hz, gave no `written again`: it did not act.
- The second start, 20 ms after one that came after other writes: that
  it is heard is a guess.

The zero calibration (`Zero calibration` in the settings list,
`CAL:ZERO`):

- Since it does without the stock self-calibration (`CaliResult`,
  2026-12-18), on the virtual device only: the coarse steps of four
  divisions while the mean is out of the ADC's range, the checks that
  refuse an input that is not at 0 V (`ZERO_NOISE`, `ZERO_FAR`, which
  `ZERO_DC` took the place of, see below,
  `SPAN_FAR`, `ZERO_LEFT`), that coupling GND draws the line at 0 V with
  the level it found (`CAL:ZERO:GND?`), and how long a run takes. Seen
  on a 2C72 (`c55e5aa`): the start message, both channels calibrated
  alone, the middles and the spans against `CaliResult`, and 0 V within
  1.3 counts at positions from -4 to 4 divisions, see "How it is
  applied" in `docs/calibration.md`.
- Since the standard deviation in place of the span of a capture
  (`ZERO_NOISE`, `INTERLEAVE_AGREE`, issue 9, 2026-12-18). Seen on the
  2C72 that failed with them before: CH1 alone, shorted with a clip
  lead held off the desk, passes (with the halves still measured at
  250 MS/s); with the BNC shorted and 250 MS/s given the values of
  200 MS/s, passes, the trace within a count of 0 V at the measured
  rates and within 2 at 250 MS/s; with clip leads so, passes too, the
  differences of the halves within 0.6 counts of those with the BNC
  shorted. Seen on the 2C72 (5d3a258+): the
  test signal at 1 kHz through a 10X probe ends with `102` and `There
  is noise or a signal at the inputs.`; at 1 MHz, which is a flat line
  at 1 ms/div, with `-340`. Not seen on a device: the rows `Failed:
  noisy input`, `Failed: not at 0 V` and `Done, halves failed`. On the virtual device only: a hum of
  50 Hz ends with `101` and the message `The ADC halves were not
  calibrated.` Not seen: the 2D42 of issue 9, the message and the row
  `Done, halves failed` on a device. All of this until the change
  below, which took `101`, `102` and their messages out.
- A voltage at an input by coupling AC, in place of the middle held
  against the nominal one (`ZERO_DC` for `ZERO_FAR`, `Fpga::voltage`,
  2026-12-19); a fast clock with no fit fails the run
  (`Fpga::fit_clocks`); after a failure the record is read from the
  flash again, no copy of it kept during the run; `CAL:ZERO:CLE` puts
  the row `Zero calibration` back to `Probes off, Enter`. Seen on a
  2C72 on USB power, the inputs open: with an older build, over SCPI,
  the means with coupling AC 0.1 to 0.3 counts below those with
  coupling DC at 10 mV/div, each channel alone and both; `CAL:ZERO`
  passing in 68 s after a zero calibration and in 70 to 72 s after
  `CAL:ZERO:CLE`, 0 V within 0.25 counts at 10 mV/div afterwards, each
  channel alone and both; the row after `CAL:ZERO:CLE`; after a run
  that failed, all of `CAL:ZERO:*` as before it, and `SYST:STAC?` 2736
  in place of 3272. Not seen: 20 mV DC at an input (`-340`; on the
  virtual device only), the battery, `tools/stack.py --zero`.
- The zero calibration fails now and then with nothing connected
  (2026-12-19, the 2C72 on USB power, the inputs open): 5 of 34 runs,
  most of them after `CAL:ZERO:CLE`, with builds that differed in
  what they print after a failure only. A run after one that failed
  passed each time. What the console had of four of them, each at the
  first captures of a V/div, which come after those at the fast clocks
  of the V/div before:
  - Both channels, 100 mV/div, CH1: `6220 DAC moved it 2550 tenths of
    a count`, the trace at the top with the position 60
    and at the bottom with -60.
  - CH1 alone, 10 V/div: the middle two spans below the nominal one
    after the eight passes, 23807, and every sample 0 there, also
    500 ms later and after `set_up` once more (`12440 DAC moved it 0
    tenths`). Right after the run, with the settings of before, the
    trace was as it should be.
  - CH1 alone, 50 mV/div: `too noisy` at the first capture.
  - Both channels, 50 mV/div, CH1: `1270 tenths of a count left`,
    every sample 255 in the last capture, after the middle and the
    span were found.
  The cause is not known. Not the time after a relay or an offset: 50
  mV to 100 mV/div and 5 V to 10 V/div move no relay, and 500 ms more
  changed nothing. A capture that is all 255 is read again four times
  (`Fpga::samples`) and one that is all 0 is kept, and the zero
  calibration takes either for a trace out of the ADC's range and moves
  the middle by a span (`Fpga::move_middle`): so one capture that is
  not of the input fails a run, and whether these were of the input is
  not known. Whether it failed so before 2026-12-19 is not known
  either: `daa7de6` was seen passing, how many times was not counted.
  To find it: a build that prints, after a failure, the means over the
  whole range of the offset DAC, the two halves of the samples, the
  status and the first bytes, and the captures after it. One was
  made, and the failure it caught was in a branch it did not print in;
  the image has no room for more until the flash is divided anew
  ("More flash for the image" below).
- With the inputs open, all or nothing (2026-12-18): `ZERO_NOISE` 4
  counts in place of 16, the first failure ends the run and both
  channels keep everything they had, nothing saved; one capture for the
  halves of the ADC, whose `INTERLEAVE_AGREE` is now `CLOCK_AGREE` in
  `measure_clocks`, which fails the run, as samples that are not flat
  at a fast clock do (they gave no value for that clock before); `101`
  and `102` gone,
  every failure `-340`, the row `Failed`. Seen on a 2C72 on USB, inputs
  open: the run passes in 64 s, no channel refused by `ZERO_NOISE` or
  `CLOCK_AGREE` at any V/div or fast clock, the halves within 0.2
  counts of the run before, and the mean at 10 mV/div within 0.7
  counts of 0 V at 1 ms/div and at 200 ns/div, each channel alone
  (interleaved) and both. A first build failed at coupling GND with the
  interleaved sampling, by the standard deviation of all samples, which
  the 8 counts between the halves make 4 (now that of each half,
  `raw_means`): `-340`, and all five `CAL:ZERO:*` queries the same
  afterwards. To see on a device: that open inputs pass on a 2D42
  powered by the USB of a laptop (a failure by `ZERO_NOISE` prints
  `too noisy` on the console), that a probe shorted with its clip
  fails, the halves the same as with two captures, that no fast clock
  is refused by `CLOCK_AGREE` with nothing connected (the console
  prints `the captures differ`), and the row `Failed`.

- On a 2D42: both channels at once, the two halves of the ADC measured
  too. The zero calibration before this one did not measure them there,
  see below.
- The correction of 0 V on external power ("On external power" in
  `docs/calibration.md`, `Fpga::power_shift`, 2026-12-18). Seen on a
  2C72 with both channels: a run on USB, then on the battery with the
  default of -23, the shift measured by a run on the battery (-23,
  -24), and USB again; the trace stays at 0 V within a count, and the
  rows `Done: CH1, CH2, USB` and `Done: CH1, CH2`. Not seen: a run during
  which the cable is put in or pulled out (`-340`, the zero kept), a
  channel calibrated alone (`Done: CH2`), the means on the battery
  better than the console's whole counts, a 2D42 or other devices,
  for which -23 is not known to be right.
- The level with coupling GND by channel mode ("The level with
  coupling GND by channel mode" in `docs/calibration.md`, 2026-12-18).
  Seen on a 2C72: after a zero calibration with both channels on, the
  trace with coupling GND within half a count of 0 V at every V/div
  with both and with each alone. Not seen: a zero calibration of one
  channel alone, a record of the build before.
- The correction of 0 V at the fast clocks of the FPGA ("At the fast
  clocks" in `docs/calibration.md`, `Fpga::measure_clocks`,
  `Fpga::clock_shift`, 2026-12-18). Seen on a 2C72 on the battery: a
  record of the build before gives no correction (`NAN`); after a zero
  calibration with both channels on, 0 V within 0.5 counts at 100 and
  71.4 MHz in most cases, up to +1.0 at 38.5 MHz and -1.5 for CH2 at
  125 MHz (see "At the fast clocks" in `docs/calibration.md`), where it
  was -3 counts; a calibration of CH1 alone after it; the record of
  255 bytes the same after a restart; on USB power, with the
  calibration made on the battery and after one on USB. Not seen: a
  noisy input at a fast clock (the clock keeps what it had), other
  devices. Open: CH2 stays 1.4 to 1.5 counts below 0 V at 125 MHz (no
  limit of the sample rate) after every calibration.
- The level with coupling GND at the fast clocks (`gnd_clock`, record
  version 4, 2026-12-18). Seen on a 2C72 on USB: a record of version 3
  dropped (`CAL:ZERO:POW?` `EXT,NONE`), and after a zero calibration
  with both channels the trace with coupling GND within 0.5 counts of
  0 V at every fast clock without the interleaved sampling, both
  channels and each alone (up to +1.8 counts before).
- The level with coupling GND with the interleaved sampling
  (`gnd_interleave`, 2026-12-18). Seen on a 2C72 on USB: CH1 alone with
  coupling GND within 0.53 counts of 0 V at 250 and 200 MS/s (+5.1 and
  +3.5 before), and the record of version 4 read back after a restart.
  Not seen on a device: a level with coupling GND far from -116
  measured again (`GND_FAR`, once seen at 0 for CH1 alone).
- Known: after the zero calibration, the trace at 10 mV/div is 1.2 to
  1.5 counts low at 125 MHz for CH2 and up to 1.4 counts high at
  38.5 MHz, steadily; the cause is not known (see "At the fast clocks"
  in `docs/calibration.md`).
- That a channel that failed keeps what it had of the two halves of
  the ADC (`CAL:ZERO:INT?`), with a level at its input that is a little
  more than 15 counts from the middle at 10 mV/div, about 6 mV to
  8 mV, or one that fails with both channels on only. The virtual
  device does not show it: its two halves are as far from the middle
  either way, and such a level was refused there before too. Seen on
  a 2C72 (2026-12-18, `5baed89`) with the test signal on CH1: the run
  failed at 10 mV/div, the two halves were not measured, `CAL:ZERO:INT?`
  was the same afterwards and the record in the flash too (`as saved
  before`).

Seen on a 2C72 (2026-12-18) with CH1 alone: with the test signal at
the input it fails, `-340`, with `The zero calibration failed.` and
`Short the inputs to ground first.` over the traces and `Failed: inputs
open?` in the settings list. It kept the corrections that it found at
the V/div where the signal was small enough to pass for 0 V, and saved
them, see `Fpga::calibrate_zero` in `docs/calibration.md`; since then
the channel keeps its corrections of before, and a run with the signal
left the zero as it was at every V/div, 0.00 division from 100 mV/div
to 10 V/div. Started with `Enter` in the settings list while stopped,
the probe shorted: the row said `Running`, then `Done`, and the scope
stayed stopped. With the test signal on CH2 alone the run failed too,
and CH2's zero was the same afterwards at every V/div from 50 mV/div to
10 V/div.

Seen on a 2D42 (2026-12-18, `76d651c`) with both channels on, the
inputs shorted by a red and a black lead clipped together on each BNC:
the zero of both channels was found at every V/div, alone and together,
within 0.2 counts, and saved. The two halves of the ADC were not:
"interleave of CH1: 79..166, not flat" and of CH2 18..221 at 10 mV/div
and 200 ns/div, more than the 40 counts of `INTERLEAVE_FLAT`. So the
run gave `-340` and `Short the inputs to ground first.`, with the inputs
shorted. Whether the leads catch that much or a 2D42 has more noise
there is not known: not tried with a shorting cap. `CAL:ZERO:INT?` was
`NAN` before and after.
That was the zero calibration before it did without `CaliResult`
(`INTERLEAVE_FLAT` is gone): the one of now runs with the inputs open,
and shorted clip leads that pick up that much fail it by `ZERO_NOISE`.
Not tried on a 2D42 yet, see above.

The settings and the zero calibration in the flash (`src/storage.rs`):

- The way back to the first page of a pair, which is the first time a
  page is erased. The change to the second page was seen for both pairs.
- That a build from before, given a record of version 3, uses the stock
  self-calibration as it did without one.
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
it after power-on. On a 2C72 (2026-12-18, `7f9ec17`), after the start
of a flash: 6580 bytes of 9940 at the most, the multimeter with its
menu deepest. The save at power off cannot be seen with `SYST:STAC?`.

The screen (`src/ui/`): not tried, `DISP:DATA?` on a panel that is an
ILI9341. On a processor from ST, the STM32 of a 2D42, it gave every
picture of 2026-12-18. The three sets of measurements were seen of CH1
alone with the test signal at 1 kHz, the values of `MEAS:ITEM?` at
10 us/div, 200 us/div and 100 ms/div too, and of the generator's sine
and trapezoid on a 2D42, see "The measurements" below. With both
channels on and the test signal on CH2 (2026-12-18), the box had the
values of the channel that `F3` chose, in its colour: 2.13 Vpp,
1.000 kHz, 1.39 V RMS and 50.1 % of CH2, 68 mV of the open CH1. To the
eye, on a 2D42 (2026-12-18) with both channels on: nothing flickers,
the dots of the grid are clear, and the two channels are easy to tell
apart. Right after `*RST` with a channel turned on, one capture was once
drawn with CH1 two divisions lower than it is and no CH2, and not again
in 15 tries. On a 2D42 (2026-12-19, `76d651c`), thirty times `*RST` and
`CHAN2:DISP ON` with the screen read 0.15 s after, CH1 open: CH1 was
where it is every time.

Remote control (`docs/scpi.md`). What was run on a device is at the top
of that file. Not tried:

- A reply that comes whole, a frame with its 6144 bytes most of all,
  on a clone with `usb_driver.rs` other than the one it was seen on.
  On the STM32 of a 2D42: two hours of frames, all whole, see
  `docs/scpi.md`.
- That what was set is seen on the screen: the values were read back,
  and the screen looked at for a few only.
- The data toggle after `CLEAR_FEATURE(ENDPOINT_HALT)` and after a
  `SET_CONFIGURATION` that no bus reset came before (2026-12-18,
  `data0` in `src/usb_driver.rs`), which the USB specification (9.4.5)
  has at DATA0. Seen for `CLEAR_FEATURE` on a 2C72 of kind 3, see
  "Seen on a device" in `docs/clones.md`. Not tried: a processor from
  ST, and the `SET_CONFIGURATION` without a bus reset. The virtual
  device cannot stand in for it. To try: after an odd number of
  packets each way, `CLEAR_FEATURE(ENDPOINT_HALT)` as a plain control
  transfer to the IN and to the OUT endpoint, then `*IDN?`, which has
  to be answered; not `libusb_clear_halt`, which loses packets of its
  own on a Linux host with xHCI.
- That a program written for OpenOSC reads the preamble and a frame
  right: the forms are from its documents, not from a run against it.
- `CAL:ZERO:CLE` in this run; it was run before. `CAL:ZERO` was run on
  a 2D42 (2026-12-18), see "The zero calibration" above.

A key pressed by a finger in the remote mode: on a 2C72 (2026-12-18)
with the port open, on the screen of the multimeter, `Menu` pressed
twice did nothing, and the power key turned the device off, which saved
its settings. On a 2D42 (2026-12-18) with a program that does not set
DTR, so that the scope does not know of it, the remote mode ended at the
first key, `Menu`, which did nothing else; the scope ran on.

The measurements (`src/measure.rs`; the multi-function key,
`WAV:MEAS?`, `MEAS:ITEM?`) were run with the test signal on CH1, 1 kHz
to 1 MHz, duty cycles of 25 %, 50 % and 80 %, DC and AC coupling, with
a position, with a part of the points, with a signal that leaves
the range, and with a 10X probe (all values ten times those at 1X); the
five sets were seen on the screen. Seen on a 2D42 (2026-12-18) with a
sine of 1 kHz and 2 Vpp from the generator: `VRMS` 0.702 V, `RTIM`
297.7 us and `FTIM` 297.5 us (295 us for a sine, 10 % to 90 %), `PDUT`
50.0 %. Rise and fall times slower than a sample, with the generator's
trapezoid on CH2 of the 2D42, the rise and the fall each 10 % of the
period: 80 us at 1 kHz, 8 us at 10 kHz, 800 ns at 100 kHz and 80 ns at
1 MHz (10 % to 90 %) measured within 3 % (`RTIM`) and 6 % (`FTIM`);
160 ns, 2 % at 100 kHz, 7 % short. The 280 ns to 350 ns of the edges of
the test signal of a 2C72 at 5 us/div and faster were not checked
against anything else.

The bandwidth limit (`F4` after `Channel`, `CHAN<n>:BWL`) was run on
CH1 with the test signal at 10 MHz, which it made 8 % smaller, see
"Registers 00 and 01" in `docs/fpga.md`, and set with `F4` on CH2; it
was there again after the device was off, and the device started with
the record of the settings of before this change in its flash, which
is of another version. On CH2 (2026-12-18) it took the test signal of
10 MHz from 0.70 to 0.53 Vpp, 25 % smaller, the mean of five captures
each, twice. A signal above 20 MHz on a 2D42 (2026-12-18): see
"Registers 00 and 01" in `docs/fpga.md`. The status bar does not tell
that it is on.

`TFOR`, `*OPC?` ended by a line, the model in `*IDN?` and
`SYST:DMM:READ?` were run: one capture without a trigger in the normal
and in the single sweep, `0` from `*OPC?` 9 ms after a `STOP`, `2C72`
with a serial number that ends in `-70`, and the reading of eight
functions with nothing at the inputs; `2D42` on a 2D42, and with its
generator at the inputs of the multimeter readings without a prefix
(`999,3,0,V,DC AUTO`), one held at 1 V while the output went to -1 V
(`1000,3,0,V,DC AUTO HOLD`), the relative mode (`499,3,0,V,DC AUTO
REL`) and `SYST:DMM:STAT?`. Not tried: a device without a serial
number.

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
- The number of the capture going round, after 2^32 captures; two hours
  of frames on a 2D42 are in `docs/scpi.md`.
- The stack before a release, with the signal at the input changed
  meanwhile: on a 2C72 (2026-12-17) the stack in use went from 6588 to
  6796 bytes with the scope running, no key and no command, while the
  probe was moved from a short to the test signal, and what used them
  is not known (`least` in `tools/size.sh`).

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

Another window during a scan before its samples are there, on a 2C72
(2026-12-18): after 1 s/div to 2 s/div and `DISP:FFT:WIND RECT`, the
spectrum of the capture of before was drawn with the new window and
Hz/div gray, as after another time base while stopped, not the empty
screen that was expected; the new spectrum came when the samples were
there. On a 2D42 (2026-12-18) at 500 ms/div, the time base left as it
was, the rectangular window during a scan left the screen empty until
the scan was done. The roll and the spectrum are two values of
`TIM:MODE`: there is no roll with the spectrum.

What a program left of its line is not executed for the next one that
opens the port (2026-12-18, `Scpi::line` and `scpi::task`): run on the
virtual device only (`tools/test-sim.py`, `connections`). To see on a
device: after `*RST;TRIG:SWE NORM;TRIG:EDGE:LEV 1` with no signal, send
`SING;*WAI;CHAN1:SCAL 2;OUTP ON`, close the port and open it anew;
`CHAN1:SCAL?` is to answer `5.0e-01` and `OUTP?` `0`, with no error.
And `NONE`, then `SYST:KEY Time,10000`, close and open: `*IDN?` is to
answer at once, `*ESR?` `0` and `SYST:ERR?` no error.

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

## Found in the review of 2026-12-18

A review of `f35d225`: three findings, all of them there in the code.
Two were found by the second review of 2026-12-15 too: the rest of a
line after another program opened the port, and the data toggle after
`CLEAR_FEATURE(ENDPOINT_HALT)`. All three are done; the toggle was
seen on a 2C72 of kind 3, not on a processor from ST (see "Remote
control" above).

A save that is cut short twice in a row no longer loses the last good
record of a pair of pages (2026-12-18, `record::place`): when the newer
page is full, the page erased is never that of the record that is read,
and the newer page itself is erased and written again if it has no good
record and the older one has. Run on the computer only, with the tests
of `src/record.rs` (`cut_short_twice_after_a_full_page`,
`cut_short_twice_anywhere`, which fail with the rule before). On a
device it cannot be tried without cutting the power during a save; what
can be seen there is that the settings still go from page to page as
before (`SYST:STOR?`, "This firmware" in `docs/storage.md`).

A page that a save cut short left without its signature, while it was
erased or while the signature was written, no longer stops the saves of
its pair (2026-12-18, `record::pages`): it is `Page::Damaged` when the
other page of the pair is in use, or when only its first word is
written, and is erased when a record goes there. `SYST:STOR?` shows it
as `damaged`. Run on the computer only: the tests of `src/record.rs`
(`cut_short_twice_anywhere` now asks that the third save is made in
every case, `damaged_or_foreign`, `first_signature_cut_short`) and the
virtual device with such pages in the file of `--flash`.

## Known and not done

- The virtual device's signals run on the clock of the computer
  (`origin.elapsed()` in `src/sim/fpga.rs`), not on the captures: the
  test of the zero calibration with a hum of 50 Hz in
  `tools/test-sim.py` (`zero_noisy`) fails now and then, when the two
  captures of the halves fall at the same phase of the hum and the
  halves are measured from it. To do: the time of the model from the
  captures and the time bases, so that a test gives the same result
  every time.

- The shift of 0 V at the fast clocks of the FPGA is not kept by
  supply: with a channel alone it was 0.5 to 0.9 counts larger on the
  battery than on USB, which the other supply keeps after one zero
  calibration ("At the fast clocks" in `docs/calibration.md`).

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
- When a cursor is on the line of 1 kHz of the logarithmic spectrum, its
  letter is drawn over the "1" of the label "1 kHz" (seen on a 2C72,
  2026-12-18).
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

### Splitting `src/fpga.rs`

Planned on 2026-12-18, not started. `src/fpga.rs` has 5428 lines: the
registers of the FPGA, the scope on them and what `ui`, `scpi` and
`storage` see of it, and `task` alone is 1356 lines with about twenty
variables of the loop. It has no tests of its own; `tools/test-sim.py`
and the device are all there is. A split gives neither a smaller image
nor a faster one (`lto = "fat"`, `codegen-units = 1`), so only what
pays is planned, each when the code there is worked on anyway:

1. `src/fpga/wire.rs`: the frames (`WRITE`, `READ`, `REG_*`) and
   `send`, `send_twice`, `write`, `write_start`, `receive`, `read` and
   the reads built on them, with `send` and `send_twice` private there,
   so that no other code can write a register once (the rule "every
   write twice but register `17`" checked by the compiler, not by a
   review). Before it, `git mv src/fpga.rs src/fpga/mod.rs` alone, as
   its own commit, for the history.
2. `src/fpga/settings.rs`: `Settings`, `Input`, `Coupling`, `Slope`,
   `Sweep`, `Trigger`, `RateLimit`, `View`, `Layout` and their tables,
   with host tests (`cargo test --target host-tuple`) of `pre_post`,
   `clock`, `mode_register`, `stage`, and of `corrected` and `raw`.
3. `src/fpga/task.rs` with the variables of the loop in a struct
   (`running`, `standby`, `held`, `last`, `leased`, `sequence`,
   `state_sent`, `was_remote` and the others) and the arms of the
   `match` as its methods: the keys, `Remote` (about 330 lines), the
   read of a capture. When the loop is changed next (Welch's method or
   the gain of the halves above). It is the one step that can change
   what the firmware does: `tools/test-sim.py`, then a device.

Left for when they are touched, since they only move code: `zero.rs`
(the zero calibration), `auto.rs`, `generator.rs`, `setup.rs` (from
`Settings` to the registers), `capture.rs`, `picture.rs`,
`spectrum.rs`, and the types of `Command`, `Remote`, `Status`,
`Capture` in `mod.rs` or a file of their own. Items stay at
`crate::fpga::` by `pub use`, so `ui`, `scpi` and `storage` do not
change.

Each move its own commit, checked by `tools/size.sh`: the sections are
to stay the size they were, or nearly. With each, the references to
`src/fpga.rs` in `AGENTS.md`, `ARCHITECTURE.md`, `docs/fpga.md`,
`docs/storage.md`, `docs/calibration.md`, this file, `src/link.rs`,
`src/sim/` and `tools/test-sim.py`, and the commits of the moves in
`.git-blame-ignore-revs`.

### More flash for the image

Planned on 2026-12-18. The first commit, the layout, is in the code
(2026-12-19); the second, saving tables in the slots, is not started.
The image had 285128 of the 286720 bytes up to `0x0804b000`. The flash that the stock application saves to
is given to the image, and what this firmware saves moves to the end of
the flash:

| Address | What |
| --- | --- |
| `0x08000000..0x08005000` | Hantek's bootloader, as now |
| `0x08005000..0x0807a000` | the image, 468 KB for 280 KB |
| `0x0807a000..0x0807c000` | four arbitrary waves, a page each |
| `0x0807c000..0x0807e000` | the settings, four pages |
| `0x0807e000..0x08080000` | the zero calibration, four pages |

Decided with it:

- Going back to the stock firmware is by a full backup only. Its saved
  data (`0x0804b000..0x0805e000`) and its copy of `CaliResult` at
  `0x0806f000` are not kept: `CaliResult` is what its self-calibration
  makes, the first copy is in the UFM, and this firmware uses none of
  it. With Hantek's update file alone the stock application reads this
  firmware's code as its settings; `FLASHING.md` is to say so.
- Of the four pages of the settings and of the zero calibration the
  first two are written, as the pair is now (`record.rs` stays); the
  other two are kept for later.
- What was saved at `0x0805e000..0x08060000` is not carried over: the
  settings start from the defaults and the zero calibration is run
  again.
- `Arb 1` to `Arb 4` are made by a formula, and `flash::stock_wave` and
  the read of `0x0805a000` go. The four slots of `2D72_dump.bin` of
  `../hanteker` are, as samples from -32767 to 32767 at `i` of 512:
  1. eight steps up of 64 samples, `-32767 + 9362 * (i / 64)`, exactly;
  2. the same with the other sign, exactly;
  3. `32767 * exp(-3 * i / 512) * sin(2 * pi * 10 * i / 512 - 45°)`,
     within 2 counts: the sine from `SINE` of `awg.rs`, the power of
     `exp(-3 / 512)` in fixed point;
  4. eight pulses of 16 samples every 32 from sample 128, at 0.32, 0.60,
     0.847, 1, 1, 0.847, 0.60 and 0.32 of the span, the least between
     them and elsewhere, exactly.

  A host test compares them with a few samples of the dump, not with
  its tables, which are Hantek's. The docs have these shapes seen on a
  2D42; whether its slots hold the same as those of the 2D72 is not
  known.
- Read from the code of the stock application `2021090901` (C), not
  tried on a device, and to go into `docs/fpga.md` and
  `docs/storage.md`: it has no shapes of its own for the four slots.
  `0x0801c9f4` copies the 1024 bytes of a slot to `0x2000b2bc` without
  a check, its one caller (`0x08019f24`, wave types 4 to 7) sends them
  to the FPGA, and the four calls of the writer `0x0801c9a4` are all in
  the handler of the data from USB. So a blank slot puts out a steady
  level, 512 samples of `0xffff`, and the shapes of the dump were
  loaded over USB.

In two commits:

1. The layout. `src/flash.rs`: `BASE`, `PAGES` and the assertions, with
   `address` still the one place an address for a write is made, and a
   check of the size of the flash before the last pages are read or
   written (what the clones answer: `docs/clones.md`); `src/storage.rs`
   and `src/sim/flash.rs`, which has four pages in its file now;
   `memory.x`, `tools/elf2bin.sh`, `tools/mkdfu.py`, `tools/size.sh`;
   the flasher: `APP_END`, `SETTINGS_START` and `SETTINGS_END` in
   `layout.rs`, the ranges of `file.rs`, `CALIBRATION_COPY`,
   `--calibration` of `restore` and the box in the window taken out, the
   texts with `0x0805e000`; `SYST:STOR?` and `tools/test-sim.py`; the
   formulas of `Arb 1` to `Arb 4`; `AGENTS.md`, `FLASHING.md`,
   `README.md`, `ARCHITECTURE.md`, `MANUAL.md`, `SIMULATOR.md`,
   `docs/storage.md`, `docs/README.md`, `docs/fpga.md`, `docs/scpi.md`.
   The pages of the arbitrary waves are only kept free by it: `address`
   gives none of them. An older flasher refuses the larger image.
2. Saving the table loaded with `SOUR:ARB:DATA` in one of the four
   slots: a page each, the codes packed to 12 bits (1536 bytes for 1024
   points), with the number of points and a checksum before them; SCPI
   commands to save, load and clear a slot, in `docs/scpi.md` and
   `MANUAL.md`. A slot without a table plays its formula, so `Arb 1` to
   `Arb 4` are always there, and clearing a slot brings the shape back.

### Reading the calibration record over SCPI

Planned on 2026-12-18, not started. The 768 bytes of the calibration
record that the start-up reads from the UFM are printed only on the
console (`Calibration::print`), once, before `SYST:LOG ON` can be sent:
without a wire on USART1 there is no way to keep a copy. A query, as
`DIAG:UFM?`, answers them as a block, `#3768` and the bytes, as
`DIAG:FPGA:CONF?` does.

- It copies the record kept in RAM (`fpga.calibration`); it does not
  read the UFM again, so nothing new goes over PB4.
- In every build, not only with the feature `fpga-readback`.
- An error if the record was not read at start-up; on the virtual
  device, which has none, the same `-230` as `DIAG:FPGA:CONF?`.
- `docs/scpi.md`, `docs/calibration.md`, and a way to save it to a file
  with `tools/scpi.py`.

### Splitting `tools/test-sim.py` into separate tests

Planned on 2026-12-18, not started. `tools/test-sim.py` runs its checks
one after the other in one process, about 160 s, and nothing can run
next to it: every virtual device listens on the same `127.0.0.1:5026`,
and the checks share globals (`failed`, `CALIBRATED`, made by
`calibrate` for all the others). Split it into tests that can run in
parallel:

- Each test (`scope_mode`, `spectrum`, `connections`, ...) a function
  that starts its own virtual devices and returns its failures, with no
  state shared with the others.
- A port for each device: `--listen 127.0.0.1:0`, with `src/sim/mod.rs`
  printing `listener.local_addr()` in `SCPI on ...` (now it prints the
  option, so `:0`) for the test to read, or the test takes a free port
  itself; `Device`, `WebSocket` and `post` use the device's address,
  not `ADDRESS`.
- `calibrate` first, once, its flash then read-only for every test
  that copies it; the tests after it in parallel.
- Choosing: `tools/test-sim.py -j N` (default the number of processors)
  and the names of the tests to run, `--list` to print them.
- Each test's log printed whole when it fails, not mixed with the
  others'.
- CI (`.github/workflows/build.yml`) keeps calling it the same way; the
  time it takes there is what to compare.

### No keys while the zero calibration runs

Planned on 2026-12-19, not started. The task of `fpga` does not read
its commands while the zero calibration runs, about 67 s, and the
screen goes on taking the keys. `DMM` puts the multimeter on the screen
at once, and it measures next to the calibration: whether that disturbs
the means is not known. `AWG` does nothing until the calibration is
over and then puts the generator on the screen; it is sent with
`try_send` and is lost if four commands wait already. The keys of the
scope are dropped afterwards (`Command::scope_key`), and those that
`ui` does itself (the settings list, the cursors, the set of
measurements) work. Read from the code, not seen on a device.

While the zero calibration runs, the settings list is closed, the
message `The zero calibration is running.` is over the traces, and no
key does anything, except the power key:

- `src/ui/mod.rs`: `Event::State(Calibrating)` closes the list as
  `Event::BatteryEmpty` and `Event::Remote` do, forgets the key that is
  held and sets a flag, also for a `CAL:ZERO` of a program. While it is
  set, a key that goes down in `Event::Key` is left out;
  `Event::Calibrated` takes it away. The keys are locked already while
  a program has the port open: use that if it fits.
- The value `Running` of the row `Zero calibration` goes: the list is
  not seen then.
- The power key has to work meanwhile. It seems not to go through
  `ui`: look before the change.
- `src/fpga.rs` stays as it is but for its comments: the keys that came
  meanwhile are still dropped after the auto set.
- `MANUAL.md` (the paragraph of the zero calibration, and the row of the
  message: the keys are locked, except the power key),
  `ARCHITECTURE.md`, and an entry in "Not tried on a device".
- `tools/test-sim.py`: the zero calibration started with `SYST:KEY`,
  then `DMM` and `AWG`, after which the screen is still that of the
  scope, during the run and after it.

Open: the same for the auto set (`Auto`), which has the same gap for
`DMM` and `AWG`, for a shorter time. One more condition where the keys
are left out.

Put off: a key that ends the zero calibration. `Fpga::calibrate_zero`
would look for it between its steps, which costs flash; what a failure
does already puts everything back (`Fpga::load_zero`).

### DFU mode from the firmware, without `F1`

Planned on 2026-12-19, not started. Hantek's bootloader enters DFU mode
only when `F1` is held: it keeps no flag, and its `main` (`0x080024e0`
in the 2C72 dump) has no other way in. It sets PB12 up as an input with
pull-up through `GPIO_Init` and reads bit 12 of `GPIOB->IDR`
(`0x08001aa8`, `0x0800216e`); it never resets a GPIO port
(no `RCC_APB2RSTR` in it). Two things of the STM32F1 (RM0008) make it
see `F1` held:

- A pin in analog mode reads 0 in `IDR`: its Schmitt trigger is off.
- `GPIOx_LCKR` locks the mode of a pin until the next reset, so the
  write of `GPIO_Init` to `CRH` leaves PB12 analog.

Every way out of DFU mode is a reset (`NVIC_SystemReset` on leaving,
standby on the power key), which takes the lock away: the firmware
starts with PB12 as usual. Only the reset vector of the bootloader is
used, no address inside it, so it does not depend on which build of
the bootloader the device has (the 2D72's differs).

Undoing what embassy set up (USB, DMA, timers, NVIC, clocks) before a
jump is avoided by going through a reset, a trampoline at the start of
the firmware:

1. A command (below) answers, sets PC15 low (the pull-up of D+ off)
   for 200 ms so that the host sees the device go, writes a magic
   number into a backup register (`BKP_DR1`; PWR and BKP clocks, `DBP`)
   and calls `NVIC_SystemReset`.
2. The bootloader starts the firmware as after power-on: `F1` is not
   held.
3. First thing in `board::main`, before `embassy_stm32::init` and
   before PE1 goes high: if `BKP_DR1` holds the magic number, clear it,
   then:
   - PB12 analog (`CRH` bits 16..19 zero), lock it with the sequence of
     `LCKR` (`LCKK|LCK12`, `LCK12`, `LCKK|LCK12`, read, read);
   - check that the lock took: `LCKK` reads 1, `IDR` bit 12 reads 0,
     and a write of input with pull-up to `CRH` leaves it as it was
     (what `GPIO_Init` of the bootloader will do);
   - interrupts masked, MSP from `0x08000000`, `VTOR` `0x08000000`,
     interrupts unmasked (DFU mode needs the interrupt of USB), jump to
     the address at `0x08000004`.

   If a check fails, print it on the console and `NVIC_SystemReset`:
   the lock goes, the magic number is gone, the firmware starts as
   usual. Clearing the magic number first keeps a failure from looping.
   If `__pre_init` turns out to be needed (code that `embassy::main`
   runs before the body), do it there, in assembly or with nothing
   that needs `.data` or `.bss`.

What starts it, open:

- A SCPI command, as `SYST:DFU` (no such command in OpenOSC). The reply
  goes out before the reset.
- A row of the settings list, `Firmware update`, with `Enter`; a
  message on the screen first (`The device is in DFU mode. Use the
  flasher to update the firmware.`)? The screen goes dark with PE1 in
  DFU mode, so the message has to come before.
- The flasher: `hantek-flash flash` sending the command over the
  serial port when it finds the firmware and no device in DFU mode.
  Needs a serial port crate in `flasher/`; later, after the command
  works.

Not known, to try on a device before anything else, with a small test
build (lock, jump, `dfu-util -l`, then `dfu-util -s 0x08005000:leave`
back):

- That analog reads 0 and `LCKR` locks on each make of processor of
  `docs/clones.md`: GD32 has the same registers; AT32 has a write
  protection register at the offset of `LCKR`, with a sequence of its
  own. Where the checks of step 3 fail, nothing breaks: the firmware
  starts again.
- That the backup register keeps its value over `NVIC_SystemReset` and
  the bootloader on each make.
- That the host sees the device go and come back as `0483:df11` with
  PC15 low for 200 ms and then floating, as the bootloader leaves it.
  At power-on DFU mode works with PC15 floating (seen).
- Whether a lock left by a failure is taken away by `IOPBRST` in
  `RCC_APB2RSTR` too, or only by a reset; for a check of `LCKR` at
  start-up that prints a warning (`F1` would read as held all the
  time).

Nothing writes the flash and nothing of the bootloader changes: the
worst case is a firmware that starts again, or the bootloader's
HardFault loop (`b .`) with the processor on and PE1 low until the
battery is out. That loop also catches an empty image today: `main`
returns, IAR's `exit` runs `bkpt 0xab`, and without a debugger that is
a HardFault. Write that into `docs/bootloader.md`, which says "nothing
runs".

Documents: `docs/bootloader.md` (the way in, what was found above),
`docs/scpi.md`, `MANUAL.md` and `README.md` (updating without `F1`),
`FLASHING.md`, `ARCHITECTURE.md` (`board.rs`, `power.rs` or a new
module), and an entry in "Not tried on a device". The virtual device:
the command answers and does nothing, or an error; say which in
`SIMULATOR.md`.
