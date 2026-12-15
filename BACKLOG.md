# Backlog

What is in the code and was not run on a device, or not far enough to
say that it works, and what was put off. Take an entry out when it was
seen on a device, and write what was seen where it belongs in `docs/`.

## Not tried on a device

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

The auto set (`Auto`, `AUT`) was run with one signal only, a PDM
stream of 4 Mbit/s, 0 to 4.3 V, through a 10X probe on CH1. Not tried:

- Slow signals, the test signal of 1 kHz and that of 1 Hz, which is
  too slow: the time base is to stay. A small signal, AC coupling, a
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
- The sample rates of 2 us/div, 10 us/div to 200 us/div and 2 ms/div to
  50 ms/div: captures came, the rate was not measured.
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

- The change to the second page of a pair, when the first is full:
  after some 60 times off and on for the settings, 23 zero
  calibrations for the other.
- A page with something else in it, a record cut short, and a record
  of another version.
- The save by an empty battery.

The screen (`src/ui/`):

- The measurements with both channels on, of CH2, at other time bases
  than 1 ms/div, and of a signal that is not the test signal. The three
  sets were seen of CH1 alone with the test signal at 1 kHz.

- The settings list: that `Backlight` changes the brightness and that
  `Sound` silences the keys. The values were read back, the panel and
  the buzzer not looked at and listened to.

- Right after `*RST` with a channel turned on, one capture was drawn
  with CH1 two divisions lower than it is and no CH2; the next ones
  were right. Not looked into.

- How it looks to the eye: whether anything flickers, whether the dots
  of the grid can be seen and the two channels told apart. Only the
  memory of the panel was read, with `DISP:DATA?`.
- `DISP:DATA?` on a panel that is an ILI9341, and on a processor from
  ST.

Remote control (`docs/scpi.md`); only `*RST`, `SING`, `*OPC?` and a
capture of CH1 read with `tools/scpi.py --csv` were run on a device:

- A reply that comes whole, `WAV:DATA?` with its 3072 bytes most of
  all, on the other kind of processor than the one it was seen on (a
  clone with `usb_driver.rs`, or one from ST).
- Every setting set and read back, and seen on the screen:
  `tools/scpi.py` with each command of `docs/scpi.md`.
- `Fpga::apply`, which writes only what differs: that the scope goes on
  capturing after each kind of change, while running and after a change
  made while stopped.
- `WAV:PRE?` and `WAV:DATA?` in the scan, in the roll, with both
  channels on and with the interleaved sampling.
- `SYST:LOG ON`: console lines on the port, and off again.
- A program that does not set DTR, and one that opens the port while
  another's reply waits.
- That a program written for OpenOSC reads the preamble right: its form
  is that of a Rigol DS1000Z, a guess.

## Known and not done

- The frequency and the period are measured of the channel the trigger
  is on only, from the edges through the trigger level; there is no
  RMS, rise time or duty cycle, and no command of the remote control
  for any measurement.
- The settings are saved by the power key and by an empty battery
  only: not when the supply goes away, and not by a hold of 3 s with a
  main executor that hangs.
- The settings list has no row that puts the settings back to those of
  the start; `*RST` does it for those of the scope.

- A start that is not heard below 1 ms/div, where a capture is shorter
  than the 20 ms after which it is looked for: the capture of before is
  read once more.
- A write of a register other than `06` and `08` that is not heard is
  not found out, see "A write may not be heard either" in
  `docs/quirks.md`.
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
  - It sends what is not here: `*ESE` as a mark, `SYST:REM`,
    `CHAN<n>:FCNT?`, `ACQ:STAT?`, `ACQ:SETT?`, the multimeter.
  - It reads `WAV:PRE?` as the ten fields this firmware sends, in the
    same order (`src/io/scope.ts`).

  The way meant: more commands here first, then a change of the panel
  (a fork or a pull request) that knows these IDs and this `*IDN?`. Not
  the IDs and the name of OpenOSC in this firmware.
- Captures sent as fast as they are taken, for a program on the host
  that shows them as `hanteker_gui` does. Read from the code, nothing
  measured:
  - What to reach: the patched stock firmware sends 26 to 36 captures
    of 1200 bytes a second and 15 to 18 of 6000 bytes, in remote
    control, and 12 to 14 of 1200 bytes with its screen on
    (`firmware/README.md` in `hanteker`).
  - The acquisition is not what limits it: a capture is started again
    with register `17` alone, without the relay pulses, and a pass of
    `fpga::task` is the 5 ms of `POLL`, the read and the time of the
    samples. A guess of 40 to 60 captures a second at the fast time
    bases, of which the screen takes ten.
  - `WAV:PRE?` and `WAV:DATA?` are what limits it. Each goes through
    `fpga::COMMANDS`, which the task looks at once in a pass, and
    copies the 3072 samples anew; that is two round trips for a
    channel. The two channels are copied from the capture that is held
    when each is asked for, so with the scope running they are of two
    captures, and the preamble may be of a third. Nothing tells the
    host that a capture is a new one. The reply goes through the 256
    bytes of `usb::REPLIES` in packets of 63 bytes, filled by `scpi` in
    the main executor, which waits for the read of a capture and for
    the screen. A guess of 10 to 20 captures a second of one channel,
    half of that of two.

  The way meant:
  - One query for a frame, `WAV:FRAMe?` or the like, which OpenOSC does
    not have: a block with a short binary header (the number of the
    capture, the channels, the time base, V/div, the positions, where
    the trigger is, the state) and the samples of every channel that is
    on, of one capture.
  - It is answered when a capture comes that was not sent yet, or after
    a time given with it. No samples that are not asked for: a reply
    stays the answer to a query.
  - `fpga::task` copies the frame right after a good capture, if one is
    waited for and the buffer is free; `fpga::WAVEFORM` grows to the
    6144 bytes of two channels.
  - The USB task takes the buffer whole and sends its packets one after
    the other, from its own executor, so that the read of a capture and
    the screen do not hold them up.
  - `WAV:STAR` and `WAV:STOP` choose the part of the capture, as now.
  - Perhaps the traces drawn less often while frames are asked for.
  - On the host: `hanteker_lib` talks the vendor protocol of the stock
    firmware, so it needs a second way to a device, a serial port and
    SCPI, and another conversion of the samples, which come with the
    correction and 25 counts to a division. Not the vendor protocol in
    this firmware.

  To measure first, on a device: how many captures a second
  `fpga::task` takes, and how many bytes a second `usb_driver.rs` sends
  on a clone, where it never sent more than one capture at a time.
