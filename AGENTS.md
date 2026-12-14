# AGENTS.md

This file provides guidance to coding agents (Claude Code and others) when working with code in this repository. `CLAUDE.md` is a symlink to it.

## What this is

An open firmware, in Rust on embassy, for the Hantek 2C42, 2C72, 2D42 and 2D72 handheld scopes (STM32F103VET6 or a clone, plus a Lattice MachXO2 FPGA). It replaces Hantek's application and keeps Hantek's DFU bootloader. The code is a skeleton so far; most of the repository is `docs/`, the reverse-engineered description of the hardware and of the stock firmware that the code is written from.

## Commands

The target (`thumbv7m-none-eabi`) is set in `.cargo/config.toml`, so plain cargo commands cross-compile.

- `cargo build --release`: build.
- `cargo clippy --release`: lint.
- `cargo run --release`: build and write to the device with `tools/flash.sh` (dfu-util, `0483:df11`, to `0x08005000`, then leave DFU mode). The device has to be in DFU mode first: hold F1 while turning it on.
- `tools/build-dfu.sh`: build and pack `target/hantek2xx2-fw.dfu` (ST's DfuSe format, for DfuSe Demo or `dfu-util -a 0 -D`).

There are no tests: `cargo test` cannot build for this `no_std` target. The scripts need `dfu-util`, `python3`, and `arm-none-eabi-objcopy` or `rust-objcopy`.

## Things that can brick a device

- **PB4 is the chip select of the FPGA's configuration port.** The same SPI port that reads the calibration out of the FPGA's user flash (UFM) can erase the FPGA's configuration, of which no copy exists anywhere. The firmware may have code for reading and writing the UFM on that port and for nothing else. The calibration and serial number live in that UFM, not in the processor's flash. See "Read this first" in `docs/README.md` and `docs/calibration.md`.
- **Flash layout** (`memory.x`, which asserts these at link time; `tools/elf2bin.sh` and `tools/mkdfu.py` check them again):
  - `0x08000000..0x08005000`: Hantek's bootloader. Not write-protected; never in an image.
  - `0x08005000..0x0804b000`: this firmware.
  - `0x0804b000..0x0805e000`: data saved by the stock application; left alone so that going back to the stock firmware works.
  - `0x0806f000..0x0806f800`: stock copy of a part of the calibration; leave alone in any case.
- **PE1 keeps the supply of the board on.** A firmware that hangs with PE1 high cannot be turned off by the power key and drains the battery. Hence the panic handler and `HardFault` in `src/power.rs` print through `console::Emergency` and call `power::off()` (standby mode). Keep every failure path ending there.

## How the code is put together

- The bootloader jumps to `0x08005000` if the first word looks like a stack pointer, and leaves VTOR at `0x08000000`; the `set-vtor` feature of cortex-m-rt puts it right. Nothing the bootloader set up (clocks, SysTick, USART1) is relied on.
- `src/main.rs` sets the clocks as the stock firmware does (8 MHz HSE, 72 MHz), turns JTAG off to free PB4, and holds pins by keeping their `Output` alive: dropping an embassy `Output` turns the pin back into an input, which for PE1 means power off.
- `src/console.rs`: `print!`/`println!` on USART1 (PA9, 115200), where the stock firmware and the bootloader print too. What is printed goes into a buffer of 2 KB that the interrupt of USART1 sends; interrupts are masked only for the copy, since USB cannot wait for a line. A full buffer makes the caller wait, so nothing is lost. `flush()` sends the rest with interrupts off; `power::off` and the fault handlers call it. A serial adapter on PA9 is the main debugging tool, and what is printed before a program opens the USB port is seen only there.
- `src/power.rs`: the power key, `off()` and the reason of the last reset, printed at start. A press turns the device off once the key is let go; a hold of 3 s does it at once, from an executor that runs in the interrupt of the unused USART3 and so goes on when the main one hangs. Standby needs `DBG_STANDBY` clear, which embassy sets unless `enable_debug_during_sleep` is false, and no interrupt left pending.
- `src/battery.rs`: the battery voltage once a second, ADC1 channel 15 against the internal reference, printed on the console when it changes, with its own few lines of ADC driver (see `docs/clones.md` for why); turns the device off below 3.1 V on battery power. The threshold is a guess, see `docs/power.md`.
- `src/usb.rs`: a CDC ACM serial port with embassy-usb, and the pins of the cable, driven much as the stock firmware does: the pull-up of D+ (PC15) is off for 200 ms at start and then on for good, and only then is the USB peripheral let out of reset, PC0 goes low once a host gave an address and high again when external power (PC1) is gone, PC2 is low (see "Charging" in `docs/power.md`; what PC0 does is a guess there). `console` hands it a copy of every line; it is sent while a program has the port open (DTR) and dropped otherwise, never waited for. `external_power()` is where the battery task gets PC1 from. The task runs in its own executor in the interrupt of the unused UART4, below the power key and above the main executor. The IDs are a test number of pid.codes, `1209:0001`, to be replaced before a release.
- `src/usb_driver.rs`: the driver of the USB peripheral for embassy-usb, in place of the one of embassy-stm32, which does not work on a processor of kind 3 (most likely an HK32F103): see "Seen on a device" in `docs/clones.md`. It sets the status bits of the endpoint registers from what they hold, does a bus reset in the interrupt, puts endpoint 0 to NAK at every SETUP packet, never suspends, and copes with a packet the chip sends by itself. Not run on a processor from ST. Keep the counters it prints after a bus reset: they are how the next oddity will be found.
- `src/keys.rs`: scans the key matrix every 20 ms, prints every key that goes down or up and sends it to the UI. Rows are open drain and every key is tracked by itself, unlike the stock scan, see `docs/keys.md`.
- `src/lcd.rs`: the LCD on the FSMC, started as the stock firmware does it and with its coordinates (y from the bottom, pixels column by column), and the backlight on TIM1. It is a `DrawTarget` of embedded-graphics, in that crate's coordinates (y from the top); filled rectangles are fast, and so is text with a background, which comes a character at a time and is put into the panel's order first; anything else goes pixel by pixel. No DMA.
- `src/ui.rs`: the one loop that draws. Other tasks send it an `Event` through `EVENTS` and do not touch the LCD. It keeps which of the channels, the time base or the trigger the arrow and function keys act on (`Focus`), and turns keys into `fpga::Command`s. Left of the trace is the mark of the trigger level, above it that of the trigger in time; the status line begins with what the scope is doing (`Trig'd`, `Auto`, `Wait`, `Stop`), which `fpga::task` sends as `Event::State`.
- `src/ufm.rs`: `Port`, which owns PB4 and can do one thing with it: read the 768 bytes of the UFM, with the frames of the stock read as constants and no way to pass an opcode in. Keep it so: no erase, program or refresh opcode in this file or anywhere else. `fpga::task` lends it the SPI once, at start, before the scope is set up.
- `src/calibration.rs`: the record from the UFM, by the layout of `docs/calibration.md`: prints it on the console at start, as a hex dump (a copy worth keeping) and as values, and gives the serial number, `bias_zero` and the gains. Read only.
- `src/fpga.rs`: the link to the FPGA, SPI1 with the chip select PA4, blocking, and the scope on it. What can be set is in `Settings`: which channels are on (`F2`), and V/div (`Left` and `Right`) and coupling (`F1`) of each, for the channel that `Channel` chose; the time base, 5 ns/div to 50 ms/div (`Up` and `Down` after `Time`); below 1 us/div one channel that is on alone is sampled by both halves of the ADC in turn (register `0e`, and `pre` and `bak` halved), every second sample gets the correction of the calibration, and below 200 ns/div, where the samples are fewer than the columns of the screen, the trace is the straight lines between them; the frequency of the test signal, 1 kHz, 100 kHz or 1 MHz (`AWG`), the faster ones for checking the time bases; and the trigger, after `Trig`: its channel (`F1`; the other one if that is off), slope (`F2`), sweep (`F3`: auto, normal, single) and level (`Up` and `Down`; `Enter` puts it half way up the signal). The level is kept in counts of the screen and written to the FPGA with the gain correction undone, which the stock firmware does not do. `F4` sets bit 2 of register `02`, which makes the FPGA capture without a trigger (seen on a device; a guess that it is the stock `Force`). A single sweep is a normal one that the firmware stops after its capture. `Left` and `Right` after `Time` move the trigger on the screen, up to nine divisions from the middle, and `Enter` puts it back: the screen is a part of the capture, which has the trigger in its middle (`pre` and `bak` stay 1536), so nothing is written to the FPGA and a capture that is held while stopped can be moved too. The generator is set to the test signal of the C models, a square wave. Once a second it prints the period of the signal in samples and in ns, which with the test signal tells whether the sample rate is right, and with it where the first edge of the capture is and, with the interleaved sampling, how the even and the odd samples differ. Of the calibration it uses the offset of the middle and the gain, both by V/div, and the level of a grounded input, which with coupling GND is far below the middle. It sets the registers as the stock run does, relay pulses included, reads every capture, puts ten a second into `TRACE` for the UI, both channels, with the gain correction, and starts the next with register `17` alone. A capture carries the settings its acquisition was started with. `Run/Stop` stops and starts it, with the two LEDs; a setting changed while stopped is written at the next run. Every read goes through `Fpga::receive`, which counts answers that are all `0xff`; registers are read again, the end address is checked, captures of one channel with zero in every second byte are dropped (`docs/quirks.md`). With both channels on the whole memory of 6144 bytes is read, channel 1 at the even addresses. PB4 is not driven by this module: it holds the `ufm::Port` that `main` made, so that the pin stays an output, high.
- `src/timebase.rs`: the 34 time bases of the stock firmware by index: name, the two clock dividers, sample period and rate. How many samples there are to a column of the screen is here too, as a fraction. Those up to `SLOWEST` can be set so far, the ones with a capture that is read whole.
- `src/buzzer.rs`: `beep()`, 40 ms of 3.03 kHz on TIM8 channel 2 (PC7). The key scan calls it when a key goes down; the stock firmware beeps on release.
- `src/mcu.rs`: tells the four makes of processor apart the way the stock firmware does (`j_id`). Clones behave differently in places, see `docs/clones.md`.
- Timer use is constrained by the board: TIM1 (backlight, multimeter wave), TIM4 and TIM8 (buzzer) are taken, so embassy's time driver is on TIM2.

## Planned: SCPI

Not implemented yet. The USB interface is to be SCPI over the CDC ACM port of `src/usb.rs`, not the vendor-class protocol of the stock firmware (so `hanteker_lib` will not talk to this firmware as it is). The port carries the console output so far and drops what it receives. Ideally the firmware can switch it between logging and SCPI.

## The docs

`docs/README.md` is the index and has the pin table, clocks, memory map and the stock start-up sequence; read the relevant file there before writing a driver. `docs/quirks.md` ends with a list of what a new firmware must do about the FPGA link (retry reads that come back `0xff`, keep the channel layout with each capture, relay pulses on restart).

- Statements in the docs come from disassembly and emulation, and are untested on hardware unless the text says "seen on a device". Tables mark C (read from the code) and G (guessed). Keep that distinction when adding to them, and say in commit messages whether something was run on a device.
- The docs were written inside another repository (`hanteker`, a sibling checkout at `../hanteker`). Links to `../README.md`, `FIRMWARE.md`, `firmware/`, `flash.py`, `dfu.py` and `hanteker_lib/` point there, not here.
- Source comments refer to the docs by file and section name; keep those references in step when either side moves.

## Writing user-facing text

Text on the screen (labels, menus, messages), the replies and error messages of the planned SCPI interface, and the README are read by people using a scope, often not native English speakers. Write them as plain technical English, the way the manual of a commercial scope would:

- Lead with what the control does or what the user should do, then the detail: "Hold F1 while turning the device on to enter DFU mode", not "DFU mode: F1 at power-on".
- Use the standard terms of the field instead of describing them: Nyquist, aliasing, FFT length, peak-to-peak, RMS, rise time (10–90 %), V/div, time base, trigger, roll mode, coupling, probe attenuation. Spell them the same way everywhere.
- Use normal English grammar: articles, possessives ("the channel's scale", not "the scale of the channel the trigger is of"), and verbs. Prefer the imperative for actions ("Reset the calibration") and short noun phrases for values ("Battery voltage"). No contractions: "does not", "cannot", not "doesn't", "can't".
- One idea per sentence. The screen is 320 pixels wide: keep a message to a line or two, and shorten by leaving detail out, not by dropping articles and verbs. Abbreviations that are printed on a scope anyway (CH1, Trig, Vpp, DC, AC) are fine in labels.
- Put numbers and units in, with a space between them: "3.70 V", "below 3.1 V", "1 kHz".
- Say when something is unavailable and what to do about it: "The battery is empty. Connect the charger", "Choose a larger V/div".
- Name keys exactly as they are printed on the front panel (`F1`, `Run/Stop`, `Auto`), and menu items exactly as the screen shows them; in Markdown, in backticks.
- Keep it accurate: rewording must not change what is claimed. When in doubt about a number or behaviour, check the code or the docs.

Lines on the debug console, code comments, `docs/` and these agent notes are not bound by this, but the same plain style is welcome there too.
