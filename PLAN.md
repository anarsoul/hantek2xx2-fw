# Plan

What is to be done: before the first release, what is known and was put off, and what is planned.
Take an entry out when it is in the code, and put what of it was not tried on a device into [UNTESTED.md](UNTESTED.md).
What was run on a device and seen is in [HISTORY.md](HISTORY.md).

## Before the first release

- Worth doing, not needed: an empty battery seen once at the stock threshold of 3.1 V (`docs/power.md`);
  kind 3 turned off at 3.3 V on the corrected reading, seen;
  now 3.35 V, not seen.

## Known and not done

- USB IDs of our own in place of the test number `1209:0001`, which pid.codes does not mean for devices that are given away:
  a PID of pid.codes, asked for with https://github.com/pidcodes/pidcodes.github.com/pull/1471 (2026-12-23, waits to be merged).
  The first release does not wait for it and goes out with the test number (decided on 2026-12-29).
  To do once it is merged: the new number in the firmware and in what finds the scope by it, `tools/scpi.py` and the programs on the host.
- The power off for an empty battery is in `battery::task`, in the main executor:
  with that one hung, the battery is drained (found in the review of 2026-12-15, read from the code).
  It no longer waits for the screen to take the notice, and `console::flush` gives up after about 250 ms.
  Not moved to the executor of the power key (decided on 2026-12-19): the ADC would have to go there too.
- The virtual device's signals run on the clock of the computer (`origin.elapsed()` in `src/sim/fpga.rs`), not on the captures:
  the test of the zero calibration with a hum of 50 Hz in `tools/test-sim.py` (`zero_noisy`) gave a different result from run to run, and since `ZERO_DC` took the place of `ZERO_FAR` the run mostly passed with it, so the hum was taken out of the test.
  To do: the time of the model from the captures and the time bases, so that a test gives the same result every time, then the hum back in the test, and whether the zero calibration should refuse it.

- The shift of 0 V at the fast clocks of the FPGA is not kept by supply:
  with a channel alone it was 0.5 to 0.9 counts larger on the battery than on USB, which the other supply keeps after one zero calibration ("At the fast clocks" in `docs/calibration.md`).

- The zero calibration fails now and then with nothing connected (2026-12-19, the 2C72 on USB power, the inputs open):
  5 of 34 runs, most of them after `CAL:ZERO:CLE`, with builds that differed in what they print after a failure only.
  A run after one that failed passed each time.
  What the console had of four of them, each at the first captures of a V/div, which come after those at the fast clocks of the V/div before:
  - Both channels, 100 mV/div, CH1: `6220 DAC moved it 2550 tenths of a count`, the trace at the top with the position 60 and at the bottom with -60.
  - CH1 alone, 10 V/div: the middle two spans below the nominal one after the eight passes, 23807, and every sample 0 there, also 500 ms later and after `set_up` once more (`12440 DAC moved it 0 tenths`).
    Right after the run, with the settings of before, the trace was as it should be.
  - CH1 alone, 50 mV/div: `too noisy` at the first capture.
  - Both channels, 50 mV/div, CH1: `1270 tenths of a count left`, every sample 255 in the last capture, after the middle and the span were found.
    The cause is not known.
    Not the time after a relay or an offset: 50 mV to 100 mV/div and 5 V to 10 V/div move no relay, and 500 ms more changed nothing.
    A capture that is all 255 is read again four times (`Fpga::samples`) and one that is all 0 is kept, and the zero calibration takes either for a trace out of the ADC's range and moves the middle by a span (`Fpga::move_middle`):
    so one capture that is not of the input fails a run, and whether these were of the input is not known.
    Whether it failed so before 2026-12-19 is not known either: `daa7de6` was seen passing, how many times was not counted.
    Seen again on 2026-12-29 with Hantek's design, 2 of 24 runs, and in none of 24 with the open gateware ("The zero calibration" in `HISTORY.md`):
    too few to say that the open gateware does not have it.
    In both the trace moved at least twice as far as the offset DAC should move it, as if the gain of a finer V/div were still on.
    That is a guess.
    Not to be looked for in Hantek's design any more (decided on 2026-12-29), since the open gateware is to take its place, see "Planned".
    What would find it: a build that prints, after a failure, the means over the whole range of the offset DAC, the two halves of the samples, the status and the first bytes, and the captures after it.
    One was made, and the failure it caught was in a branch it did not print in; since 2026-12-19 the image has room for more (up to `0x08079000`).
