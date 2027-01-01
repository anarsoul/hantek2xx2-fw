# History

What was run on a device and what was seen there, by subject, with the dates of the runs; the reviews that are closed; and the plans that were carried out.
What is in the code and was not seen on a device is in [UNTESTED.md](UNTESTED.md), and what is to be done in [PLAN.md](PLAN.md).
Write what was seen here when an entry leaves `UNTESTED.md`, and what lasts of it where it belongs in `docs/`.

## The drivers and the flash

The new layout of the flash (2026-12-19): the settings at `0x0807c000` and the zero calibration at `0x0807e000` were saved and read again after a restart on a device.
On a 2D42 (2026-12-20), `hantek-flash flash` wrote an image past `0x0804b000`, `c8c6c2e`, 295 032 bytes up to `0x0804d078`:
145 pages written and checked, and the firmware started.
The way back to the first page of a pair, on the pair of the zero calibration of a 2D42 (2026-12-20, `b4b0a70`), by `CAL:ZERO:CLE` and `CAL:ZERO` in turn, a record of 260 bytes each:
`SYST:STOR?` went from `0:264,blank` to `0:1824,blank`, then `0:1824,1:264` to `0:1824,1:1824`, and the next save erased the first page and wrote `2:264,1:1824`.
`CAL:ZERO:CLE` twice in a row wrote nothing the second time, and a failed `CAL:ZERO` wrote nothing either.
Every record read back as saved: after each `CAL:ZERO:CLE` `CAL:ZERO:POW?` `EXT,NONE,NAN,NAN` and `CAL:ZERO:INT?` `NAN`, after each run `EXT,EXT,NAN,NAN`.

The copy of the calibration of the factory on a 2C72 (2026-12-19), with the image ending at `0x08079000` and the two new pages below the twelve:
the settings and the zero calibration of before were read at the start (`SYST:STOR?` gave `0:260,blank,0:264,blank`).
The UFM has all three flags set, so no copy was made at the start:
`CAL:FACT?` gave `-230`, and `CAL:FACT:STOC?` 252 bytes of `0xff`, nothing of the stock firmware being left at `0x08059800` and `0x0805c000`.
`tools/scpi.py --factory-load` with the record of `DIAG:UFM?` saved 252 bytes, which `CAL:FACT?` sent back the same, also after a restart and after the firmware was written anew;
a copy with a flag of 2 gave `-222` and changed nothing.
After the restart the console had `from the copy in the flash: CaliParam true, current ranges true`, the factors of the current ranges as from the UFM (1125/1024, 1024/1024, 1024/1024), the serial number in `*IDN?`, and the page `Info` had `Flash` and `Flash, 2 of 3`.
After `CAL:FACT:CLE` and a restart, `UFM` and `UFM, 2 of 3` again and `CAL:FACT?` `-230`.
On a 2D42 (2026-12-20, `c8c6c2e`) the page `Info` had `UFM` for the gains and the generator and `UFM, 2 of 3` for the multimeter;
`CAL:FACT?` gave `-230` and `CAL:FACT:STOC?` 252 bytes of `0xff`.
`0x08059800` and `0x0805c000` are blank in each of its three backups of the whole flash, the first from the stock firmware.
The first build took a flag of 0 or 1 only and did not use the current ranges of the copy:
this device has `0xff` for the flag of the AC mA range, which the factory did not measure, next to 1 for the DC one.
`0xff` is a flag now, of a part that is not there.

The split of the drivers from what uses them (2026-12-17: `link`, `leds`, `flash`, `adc`, `matrix`, `cs7721`, `port`) was run on a 2C72 over SCPI:
the test signal from 1 Hz to 1 MHz on CH1 with a 10X probe, both slopes, the normal and the single sweep, auto set, V/div and coupling, and both channels;
`SYST:KEY` and seven functions of the multimeter with nothing at its inputs;
the saved settings and zero calibration read at the start;
the port closed in the middle of a capture and opened anew.
48.5 frames a second at 10 us/div and 22.2 at 1 ms/div in the remote mode, as before; 5920 bytes of the stack never used.
A program that opens the port at once after another left a block unread gets up to 128 bytes of it, two packets; 50 ms later none.
The settings were there again after turning off and on, and `*IDN?` gave the model and the serial number 31 ms after the port appeared.
By hand: the keys and their beep, the relays with V/div, the red LED of `Run/Stop` when stopped, and a NiMH cell on the multimeter, 1.291 V as expected.
On a 2D42 (2026-12-18, `76d651c`) over SCPI: the generator's sine at CH1 measured, the settings list, the multimeter screen and `SYST:DMM:READ?` with nothing at its inputs;
a key by hand (`Menu` in the remote mode), and the multimeter fed by the generator, see below.

The start without the print of the calibration record on the console, on a 2C72 (2026-12-27):
the grey bar at the right of the traces, which was seen for a moment when the scope was turned on, is gone.
The print was 4.5 KB on the virtual device, and by the baud rate it held the main executor for about 0.34 s, in the middle of the first redraw.
That time was not measured.

The start of the screen and the generator's picture on a 2D42 (2026-12-27):
no grey bar any more at the right of the traces when the scope is turned on, nor in the frame of the picture when the wave type changes.
The backlight, which came on 653 ms after the start of the firmware, with the screen not drawn yet, came on when the first screen was drawn, 28 ms later, without the other tasks running between the strips of that screen.
Timed with a temporary query, one start.
With the other tasks running after every strip, it was 373 ms to 381 ms later in four starts:
the drawing takes 12 ms, and the rest is about what the print of the calibration record took, which was still in that build.
Without the print the other tasks run after every strip again, see below.
With the setting `Open gateware` off.

The same on a 2C72 (2026-12-27), with the other tasks running after every strip and without the print, six starts with the console recorded, times from the first line of the firmware:
the LCD was ready and the first screen begun at 652 ms in all of them.
With the setting `Open gateware` on, four starts, the gateware was loaded at the first try by 752 ms, and the scope ran at 1006 ms or 1007 ms;
with it off, two starts, the scope ran at 942 ms and 943 ms.
The firmware does not print when the backlight comes on, so that time was not measured.
On the generator screen no flash was seen in the picture of the wave while the duty cycle was changed.
That build read the brightness after the first screen was drawn, and not before.

The build with that changed too, `318ca3e`, which is `32103cf` on `main`, on a 2D42 (2026-12-27, reported in pull request 15), with the setting `Open gateware` off and on:
no grey bar at the start, and no grey flash in the picture of the wave.
When the backlight comes on was not measured.

The backlight timer and the auto power off on a 2D42 (2026-12-28), with three builds, set to 30 s and 5 min.
The first was made before the pages of the settings list had numbers, before the first screen was drawn without a grey flash, and before the change of `Idle::set_limits` below.
On the battery the screen dimmed, and a key brought the light back; the message came 10 s before the power off, and the scope turned off.
Both settings were there after the next start.
The second had all but the change of `Idle::set_limits`: with the USB cable in for more than 5 min the screen dimmed and the scope stayed on;
without it, a key while the message was shown took it away, and the scope stayed on.
The third had that change too, by which a time that is set over SCPI long after the last key is not over at once, and the code as it is in the commit that added the auto power off.
With USB power, `DISP:BRIG:TIM 30` was sent three times after more than 30 s without a key, while the scope drew:
the screen was not dimmed at once, but 30.0 s after the last of them, and one more brought the light back.
On the virtual device the error that this looks for came once in 140 tries, so three show little.

The settings list that keeps what it drew of one page only (`PAGE_ROWS` in `src/ui/menu.rs`), on a 2C72 with the open gateware and on USB power (2026-12-28), with the code of the commit that added it, over SCPI with `SYST:KEY`:
its three pages were drawn as they should.
A page on which a value or the chosen row had changed was the same, pixel by pixel, as the page drawn anew, and the traces were the same after the list was closed.
With the same build `DISP:BRIG:TIM 30` dimmed the screen after 30.1 s and a key of `SYST:KEY` ended it, both by the console.

## The text on the screen

The text in DejaVu Sans (2026-12-17): the large text of the generator and the multimeter (`text_on` and `draw_unit` in `src/ui/large.rs`) and all small text (`draw_small` in `src/ui/text.rs`), with the places of the small text in pixels.
Seen on a 2D42 over SCPI:

- the multimeter in all functions but AC and the `A` input, with `REL` and `AUTO`, the units V, mV, MΩ, Ω, nF, mA and A, and the window of the functions;
- the generator on all wave types, values of up to 19 characters ("1.234 V (2.468 Vpp)"), and a shorter name or value after a longer one, which left nothing behind;
- the status bar with 500 mV DC and GND, 500 us and 500 ms, the trigger at -600 mV, "AWG On" and "AWG Off";
  the spectrum, linear and logarithmic;
  the cursors' letters and readout;
  the settings list with the whole serial number;
- a redraw of all strips, timed with a temporary query: 12.8 ms with the box of rise and fall and 15.3 ms with the cursors' readout, against 14.2 and 18.4 ms with the font of 6 by 12;
  the spectrum 12.6 ms both ways;
  5616 bytes of the stack never used after those screens.

Seen on a 2D42 (2026-12-18) with DejaVu Sans (e244bd5): the units with k, Hz and %, and a message box over the traces.
The small text writes `us`; only the large text of the multimeter has µ.
The screenshots of the README were taken again on the 2D42: the scope with Vpp and frequency, the settings list, the multimeter and the generator.

After a review of the widths in the small font: the lines of a message box over the reading are centred by their width, not by their count of characters;
"No FPGA" takes the place of the CH1 field too, as "AWG Off" does;
the border between the time base and the trigger moves with the spectrum, so that "500mHz" and "100 kHz" fit, and the trigger field is 52 pixels with the scope, for "X-600mV";
a level of the spectrum without the coupling if it does not fit ("-100 dBV" with GND);
the box of the cursors' readout wide enough for its widest line, "1/ΔT 1.234 MHz" (89 pixels), not 84 at the most.
Seen on the 2D42: "X-600mV" and "/-600 mV" whole;
"500mHz", "200mHz", "50 mHz", "20 kHz" and "2 MHz" whole, with "Normal" beside them;
the fields clean after the spectrum and back, twice;
"-100 dBV" with GND and "-60dBVGND";
"1/ΔT 1.226 MHz" whole in its box;
"Remote control is active." in the middle of its box over the reading and over the generator.
No time base gives "100 kHz": Hz/div is the step of 1, 2 or 5 that puts 12 divisions within half the sample rate (`fft::division_mhz`), which for 100 kHz needs 2.4 to 4.8 MS/s, and the time bases give 2 MS/s at 50 us/div and 5 MS/s at 20 us/div.
Seen on a 2D42 (2026-12-18): 20 kHz, 50 kHz, 200 kHz and 200 kHz at 100, 50, 20 and 10 us/div.

The glyphs as `tools/name-font.py` places them, so that "AWG" no longer reads "AW G".
A box that one bit a pixel leaves a whole column or more wider than the outline's side bearings is that much narrower (W and w, the comma and the backtick in the small font, the asterisk in the large one).
Blank columns that are all on one side are shared as those bearings are (F, b, p and w in the large font).
Seen on the 2D42: "AWG On", "Test signal AWG" and "Waveform" without a gap at the W; "Amplitude", "1.0 V (2.0 Vpp)" and "Freq. step" evenly spaced.

