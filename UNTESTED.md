# Not tried on a device

What is in the code and was not run on a device, or not far enough to say that it works.
Add an entry when something is committed untried.
Take an entry out when it was seen on a device, and write what was seen in [HISTORY.md](HISTORY.md) and where it belongs in `docs/`.
What was seen already of the entries here is in `HISTORY.md`; what is to be done is in [PLAN.md](PLAN.md).

## The remote control for OpenOSC Panel

What `docs/scpi.md` has under "OpenOSC Panel" (2026-12-21), on the virtual device only, with `contract` of `tools/test-sim.py`:

- The x origin of 0 for a capture of the auto sweep that did not wait for a trigger, which goes by bit 0 of the status of the FPGA.
  In roll mode it was seen, see `HISTORY.md`.
- The `Amplitude` row of the screen on a D model, which has the peak-to-peak voltage as `SOUR:VOLT` has.
- The new fields of `SYST:CAP?` and `WAV:POIN` below 100.
- How many frames a second a program gets at 20 ms/div with the wait of 0.9 s.
- The panel itself with a D model; it was run with a 2C72, see `HISTORY.md`.
- What a review of these changes found (2026-12-21), with `contract` and `connections` of `tools/test-sim.py` for the first two and no test for the others:
  - `WAV:STAR` and `WAV:STOP` are all points again when a program opens the port.
  - In roll mode, the part that fills the capture has a new number if samples of the parts before are no longer in it.
  - `WAV:FRAM?` reads the channels anew when the second one is of another part of the capture than the first.
  - `WAV:SPEC?` after a `WAV:SNAP` that found no capture waits for a spectrum made after it.

## The remote control

The errors kept at `*RST`, the model with `SYST:AWG:FORC ON` on a D model, and `-241` for `SOUR:ARB:SAVE`, `LOAD` and `CLE` on a model without a generator (2026-12-26):
on the virtual device only, with `contract` and `arbitrary` of `tools/test-sim.py`.

## The flash and the saved records

The new layout of the flash (2026-12-19).
Not seen: what a processor of another make answers at `0x1ffff7e0` (below 512 KB nothing is saved), the erase of a page of the settings at the new addresses, and the four shapes of `Arb 1` to `Arb 4` on the output of a D model.

The slots of `ARB1` to `ARB4` (2026-12-19): `SOUR:ARB:SAVE`, `LOAD`, `CLE`, `CAT?` and `DATA? <slot>`, the tables in the pages at `0x0807a000`.
Seen on the computer only, with the tests of `src/record.rs` and `tools/test-sim.py`:
a saved table on the output of a D model, nor one after the scope was turned off.
The save and its read back were seen on a 2D42, see `HISTORY.md`.

The settings and the zero calibration in the flash (`src/storage.rs`):

- The way back to the first page of the pair of the settings, which is the first time a page is erased.
  The change to the second page was seen for both pairs, and the way back for the pair of the zero calibration, see `HISTORY.md`.
- A page with something else in it, a record cut short, and a record that is shorter or longer than that of the build:
  on the computer only, with the tests of `src/record.rs`.
- The save by an empty battery.


A save that is cut short twice in a row no longer loses the last good record of a pair of pages (2026-12-18, `record::place`):
when the newer page is full, the page erased is never that of the record that is read, and the newer page itself is erased and written again if it has no good record and the older one has.
Run on the computer only, with the tests of `src/record.rs` (`cut_short_twice_after_a_full_page`, `cut_short_twice_anywhere`, which fail with the rule before).
On a device it cannot be tried without cutting the power during a save;
what can be seen there is that the settings still go from page to page as before (`SYST:STOR?`, "This firmware" in `docs/storage.md`).