- The trace can still be off with a slow signal that is about a division high, as a sine:
  the trigger then comes 10 counts after the level (`TRIGGER_HYSTERESIS`), and the firmware finds the crossing of the level only up to 300 ns (`EDGE_LATE`) or 16 samples (`EDGE_WINDOW`) before that.
  With the slope `Either` and a signal whose half period is not much longer than 16 samples, the edge of the other slope after the trigger can be the nearer one, and is taken then.
  Both read from the code, not seen.
  To try: smaller distances of the two thresholds from the level, or the low threshold as in "What the configuration of the FPGA showed" below.
- After the zero calibration, the trace at 10 mV/div is 1.2 to 1.5 counts low at 125 MHz for CH2 and up to 1.4 counts high at 38.5 MHz, steadily;
  the cause is not known (see "At the fast clocks" in `docs/calibration.md`).
- The auto set does badly with a signal as slow as 1 Hz, with one within a few Hz of a multiple of 49 766 Hz, now and then with noise alone at an input, and once right after a change of V/div:
  what was seen is under "The auto set" in `HISTORY.md`.
- Put off for the multimeter: the strip chart of the last readings of `design/ui.md`; a manual range.
- Put off for the generator: digit entry for the frequency.
- Not to be done, since it costs too much for what it gives (decided on 2026-12-15):
  captures that are aligned, with the trigger at the same point of every one, as a program for OpenOSC may expect.
  Here the trigger is at the same point within a few samples, and the x origin of the preamble tells where.
  With both channels on a capture fills the memory of the FPGA, so there are no spare samples to shift it by:
  every capture would lose points at its ends, for all programs, and hantek2xx2-gui takes one of less than 3072 points for one that is not complete.
  A program can do it for nothing with the x origin; zoyi_gui, which clears its persistence when the x origin changes, has to.
  The place between two samples where the signal crossed the level (`WAV:TOFF?` was the idea) is not told for the same reason:
  a program finds it in the samples, as zoyi_gui does.
- When a cursor is on the line of 1 kHz of the logarithmic spectrum, its letter is drawn over the "1" of the label "1 kHz" (seen on a 2C72, 2026-12-18).
- A capture that is read while the scope runs and is not good (`dropped`) leaves none to read.
  A `STOP` right after it has `WAV:FRAM?` answer `NAN` until the next run.
- What zoyi_gui still needs to know of this firmware, seen with its code for it turned off (2026-12-15, on a 2C72 and with hantek2xx2_sim):
  it connects, and draws both channels, the overview and a stopped capture as it should.
  With the trigger away from the middle a part of the screen is empty, since it looks for the trigger at `TRIG:POS` percent of the capture (`TRIGREC=FIXED` tells otherwise).
  At 100 ms/div the parts of a capture are drawn from where the whole one would begin, and `WAV:STAR` is beyond the first of them.
  After `TIM:SCAL` and `SING` in one go it kept the old time base on the screen.
- The measurements take the least and the greatest sample for the levels of the signal:
  there is no top and base of a histogram, so an overshoot or a spike makes the rise time shorter and moves the middle the edges are counted at.
  The RMS and the mean are of the whole capture, not of whole periods.
  No frequency counter.
- `SING` and `*OPC?` at 100 ms/div with the test signal of 1 Hz did not come back within 60 s, twice in some 250 runs; 4 s is usual.
  Not caught: 240 runs after that, with the console on and without, all ended.
  A line ends `*OPC?` now; `*OPC` and `*WAI` still have no way out but the port being opened anew.
- What the session of the desktop program asked for and is not done (`comments.md` and `responses.md` of 2026-12-14, not in the repository):
  a counter of the settings changed with the keys.