`Scope`, `DMM` and `AWG` with the settings list open, on a 2D42 (2026-12-20, `b4b0a70`) over `SYST:KEY`:
the key of what is on the screen closed the list, and the oscilloscope, the multimeter and the generator screen were drawn again, in the same mode.

## The generator and arbitrary waves

Arbitrary waves (2026-12-17, `src/arbitrary.rs`): seen on a 2D42 with the output to CH1: every command and its errors;
uploads of 2, 256 and 1024 points, also while the wave plays;
a byte 0x0a in a block;
a form feed between the header and the block;
`F2` through all nine types;
the pictures;
`ARB1` to `ARB4` as the stock firmware put them out;
and every block that is refused or whose line does not run (cut short, `#0`, two blocks on a line, a line that is not UTF-8, the port opened anew, a block past the 128 bytes of a line), each of which left no table and the output at the offset.
The start after a saved `ARB`, seen on a 2D42 (2026-12-18, `76d651c`):
saved at 15 MHz, 0.7 V and 0.3 V with the output on, it started as a square wave at 10 MHz with the rest kept, no table, on the generator screen.
`ARB1` to `ARB4` whose slots are blank, seen on the 2D42 with its four pages at `0x0805a000` erased with `hantek-flash restore` and written back after:
a saved `ARB2` started as a square wave at 10 MHz with the rest kept;
`ARB1` to `ARB4` give `-221`;
`F2` goes from `Trapezoid` to `Square`, and to `Arbitrary` only with a table loaded.

On a 2C72, which has no generator (2026-12-17), with the test signal at CH1: `SOUR:ARB:DATA` gives `-241` and loads nothing, as `SOUR:FUNC ARB` and `ARB1` do;
a line with `#0` before `;SOUR:FREQ 5000` gives `-161` and leaves the frequency;
two blocks on a line and a block cut short give `-161`;
with `SYST:AWG:FORC ON` tables of 4 and 1024 codes are loaded, read back and selected, `ARB1` gives `-221` (its slot is blank there) and a refused block empties the table;
after `SYST:AWG:FORC OFF` the test signal is as before, 1 kHz, 2 kHz and 10 kHz at 50 %, 30 % and 70 %, 0 V to 2 V.
The screen of the test signal is as it was.
On a 2D42, which has a generator (2026-12-18, `76d651c`), a line with `#0;OUTP OFF` or `#3x1;OUTP OFF` gives `-161` and the output stays on;
every refused block of `tools/test-sim.py` empties the table and puts the output at about 0 V.

The generator (`src/awg.rs`, `Fpga::change_generator`; the `AWG` key, `SYST:MODE GEN`, `SOUR:...`, `OUTP`) was run on a 2D42, see below.
On a 2C72, which has none, the screen of the test signal was seen, its keys were tried with `SYST:KEY`, and the output was measured on channel 1:
2199.4 Hz and 47.0 % high for 2200 Hz and 47 %, 12345.7 Hz and 25.4 % for 12345 Hz and 25 %, 776.8 Hz and 80.2 % for 777 Hz and 80 %;
`F2` after `Time` goes through the four frequencies and keeps the duty cycle;
what the test signal does not have gives `-241`;
the screen, the frequency and the duty cycle were there again after the device was off.
Taken for one with a generator (`SYST:AWG:FORC ON`) the screen was seen with every wave type, the keys and the limits were tried over SCPI, and the frequency and the duty cycle were measured at the output, see "The generator" in `docs/fpga.md`.
6.6 KB of the stack were never used then, 9.5 KB before.

Seen on a 2D42 (2026-12-18, `76d651c`) with the output on CH1: `SYST:AWG:PRES?` is 1 with `SYST:AWG:FORC` off, so status bit 6 is set.
At 1 kHz and 1 V, 1000 Hz and 1.98 to 2.04 Vpp each: the square at 20 %, 50 % and 80 % (20.1 %, 50.1 % and 79.9 % measured), the sine, the ramp at 10 %, 50 % and 90 % (rise times of 78 us, 401 us and 716 us, the fall times the other way) and the trapezoid of 20 %, 30 % and 20 %.
The amplitude from 0.1 V to 2.5 V gave twice it peak to peak, within 4 % at 0.1 V and 0.2 V and within 1 % from 0.5 V up, and 0 V gave 0.03 Vpp.
The offset from -2 V to 2 V with 0.5 V of amplitude was within 50 mV of what was set, the reading with the output off taken off, at 1.01 to 1.03 Vpp.
So the factors of the calibration are used.
An amplitude of 2.6 V, or the amplitude and the offset above 2.5 V together, gives `-222` and keeps the value of before.
The frequency from 1 Hz to the limit of each type, the square 10 MHz, the ramp 1 MHz, the sine 25 MHz and the trapezoid 5 MHz, was within 1 %, 1 Hz as 0.99 Hz;
1 Hz above the limit gives `-222`, and a type with a lower limit takes the frequency down to it.
At 1 MHz the square was 2.64 Vpp with the bandwidth limit, at 10 MHz 3.22 Vpp without it; the sine 2.44 Vpp at 10 MHz and 2.38 Vpp at 25 MHz.
With `SYST:KEY` on the generator screen, `F2` goes through the nine types, and `F1` and `Run/Stop` turn the output off and on.
`Right` on `Frequency` adds 100 Hz, and after `F3` 1 kHz;
`Left` on `Amplitude` takes 0.1 V off, `Right` on `Offset` adds 0.1 V, and `Left` on `Duty cycle` takes 1 % off.
`Scope` leaves the screen with the output on.
The LED of `Run/Stop` on the generator screen was green with the output on and red with it off, and the screen of the generator, its settings and the output on were there again after the device was off.

`SOUR:ARB:DATA? <slot>` for a slot without a table, on a 2D42 (2026-12-20, `b4b0a70`), the four slots blank (`SOUR:ARB:CAT?` `0,0,0,0`):
512 codes each, the steps up and down, the decaying sine and the eight pulses, the shapes of `awg::slot_sample`.
They are not the tables that the stock firmware played on this 2D42, see "Arbitrary waveforms" in `docs/fpga.md`.

`SOUR:ARB:SAVE` to the pages of the slots, on the same 2D42 (2026-12-20, `b4b0a70`):
a table of 512 codes to slot 1 and one of 1024 to slot 2, `SOUR:ARB:CAT?` `512,1024,0,0`;
each read back the same with `SOUR:ARB:DATA? <slot>`, and with `SOUR:ARB:LOAD` and `SOUR:ARB:DATA?`.
A `*IDN?` sent right after the save was answered 186 ms after the save was sent for 512 codes and 332 ms for 1024, also when the slot held the same table already.
A table of 512 codes over the one of 1024 in slot 2 read back the same, `ARB1` was selected with no error, and `SOUR:ARB:CLE` took 26 ms to 33 ms;
after it `SOUR:ARB:CAT?` `0,0,0,0` and `SOUR:ARB:DATA? 1` the 512 codes of the built-in shape.
Not seen: the saved table on the output, nor after the scope was turned off.

## The flasher

The flasher (`flasher/`, `hantek-flash` and `hantek-flash-gui`) was run on Linux with a 2C72 (2026-12-15), the command line and the window: `list`;
`backup`, the same file as dfu-util's upload of the whole flash;
`flash` of Hantek's `HantekHTX2021090901.dfu` over this firmware (118 pages of 121 written) and of this firmware back over it (118 of 118), 50 s each, written and checked;
both started after the write.
On 2026-12-18 `tools/flash.sh` (`cargo run --release`) wrote 132 of 132 pages over a build of another version, 66 of 132 over one that differed in the version string, and nothing over the same build:
"All 132 pages already hold what is to be written", 0.6 s.
`hantek-flash` built on macOS on Apple silicon was run with a 2D42 (2026-12-15 to 2026-12-18): `list`;
`flash` many times, 131 to 136 pages in about 1 min 5 s;
`backup`;
and `restore` without `--calibration`, with and without `--no-leave`, which wrote only the pages that differed:
4 for the four pages of `ARB1` to `ARB4` erased, 5 for them and the settings page put back, after which a backup was the same as the first to the byte.

The check after a write, read in one for pages that follow each other (2026-12-19, Linux, `tools/flash.sh`):
before, 140 pages were checked in 14.8 s, about 100 ms a page for the set address of each read;
after, 144 pages in 0.6 s, as long as the read before the write (0.5 s).
Writing took 44 s both times.
On a 2D42 (2026-12-20, macOS), `flash --erase-settings --no-leave` of `71a313d` wrote 145 pages and erased the 2 pages in use of the 8 of the settings and the zero calibration, and checked them blank.
A backup before and one after differ in the image and in `0x0807c000` and `0x0807e000` only, both blank after:
the bootloader, the slots at `0x0807a000` and the rest of the flash are the same.
`leave` by itself started the firmware, which had the default settings, `SYST:STOR?` `blank,blank,blank,blank`, `CAL:ZERO:INT?` all `NAN` and the row `Probes off, Enter`;
a zero calibration with the inputs open passed after it, the halves within 0.2 counts of the run before.

At the time of `v0.1.0-rc3` (2026-12-29) the installation was done from the beginning on Windows, with the window of the flasher too, and the flasher was run on macOS on Apple silicon:
all of it worked.
The version of Windows, the model of the scope and the commands were not written down, nor whether it was `Hantek Flasher.app` or `hantek-flash` on macOS.

## The multimeter

The commands for zoyi_gui (`*ESE`, `SYST:CAP?`, `SYST:DMM:RES?`, `SYST:DMM:STAT?`) were run on a 2C72 with nothing at the inputs of the multimeter:
every function, an open input, the hold, where the sequence stands, the relative mode, 2.86 readings a second, and a count and a mean that are those of the readings a program took itself.
After replies that were left unread, a frame in the middle of them, `*ESE` brought a program back to the replies at the first try.
A known voltage and a known resistance were measured right.

The multimeter (`src/dmm.rs`; `SYST:MODE DMM`, `CONF:...`, `MEAS?`, `READ?`, `SYST:DMM:PACK?`) was run with nothing at its inputs:
every function comes up with its unit, AC and DC of the current functions as asked, and the scope runs again after `SYST:MODE SCOP`.
A voltage, a resistance, continuity, a capacitance and a p-n junction in the diode test were measured with the keys and the screen.
On a 2D42 (2026-12-18, `76d651c`) fed by its own generator at V and COM, which plays on in the multimeter mode:
DC V of a flat `ARB` table at offsets -2 V to 2 V within 5 mV (`1998,3,0,V,DC AUTO`), DC mV at -200 mV to 300 mV within 2 mV (`2019,1,-3,V,DC`), and AC V of a sine at 1 kHz, 1.401 V for 1.414 V down to 0.169 V for 0.177 V, 0.065 V for 0.071 V at 0.2 Vpp, 8 % low at the bottom of the range;
0.702 V to 0.704 V at 50 Hz to 400 Hz.

