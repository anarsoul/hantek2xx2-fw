# Plan

What is to be done: before the first release, what the reviews found,
what is known and was put off, and what is planned. Take an entry out
when it is in the code, and put what of it was not tried on a device
into [UNTESTED.md](UNTESTED.md). What was run on a device and seen is in
[HISTORY.md](HISTORY.md).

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

## Known and not done

- The virtual device's signals run on the clock of the computer
  (`origin.elapsed()` in `src/sim/fpga.rs`), not on the captures: the
  test of the zero calibration with a hum of 50 Hz in
  `tools/test-sim.py` (`zero_noisy`) gave a different result from run
  to run, and since `ZERO_DC` took the place of `ZERO_FAR` the run
  mostly passed with it, so the hum was taken out of the test. To do:
  the time of the model from the captures and the time bases, so that
  a test gives the same result every time, then the hum back in the
  test, and whether the zero calibration should refuse it.

- The shift of 0 V at the fast clocks of the FPGA is not kept by
  supply: with a channel alone it was 0.5 to 0.9 counts larger on the
  battery than on USB, which the other supply keeps after one zero
  calibration ("At the fast clocks" in `docs/calibration.md`).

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
  since 2026-12-19 the image has room for more (up to `0x0807a000`).
- After the zero calibration, the trace at 10 mV/div is 1.2 to 1.5
  counts low at 125 MHz for CH2 and up to 1.4 counts high at 38.5 MHz,
  steadily; the cause is not known (see "At the fast clocks" in
  `docs/calibration.md`).
- The auto set does badly with a signal as slow as 1 Hz, with one within
  a few Hz of a multiple of 49 766 Hz, now and then with noise alone at
  an input, and once right after a change of V/div: what was seen is
  under "The auto set" in `HISTORY.md`.
- Put off for the multimeter: the strip chart of the last readings of
  `design/ui.md`; a manual range.
- Put off for the generator: digit entry for the frequency.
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
  9.6.2). Nothing else is wrong: the port works. `src/usb.rs` now
  sends 2.0 (`UsbVersion::Two`, as the stock application), which takes
  away the request for the BOS descriptor but not this one: embassy-usb
  0.6 has no 1.1, and the kernel still says it with 2.0 (seen on a
  device, 2026-12-19). The fix is a change of embassy-usb that stalls
  the request when the driver cannot do high speed. A stall of the
  request in `ControlPipe::setup` of `src/usb_driver.rs`, before the
  stack sees it, would do it here without that, and was put off: the
  message is harmless. Windows 10 takes the CDC ACM port with 2.0 (seen
  on a device).

## Planned

### The spectrum (FFT)


Planned on 2026-12-16. The spectrum of one channel is in the code, see
"The spectrum" in `HISTORY.md`. Later:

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
- How long a spectrum takes. Seen on a device: 20 ms in all at first,
  when the columns took divisions of 64 bits, which the processor does
  in software; with shifts in their place 12.2 to 12.9 ms, of which the
  FFT is 10.6 to 11.2 ms (at 200 ns/div and at 1 ms/div), against about
  6 ms by the disassembly. Ten a second are 12 % of the processor. To
  make it faster if needed: the largest value of a stage found in the
  butterflies of the stage before and not in a pass of its own, loads of
  the 24-bit values by halfword and byte, radix 4.

### A virtual device on the computer

In the code since 2026-12-17: how it was planned and what was done is in
`HISTORY.md`, and what was not tried of it in `UNTESTED.md`. Left:

- In hantek2xx2-gui, once the GUI was seen working with the virtual
  device: take out its own simulation, `hantek2xx2_sim`, `--virtual` and
  `hantek2xx2_lib/src/scpi/virtual_scope.rs`, and point its README to
  the virtual device here. A commit of that repository, not of this one.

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
  `ARCHITECTURE.md`, and an entry in `UNTESTED.md`.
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
module), and an entry in `UNTESTED.md`. The virtual device:
the command answers and does nothing, or an error; say which in
`SIMULATOR.md`.