A page that a save cut short left without its signature, while it was erased or while the signature was written, no longer stops the saves of its pair (2026-12-18, `record::pages`):
it is `Page::Damaged` when the other page of the pair is in use, or when only its first word is written, and is erased when a record goes there.
`SYST:STOR?` shows it as `damaged`.
Run on the computer only: the tests of `src/record.rs` (`cut_short_twice_anywhere` now asks that the third save is made in every case, `damaged_or_foreign`, `first_signature_cut_short`) and the virtual device with such pages in the file of `--flash`.

The copy of the calibration of the factory (2026-12-19): the read of `0x08059800` and `0x0805c000` at start on a device whose UFM has no `CaliParam`, and the copy that it makes of them.
Seen on the computer only, with the tests of `src/calibration.rs` and `tools/test-sim.py` (`--stock-flash`):
the 2C72 that the rest was run on has both parts in the UFM and nothing at the two places.
Not on a scope either: a `CaliParam` as an older stock firmware wrote it, of which only the one of the 2D72 of `docs/calibration.md` was looked at;
a copy with other factors than those of the UFM;
the place of a part covered by the image (`storage:` on the console says it);
and a reading taken after `CAL:FACT:CLE` and before the next start, when no factor is used, also with a copy saved after it (`Calibration::retire`).

## The screen and the keys

The rows `Gain factors`, `Generator factors` and `Multimeter factors` of the page `Info` (2026-12-18), how many of the factors the UFM has:
seen on a 2C72 and a 2D42, see `HISTORY.md`.
Not seen: `Not read`.

The split of the drivers from what uses them (2026-12-17).
Not tried on a D model: the other keys by hand.

The text in DejaVu Sans (2026-12-17).
Not seen yet: "No FPGA"; the generator screen of a model without a generator (2C42 and 2C72), with its note; and how long the generator screen takes to draw.

Smooth text with the feature `dejavu` (2026-12-17): both fonts have two bits a pixel, made with full hinting, and are drawn in 4 colours from the background to that of the text (`shades` in `src/ui/text.rs`);
the strokes over a box are given the colour of the box.
"*", "K" and "k" of the large font and "w" and "y" of the small one are a pixel wider than before.
Seen on the virtual device: the scope, the settings, the generator and the multimeter.
Not seen on a device: how the two colours between look on the panel, and whether a redraw of all strips still takes 14 ms.

The screen (`src/ui/`): not tried, `DISP:DATA?` on a panel that is an ILI9341.

The start without the print of the calibration record on the console, and the backlight that comes on when the first screen is drawn (2026-12-27).
Seen on a 2C72 and a 2D42, see `HISTORY.md`.
Not measured: when the backlight comes on, which the firmware does not print.

The backlight timer and the auto power off (2026-12-28): seen on a 2D42, see `HISTORY.md`.
Not seen on a device: a key that ends the dimming in the remote mode;
and a time of the auto power off that is set over SCPI long after the last key, which is not over at once (`Idle::set_limits`):
it needs the battery, so on the virtual device only.

The messages in a box over the traces.
Not tried: `The battery is empty.` for 3 s before the device turns off, with the settings list open too, which it closes.
It needs a battery that is empty.

## The flasher

The flasher (`flasher/`, `hantek-flash` and `hantek-flash-gui`).
Not tried:

- The refusal of `leave` with no firmware.
  (`restore` with `--calibration` was taken out with the layout of 2026-12-19.)
- The window with two devices in DFU mode (2026-12-23): the question before a write names the one that was chosen, and with that one unplugged its button is off and nothing is written to the other.
  Only the test of `gone` in `flasher/gui/src/app.rs` was run.
- The box in the window's question before a write that erases the settings, as `flash --erase-settings` does.
- The build for macOS on Intel.
- The window on Windows with Direct3D 12, and the software adapter.

## The multimeter

The commands for zoyi_gui (`*ESE`, `SYST:CAP?`, `SYST:DMM:RES?`, `SYST:DMM:STAT?`).
Not tried: a change of the range in the statistics (tried on the computer only), a frame without a number (14), and a D model.
The program zoyi_gui itself was run with a 2C72, see `HISTORY.md`.