The input path of DC V before A and mA when the multimeter is entered (`Function::entry_steps`, 2026-12-24, a build of changed files on `713eee4`), on a 2C72.
A NiMH cell of 1.292 V through 5.08 kOhm, both measured with the same device, at the `mA` input: 0.254 mA expected.

- Turned off and on with DC mA saved, so that it is the first function after power-on: 0.25 mA.
- Entered in DC mA after it was left in resistance: 0.25 mA.
- From resistance to DC mA within the multimeter, where the path stays that of resistance, as in the stock firmware:
  0.25 mA too, after 0.13, 0.19, 0.22 and 0.24 mA in the first readings.
  Seen once; whether the slow rise is from the path or from the contact was not found out.

With nothing at the inputs all eleven functions came up with their units.
On the console 0.75 s passed from `dmm: on` to the function for resistance, and 0.91 s for the currents, which have the steps of DC V before them.
The firmware without the change was not tried with a current, so that it read wrong there is not known.

PB15 while the multimeter is off (2026-12-29, a build of changed files on `743a79d`), on a 2C72.
Up to `v0.1.0-rc2` the firmware held the pin high there, and the block beside `COMM_GND`, probably the transformer of the isolated supply of the multimeter, became hot within seconds.
With PWM mode 2, which holds the pin low as the stock firmware does, it stayed cold in the oscilloscope mode, felt by hand soon after the start.
The level of the pin was not measured.
With the wave high for 54 % of the period and not 46 %, the multimeter was entered twice over USB and gave readings in DC V, without `BAT`;
no known voltage was measured.
At the time of `v0.1.0-rc3` (2026-12-29) the scope ran for more than 15 minutes and nothing became hot.
The multimeter then read 1.402 V at a used battery, 5.1 kΩ at a resistor of 5.1 kΩ and 48.09 nF at a capacitor of 47 nF.
The battery was not measured with another multimeter.

The screen of the multimeter (`src/ui/meter.rs`; the `DMM` and `Scope` keys) was seen in every function, with the settings list over it and after that was closed.
The Ω a row lower, where it was moved after it was seen a row above the letters beside it, was seen in "kΩ" on a 2C72 (2026-12-18), on the line of the k.

The window in which a function of the multimeter is chosen (`src/ui/functions.rs`; `F1`, `Up` or `Down` on the screen of the multimeter) was run on a 2C72 with `SYST:KEY` and pictures of the screen:
the frame at the edges and back in its column after a shorter row, the labels of `F1` and `F4`, one function set by `Enter` and none while the frame moved, `F4`, `DMM` and `Menu` closing it without a change.

The hold (`Run/Stop`, `SYST:DMM:HOLD`), with `Hold` in the status bar and the LED of the key red, green without it;
the relative mode (`F3`, `SYST:DMM:REL`) and the minimum and the maximum under the digits (`F4`, `SYST:DMM:STAT?`) were run, over SCPI and with `SYST:KEY`.
Seen then: the digits stayed as they were when the relative mode came on with the same frame;
the screen is told of every change of the reading since, which was not run.
The multimeter with resistance was there again after the device was off (2026-12-18, a 2C72).

## The scope

The cursors (`src/cursors.rs`, `Overlay` in `src/ui/scope.rs`; the multi-function key, `CURS:...`) were run on a 2C72 with `SYST:KEY` and pictures of the screen:
with the test signal of 1 kHz and cursors on two rising edges and on the top and the base, the box says 1.000 ms, 1.000 kHz and 2.00 V, as the measurements do.
Seen too: every key of the focus, a step of a pixel, a held arrow up to the edge, A and B together keeping their distance at the edge, and `Enter`.
Also seen: the values after another time base, probe and position;
no cursors in the X-Y mode, and those of the voltage alone in the roll;
the range errors of `CURS:...`.
A redraw of all strips takes 15.4 ms with all four cursors and 14.1 ms without.
`SYST:STAC?` said 3848 after these runs; what it said before the cursors is not known.
They were there again after the device was off and on.
A held arrow moves 84 pixels in 3 s where 114 were meant, the redraws between the steps taking their time.

The trigger level and the voltage cursors in uV (`2c1064e`) were run on a 2C72 (2026-12-19) over SCPI, with a flat trace on CH1:
at 10 mV/div `TRIG:EDGE:LEV?` answered `4.0e-04`, `-1.24e-02` and `-3.96e-02` for the levels set, and the status bar showed `/ -39.6 mV`;
with the cursors at 12.4 mV and -0.4 mV the box showed `ΔV -12.8 mV`, as `CURS:YDEL?`.
At 1 V/div, the level 1.04 V read `1.04e+00` and `/ 1.04 V`, and the cursors `ΔV -1.28 V`.
The label of a single cursor above `F2`, with the multi-function key, was not looked at; it is drawn by the same code.

The RAM that was freed (`fpga::Picture`, `fpga::shown()`, the rows of a screen picture in a strip) was run on a 2C72:
the traces, the measurements, the X-Y mode entered and left while running and while stopped, the persistence, pictures of the scope, the settings list and the multimeter, the auto set, and 2264 frames of `WAV:FRAM?` in the remote mode without one repeated or left out.
`SYST:STAC?` said 9008 after these runs, of 14876 bytes of stack.
The means of the measurements with a signal that changes, seen on a 2D42 (2026-12-18):
after the amplitude went from 2 Vpp to 1 Vpp, the screen showed `Vpp 1.31 V` 0.25 s later, a mean of captures of both, and `Vpp 1.04 V` 1.75 s later.

The limit of 76.9 MS/s (`RateLimit::Grade40`, the third value of `Max sample rate`, `ACQ:SRAT:MAX`), for the -40 grade of the AD9288, was run on a 2D42, see "At 125 MS/s a half of the ADC leaves codes out" in `docs/quirks.md`;
on a 2C72 (2026-12-18) it was there again after the device was off.

The limit of 142.9 MS/s (`RateLimit::Grade80`, `ACQ:SRAT:MAX`), for the -80 grade, was run on a 2C72, see "At 125 MS/s a half of the ADC leaves codes out" in `docs/quirks.md`, and was there again after the device was turned off and on.

The limit of the sample rate (`Max sample rate` in the settings list, `ACQ:SRAT:LIM`) was run with a PDM stream of 4 Mbit/s on CH1, see "At 125 MS/s a half of the ADC leaves codes out" in `docs/quirks.md`.
The row of the settings list was changed with `SYST:KEY`: `Left`, `Right` and `Enter` each change it, and the row and `ACQ:SRAT?` follow.
It was there again after the device was off and on, and the zero calibration was run with it on.

The vertical position of a channel (`Up` and `Down` after `Channel`, `CHAN<n>:OFFS`).
Seen on a 2C72 (2026-12-18) with the test signal on CH2 alone, the probe at 1X:
its low and high levels stayed within 0.08 division (two counts) of where they were at the middle, at 50 mV/div from -2 to +1 division, at 100 mV/div from -3 to +2, at 200 mV/div from -4 to +4, at 500 mV/div and 1 V/div at -4 and +4.
At 50 mV/div and +2 divisions the top of the signal is clipped at the top of the ADC, 5 divisions up.
On a 2D42 (2026-12-18) with the generator at CH1 at 100 mV, 200 mV and 5 V/div:
2 divisions up moved the samples by 50.2 to 50.5 counts, and the mean in volts and Vpp stayed.

The X-Y mode (`Mode` on `F1` after `Time`, `TIM:MODE XY`) was run with two square waves, which is a rectangle with its diagonals, at 200 us/div and at 100 ms/div, and the mode was there again after the device was off.

The persistence (`Persistence` in the settings list, `DISP:PERS`) was run with a PDM stream on CH1 at 200 ns/div and at 10 us/div:
the earlier traces are there, dimmer, under the trace;
a redraw of all strips takes 14.2 ms to 14.4 ms with it, as without;
9.5 KB of the stack were never used.
Seen on a 2C72 (2026-12-18): the row of the settings list changed with `Right`, `Left` and `Enter`, and infinite persistence at 100 ms/div, where a trace is shown as it comes:
the earlier traces of 10 Hz stayed, dimmer, under the trace of 1 Hz while it was drawn;
persistence of 5 s was there again after the device was off.
With the keys on CH2, the earlier traces of CH2 (the test signal of 1 kHz under that of 2 kHz) were there too.
Seen on a device with CH1 on alone: the earlier traces are there with the keys on CH1 and with the keys on CH2, which is off.

The screen (`src/ui/`).
On a processor from ST, the STM32 of a 2D42, it gave every picture of 2026-12-18.
The three sets of measurements were seen of CH1 alone with the test signal at 1 kHz, the values of `MEAS:ITEM?` at 10 us/div, 200 us/div and 100 ms/div too, and of the generator's sine and trapezoid on a 2D42, see "The measurements" below.
With both channels on and the test signal on CH2 (2026-12-18), the box had the values of the channel that `F3` chose, in its colour:
2.13 Vpp, 1.000 kHz, 1.39 V RMS and 50.1 % of CH2, 68 mV of the open CH1.
To the eye, on a 2D42 (2026-12-18) with both channels on: nothing flickers, the dots of the grid are clear, and the two channels are easy to tell apart.
Right after `*RST` with a channel turned on, one capture was once drawn with CH1 two divisions lower than it is and no CH2, and not again in 15 tries.
On a 2D42 (2026-12-19, `76d651c`), thirty times `*RST` and `CHAN2:DISP ON` with the screen read 0.15 s after, CH1 open: CH1 was where it is every time.

The measurements (`src/measure.rs`; the multi-function key, `WAV:MEAS?`, `MEAS:ITEM?`) were run with the test signal on CH1, from 1 kHz to 1 MHz.
They were run with duty cycles of 25 %, 50 % and 80 %, with DC and AC coupling, with a position, with a part of the points, with a signal that leaves the range, and with a 10X probe (all values ten times those at 1X);
the five sets were seen on the screen.
Seen on a 2D42 (2026-12-18) with a sine of 1 kHz and 2 Vpp from the generator:
`VRMS` 0.702 V, `RTIM` 297.7 us and `FTIM` 297.5 us (295 us for a sine, 10 % to 90 %), `PDUT` 50.0 %.
Rise and fall times slower than a sample, with the generator's trapezoid on CH2 of the 2D42, the rise and the fall each 10 % of the period:
80 us at 1 kHz, 8 us at 10 kHz, 800 ns at 100 kHz and 80 ns at 1 MHz (10 % to 90 %) measured within 3 % (`RTIM`) and 6 % (`FTIM`);
160 ns, 2 % at 100 kHz, 7 % short.

The bandwidth limit (`F4` after `Channel`, `CHAN<n>:BWL`) was run on CH1 with the test signal at 10 MHz, which it made 8 % smaller, see "Registers 00 and 01" in `docs/fpga.md`, and set with `F4` on CH2;
it was there again after the device was off, and the device started with the record of the settings of before this change in its flash, which is of another version.
On CH2 (2026-12-18) it took the test signal of 10 MHz from 0.70 to 0.53 Vpp, 25 % smaller, the mean of five captures each, twice.
A signal above 20 MHz on a 2D42 (2026-12-18): see "Registers 00 and 01" in `docs/fpga.md`.
The status bar does not tell that it is on.