- The settings are saved by the power key and by an empty battery only: not when the supply goes away, and not by a hold of 3 s with a main executor that hangs.
- A start that is not heard, without other writes before it, below 1 ms/div, where a capture is shorter than the 20 ms after which it is looked for:
  the capture of before would be read once more.
  Not seen.
  After other writes the status is not believed until the start was written again, since a single sweep started while stopped gave the capture of before at 200 us/div;
  72 such sweeps were right after that.
- The line of the console once a second still has `first edge` and `even less odd`, which were for finding out the interleaved sampling.
- Try OpenOSC Panel (https://fyfar.github.io/openosc-panel/) with a scope, see "The remote control for OpenOSC Panel" in `UNTESTED.md`.
  Since its version 0.55.2 (`Fyfar/openosc-panel`, pull request 113, 2026-12-22) it works with a device that answers as its `COMMANDS.md` asks, as this firmware does, see "OpenOSC Panel" in `docs/scpi.md`.
  It was tried with the virtual device only.
  The browser offers the port of this firmware (`1209:0001`) after "Show all serial ports (other firmware)" on the panel's connect card:
  without it the panel asks for the ports of OpenOSC only.
  Not the IDs and the name of OpenOSC in this firmware.
- More frames a second than `WAV:FRAM?` gives now, see "Frames" in `docs/scpi.md`:
  45 of one channel and 26 of both in the remote mode, 20 and 17 with the traces drawn.
  The patched stock firmware sends 26 to 36 captures of 1200 bytes a second and 15 to 18 of 6000 bytes.
  What takes the time: a capture is read for the screen every 33 ms at the most and a redraw is 14 ms, which the remote mode does away with;
  then the read of a capture from the FPGA, 10 ms with both channels by an earlier measurement, and the bytes on the USB port, about 5 ms for 3072 (seen on a device), one after the other.
  A second buffer, so that the next capture is read while the frame is sent, would take 3 KB, and about 1.9 KB of RAM are left above what the stack needs (`least` in `tools/size.sh`).
  On the host, `hanteker_lib` talks the vendor protocol of the stock firmware; the program that reads frames is `hantek2xx2-gui`.
- Linux says "not running at top speed; connect to a high speed hub" when the scope is plugged in (seen on a device).
  The kernel asks for the device qualifier of a full-speed device whose `bcdUSB` is 2.0 or more, and takes an answer as a sign that it can do high speed.
  By default embassy-usb 0.6 sends `bcdUSB` 2.1 (`UsbVersion::TwoOne`) and answers `GET_DESCRIPTOR(DEVICE_QUALIFIER)` whatever the speed (`lib.rs`);
  a full-speed-only device must stall it (USB 2.0, 9.6.2).
  Nothing else is wrong: the port works.
  `src/usb.rs` now sends 2.0 (`UsbVersion::Two`, as the stock application), which takes away the request for the BOS descriptor but not this one:
  embassy-usb 0.6 has no 1.1, and the kernel still says it with 2.0 (seen on a device, 2026-12-19).
  The fix is a change of embassy-usb that stalls the request when the driver cannot do high speed.
  A stall of the request in `ControlPipe::setup` of `src/usb_driver.rs`, before the stack sees it, would do it here without that, and was put off:
  the message is harmless.
  Windows 10 takes the CDC ACM port with 2.0 (seen on a device).

## Planned

- The open gateware for every scope in place of Hantek's design, in the releases after v0.1.0 (decided on 2026-12-29).
  Until then the setting `Open gateware` stays off by default.
### The spectrum (FFT)


Planned on 2026-12-16.
The spectrum of one channel is in the code, see "The spectrum" in `HISTORY.md`.
Later:

- Welch's method over the three blocks of 1024 of a capture, put off: three to five FFTs a capture.
  The average in power and not in dB, if the level of noise matters: the scale of each spectrum (its halvings) would have to be the same first.
- A correction of the gain of each half of the ADC with the interleaved sampling, put off (2026-12-16):
  the gain differs by about 1.3 % at low frequencies and by 3 to 8 % at 7.3 MHz, so one number for each sample rate takes the image from -45 to -55 dBc below a few MHz only ("7.
  The interleaved samples do not match" in `docs/quirks.md`).
  `Interleaved sampling` (`ACQ:INT OFF`) leaves the image out at half the rate.
  A correction that follows the frequency, a short filter on one half, would need a measurement over the band.
- How long a spectrum takes.
  Seen on a device: 20 ms in all at first, when the columns took divisions of 64 bits, which the processor does in software;
  with shifts in their place 12.2 to 12.9 ms, of which the FFT is 10.6 to 11.2 ms (at 200 ns/div and at 1 ms/div), against about 6 ms by the disassembly.
  Ten a second are 12 % of the processor.
  To make it faster if needed: the largest value of a stage found in the butterflies of the stage before and not in a pass of its own, loads of the 24-bit values by halfword and byte, radix 4.

### A virtual device on the computer

In the code since 2026-12-17: how it was planned and what was done is in `HISTORY.md`, and what was not tried of it in `UNTESTED.md`.
Left:

- In hantek2xx2-gui, once the GUI was seen working with the virtual device:
  take out its own simulation, `hantek2xx2_sim`, `--virtual` and `hantek2xx2_lib/src/scpi/virtual_scope.rs`, and point its README to the virtual device here.
  A commit of that repository, not of this one.

### Splitting `src/fpga.rs`

Planned on 2026-12-18, not started.
`src/fpga.rs` has 6400 lines (2026-12-26): the registers of the FPGA, the scope on them and what `ui`, `scpi` and `storage` see of it, and `task` alone is 1480 lines with about twenty variables of the loop.
It has no tests of its own; `tools/test-sim.py` and the device are all there is.
A split gives neither a smaller image nor a faster one (`lto = "fat"`, `codegen-units = 1`), so only what pays is planned, each when the code there is worked on anyway:

1. `src/fpga/wire.rs`: the frames (`WRITE`, `READ`, `REG_*`) and `send`, `send_twice`, `write`, `write_start`, `receive`, `read` and the reads built on them.
   `send` and `send_twice` are private there, so that no other code can write a register once:
   the compiler checks the rule "every write twice but register `17`", not a review.
   Before it, `git mv src/fpga.rs src/fpga/mod.rs` alone, as its own commit, for the history.
2. `src/fpga/settings.rs`: `Settings`, `Input`, `Coupling`, `Slope`, `Sweep`, `Trigger`, `RateLimit`, `View`, `Layout` and their tables, with host tests (`cargo test --target host-tuple`) of `pre_post`, `clock`, `mode_register`, `stage`, and of `corrected` and `raw`.
3. `src/fpga/task.rs` with the variables of the loop in a struct (`running`, `standby`, `held`, `last`, `leased`, `sequence`, `state_sent`, `was_remote` and the others) and the arms of the `match` as its methods:
   the keys, `Remote` (about 330 lines), the read of a capture.
   When the loop is changed next (Welch's method or the gain of the halves above).
   It is the one step that can change what the firmware does: `tools/test-sim.py`, then a device.

Left for when they are touched, since they only move code: `zero.rs` (the zero calibration), `auto.rs`, `generator.rs`, `setup.rs` (from `Settings` to the registers), `capture.rs`, `picture.rs` and `spectrum.rs`.
Also left: the types of `Command`, `Remote`, `Status` and `Capture`, in `mod.rs` or a file of their own.
Items stay at `crate::fpga::` by `pub use`, so `ui`, `scpi` and `storage` do not change.

Each move its own commit, checked by `tools/size.sh`: the sections are to stay the size they were, or nearly.
With each, the references to `src/fpga.rs` in `AGENTS.md`, `ARCHITECTURE.md`, `docs/fpga.md`, `docs/storage.md`, `docs/calibration.md`, this file, `src/link.rs`, `src/sim/` and `tools/test-sim.py`, and the commits of the moves in `.git-blame-ignore-revs`.

### A key that ends the zero calibration

Put off: the keys are locked while it runs, about 70 s (`ui::locked`).
`Fpga::calibrate_zero` would look for the key between its steps, which costs flash; what a failure does already puts everything back (`Fpga::load_zero`).

### The multimeter during the zero calibration, and the zero calibration from the multimeter

Read from the code, not seen on a device.

- `SYST:MODE DMM` of a program still turns the multimeter on while a zero calibration or an auto set that a key started runs.
  To do: refuse it with an error, as `CAL:ZERO` is refused with the multimeter on.
- `Zero calibration` in the settings list does nothing over the multimeter or the generator: `fpga` drops the command.
  To do: a message, or the scope put on the screen first.

### DFU mode from the firmware, without `F1`

Planned on 2026-12-19, not started.
Hantek's bootloader enters DFU mode only when `F1` is held: it keeps no flag, and its `main` (`0x080024e0` in the 2C72 dump) has no other way in.
It sets PB12 up as an input with pull-up through `GPIO_Init` and reads bit 12 of `GPIOB->IDR` (`0x08001aa8`, `0x0800216e`);
it never resets a GPIO port (no `RCC_APB2RSTR` in it).
Two things of the STM32F1 (RM0008) make it see `F1` held:

- A pin in analog mode reads 0 in `IDR`: its Schmitt trigger is off.
- `GPIOx_LCKR` locks the mode of a pin until the next reset, so the write of `GPIO_Init` to `CRH` leaves PB12 analog.

Every way out of DFU mode is a reset (`NVIC_SystemReset` on leaving, standby on the power key), which takes the lock away:
the firmware starts with PB12 as usual.
Only the reset vector of the bootloader is used, no address inside it, so it does not depend on which build of the bootloader the device has (the 2D72's differs).

Undoing what embassy set up (USB, DMA, timers, NVIC, clocks) before a jump is avoided by going through a reset, a trampoline at the start of the firmware:

1. A command (below) answers, sets PC15 low (the pull-up of D+ off) for 200 ms so that the host sees the device go, writes a magic number into a backup register (`BKP_DR1`; PWR and BKP clocks, `DBP`) and calls `NVIC_SystemReset`.
2. The bootloader starts the firmware as after power-on: `F1` is not held.
3. First thing in `board::main`, before `embassy_stm32::init` and before PE1 goes high: if `BKP_DR1` holds the magic number, clear it, then:
   - PB12 analog (`CRH` bits 16..19 zero), lock it with the sequence of `LCKR` (`LCKK|LCK12`, `LCK12`, `LCKK|LCK12`, read, read);
   - check that the lock took: `LCKK` reads 1, `IDR` bit 12 reads 0, and a write of input with pull-up to `CRH` leaves it as it was (what `GPIO_Init` of the bootloader will do);
   - interrupts masked, MSP from `0x08000000`, `VTOR` `0x08000000`, interrupts unmasked (DFU mode needs the interrupt of USB), jump to the address at `0x08000004`.

   If a check fails, print it on the console and `NVIC_SystemReset`: the lock goes, the magic number is gone, the firmware starts as usual.
   Clearing the magic number first keeps a failure from looping.
   If `__pre_init` turns out to be needed (code that `embassy::main` runs before the body), do it there, in assembly or with nothing that needs `.data` or `.bss`.

What starts it, open:

- A SCPI command, as `SYST:DFU` (no such command in OpenOSC).
  The reply goes out before the reset.
- A row of the settings list, `Firmware update`, with `Enter`;
  a message on the screen first (`The device is in DFU mode. Use the flasher to update the firmware.`)?
  The screen goes dark with PE1 in DFU mode, so the message has to come before.
- The flasher: `hantek-flash flash` sending the command over the serial port when it finds the firmware and no device in DFU mode.
  Needs a serial port crate in `flasher/`; later, after the command works.

Not known, to try on a device before anything else, with a small test build (lock, jump, `dfu-util -l`, then `dfu-util -s 0x08005000:leave` back):

- That analog reads 0 and `LCKR` locks on each make of processor of `docs/clones.md`: GD32 has the same registers;
  AT32 has a write protection register at the offset of `LCKR`, with a sequence of its own.
  Where the checks of step 3 fail, nothing breaks: the firmware starts again.
- That the backup register keeps its value over `NVIC_SystemReset` and the bootloader on each make.
- That the host sees the device go and come back as `0483:df11` with PC15 low for 200 ms and then floating, as the bootloader leaves it.
  At power-on DFU mode works with PC15 floating (seen).
- Whether a lock left by a failure is taken away by `IOPBRST` in `RCC_APB2RSTR` too, or only by a reset;
  for a check of `LCKR` at start-up that prints a warning (`F1` would read as held all the time).

Nothing writes the flash and nothing of the bootloader changes:
the worst case is a firmware that starts again, or the bootloader's HardFault loop (`b .`) with the processor on and PE1 low until the battery is out.
That loop also catches an empty image today: `main` returns, IAR's `exit` runs `bkpt 0xab`, and without a debugger that is a HardFault.
Write that into `docs/bootloader.md`, which says "nothing runs".

Documents: `docs/bootloader.md` (the way in, what was found above), `docs/scpi.md`, `MANUAL.md` and `README.md` (updating without `F1`), `FLASHING.md`, `ARCHITECTURE.md` (`board.rs`, `power.rs` or a new module), and an entry in `UNTESTED.md`.
The virtual device: the command answers and does nothing, or an error; say which in `SIMULATOR.md`.

### What the configuration of the FPGA showed

Found on 2026-12-24 with `xo2 capture` of [hantek2xx2-gw](https://github.com/anarsoul/hantek2xx2-gw), see "The acquisition in the configuration" in `docs/fpga.md`.
All of it is from the simulation, but for the length of the wait in the last entry, which was seen on a device: try each there first.

- Trigger at the level only: write the high threshold of register `03` as 255 for a rising edge, and the low one as 0 for a falling one.
  A small signal then does not trigger at all, unless the other threshold is nearer to the level.
  Not for both edges.
- Take the jump of one sample out of the trace of one channel, by the difference of registers `01` and `03`.
- Captures of 6144 samples with one channel, `pre` and `bak` 3072.
  The buffer has room, as both channels take 6144 bytes too, but `DEPTH` is one number for all of the firmware.
- End the wait of the auto sweep with bit 2 of register `02` after a time of our own: without a signal it is 2 s at 100 ms/div and 4 s at 200 ms/div.

### The wave table at the slower clocks of the capture

Found on 2026-12-23 in the configuration of the FPGA, not seen on a device ("The clocks of the FPGA" in `docs/fpga.md`):
the wave table of the generator is written on the clock of the capture, with an address that comes from another clock, so with `c8 07` other than 3 a word of the table could get the data of a later one now and then.
To do, on a 2D42 or a 2D72: write a table that tells every word apart, a ramp, some thousand times at 500 ns/div (100 MHz) and at 1 ms/div (10 MHz), and look at the output in a capture after each for a sample that is not its own;
the same at 200 ns/div (125 MHz), where none is expected.
If they come: write the table with the clock of the capture at 125 MHz and put the clock of the time base back after it, or write it twice and see whether that is enough.

### High resolution with a gateware of its own

Planned on 2026-12-26, not started.
Each sample is the sum of codes of the ADC that follow each other, 12 bits in place of 8, in a second gateware beside `fpga/third.bit`, loaded when the user chooses the mode.

What a draft showed (2026-12-26, not kept in a repository and not run on a device):

- An accumulator of 2 to 256 codes for each channel, 16 bits, put into `gateware/capture.v` of hantek2xx2-gw as it is, takes 1209 of the 1280 LUTs in place of 1050, and 935 flip-flops in place of 870.
  Two of eight seeds passed at 125 MHz;
  in five of the six others the slowest path was in the new counter of the codes, which needs a step more, and the seed 16 found no place.
- Without the generator it takes 1156 LUTs and 845 flip-flops, and five of the eight seeds passed.
- In a simulation of `capture.v` the sums were right in 30 modes: channel 1, channel 2 and both, 4 to 256 codes, dividers of 1 to 300.
  `xo2 third` found no fault in the old modes with the two seeds that passed.

What is to be gained, by calculation: half a bit for each doubling of the number of codes, if the noise of one code has nothing to do with that of the next.
At 100 MHz that is 1.2 bits at 5 us/div (5 codes), 1.7 at 10 us/div, 3.3 at 100 us/div and about 4 from 200 us/div on.
**[G]** 10 to 11 bits of resolution in practice; the linearity of the ADC does not get better.
A division is 25 codes on the screen, so the spectrum, the measurements, a vertical zoom and SCPI gain more than the trace.

The design:

- 2048 samples of 12 bits: both channels fill the ring of 6144 bytes, and one channel takes 3072, so the buffer of the FFT and `WAVEFORM` stay the size they are.
  The packing was not tried; the draft writes 16 bits a sample.
- The trigger on the sums, for noisy signals and for PDM: three thresholds of 12 to 16 bits, which the firmware scales by the number of codes.
  The address of the trigger is then a sample late, always the same.
  Some 40 to 70 LUTs by estimate.
  If there is no room: a trigger in the firmware, which looks for the edge in a capture without one, but can miss a rare event between two captures.
- Without the interleaved sampling and the samples as the ADC gives them, which this mode does not need.
- With the generator if there is room, since its signal is what the response of a circuit is looked at with.
  Without it a plain divider for the test signal.
- The two gatewares from the same sources, with parameters.

The change of the gateware while the scope runs:

- `Fpga::configure` does it already with the feature `fpga-diag`, which was seen on a device.
  The bitstream takes 12.5 ms at 18 MHz, all of the change 0.2 to 0.3 s by estimate.
- The generator stops for that time, and its output is off before the load, as now.
  After it the table, the frequency and the output are to be set again, with the phase from 0.
  With the output on, a message says first that the signal will be interrupted.
- Only when the user changes the mode, never with the time base:
  each load sends the erase of the SRAM, `0e 01`, and one wrong bit in it erases the flash of the FPGA.
  The check of the status before it stays.
  `AGENTS.md` allows a load at start only: the user has to change that rule first.
- A gateware is 20714 bytes in the image, which ends 20608 bytes before the stock firmware's `CaliParam` at `0x08059800`.
  With a second one `flash::stock` would read nothing there, which matters to a device without a saved copy of the factory calibration.
  Make the image smaller, or put the gateware above these pages.

In the firmware: the ADC at 100 MHz at the slow time bases too, which are at 10 MHz now;
the measurements, the FFT, the cursors and the corrections with 12 bits and 2048 samples;
a setting, new SCPI commands beside the old ones, and the model in `src/sim/`.
The zero calibration may need values of its own for this gateware: the one of now is right within 1.4 codes with the open gateware, which is a lot at 12 bits.

The mode is checked with a PDM stream from an ESP32-C3, whose I2S port sends one:
a sine of a known frequency and amplitude, from a full scale down to where it is lost in the noise.
The sums are to give the sine back, and the trigger on them is to hold it still, which a trigger on the codes cannot, as it sees the single bits.

- The stream has a clock of its own, so there have to be at least two codes to a bit, or bits are left out and alias.
  With 256 codes a sample that is 128 bits at the most.
- By calculation, for 2.4 Mbit/s and 5 ms/div (20 kS/s, 120 bits a sample) the noise that is left after the sums is 1 to 3 % of the scale.
  A small sine needs a second stage of the filter, or the spectrum.
- To compare with: the same stream through an RC low-pass, 10 kOhm and 1 nF (16 kHz), on the other channel.

The steps:

1. Measure the gain before anything is built: captures at 100 MS/s with `WAV:RAW?`, averaged on the computer over 5 to 256 samples, on both channels and at several V/div.
   Noise that does not fall with the square root of the number ends the plan here, or limits it.
2. Build the gateware with the trigger on the sums and the 12 bits, with the generator and without, and see which fits and passes with enough seeds.
   Add the mode to the checks of `xo2 third`.
3. Load it into a scope with `fpga-diag`, and look at the edges of the clocks of the ADC, the noise and the trigger.
4. The change of the gateware and the mode in the firmware, on the virtual device first.
