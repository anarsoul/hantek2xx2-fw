# Plan

What is in the code and was not run on a device, or not far enough to
say that it works, and what was put off. Take an entry out when it was
seen on a device, and write what was seen where it belongs in `docs/`.

## Not tried on a device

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
device was off. Put off: the arbitrary waveforms, which the stock
firmware keeps in its own flash pages; digit entry for the frequency.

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
- The test signal of 100 kHz and of 1 MHz: `100`, no signal. It is in
  step with the sample clock, and at the 50 kS/s of the search every
  sample is at the same place of its period. Not so with a signal from
  elsewhere.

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

- Fewer segments. The steps of the segments are a guess.
- The red icon below 3.3 V, which needs a battery that is nearly
  empty.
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
6204, which is what the margin is made of. The save at power off
cannot be seen with `SYST:STAC?`.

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
the rates. Not tried:

- The keys in the remote mode with a finger: that they do nothing while
  a program has the port open, that the power key still turns the
  device off, and that a key ends the mode when nobody has the port
  open. `SYST:KEY` was seen to act, and the port being closed to end
  the mode.
- A key that changes a setting in the middle of a frame, which leaves
  zeros for the second channel and `-230`.
- A signal on CH2 in a frame; it had the noise of an open input.
- Frames for hours: the number of the capture going round, the stack.
  5.1 KB of the stack were never used after these runs, 5.5 KB at
  start.

## Before the first release

- USB IDs of our own in place of the test number `1209:0001`, which
  is not to be given out: a PID of pid.codes, asked for with a pull
  request to `pidcodes/pidcodes.github.com` (`org/<name>/index.md` and
  `1209/<PID>/index.md`; any free PID but `0xxx` and `1xxx`).
  `tools/scpi.py`, `tools/flash.sh` and the programs on the host find
  the scope by them.
- A flasher of our own for Linux, Windows and macOS, in place of
  dfu-util and of DfuSe Demo: a command line and a window (egui) on
  nusb, which writes the `.dfu` file to `0483:df11` and checks the
  addresses as `tools/mkdfu.py` does.
- Worth doing, not needed: the auto power off and the backlight timer
  of the stock firmware; an empty battery seen once, since 3.1 V is a
  guess (`docs/power.md`).

## Found in the review of 2026-12-15

Read from the code, none of it seen on a device. In the order to be done.

- A remote command can be lost and `scpi` wait for its answer for
  good. `auto_set` and `zero` in `fpga.rs` empty `fpga::COMMANDS` when
  they end, to drop the keys pressed meanwhile; a `Command::Remote`
  that came in then is dropped too, and `scpi::remote` waits for
  `fpga::ANSWER` without a time limit, which opening the port anew does
  not end. Likewise a `Suspend` of `dmm::task`: the multimeter is on
  the screen and the scope runs. It takes the keys (`Auto`, or `Zero
  calibration` in the settings list) while a program sends commands.
  To do: drop only the keys of the scope, and answer every
  `Command::Remote` (with `Refused::Conflict` if nothing else).
- A host that stops taking the replies stops `scpi`, and what was left
  goes to the next program. In the `send` part of `usb::task` the
  write of a packet of `REPLIES` or `LOG`, and of the replies before a
  block, has no time limit, only the packets of the block do. When a
  program closes the port in the middle of a reply (on Linux the IN
  endpoint is then not read), the task waits there; `reply_block`
  waits for `BLOCK_SENT`, which does not come, until a program opens the
  port, and then the old packet and the old block go to it, and `scpi`
  sends the rest of the old reply after them. To do: a time limit on
  every write of a packet, the block given up (`BLOCK_SENT` false) when
  the session changes or the task leaves for `wait_connection`, and
  `Block` not sent to another session. Mind the pointer in `Block`:
  `reply_block` is not to return, by a timeout of its own or by being
  dropped, while the task can still read the bytes.
- The two channels of one `WAV:FRAM?` can be of two captures.
  `Remote::Lease` ends by itself after `LEASE`, 500 ms; if the first
  channel takes longer to send (a slow host: each packet may take up to
  2 s), `fpga::task` reads the next capture into the same memory, and
  the second channel is of it. `frame` compares only the `Reduction` of
  the two, which is the same while nothing was set. To do: the number of
  the capture with the `Waveform`, compared for each channel, and the
  zeros and the error of the other case of `frame` when it differs.
- `dmm::ANSWER` is one for every command, of the keys as of `scpi`: a
  function set with the keys, which takes a second, wakes `scpi::meter`
  before its own command was done, and a query right after it reads
  the old state. To do: answer only the commands of `scpi`, as
  `fpga::Command::Remote` is.
- `*OPC?` is ended by a line only if that line was not read yet:
  `scpi::task` reads up to 64 bytes and executes the lines one after the
  other, and `Scpi::wait` looks only at `usb::RECEIVED`. A `STOP` that
  came in the same packet as `SING` and `*OPC?` is already out of the
  pipe and does not end the wait. To do: tell `wait` about the bytes that
  were read and not executed yet.
- The measurements on the screen leave out the correction of the
  interleaved samples (`Fpga::capture_to`: "What is added to every
  second sample ... is left out"), which the trace and `WAV:DATA?` have.
  Below 1 us/div with one channel the difference of the halves, a few
  counts, adds to Vpp and moves the minimum, the maximum and the mean.
  To do: add `Correction::interleave` in the closure `at` there; the
  zero calibration reads the samples by itself and is not changed by
  it.
- `to_trace` does all its work within `SCREEN.lock`, a critical section
  with every interrupt off: the power key, USB and the key scan wait for
  it. Not measured; the loops over 3072 samples of each channel make it
  likely about 1 ms. Every user of `SCREEN` (`fpga::task`, `ui`) is in
  the main executor, so a `ThreadModeRawMutex` would do, and leave the
  interrupts on.
- The power off for an empty battery is in `battery::task`, in the
  main executor: with that one hung, the battery is drained, and
  `EVENTS.send(Event::BatteryEmpty)` waits for room without a limit.
  To do: `try_send` or a time limit there, so that the notice on the
  screen is not needed for the power off; whether the check belongs to
  the executor of the power key is to be weighed against its ADC.
- `Lcd::blit` and `usb::reply_block` are safe functions whose bytes are
  read after they return (DMA) or through a raw pointer: right with the
  callers there are, not made so by their types. Worth doing together
  with the time limit of `reply_block` above.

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