The parts of a slow capture (2026-12-24, `713eee4` with changes, a 2C72 with the test signal of 5 Hz on CH1, 100 ms/div, normal sweep), with `tools/check-parts.py`:
the points of the last part were all in the complete capture under the same number, but later by 2 samples in 9 captures of 16 and by none in 7 with channel 1 alone, and by 1 sample in all 16 with both channels on.
The x origin moved with them, so the edge stayed at 0 s.
With `Fpga::end_from` (`19e3587` with that change) by none in 16 captures with channel 1 alone, in 16 with both channels on and in 8 of channel 1 without a trigger in the auto sweep, and the x origin of a capture stayed the same.
In the auto sweep with the trigger level at -1 V, which the signal does not reach, a capture came every 5.13 s at 100 ms/div and every 10.25 s at 200 ms/div.

The scope with a gateware of our own in place of Hantek's design, `fpga/third.bit` (2026-12-24 and 2026-12-25, `fcd7ecf` with changes, and the build with the wave table on 2026-12-25, `7cc06e6`, a 2C72; that build again, from the release `v20261225`, on 2026-12-26, `e1eca90`, a 2D42 with its generator):
see "Loading the SRAM" in `docs/fpga.md`.
The release `v20261226` on 2026-12-26, `e11d82f`, a 2C72, an hour of it with settings in a random order: the same place.
The release `v20261227` on 2026-12-27, `f48a971`, a 2C72, 626 loads in a row and the test signal at both channels: the same place.
That release on the same day, `318ca3e`, a 2D42 with its generator at CH1 and CH2: the same place.
That release on 2026-12-29, `2831950`, a 2C72, an hour of it with settings in a random order: the same place.
The search for the edge 300 ns back (`EDGE_LATE`), on the same day and scope with the open gateware and with Hantek's design, `96664fe` with that change:
the same place.
The release `v20261227` once more on 2026-12-29, with that change, `993f8fe`, a 2C72, another hour of settings in a random order: the same place.

### The first release candidate

`v0.1.0-rc1` (2026-12-29, `97843ab`) on a 2C72 on USB power, its `.dfu` file from the draft of the release, written with `hantek-flash` for Linux (x86_64) from the same draft:

- 152 pages were written and checked in 49 s.
  The settings and the zero calibration were kept, and `*IDN?` and the page `Info` said `v0.1.0-rc1`.
- With the open gateware (`Vf3`): the test signal, a single capture as CSV, the spectrum, and DC V of the multimeter with nothing connected.
- With Hantek's design (`V07`): `tools/check-third.py signal1` without a `!`, `tools/check-parts.py -n 5` with every part moved by 0, the spectrum, and the multimeter set to resistance, continuity, the diode test and capacitance over SCPI with nothing connected.
- Not tried: a signal at CH2, a known value at the multimeter, and the keys of the front panel.

### The release v0.1.1

`v0.1.1` (2026-12-31, `66385b9`) on a 2C72 on USB power, its `.dfu` file from the draft of the release, written with `hantek-flash` for Linux (x86_64) from the same draft:

- 161 pages were written and checked in 51 s, and the scope started by itself.
  `*IDN?` said `v0.1.1`.
- The records of the settings and of the zero calibration were there after it (`SYST:STOR?`: `0:820,blank,0:524,blank`), and the zero calibration was in use (`CAL:ZERO:POW?`, `CAL:ZERO:OFFS?`).
- A square wave at CH1 at 100 us/div: a capture as CSV, 3072 points, and the picture of the screen with a steady trace and `Trig'd`.
- The lock of the keys in the remote mode was tried before the release was made, and not again with this file.

### The open gateware loaded at start

Seen on a 2C72 on USB power (2026-12-26, `40c685c` with the setting `Open gateware` added), the test signal at both channels:

- After the first start with the new firmware, on the settings of the one before, the setting was `Off` and Hantek's design ran.
- With it set to `On`, and the scope turned off and on with the power key, the gateware was loaded in one go:
  `LOADED`, status `00280f00` after the bitstream and `00280100` at the end.
  It went out unpacked on the way, 32 bytes at a time.
  The `Info` page showed `Vf3`, and `SYST:GAT?` answered `1,1`.
- With it set to `Off` again, and the scope turned off and on, Hantek's design ran, `V07`.
  The FPGA answered with that version before anything was sent to load it: it loses its supply when the scope is turned off with the USB cable connected.
- The settings list and the message to turn the device off and on were as they should be, for both changes.
- The UFM was the same with Hantek's design, with the gateware and with Hantek's design again.
- `tools/check-third.py signal1 signal2` agreed between the two designs but in one line, the time between the two halves of the ADC on CH2 at 125 MHz.
  Measured again at five frequencies it was +0.23 to +0.70 ns from half a period with the gateware, +0.42 ns in the mean, and -0.51 to +0.28 ns with Hantek's design, -0.13 ns in the mean.
  On CH1 it was +0.13 and +0.14 ns.
- Of 22299 transfers with the gateware all were answered; with Hantek's design 73 of 18688 were not.
- At least 3040 bytes of the stack were never used.

Seen on a 2D42 (2026-12-27, `318ca3e`, the release `v20261227`, reported in pull request 15):

- With the setting `On` the gateware was loaded at start on USB power and on the battery.
- `Reset settings` set it to `Off`, and Hantek's design ran after the next start.

A gateware that does not run after a load, on a 2C72 on USB power (2026-12-26, `deb8aea` with `fpga-diag` and changes), the test signal at CH1, 5 us/div, `DIAG:FPGA:REFR` and `DIAG:FPGA:LOAD` in turn:

- 7 of some 690 loads failed with `FAIL_VERS`: a good status, and register 05 zeros, in the last 5 for all of 50 ms.
  Hantek's design ran after each, and the next load was good.
- With up to three tries (`TRIES`) none of 381 loads failed: 376 were good at the first try and 5 at the second.
- Of the 10 of these in which running and stopped loads took turns, 8 came with the scope running and 2 after `STOP`, of some 390 loads each:
  too few to say that it matters.
- 3060 bytes of the stack were never used.

### The two channels at the same time

Seen on a 2C72 with Hantek's design (2026-12-26), the test signal of 7.8125 MHz at both channels, 20 captures for each line, with the trigger on CH1 and on CH2 alike.
The firmware takes out half a period of the clock of the ADC, see "The clocks of the two halves" in `docs/fpga.md`:

| Clock of the ADC | CH2 later by the samples | CH2 later by the x origins |
| --- | --- | --- |
| 125 MHz | 3.7 and 3.8 ns | -0.3 and -0.2 ns |
| 100 MHz | 6.1 and 6.2 ns | 1.1 and 1.2 ns |
| 71.4 MHz | 8.3 ns | 1.3 ns |
| 38.5 MHz | 14.2 and 14.1 ns | 1.2 and 1.1 ns |

- On the screen at 20 ns/div the two traces lay on each other with the trigger on either channel, and X-Y was a line and no loop.
- The file of `tools/scpi.py --csv` had the channels 1.0 ns apart at 100 MHz.

The same with the open gateware of the release v20261226 loaded, `47 57 03 01`, and the firmware `3f0974c`:

| Clock of the ADC | CH2 later by the samples | CH2 later by the x origins |
| --- | --- | --- |
| 125 MHz | 4.5 and 4.6 ns | 0.5 and 0.6 ns |
| 100 MHz | 5.8 ns | 0.8 ns |
| 71.4 MHz | 8.6 ns | 1.6 ns |
| 38.5 MHz | 14.4 ns | 1.4 ns |

- The traces lay on each other and X-Y was a line, as with Hantek's design, and the channels were 1.0 ns apart in the file of `--csv` at 100 MHz.
- The UFM was the same before the load and after the measurement.

## The auto set

The auto set (`Auto`, `AUT`) was run with a PDM stream of 4 Mbit/s, 0 to 4.3 V, through a 10X probe on CH1, and with the test signal of 1 kHz on CH1, alone and with CH2 on and nothing there:
from 5 V/div and 1 us/div it set 500 mV/div, 500 us/div and the level half way up, and with both on CH1 was in the upper half and CH2 as it was.
With coupling GND it changed nothing and gave `100`.
Since the levels are looked for at 49.77 kS/s (`AUTO_LEVELS_CLOCK`), seen on a 2C72 with the test signal at about 0.2 V on CH1:
1 MHz found five times of five (50 mV/div, 500 ns/div), 1 kHz five of five (500 us/div), 100 kHz four of five (5 us/div);
and five of five each, at 50 mV/div with the level half way up, 50 kHz (5 us/div), 100 kHz (5 us/div) and 150 kHz (2 us/div).
On a 2D42 (2026-12-18) with its generator, a sine of 0.2 Vpp on CH2 and CH1 open, from 5 V/div and 1 us/div, five of five each:
1 kHz (100 mV/div, 500 us/div), 1 MHz (100 mV/div, 500 ns/div) and 10 MHz without the bandwidth limit (200 mV/div, 50 ns/div), the trigger on CH2, 2.6 s to 3.1 s each.
Seen to do badly:

- The test signal of 1 Hz: it set 20 mV/div and 20 ms/div.
  Its captures are 61 ms long, so it saw one level and its noise, and took the noise for the signal.
  A signal that slow should be told as none, or be looked for with slower captures.
- The test signal of 100 kHz and of 1 MHz, before the levels were looked for at 49.77 kS/s:
  it is in step with the sample clock, and at the 50 kS/s of 2 ms/div every sample was at the same place of its period, a flat line.
  Whether a signal was found then hung on single samples off that line, so it was found now and then, with V/div and the trigger level from the noise.
  A generator within a few Hz of a multiple of 50 kHz must have done the same: so on the virtual device, not seen on a device.
- A signal within a few Hz of a multiple of 49 766 Hz is the flat line now, and is not found: no round frequency is one, but a generator can be set to it.
  Seen on a 2C72 with the test signal at 49 766 Hz: `100` once of five, and four times V/div and a time base from the noise, 10 or 50 mV/div and 10 ns/div to 10 us/div.
  On the 2D42 with its generator at 49 766 Hz on CH2: of 0.2 Vpp `100` three times of five, once found (50 mV/div, 10 us/div) and once 20 mV/div and 1 us/div from the noise;
  of 2 Vpp `100` five times of five.
- Once in the fifteen runs of the 2C72 at 49.77 kS/s, the first capture after `CHAN1:SCAL 5` and `AUT` sent at once was at the top of the ADC from end to end, at 10 V/div:
  clipped at the coarsest V/div, the search took that as settled and ended with `100`.
  It looks like the input not settled after the change of V/div; not looked into.
- With the generator's output off and the cable still at CH1, on a 2D42 (2026-12-18), it once gave `No signal found` and once took the 30 to 60 mVpp of noise for a signal, at 10 mV/div and 200 ns/div.