The multimeter (`src/dmm.rs`).
Not tried: a current at the `A` input, an AC current, and more than 0.25 mA at the `mA` input;
the input path of DC V that is set before A and mA when the multimeter is entered (`Function::entry_steps`), with a current in A or AC, or with a current after DC mV;
whether frames come without the pulse of bit 7 of register A;
PB15 low while the multimeter is off, in PWM mode 2 (`src/cs7721.rs`):
that the transformer beside `COMM_GND` stays cold after the multimeter was left, and a voltage compared with another multimeter with the wave high for 54 % of the period and not 46 %;
a chip that stops sending, which is started anew;
a current with a factor other than 1, which is drawn from its number and not from the segments of the frame.

The Ω on the screen of the multimeter (`src/ui/meter.rs`), a row lower than it was at first.
Not seen: the µ there.

The window in which a function of the multimeter is chosen (`src/ui/functions.rs`).
Not seen: a message over it.
Which input each function is measured at (V/Ohm, mA, A, the rows of the window) is a guess from the front panel, not seen.

A message over the multimeter (`Meter::set_message`), which `The battery is empty.` is for the 3 s before the device turns off: not run.
It needs a battery that is empty.

The relative mode of the multimeter (`F3`, `SYST:DMM:REL`).
Seen then: the digits stayed as they were when the relative mode came on with the same frame;
the screen is told of every change of the reading since, which was not run.
Not tried: `F3` right after a function was set does nothing while there is no reading, which is not told on the screen.

## USB and the remote control

The strings of the USB device descriptor (`usb::identify`): not tried are a host with Windows, a scope without a serial number, and an FPGA that does not answer, where USB is to come up after 5 s without the serial number.

That the device says it is self-powered (`config.self_powered` in `src/usb.rs`) and asks for 100 mA (`config.max_power`, 500 mA before), with a new `bcdDevice` (`DEVICE_RELEASE`), after the scope did not start on one USB 3.0 port of Windows 11.
It still did not start there (`HISTORY.md`); not tried: whether Windows starts it on a port of a hub without its own power supply.

The direction from the host of endpoint 0 at NAK during the status stage of a request without data to the host (`status` and `data_out` in `src/usb_driver.rs`), which let a scope start on Windows 11 with an xHCI of AMD (`HISTORY.md`).
The scope of that report has a processor of kind 3.
A processor from ST works with it on a Mac (`HISTORY.md`).
Not tried: a processor from ST on a host that asks for the packet of the status stage as late as that xHCI, a host with EHCI, and Windows 10.

Remote control (`docs/scpi.md`).
What was run on a device is at the top of that file.
Not tried:

- A reply that comes whole, a frame with its 6144 bytes most of all, on a clone with `usb_driver.rs` other than the one it was seen on.
  On the STM32 of a 2D42: two hours of frames, all whole, see `docs/scpi.md`.
- That what was set is seen on the screen: the values were read back, and the screen looked at for a few only.
- The data toggle after `CLEAR_FEATURE(ENDPOINT_HALT)` and after a `SET_CONFIGURATION` that no bus reset came before (2026-12-18, `data0` in `src/usb_driver.rs`), which the USB specification (9.4.5) has at DATA0.
  Seen for `CLEAR_FEATURE` on a 2C72 of kind 3, see "Seen on a device" in `docs/clones.md`, and on the STM32 of a 2D42, where no reply was lost after it (`HISTORY.md`).
  Not tried: the `SET_CONFIGURATION` without a bus reset.
  The virtual device cannot stand in for it.
- That a program written for OpenOSC reads the preamble and a frame right: the forms are from its documents, not from a run against it.

The model and the serial number in `*IDN?`.
Not tried: a device without a serial number.

Frames and the remote mode (`WAV:FRAM?`, `WAV:SEQ?`, `WAV:SNAP`, `SYST:REM`).
Not tried:

- The end of the port by the frame number of USB (`usb_driver::frame`, 2026-12-31) on a processor from ST, and with a host that suspends the bus and resumes it, after which the port is open again and the first command is answered (`port::resumed`).
  Seen on a 2C72 with the WiFi bridge and with a computer, see `HISTORY.md`.
- Whether a key ever came between the reads of the two channels of a frame in the runs of `HISTORY.md`, so that the next capture was read (`FRAME_TRIES`):
  nothing tells it from the host.
- A packet that the host never takes: `put` in `src/usb.rs` gives up the write after `REPLY_PATIENCE`, but the packet that was put into the endpoint before stays VALID, and every packet after it waits for it.
  Seen when IN stopped for good (the hang of the SCPI task, see "Seen on a device" in `docs/clones.md`, since fixed).
  Putting the endpoint to NAK when a packet is given up would let the next ones through; not done, nothing makes it happen now.
- A read of the roll or of a slow acquisition that is dropped (`capture_to` gives `None`) leaves no capture held, since `samples` were written over;
  before, the one of before stayed held over them.
- The number of the capture going round, after 2^32 captures; two hours of frames on a 2D42 are in `docs/scpi.md`.
- The stack before a release, with the signal at the input changed meanwhile:
  on a 2C72 (2026-12-17) the stack in use went from 6588 to 6796 bytes with the scope running, no key and no command, while the probe was moved from a short to the test signal, and what used them is not known (`least` in `tools/size.sh`).

## The scope

The vertical position of a channel (`Up` and `Down` after `Channel`, `CHAN<n>:OFFS`):

- A device without `bias_up` and `bias_dn`: `OFFSET_SPAN` is from one 2C72, and its second half a guess.
  The record's own are no better, see "What `bias_up` and `bias_dn` are worth" in `docs/calibration.md`.

The X-Y mode (`Mode` on `F1` after `Time`, `TIM:MODE XY`).
Not tried: a figure of two sine waves.

The auto set (`Auto`, `AUT`).
Not tried: a signal on both channels.

Time base and trigger:

- The check of `bak` at the slow time bases (`Fpga::wrong_post`):
  a capture whose end is not `bak` after its trigger is dropped and `pre` and `bak` are written again.
  Move the trigger left and right a few times at 200 ms/div;
  the console says `written again` when it acts, and the capture after that has to have its edge at the mark.
  On a 2C72 (2026-12-18) 16 moves in the normal sweep at 200 ms/div, the test signal at 1 Hz, gave no `written again`: it did not act.
- The second start, 20 ms after one that came after other writes: that it is heard is a guess.

The measurements (`src/measure.rs`).
The 280 ns to 350 ns of the edges of the test signal of a 2C72 at 5 us/div and faster were not checked against anything else.

The setting `Open gateware`, which was seen on one 2C72 on USB power, and on one 2D42 on USB power and on the battery.
Not tried on a scope:

- `79` at start with the setting off, when the open gateware still runs after a reset of the processor alone.
  Turning the scope off does not lead there: the FPGA loses its supply.
- A load at start that fails: the message.
  The way back to Hantek's design was seen with `DIAG:FPGA:LOAD`.
- The third load when the gateware was taken and does not run (`TRIES` in `src/gateware.rs`); the second was seen.

What was not tried of the scope with `gateware/third.v` of hantek2xx2-gw in place of Hantek's design, see "Loading the SRAM" in `docs/fpga.md`:
the zero calibration on the battery, another scope than one 2C72 and one 2D42, and more than an hour or two of use.
With the build that has the wave table, `47 57 03 01`, not tried either:

- The wait of 20 ms for its version (`VERSION_POLLS` in `src/gateware.rs`) in many loads:
  the 626 in a row were with a build that waited 5 ms, and with the longer wait there were a few starts only.
- The generator on another scope than one 2D42, a 2D72 above all: [docs/generator-test.md](docs/generator-test.md).

## The battery and the power off

The battery icon in the status bar.
Not seen:

- Fewer segments, at the steps of 3.45, 3.52, 3.61 and 3.82 V taken from one discharge on kind 3 (`docs/power.md`).
- The red icon below 3.42 V, which needs a battery that is nearly empty.
- The icon on processors other than kind 3, which has steps of its own: 3.4, 3.6, 3.75 and 3.9 V, red below 3.3 V (`STOCK_STEPS`).
  Their reading is the stock one and was not compared with a multimeter:
  "Measuring the battery of another device" in `docs/power.md` says how to take the numbers for them.
- The corrected reading of kind 3 (`battery_mv`): the line is from the points of one device.
  Seen on that device with the scope running: within 0.01 V of a multimeter from 4.10 V down to 3.36 V, and the power off at 3.3 V;
  with the multimeter on the screen 0.08 V high at six voltages (`docs/power.md`).
  Not seen: the 0.08 V taken off with the multimeter (`METER_LESS_DROP_MV`), the power off at 3.35 V, and the scope stopped by `Run/Stop` or the generator's screen, taken as the scope running and not measured.
- The first reading after a start dropped, and a reading the screen did not take sent again.
- Without a battery the charger's status toggles, so the plus is expected to blink then.

From the review of 2026-12-15, built and not run:

- `console::flush` giving up after about 250 ms: what was printed before the power off still comes out whole on the console.

## The zero calibration

The zero calibration (`Zero calibration` in the settings list, `CAL:ZERO`):

- Since it does without the stock self-calibration (`CaliResult`, 2026-12-18), on the virtual device only:
  the coarse steps of four divisions while the mean is out of the ADC's range;
  and the checks `SPAN_FAR` and `ZERO_LEFT`, which refuse an input that is not at 0 V.
- A voltage at an input by coupling AC, in place of the middle held against the nominal one (`ZERO_DC` for `ZERO_FAR`, `Fpga::voltage`, 2026-12-19) and what came with it.
  Not seen: 20 mV DC at an input (`-340`; on the virtual device only), the battery.
- The bar of its progress (`Event::Progress`, 2026-12-23): seen on a 2C72, see `HISTORY.md`.
  Not seen: whether the drawing moves what a run finds by less than about a count, by runs of a build with it and of `83ea4e8`, without it, in turn.
- The row `Zero calibration` of the settings list from the start (`Event::Fpga`, 2026-12-19): `Done` for a record of the battery, on the virtual device only.
- The correction of 0 V on external power ("On external power" in `docs/calibration.md`, `Fpga::power_shift`, 2026-12-18).
  Not seen: a run during which the cable is put in or pulled out (`-340`, the zero kept), the means on the battery better than the console's whole counts, other devices than a 2C72 and a 2D42, for which -23 is not known to be right.
- The level with coupling GND by channel mode ("The level with coupling GND by channel mode" in `docs/calibration.md`, 2026-12-18).
  Not seen: a record of the build before.
- The correction of 0 V at the fast clocks of the FPGA ("At the fast clocks" in `docs/calibration.md`, `Fpga::measure_clocks`, `Fpga::clock_shift`, 2026-12-18).
  Not seen: a noisy input at a fast clock alone (the run fails), other devices.
- The level with coupling GND with the interleaved sampling (`gnd_interleave`, 2026-12-18).
  Not seen on a device: a level with coupling GND far from -116 measured again (`GND_FAR`, once seen at 0 for CH1 alone).

## The virtual device

The virtual device ("The virtual device" in `ARCHITECTURE.md`).
Not in it: a frame the FPGA does not hear (1 in 214), an FPGA that does not answer.

The window of the virtual device (`src/sim/window.rs`).
Tried under X11 only, not under Wayland, Windows or macOS.
The same goes for the folders of the saved settings on Windows and macOS (`src/sim/files.rs`), which are from the documentation of these systems.
The CI builds the program for all of them and runs the tests and `tools/test-sim.py`, but opens no window; `Hantek Virtual Scope.app` was not opened either.