With AC coupling, the test signal through a 10X probe was found at 1 kHz (500 mV/div, 500 us/div) and at 100 kHz (500 mV/div, 5 us/div), twice each, with the level at 0 V (2026-12-18, a 2C72).
With the test signal on CH2 and CH1 on and open, from 5 V/div and 1 us/div:
1 kHz, 100 kHz and 1 MHz found, CH2 at 1 V/div (2.1 Vpp at its input, where CH1 had 2.0 and got 500 mV/div), the trigger on CH2, CH1 as it was.
On a 2D42 (2026-12-18): a sine of 100 mVpp gave 20 mV/div and 500 us/div; with AC coupling and an offset of 1 V the coupling stayed AC, 200 mV/div.
With `AUT` over SCPI no message is shown: `100,"No signal found"` goes into the error queue.

The keys locked while it runs (`ui::locked`, 2026-12-23).
Seen on a 2C72 (`3ff0ade`), the test signal on CH1 through a 10X probe, three times:
`Channel`, `Menu`, `AWG` and `DMM`, sent with `SYST:KEY` 0.4 s after `Auto`, with `Searching for a signal...` on the screen, did nothing, then or after it.
The auto set found the signal each time, 1 kHz and 2 Vpp, and `Channel` and `DMM` worked after it.

## The messages and the battery icon

The messages in a box over the traces.
Seen on a device: `Searching for a signal...`, `No signal was found.` and that it is gone after 3 s, `The zero calibration is done.`.
Seen on a 2C72 (2026-12-18): a key takes a message away (`No signal was found.`, `Time`, which also did its own job), and `The zero calibration failed.` comes with `Short the inputs to ground first.`.
Seen on a 2D42 (2026-12-18): `The zero calibration is running.` while it runs.

The battery icon in the status bar.
Seen on a device: the outline with four segments at 4.15 V on external power, without a plus while PB7 was high (the battery was full), and with the plus, steady, once the battery was used a little and the charger connected again.

## The zero calibration

The zero calibration (`Zero calibration` in the settings list, `CAL:ZERO`):

- Without the stock self-calibration (`CaliResult`, 2026-12-18).
  Seen on a 2C72 (`c55e5aa`): the start message, both channels calibrated alone, the middles and the spans against `CaliResult`, and 0 V within 1.3 counts at positions from -4 to 4 divisions, see "How it is applied" in `docs/calibration.md`.
- Since the standard deviation in place of the span of a capture (`ZERO_NOISE`, `INTERLEAVE_AGREE`, issue 9, 2026-12-18).
  Seen on the 2C72 that failed with them before: CH1 alone, shorted with a clip lead held off the desk, passes (with the halves still measured at 250 MS/s);
  with the BNC shorted and 250 MS/s given the values of 200 MS/s, passes, the trace within a count of 0 V at the measured rates and within 2 at 250 MS/s;
  with clip leads so, passes too, the differences of the halves within 0.6 counts of those with the BNC shorted.
  Seen on the 2C72 (5d3a258+): the test signal at 1 kHz through a 10X probe ends with `102` and `There is noise or a signal at the inputs.`;
  at 1 MHz, which is a flat line at 1 ms/div, with `-340`.
  Not seen on a device: the rows `Failed: noisy input`, `Failed: not at 0 V` and `Done, halves failed`.
  On the virtual device only: a hum of 50 Hz ends with `101` and the message `The ADC halves were not calibrated.` Not seen:
  the 2D42 of issue 9, the message and the row `Done, halves failed` on a device.
  All of this until the change below, which took `101`, `102` and their messages out.
- A voltage at an input by coupling AC, in place of the middle held against the nominal one (`ZERO_DC` for `ZERO_FAR`, `Fpga::voltage`, 2026-12-19);
  a fast clock with no fit fails the run (`Fpga::fit_clocks`);
  after a failure the record is read from the flash again, no copy of it kept during the run;
  `CAL:ZERO:CLE` puts the row `Zero calibration` back to `Probes off, Enter`.
  Seen on a 2C72 on USB power, the inputs open: with an older build, over SCPI, the means with coupling AC 0.1 to 0.3 counts below those with coupling DC at 10 mV/div, each channel alone and both;
  `CAL:ZERO` passing in 68 s after a zero calibration and in 70 to 72 s after `CAL:ZERO:CLE`, 0 V within 0.25 counts at 10 mV/div afterwards, each channel alone and both;
  the row after `CAL:ZERO:CLE`;
  after a run that failed, all of `CAL:ZERO:*` as before it, and `SYST:STAC?` 2736 in place of 3272.
- The row `Zero calibration` says from the start what the saved record is, not only after a run (`Event::Fpga`, 2026-12-19).
  Seen on a 2C72 on USB power, after it was flashed and turned on, with a record of USB power (`CAL:ZERO:POW?` `EXT,EXT,NAN,NAN`): the row `Done on USB power`.
- With the inputs open, all or nothing (2026-12-18): `ZERO_NOISE` 4 counts in place of 16, the first failure ends the run and both channels keep everything they had, nothing saved;
  one capture for the halves of the ADC, whose `INTERLEAVE_AGREE` is now `CLOCK_AGREE` in `measure_clocks`, which fails the run, as samples that are not flat at a fast clock do (they gave no value for that clock before);
  `101` and `102` gone, every failure `-340`, the row `Failed`.
  Seen on a 2C72 on USB, inputs open: the run passes in 64 s, and no channel is refused by `ZERO_NOISE` or `CLOCK_AGREE` at any V/div or fast clock.
  The halves are within 0.2 counts of the run before.
  The mean at 10 mV/div is within 0.7 counts of 0 V at 1 ms/div and at 200 ns/div, each channel alone (interleaved) and both.
  A first build failed at coupling GND with the interleaved sampling, by the standard deviation of all samples, which the 8 counts between the halves make 4 (now that of each half, `raw_means`):
  `-340`, and all five `CAL:ZERO:*` queries the same afterwards.
  Seen on a 2D42 (2026-12-20, `c8c6c2e`) on the USB of a laptop, after the new layout of the flash, with no zero calibration (`CAL:ZERO:INT?` all `NAN`), inputs open:
  the run passes in 72 s and is saved, with no channel refused by `ZERO_NOISE` or `CLOCK_AGREE`;
  both channels calibrated alone and together, and the two halves of the ADC measured for both, odd less even 4.4, 3.2 and 3.2 counts for CH1 and 4.9, 3.3 and 3.3 for CH2 at 200, 142.9 and 76.9 MS/s, within 0.2 counts of the zero calibration before it did without `CaliResult`.
  Afterwards 0 V within 0.3 counts at every V/div with both channels on at 1 ms/div (up to 14 counts off before), and within 0.5 counts at 10 mV/div and 200 ns/div with each channel alone (interleaved).
  With a probe on CH1 shorted with its clip, which picks up 77 mV peak to peak of the bursts of the laptop at 10 mV/div and 200 ns/div, the run fails after 1 s with `zero of CH1: too noisy`:
  `-340`, the row `Failed`, and `CAL:ZERO:INT?` the same afterwards.
  On the same 2D42 (2026-12-20, `b4b0a70`), on the USB of the laptop, inputs open: `CAL:ZERO:CLE` and `CAL:ZERO` in turn, 10 runs; 9 passed, in 70 s to 72 s.
  The first, right after `CAL:ZERO:CLE`, failed after 64 s with `-340` and wrote nothing; the console was not read, so why is not known.
  Two runs after it with the console, one after `CAL:ZERO:CLE`, passed with no channel refused.
  The halves the same as with two captures (one capture since 2026-12-18):
  after the last run, CH1 and CH2 each alone at 10 mV/div and 200 ns/div, 12 captures of `WAV:RAW?` at each rate;
  the odd samples less the even ones were steady from capture to capture (standard deviation 0.05 to 0.18 counts at 200, 142.9 and 76.9 MS/s);
  their mean within 0.7 counts of what `CAL:ZERO:INT?` adds, -4.99, -3.40 and -3.47 for CH1 against 4.3, 3.4 and 3.4 added, and -5.14, -3.19 and -3.79 for CH2 against 4.9, 3.4 and 3.5.
  At 250 MS/s, which gets the values of 200 MS/s, the halves were -2.61 counts apart for CH1 and -1.82 for CH2 (standard deviation 0.24 and 0.28), 1.7 and 3.1 counts less than what is added;
  see "How it is applied" in `docs/calibration.md`.
- The correction of 0 V on external power ("On external power" in `docs/calibration.md`, `Fpga::power_shift`, 2026-12-18).
  Seen on a 2C72 with both channels: a run on USB, then on the battery with the default of -23, the shift measured by a run on the battery (-23, -24), and USB again;
  the trace stays at 0 V within a count, and the rows `Done: CH1, CH2, USB` and `Done: CH1, CH2`.
- The level with coupling GND by channel mode ("The level with coupling GND by channel mode" in `docs/calibration.md`, 2026-12-18).
  Seen on a 2C72: after a zero calibration with both channels on, the trace with coupling GND within half a count of 0 V at every V/div with both and with each alone.
- The correction of 0 V at the fast clocks of the FPGA ("At the fast clocks" in `docs/calibration.md`, `Fpga::measure_clocks`, `Fpga::clock_shift`, 2026-12-18).
  Seen on a 2C72 on the battery: a record of the build before gives no correction (`NAN`);
  after a zero calibration with both channels on, 0 V within 0.5 counts at 100 and 71.4 MHz in most cases, up to +1.0 at 38.5 MHz and -1.5 for CH2 at 125 MHz (see "At the fast clocks" in `docs/calibration.md`), where it was -3 counts;
  a calibration of CH1 alone after it;
  the record of 255 bytes the same after a restart;
  on USB power, with the calibration made on the battery and after one on USB.
  Open: CH2 stays 1.4 to 1.5 counts below 0 V at 125 MHz (no limit of the sample rate) after every calibration.
- The level with coupling GND at the fast clocks (`gnd_clock`, record version 4, 2026-12-18).
  Seen on a 2C72 on USB: a record of version 3 dropped (`CAL:ZERO:POW?` `EXT,NONE`), and after a zero calibration with both channels the trace with coupling GND within 0.5 counts of 0 V at every fast clock without the interleaved sampling, both channels and each alone (up to +1.8 counts before).
- The level with coupling GND with the interleaved sampling (`gnd_interleave`, 2026-12-18).
  Seen on a 2C72 on USB: CH1 alone with coupling GND within 0.53 counts of 0 V at 250 and 200 MS/s (+5.1 and +3.5 before), and the record of version 4 read back after a restart.
- That a channel that failed keeps what it had of the two halves of the ADC (`CAL:ZERO:INT?`), with a level at its input that is a little more than 15 counts from the middle at 10 mV/div, about 6 mV to 8 mV, or one that fails with both channels on only.
  The virtual device does not show it: its two halves are as far from the middle either way, and such a level was refused there before too.
  Seen on a 2C72 (2026-12-18, `5baed89`) with the test signal on CH1:
  the run failed at 10 mV/div, the two halves were not measured, `CAL:ZERO:INT?` was the same afterwards and the record in the flash too (`as saved before`).

Seen on a 2C72 (2026-12-18) with CH1 alone: with the test signal at the input it fails, `-340`, with `The zero calibration failed.` and `Short the inputs to ground first.` over the traces and `Failed: inputs open?` in the settings list.
It kept the corrections that it found at the V/div where the signal was small enough to pass for 0 V, and saved them, see `Fpga::calibrate_zero` in `docs/calibration.md`;
since then the channel keeps its corrections of before, and a run with the signal left the zero as it was at every V/div, 0.00 division from 100 mV/div to 10 V/div.
Started with `Enter` in the settings list while stopped, the probe shorted: the row said `Running`, then `Done`, and the scope stayed stopped.
With the test signal on CH2 alone the run failed too, and CH2's zero was the same afterwards at every V/div from 50 mV/div to 10 V/div.

Seen on a 2D42 (2026-12-18, `76d651c`) with both channels on, the inputs shorted by a red and a black lead clipped together on each BNC:
the zero of both channels was found at every V/div, alone and together, within 0.2 counts, and saved.
The two halves of the ADC were not: "interleave of CH1: 79..166, not flat" and of CH2 18..221 at 10 mV/div and 200 ns/div, more than the 40 counts of `INTERLEAVE_FLAT`.
So the run gave `-340` and `Short the inputs to ground first.`, with the inputs shorted.
Whether the leads catch that much or a 2D42 has more noise there is not known: not tried with a shorting cap.
`CAL:ZERO:INT?` was `NAN` before and after.
That was the zero calibration before it did without `CaliResult` (`INTERLEAVE_FLAT` is gone):
the one of now runs with the inputs open, and shorted clip leads that pick up that much fail it by `ZERO_NOISE`.
It was run on the 2D42 on 2026-12-20, see "With the inputs open, all or nothing" above.
- The keys locked while it runs (`ui::locked`) and the bar of its progress (`Event::Progress`), 2026-12-23.
  Seen on a 2C72 on USB power (`3ff0ade`), the inputs open: started from the settings list with `SYST:KEY`, the list closed, and `Channel`, `Menu`, `AWG` and `DMM` did nothing, during the run and after it.
  With the keys of the front panel there was no beep, and the power key turned the scope off during a run.
  The bar grew evenly, by 5 to 16 pixels of 168 every 4 s, and was gone at the end.
  `CAL:ZERO` passed in 69.4 s.
  The means at 10 mV/div in counts from 0 V, before it, with the zero calibration of an earlier build, and after it, without the interleaved sampling:
  - at 1 ms/div, CH1 alone 0.45 and 0.00, CH2 alone 1.12 and 0.18, with both on CH1 0.47 and 0.08, CH2 0.97 and 0.38;
  - at 200 ns/div, CH1 alone 0.47 and 0.18, CH2 alone -0.72 and -1.47, with both on CH1 0.22 and -0.87, CH2 -0.75 and -1.70.

  CH2 is low at 125 MHz as in the entry of `PLAN.md` from before the bar.
  No run of a build without the bar was made next to it.

- 24 runs with each design of the FPGA (2026-12-29, `v0.1.0-rc1`, the 2C72 on USB power, the inputs open), 18 of them after `CAL:ZERO:CLE`, with the console:
  - With the open gateware, `v20261227`, all 24 passed.
    The middle was the same from run to run within 0.8 counts at every V/div, channel mode and channel.
  - With Hantek's design 2 failed with `-340`, both after `CAL:ZERO:CLE`, and the run after each passed:
    at 5 V/div with both channels on, `zero of CH1: 6220 DAC moved it 2550 tenths of a count`, and at 50 mV/div with CH1 alone, `zero of CH1: 3072 DAC moved it 2400 tenths of a count`, where 1200 are expected.
  - 2 of 24 against none of 24 can be chance.

## USB and the remote control

The device says it is self-powered (`config.self_powered` in `src/usb.rs`, `bmAttributes` 0xc0 as in the stock application).
On Windows 11 the scope came up as "USB Composite Device", "This device cannot start (code 10)", on one USB 3.0 port and worked on another;
DFU mode worked on both (seen on a device, 2026-12-19).
A guess that it is the 500 mA of `bMaxPower`, which the stock bootloader (64 mA) and application (100 mA) do not ask for.
With the flag and `bcdUSB` 2.0 the port works on Windows 10 and on Linux (seen on a device, 2026-12-19).

With `bMaxPower` 100 mA, as the stock application, and `bcdDevice` 1.00 (`DEVICE_RELEASE`), on a 2C72 on Linux (2026-12-19):
`lsusb` shows bcdUSB 2.00, bcdDevice 1.00, bmAttributes 0xc0 (Self Powered) and MaxPower 100mA;
cdc_acm makes ttyACM0 and `*IDN?` answers over it.
On Windows 11 the code 10 stayed with these changes, on every port of that computer (seen on a device of somebody else, `792be11`, 2026-12-28):
the power was not the reason.
The scope was on a root port of an AMD USB 3.10 xHCI, and the problem status was `0xC0000001`.
An event trace of Windows (`logman` with the providers USBXHCI, UCX and USBHUB3) showed the request:
the descriptors, the strings and `SET_ADDRESS` passed, `bcdUSB` 2.00 and `bcdDevice` 1.00 among them, and `SET_CONFIGURATION(1)` ended with `USBD_STATUS_STALL_PID` (`0xC0000004`), three times of three, with a reset of the port after each.
That controller takes a frame for each stage of a control transfer:
every `GET_DESCRIPTOR` took 3 ms, and the STALL came at the first frame after the SETUP packet, 0.3 to 0.5 ms after the request was sent.
By then `status` in `src/usb_driver.rs` had put its empty packet at VALID and the other direction at STALL.
That scope has a processor of kind 3 (`Clone (no ID)` on its `Info` page), as the 2C72 that the driver was written with.
There, on Linux, the host asks at once and gets the packet that the peripheral sends by itself (`docs/clones.md`), so the packet of the driver was never the one that was fetched.
With the direction from the host left at NAK there (`status` and `data_out`), as the library of ST in the stock firmware leaves it, the scope started on that computer (seen on a device of somebody else, a build of `792be11` with the change, 2026-12-28).
That the processor answers with a STALL for both directions when one of them is at STALL is a guess that fits it; nothing else was changed.
The same build on a 2C72 of kind 3 on Linux with xHCI (2026-12-28): the kernel listed it without an error, cdc_acm made ttyACM0, and `*IDN?` answered over it.
On a processor from ST, the STM32 of a 2D42, with `bec7d58` on a Mac with Apple silicon and macOS 27 (2026-12-30), nothing failed and `SYST:ERR?` had no error after it:
- `SET_FEATURE` and `CLEAR_FEATURE` of the remote wakeup, which have no data and so end in `status`, 500 in turn, each read back with `GET_STATUS`;
- 400 changes of the speed of the port and 400 of DTR and RTS through the driver of macOS, with `*IDN?` answered after each, and 150 times the port opened and closed;
- 100 requests that the scope does not know, each refused, and the request after it answered;
- 11 resets of the port from the host, with `*IDN?` answered after each; the scope had a new address after the one where it was looked at;
- `CLEAR_FEATURE(ENDPOINT_HALT)` as a plain control transfer with the port open, 20 times to the endpoint each way, after an even and an odd number of packets in turn:
  the first `*IDN?` after it was answered each time.
  The toggle bits were not read;
- about 1600 blocks of 3072 bytes of a stopped capture, all the same, at 300 kB/s.

Whether macOS fetched the packet of the driver in the status stage or the one that the peripheral sends by itself was not looked at.

A key pressed by a finger in the remote mode: on a 2C72 (2026-12-18) with the port open, on the screen of the multimeter, `Menu` pressed twice did nothing, and the power key turned the device off, which saved its settings.
On a 2D42 (2026-12-18) with a program that does not set DTR, so that the scope does not know of it, the remote mode ended at the first key, `Menu`, which did nothing else;
the scope ran on.

The remote mode with a host that gives no power, the WiFi bridge hantek2xx2-wifi, on a 2C72 (2026-12-31).
Before, PC1 alone closed the port within 50 ms after it was opened, and the first key ended the remote mode.
With the frame number of USB (`usb_driver::frame`) the arrow keys did nothing after 53 s without a command, and the message stayed.
With hantek2xx2-gui capturing over the bridge the keys were locked, the mode ended by itself when the cable to the bridge was pulled, and after the cable was put back and the program connected again all worked as before.
With the cable to a computer pulled the mode ended too.
So the frame number stands still without a host on that scope.
With `port::resumed` (2026-12-31), on the 2C72 with a computer:
40 of 40 first commands right after the port was opened were answered, the remote mode stayed for 5 s without a command and ended when the port was closed.
A port that was closed with a reply unread and opened again at once gave the end of that reply, `:1`, before the next one in 3 of 10 runs, and in none of 30 with a pause of 0.1 s or 0.3 s between.
The suspend itself was not tried.

`TFOR`, `*OPC?` ended by a line, the model in `*IDN?` and `SYST:DMM:READ?` were run:
one capture without a trigger in the normal and in the single sweep, `0` from `*OPC?` 9 ms after a `STOP`, `2C72` with a serial number that ends in `-70`, and the reading of eight functions with nothing at the inputs;
`2D42` on a 2D42, and with its generator at the inputs of the multimeter readings without a prefix (`999,3,0,V,DC AUTO`), one held at 1 V while the output went to -1 V (`1000,3,0,V,DC AUTO HOLD`), the relative mode (`499,3,0,V,DC AUTO REL`) and `SYST:DMM:STAT?`.

`NAN` for each query of a line that is not executed (`Scpi::refuse`), on a 2C72 (2026-12-19):
a line of 158 bytes with `*IDN?` and `TIM:SCAL?` answered `NAN;NAN` and gave `-223`;
one with a byte `0xff` and three queries `NAN;NAN;NAN` and `-101`;
`SOUR:ARB:DATA #0;OUTP?` `NAN` and `-161`;
a long line without a query no reply and `-223`;
`OUTP?` before a block whose bytes stopped `NAN` after 2.0 s, and `-161`.
`*IDN?` answered after each.

What a program left of its line is not executed for the next one that opens the port (`Scpi::line` and `scpi::task`), on a 2D42 (2026-12-20, `b4b0a70`), on macOS:
after `*RST`, `TRIG:SWE NORM` and `TRIG:EDGE:LEV 1` with no signal, `SING;*WAI;CHAN1:SCAL 2;OUTP ON`, the port closed and opened anew;
`CHAN1:SCAL?` answered `5.0e-01` at once, `OUTP?` `0`, and no error.
`NONE`, then `SYST:KEY Time,10000`, closed and opened: `*IDN?` answered in 10 ms, `*ESR?` `0`, no error.

Frames and the remote mode (`WAV:FRAM?`, `WAV:SEQ?`, `WAV:SNAP`, `SYST:REM`) were run with a script, see "Frames" in `docs/scpi.md` for the rates.
A host that stops reading for 0.8 s in the middle of the first channel was tried on a 2C72, both channels at 100 us/div in the remote mode, by leaving about 3.5 KB of replies to `*IDN?` unread before `WAV:FRAM?`:
in 12 frames out of 12 the second channel came as zeros with `-230`, and the block could be parsed.
A stall before the frame gave a whole frame of a newer capture, and 200 frames before and after had none repeated and no error.
That was before both channels were read into RAM ahead of the block (`Scpi::frame`).
With that, on a 2C72 with a 10X probe on CH1 and CH2 open: 77 frames with the same stall all whole, without `-230`;
600 frames of `WAV:FRAM?` and `WAV:ENV? 500` with `SYST:KEY Up` and `Down` changing the time base between 100 and 200 us/div at random moments, the channels of every frame of one time base, no `NAN`, no error;
the rates of the table in "Frames" of `docs/scpi.md` (both channels at 200 ns/div with `SYST:REM ON`: 28.6).
Releasing the lease before the block was sent made that 14.8: the task then read captures while the block went out.

`DIAG:UFM?` on a 2C72 (2026-12-19), with `tools/scpi.py --ufm`:
768 bytes, the same as the hex dump (`ufm 000` to `ufm 2f0`) that the console printed at that start.
The serial number at 688, the three flags at 756 to 758 set, and `9c c6 00 20` twice at 760, as in "Reading the UFM" in `docs/calibration.md`.

`WAV:FRAM?` as OpenOSC Panel's `COMMANDS.md` of 2026-12-21 asks, on a 2C72 (2026-12-21, `5e9e86a` with the change), CH1 on a signal from 0 V to 1.96 V, with `WAV:STOP 16777216`, `WAV:POIN 1024` and `WAV:POIN:MODE PEAK`:

- At 1 ms/div the first line was `852,1,3072,1.0e-05,3072`, and 64 frames came in 3 s, none repeated.
- At 50 ms/div a reply of `NAN` after 0.90 s and a frame 0.66 s to 0.70 s after the next query, in turn, each frame with the next number.
- At 200 ms/div a `NAN` after 0.91 s, then the parts of one capture every 0.25 s under one number, with 760, 886, 1012 samples and so on, 126 or 128 more each, and one x origin, -1.264 s.
  With `WAV:STOP 600` the parts went on every 0.25 s with 600 points each and the samples in the first line from 1892 to 2522.
- `WAV:STAR 5000` was taken, and the reply was `NAN`.
- In roll mode at 200 ms/div the parts had one number, the x origin 0 and 106, 232, 358 and 486 samples.
  At 100 ms/div the record was full after 3 s, and each of the four frames after that had the next number and `3072,1.0e-03,3072`.
- In the normal sweep with the level above the signal (`TRIG:STAT?` `WAIT`), the capture that was held came once, then three replies of `NAN` after 0.90 s each.
  A `STOP` sent right behind a `WAV:FRAM?` was done 0.90 s after the query, and the stopped scope answered the held capture at once.
- `SYST:ERR?` had no error after all of it, and `SYST:STAC?` answered 2840.

OpenOSC Panel and zoyi_gui themselves were run with a 2C72 (written down on 2026-12-30), and both work with this firmware.
The captures, the spectrum and the multimeter were looked at in both.
The program zoyi_gui shows the spectrum that the scope sends (`WAV:SPEC?`); the panel makes its own of the samples of `WAV:FRAM?`.
The versions of the programs and of the firmware were not written down.

## The stack

The margin of the stack in `tools/size.sh` is from a run through the settings list, both channels with cursors and persistence, the X-Y mode, the roll, the auto set, the multimeter, the generator with `SYST:AWG:FORC ON` and 523 frames of the remote mode:
6028 bytes of 14764 were used at the most.
The zero calibration, run by itself, used 6204.
With the interrupts on while `to_trace` runs (2026-12-15, on a 2C72, b66b855) the zero calibration still took 6204, and the run through the screens after it 6500 of 13868, which is what the margin is made of now;
which step went deeper was not told apart then.
`tools/stack.py` does the run and prints the use after every step: run it after power-on.
On a 2C72 (2026-12-18, `7f9ec17`), after the start of a flash: 6580 bytes of 9940 at the most, the multimeter with its menu deepest.
On a 2C72 on USB power with the inputs open (2026-12-19, `cfdafe1`), after power-on:
6164 bytes of 9260 before the first step, 6372 after the first queries of `tools/stack.py`, and no step of it deeper;
in a second run without a power-on between, 6420 after the step of the spectrum, which is the most, with 2840 left.
The zero calibration at the end of that run gave `-340`; run by itself after it, it passed in 68 s and went no deeper.
On a 2C72 (2026-12-21, on `74c1059`), after the future of the SCPI task was made 584 bytes smaller, which leaves 9780 bytes for the stack:
6388 bytes after `tools/stack.py`, the multimeter with its menu deepest, and 6396 after the queries below.
`SYST:CAP?`, `WAV:MEAS?`, `MEAS:ITEM?`, `DISP:DATA?`, `WAV:ENV?` and `WAV:FRAM?`, also with `WAV:POIN 600`, answered as they should with the test signal.
In the remote mode at 200 us/div, 571 frames of one channel came at 47.5 a second and 339 of both at 28.2, all of the right length and none repeated.
On a 2C72 with the open gateware and the inputs open (2026-12-26, `8823c19`), after the start of a flash:
6200 bytes of 9700 before the first step of `tools/stack.py --zero`, 6420 after the multimeter with its menu and 6452 after the generator, which is the most, with 3248 left;
the frames and the zero calibration after it went no deeper.
The auto set found no signal, so the time base stayed at the 100 ms/div of the step of the roll, and 50 of the 300 frames were `NAN`:
a capture there can take longer than the 0.9 s that `WAV:FRAM?` waits.
At 500 us/div all of 300 came, and `tools/stack.py` sets that time base before its frames since then.
On a 2C72 with the open gateware (2026-12-28), after the start of a flash, with the settings list that keeps one page only, which leaves 9836 bytes:
6412 bytes before the first step of `tools/stack.py`, and no step of it deeper;
all of the 300 frames came.
After more keys in the settings list, pictures of the screen and changes of the channels, 6700 at the most, with 3136 left.
The save at power off cannot be seen with `SYST:STAC?`.

## The spectrum

The spectrum (`TIM:MODE FFT`, `F1` after `Time`).
Seen on a device (2026-12-16, a 2C72, CH1 with a 10X probe on a PDM signal of about 3 MHz):
it is drawn at 200 ns/div, 5 us/div, 50 us/div and 1 ms/div, with the peak and the status bar;
at the slow time bases the stream is folded into a flat floor, since the FPGA leaves samples out ("Register 0f and `c8 07`" in `docs/fpga.md`).
With the test signal of 1 kHz (10X probe, 500 mV/div, 1 ms/div; the capture had 0 V to 1.94 V and a duty cycle of 50.0 %, so -1.18 dBV for the fundamental of a perfect square wave):
the peak box said 1.002 kHz and -1.3 dBV, and the tops of the columns at 1, 3 and 5 kHz on the screen were at -1.6, -11.2 and -15.2 dBV, where a DFT of 1024 samples of the same capture in f64 on the computer gave -1.64, -11.27 and -15.47 dBV in the bins nearest to them:
within a pixel, 0.4 dB.
The stack: 6412 bytes at the most since power-on after a session of spectra at many time bases and `tools/stack.py`, which now has a step for the spectrum;
below the 6500 that `least` in `tools/size.sh` is made of.
The image that the gains of the two halves of the ADC make with the interleaved sampling, seen with the test signal at 7.3 MHz:
-40 dBc at 200 MS/s and 500 mV/div, -54 dBc at 1 V/div, -30.5 dBc at 250 MS/s ("7.
The interleaved samples do not match" in `docs/quirks.md`).
The cursors in the spectrum, with the test signal at 1 ms/div:
`F4` put cursor A on 1.002 kHz at -1.3 dBV, then on 2.960 kHz at -11.4 dBV and 4.960 kHz at -15.5 dBV, as the peak box and the columns had them before;
once on 800 Hz, an alias of the samples the FPGA leaves out, which comes and goes from one capture to the next.
`CURS:XA 3kHz` put A on 2.96 kHz, `CURS:YB -41.3` on -41.2 dBV, values off the screen gave -222, and the box had both differences.
The stack after that: 3800 bytes never used, 6308 used.
The logarithmic frequency scale (`DISP:FFT:FREQ LOG`), from bin 1 to half the sample rate:
at 1 ms/div from 97.7 Hz to 50 kHz with the lines of 100 Hz, 1 kHz and 10 kHz, at 200 ns/div from 195 kHz to 100 MHz;
`F4` found 1 kHz, 3.019 kHz at -11.2 dBV and 4.972 kHz at -15.4 dBV.
A spectrum took 13.2 to 13.7 ms on it and 12.6 to 13.2 ms on the linear scale.
The stack after that: 6572 bytes, which is the `least` of `tools/size.sh` now.
The scale was kept over a power off.
The window (`F3` after `Time`, `DISP:FFT:WIND`), with the test signal at 1 ms/div, where the fundamental is 0.24 of a bin from the middle of one:
`F4` put cursor A on 986 Hz at -2.0 dBV with the rectangular window, on 1.001 kHz at -1.1 dBV with Hann and on 1.014 kHz at -1.2 dBV with the flat top.
The FFT took 10.4 to 10.6 ms, 10.7 to 11.0 ms and 11.9 to 12.1 ms.
A change of the window while stopped drew the same capture anew with it, by the key and by `DISP:FFT:WIND`;
the window was kept over a power off;
6516 bytes of stack used after that.
The average of the spectra (`F4` after `Time`, `DISP:FFT:AVER`), with the test signal at 1 ms/div and the Hann window:
with 64 the noise floor was a smooth line in which the even harmonics showed, and `F4` of the cursors put A on 1.001 kHz at -1.1 dBV, as without it.
A change from 500 mV/div to 1 V/div started it again: the noise was rough at first and smooth after 4 s.
While stopped, 20 moves of the trigger drew the held capture anew without adding it: the trace was the same to the pixel.
`OFF`, `4`, `16` and `64` by the key and by SCPI, others -224, and the setting kept over a power off.
A spectrum took 13.4 to 13.6 ms in all, 0.5 ms more than without the average.
The stack: 6652 bytes, for which `least` in `tools/size.sh` is raised; `tools/stack.py` after a power on, 6392.
`F4` of the cursors after `CURS:XA 0`, on a stopped capture: before, 5 times in 12 on another peak than the highest (4.64 to 19.2 kHz), where a peak of the noise in column 1 was next to cursor A in column 0 and taken for the one it was on;
since `F4` goes on from a peak only where it put A itself, 12 times in 12 on 1 kHz.
Pressed again it went to 3, 5, 7, 9, 11 and 13 kHz, stopped and running, and after `Right` moved A it went to 1 kHz again.
Max hold (`F4` after `Time` after `64`, `DISP:FFT:AVER MAX`), with the test signal stepped from 1 kHz to 1.5, 2.3 and 3.7 kHz and the Hann window:
the four fundamentals stayed on the screen at the same level, that of one alone;
from 3.7 kHz to 1 kHz the held peak at 3.7 kHz stayed to the pixel;
at one frequency the peaks were those without it and the noise floor higher.
While stopped, 10 moves of the trigger drew the held capture anew without adding it, the same to the pixel.
A change of V/div started it again.
The label `Max hold` and the cycle of `F4`, `MAX` and `maximum` by SCPI, `0` and `5` -224, `MAX` kept over a power off.
6524 bytes of stack used.
The keys after `Channel` with the spectrum (2026-12-16), with the test signal of 1 kHz and a 10X probe:
the top of the grid was 10 dBV after the update from a build without it, and `Enter` put it at 30 dBV at 500 mV/div;
`Up` and `Down` moved it by 2, 1 and 1 dB at 10, 5 and 2 dB/div, the offset of the channel staying 0.
From 0.5 to 2 V/div the fundamental stayed at -1.3 to -1.7 dBV (`WAV:SPEC?`) and in its place on the screen;
at 0.2 V/div, 10 divisions of the signal, it was clipped: -6.9 dBV, and nothing on the screen said so.
Cursor A of the level at -10 dBV read -4 dBV at 2 dB/div and -20 dBV at 10 dB/div; `DISP:FFT:SCAL 7`, `DISP:FFT:REF 130` and `-161` were refused.
`F2` showed the spectrum of CH2, still in FFT, with the keys and the outline on CH2;
while stopped it turned CH1 on, the held capture of CH2 drawn with the new top of the grid until the run.
`-105dBV AC` in the status bar.
The top of the grid and dB/div kept over a power off; 4536 bytes of stack used after it.
The sign of a clipped spectrum (2026-12-16), with the test signal of 1 kHz and a 10X probe:
the field of CH1 said `Clipped DC` in red at 200 mV/div and 50 mV/div (cursor A on the fundamental at -12.7 dBV in place of -1.1 dBV), `0 dBV DC` at 500 mV/div and 1 V/div, the same on three screens taken one after the other;
it did not blink at the border.
`F2` (Source) to CH2, with nothing on it, while clipped: the sign went and CH2 showed `0 dBV DC`; `F2` back to CH1 brought it back.
The status bar with the spectrum (2026-12-16), with the test signal of 1 kHz on CH1:
the field of CH2 said `10 dB/div` in white, and `5 dB/div` after `DISP:FFT:SCAL 5`;
the field of the trigger `Normal` and `Single` after `TRIG:SWE`, in yellow;
after `Trig` the label of `F1` said `Level 940 mV`, and `1.14 V` after `Up` twice.
`F2` (Source) after `Channel` to CH2: the dB/div in the field of CH1, the field of the trigger in blue, and `Level 200 mV`.
Back in Y-T: `Off` for CH2, `/ 1.14 V` and `Source CH1` as before.
`Auto` with the spectrum (2026-12-16), with the test signal of 1 kHz and a 10X probe:
from 5 V/div and the top of the grid at -20 dBV, and from 50 mV/div and -40 dBV by the key, it set 500 mV/div and 10 dBV, which `Enter` sets too, and the spectrum stayed.
A capture of both channels held while stopped, then `TIM:MODE FFT`: an empty grid, and `WAV:SPEC?` answered `-230`, after `WAV:SNAP` too;
after `RUN` the spectrum of CH1.
The noise floor, CH2 with nothing on its input: -68.6 dBFS (a full-scale sine of 128 counts being 0) at 10 mV/div and -71.7 dBFS at 100 mV/div and 1 V/div with the Hann window, the median of the bins, 0.8 and 0.55 counts RMS of noise;
a DFT in f64 of the same samples gave the same to 0.1 dB, so the ADC's noise is above that of the FFT.
The scan at 100 ms/div (1 kSa/s), with the test signal of 100 Hz:
before the fix the screen was blank at the start of each scan, and with `DISP:FFT:AVER 64` the spectra of the parts were shown, not averaged, between the averaged ones.
After it the spectrum is shown and averaged once a capture, when 1140 to 1390 samples of it had come, and not again when it was complete:
`averaged` of `WAV:SPEC?` went up by 1 every 3 s;
nine pictures in a row were all averaged.
The level of the floor between the harmonics changed from capture to capture, from -44 to -62 dB below the peak, in the samples too:
the edges of the square wave fall on the samples in some places of a capture, 10 samples a period, and its harmonics fold back without an anti-aliasing filter.
4620 bytes of stack used after that.

- `WAV:SPEC?` (2026-12-16), seen on a 2C72 with the test signal of 1 kHz:
  the header (bin width 195.3 Hz at 200 kSa/s, peak 1001.8 Hz, 2 mV a count at 50 mV/div), a level the same as cursor A on the screen (-21.38 dBV against -21.4 dBV), `averaged` 1, counting up to 64, and `MAX`, `FLAT`, `-221` in Y-T, and 6 ms a reply;
  zoyi_gui shows it.

The fixes after the review of the spectrum, run on a 2C72 (2026-12-16, `9a8bbba`) with the test signal on CH1, over SCPI and with pictures of the screen:

- The other frequency scale while a single sweep waited for its trigger (1 Hz), both ways, and during a scan at 1 s/div to its end:
  the trace, the grid and the cursors had the same scale.
- Another probe attenuation while stopped: 1X for 10X took the trace, the cursors and `WAV:SPEC?` down by 20.00 dB;
  in Y-T `WAV:PRE?` and `MEAS:ITEM?` followed it.
- `STOP` in Y-T, then `TIM:MODE FFT`: `WAV:SPEC?` sent the spectrum, the cursor on the peak read 1.001 kHz, and `Clipped` was there at 200 mV/div.
- Max hold at 3.7 kHz, Y-T, 1 kHz, the spectrum: the bin of 3.7 kHz was at -55.6 dBV after -1.4.
  The average of 16 was the same after `STOP`, Y-T and back.
- 1 s/div with 658 to 708 samples of a scan in: dB/div and the top of the grid were changed and the spectrum stayed.
  In the remote mode `WAV:SPEC?` went on with the scan at 100 ms/div.
- 1 ms/div, `STOP`, 500 us/div: the cursors stayed at 1.002 and 2.960 kHz, Hz/div was `5 kHz`, dim, and after `RUN` all were of the new time base.
- `STOP` 0.12 s after another test signal, three times: the levels at the cursors were those of `WAV:SPEC?`.
- `F4` with a square wave of 10 kHz at 10 us/div went to the column of bin 1 on both scales, and with 200 Hz at 500 us/div to column 0.
- `SYST:STAC?` said 5912 after these runs, of 12276.

Another window during a scan before its samples are there, on a 2C72 (2026-12-18):
after 1 s/div to 2 s/div and `DISP:FFT:WIND RECT`, the spectrum of the capture of before was drawn with the new window and Hz/div gray, as after another time base while stopped, not the empty screen that was expected;
the new spectrum came when the samples were there.
On a 2D42 (2026-12-18) at 500 ms/div, the time base left as it was, the rectangular window during a scan left the screen empty until the scan was done.
The roll and the spectrum are two values of `TIM:MODE`: there is no roll with the spectrum.

## Reviews that are closed

### The second review of 2026-12-15

A review of `c3266a2`, read from the code.
The last three of its findings were done on 2026-12-23, none of them run on a device that day:
the device that the window of the flasher writes to, both channels of one capture in `tools/scpi.py --csv`, and the order of the writes before the DMA of the screen.
The last two were in the builds that ran on a 2C72 and a 2D42 on 2026-12-26 (`--csv` on the 2C72 only).

### The review of 2026-12-18

A review of `f35d225`: three findings, all of them there in the code.
Two were found by the second review of 2026-12-15 too: the rest of a line after another program opened the port, and the data toggle after `CLEAR_FEATURE(ENDPOINT_HALT)`.
All three are done; the toggle was seen on a 2C72 of kind 3, and `CLEAR_FEATURE` was tried on a processor from ST later (see "USB and the remote control").
The other two were run on the computer only, see "The flash and the saved records" there.

## Plans that were carried out

### A virtual device on the computer

Planned on 2026-12-16, to start on 2026-12-17.
The firmware running on the computer: the screen in a window, the keys from the keyboard, SCPI on a TCP port, and a model of the FPGA in place of the scope.
For trying the UI and SCPI without flashing, pictures for the README, and SCPI tests in CI.

Where the cut is: the SPI frames of the FPGA link, not the captures.
Most of `src/fpga.rs` is logic (`impl Fpga`: registers, start and status, roll, auto set, zero calibration, `to_trace`, `to_spectrum`), and a model below it runs all of that.
Only the frames and the pins are hardware.
The model is our reading of `docs/` and has its guesses (G in the tables): the virtual device shows that the firmware agrees with the model, not with a scope.

How the code is split, decided on 2026-12-17: one crate, two targets, and modules that are swapped.
The drivers are modules of their own, without the logic above them, and each has one of the same name and the same functions in `src/sim/`, taken by `target_os`.
No traits: a build has one screen and one link.
Everything else is built as it is.
The computer gets none of the code for PB4 (`ufm`), the flash writes (`flash::address`), PE1 and the panic and fault handlers.
The firmware must not grow: check `tools/size.sh` after each step.

On a device USB and the keys run above the main executor; on the computer everything is in one.
So the virtual device does not show a race between them, nor a stack that is too small.

Steps, each one commit, the firmware's steps tried on a device:

1. Done: the drivers by themselves (`link`, `leds`, `flash`, `adc`, `matrix`, `cs7721`, `port`), see "The drivers and the flash" above.
2. Done: the start of the firmware in `board.rs`, the build for the computer, SCPI on TCP, the models of the FPGA and the multimeter, the flash in a file, CI.
   "The virtual device" in `ARCHITECTURE.md`.
3. Done: the window (`src/sim/window.rs`).
4. Left, see `PLAN.md`: hantek2xx2-gui without its own simulation.

### Splitting `tools/test-sim.py` into separate tests

Planned on 2026-12-18, done on 2026-12-19.
Each test runs in a process of its own (`--child`), with its own virtual devices, each on a free port (`--listen 127.0.0.1:0`, the port read from `SCPI on`):
`calibrate` first, whose flash the others copy, then the others, `-j N` at a time;
test names choose some, `--list` prints them, and the log of a test is printed whole when it fails.
Parallel alone it took 142 s, not about 160 s: `calibrate` and then `zero_power`, each with a zero calibration of about a minute, were nearly all of it, waiting with the processor idle.
Most of that minute was the waits for the inputs to settle and for the start of a capture to be heard, which the model does not need:
the virtual device leaves them out with `--no-waits` (`fpga::model_wait`; the image is the same size).
With it the run takes 23 s with 12 processors, 36 s with 3.

### Reading the calibration record over SCPI

Planned on 2026-12-18, done on 2026-12-19.
The record that the start-up reads from the UFM was printed only on the console, before `SYST:LOG ON` can be sent.
`DIAG:UFM?` sends the copy in RAM (`fpga::CALIBRATION`) as a block, in every build, without reading the UFM again; `-230` if it was not read.
The virtual device answers with its made-up record, not with `-230` as planned.
`tools/scpi.py --ufm FILE` saves it.
Seen on a device, see "USB and the remote control" above.
