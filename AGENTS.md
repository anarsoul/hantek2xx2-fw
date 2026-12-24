# AGENTS.md

Guidance for coding agents (Claude Code and others) in this repository.
`CLAUDE.md` is a symlink to it.
How the code is put together, module by module, is in [ARCHITECTURE.md](ARCHITECTURE.md): read the part on the module you change.

## What this is

An open firmware, in Rust on embassy, for the Hantek 2C42, 2C72, 2D42 and 2D72 handheld scopes (STM32F103VET6 or a clone, plus a Lattice MachXO2 FPGA).
It replaces Hantek's application and keeps Hantek's DFU bootloader.
Most of the repository is `docs/`, the reverse-engineered description of the hardware and of the stock firmware that the code is written from.

## Commands

The target (`thumbv7m-none-eabi`) is set in `.cargo/config.toml`, so plain cargo commands cross-compile.

- `cargo build --release`, `cargo clippy --release`.
- `cargo run --release`: build and flash with `tools/flash.sh` (the flasher of `flasher/`, `hantek-flash flash`, `0483:df11`, to `0x08005000`; `HANTEK_FLASH` names a built one).
  The device has to be in DFU mode first: hold F1 while turning it on.
  Ask the user; never flash without them knowing.
- `tools/build-dfu.sh`: pack `target/hantek2xx2-fw.dfu` (DfuSe format); its arguments go to `cargo build`, as `--features dejavu`.
- `tools/fpga-readback.py`: the IDs of the FPGA and, with `--dump`, its configuration flash, from a device built with `--features fpga-readback`; reads only.
- `tools/xo2unpack.py`: decodes such a copy, or Hantek's update file, into the `.config` text of prjtrellis, with the database of prjtrellis (`--db`);
  see "Decoding the configuration" in `docs/fpga.md`.
- `xo2/`: a crate of its own built for the computer, as `flasher/`: `cd xo2 && cargo test && cargo clippy --all-targets`.
  `cargo run --release -- trace fpga.config --db prjtrellis-db` follows the routing of such a `.config` from each pad of the FPGA to the logic behind it;
  with `sim` in place of `trace` it runs that logic on the computer, writes the registers over its SPI and prints what the pads do (two seconds).
  See "The pins of the FPGA" in `docs/fpga.md`.
  With `cdc` it prints the clocks and what crosses from one to another (`--all`, `--about R9C10_Q1`), with `select` what a chip select that comes too near the clock does:
  see "The clocks of the FPGA" there.
  `run` does transfers over the SPI given on the command line with any configuration, and `trial` checks that of `gateware/trial.v`.
- `gateware/test.sh DB SEED...`: builds the trial gateware with these seeds of nextpnr and checks the clocks and, with `xo2 trial`, what it does;
  see "Checking it" in `gateware/README.md`.
- `tools/size.sh`: section sizes, the RAM left for the stack and the largest stack frame of a function; fails below `least`, or above `data` or `frame` in it.
  It also prints where the image ends and what is left before the stock firmware's copies of the factory calibration (`0x08059800`, `0x0805c000`), with a warning for the run in CI when the image has grown over one:
  `flash::stock` reads nothing there then.
- `tools/stack.py`: goes through the screens of a running device and prints the stack used after each step, for `least` in `tools/size.sh`;
  turn the device on anew first.
- `tools/semlines.py`: puts each sentence of a Markdown file on a line of its own, in place (needs `cmark-gfm`);
  with `--check 400` it changes nothing and fails where CI would.
  See "Line breaks in Markdown" below.
- `tools/scpi.py`: SCPI commands to a running device, a capture as CSV, the screen as PNG (needs pyserial).
  How to try a change on a device without the keys: [agents/scpi-testing.md](agents/scpi-testing.md).
- `flasher/`: the flasher, a workspace of its own built for the computer: `cd flasher && cargo test && cargo clippy --all-targets`.
  `hantek-flash` and `hantek-flash-gui` write to a device: never run `flash`, `restore` or `leave` without the user knowing;
  `list`, `check` and `backup` only read.
- `cargo sim`, `cargo sim -- --headless`: the virtual device, this firmware on the computer with a model of the FPGA, with and without a window;
  SCPI on `127.0.0.1:5025`, `tools/scpi.py -p socket://127.0.0.1:5025`.
  Try a change there before asking for a device: [agents/scpi-testing.md](agents/scpi-testing.md).
  Lint: `cargo clippy --target host-tuple --all-targets`, also with `--no-default-features`, which leaves the window out.
  All of it over SCPI: `tools/test-sim.py`, each test in a process of its own with its own virtual devices (`--list`, `-j N`, test names to run some of them; about 35 s).
- Host tests: `cargo test --target host-tuple`, those of `src/sim/` too.
  Or one module without its dependencies (`cargo test` cannot build for this `no_std` target):
  `rustc --edition 2024 --test src/<m>.rs -o /tmp/<m> && /tmp/<m>` for `awg`, `cursors`, `fft`, `measure`, `record`, `reduce`.

CI (`.github/workflows/build.yml`) runs the host tests, clippy with warnings as errors (also with the feature `fpga-readback`), the build, `tools/size.sh` and `tools/build-dfu.sh`, once more with the feature `dejavu` for a second artifact;
its job `programs` builds the flasher and the virtual device for Linux, Windows and macOS, to download, and runs `tools/test-sim.py` on each;
its jobs `flasher-check` and `xo2-check` run the formatter's check, clippy and the tests of `flasher/` and of `xo2/`;
its job `markdown` runs `tools/semlines.py --check 400` on the Markdown files.
Keep it in step when a module gets host tests or a build step is added.

## Things that can brick a device

- **PB4 is the chip select of the FPGA's configuration port.**
  The same SPI port that reads the calibration out of the FPGA's user flash (UFM) can erase the FPGA's configuration.
  Copies exist (Hantek's update file, what `fpga-readback` reads), but putting one back on an erased FPGA was never tried:
  treat an erase as the end of the device.
  The firmware may have code for reading the UFM on that port, and with the feature `fpga-readback` for the reads of `src/ufm.rs`'s `readback` (IDs, status, the configuration flash), and for nothing else:
  never an erase, a program or a refresh.
  The calibration and serial number live in that UFM, not in the processor's flash.
  See "Read this first" in `docs/README.md` and `docs/calibration.md`.
- **The command `c8` on PA4 writes a register of the EFB of the FPGA**, whichever register follows it, and the EFB has a port to the flash of the FPGA among its registers.
  `c8 07`, the divider of the clock of the capture, is the only one the firmware sends, as the constant `CLOCK` in `src/fpga.rs`:
  keep it a constant, and give no function a register to send after `c8`.
  See "The clocks of the FPGA" and "Not erasing the FPGA" in `docs/fpga.md`.
- **Flash layout** (`memory.x`, which asserts these at link time; `tools/elf2bin.sh`, `tools/mkdfu.py` and the flasher in `flasher/` check them again):
  - `0x08000000..0x08005000`: Hantek's bootloader.
    Not write-protected; never in an image.
  - `0x08005000..0x08079000`: this firmware.
    It covers what the stock application saved (`0x0804b000..0x0805e000`) and its copy of `CaliResult` at `0x0806f000`:
    going back to the stock firmware is by a full backup (`FLASHING.md`).
  - `0x08079000..0x08080000`: fourteen pages where this firmware saves its data (`src/storage.rs`, `src/flash.rs`):
    its copy of the factory calibration (two pages), the tables of its four slots of arbitrary waves (a page each), its settings (four pages) and its zero calibration (four pages).
    Of the four pages of the settings and of the zero calibration, the first two are used.
    They are the only flash the firmware writes.
    The bootloader is in the same flash without write protection: `flash::address` is the one place an address for a write is made, from a page number, and it panics on any outside the fourteen pages.
    Keep it so, and give no function there an address to write to.
    `flash::stock` only reads, at the two addresses where an older stock firmware kept the factory calibration (`0x08059800`, `0x0805c000`), and only while the image ends before them (`flash::covered`):
    keep both so.
    `flash::present` checks the size of the flash the processor reports before they are read or written.
- **PE1 keeps the supply of the board on.**
  A firmware that hangs with PE1 high cannot be turned off by the power key and drains the battery.
  Hence the panic handler and `HardFault` in `src/power.rs` print through `console::Emergency` and call `power::off()` (standby mode).
  Keep every failure path ending there.

## Rules the code relies on

- `src/ufm.rs` can only read the UFM, with the frames of the stock read as constants:
  no erase, program or refresh opcode there or anywhere, and no way to pass an opcode in.
  The feature `fpga-readback` adds reads only, in its module `readback`, also as constants: nothing of it in the default build, which keeps `46` out too.
- Pins are held by keeping their embassy `Output` alive: dropping one turns the pin into an input, which for PE1 means power off.
- Only `ui` draws on the screen; other tasks send it an `Event` through `ui::EVENTS`.
  There is no frame buffer: the RAM (64 KB) does not have room for one.
- A new setting goes at the end of `record::Settings` with its default in `Saved::START`;
  nothing there is removed, moved or given another meaning, and `SETTINGS_VERSION` stays.
- Every new setting gets a SCPI command, listed in `docs/scpi.md`.
- The remote control has no version number of its own: the version of the firmware in `*IDN?` and the fields of `SYST:CAP?` tell a program what it talks to.
  Avoid changes that break a program written for the last release:
  add a field at the end of a reply, or a new command beside the old one, and a word in `SYST:CAP?` for a new function that a program has to know of.
  From the first release on, the release notes list the changes of the remote control, those that break programs apart, and a release with such a change raises the major version of the firmware (`v1.x` to `v2.0`).
- Every write to the FPGA is sent twice (`Fpga::write`), except the start, register `17` (`Fpga::write_start`).
  Reads go through `Fpga::receive`.
- The copy of the factory calibration (`calibration::Factory`) is read where it is in the flash and not kept in RAM, which has no 256 bytes to spare for it:
  a copy saved or erased while the device is on is for the next start.
  It is made from the stock firmware's pages only when no copy is saved, of the parts that the UFM does not have, as the stock firmware reads them;
  a copy that is saved is never added to from there.
  A good part of a saved copy is used in place of that of the UFM, and a part that it does not have is taken from the UFM.
- A gateware (`gateware/`) is written for the speed grade `-4`, the slowest of the MachXO2 HC, which the FPGA of a 2C72 has by its marking (`docs/jtag.md`):
  - Give nextpnr the device `LCMXO2-1200HC-4TG100C`, never a faster grade.
  - Keep the logic between two flip-flops short, and split adders, comparisons and wide multiplexers over several clocks.
    At 250 MHz that is one LUT of 4 inputs, with no carry chain and no function of 5 inputs, which yosys makes of two LUTs:
    see the generator of `gateware/trial.v`.
  - Every clock passes at its frequency with several values of `--seed`, and with some margin: the delays of nextpnr are estimates.
    Do not use `--timing-allow-fail`, which hides a clock that does not pass.
  - nextpnr gives a path from one clock to another as "Max delay" and does not say whether it passes:
    take such a signal through a synchronizer, and a number of more than one bit as one that stands still while a synchronized bit tells of it.
    The clocks of the PLL are not in step with each other on the chip: nextpnr takes them to the global nets over ordinary routing.
  - Run `gateware/test.sh` with several seeds after a change, and extend `xo2/src/trial.rs` with what the gateware is to do.
    The simulation knows no delays, so it says nothing about the timing.
- No floats where whole numbers do: numbers are whole units of a power of ten.
- The version string (`FW_VERSION`, from `build.rs`) has to fit into a `Label`, 20 characters.
- Timers: TIM1 (backlight, multimeter wave), TIM4 and TIM8 (buzzer) are taken; embassy's time driver is on TIM2.
- Raise `DEVICE_RELEASE` (`bcdDevice`) in `src/usb.rs` with every change of a USB descriptor or of the answer to a standard request:
  Windows keeps what it learnt of a device by its IDs and that number.
- `src/usb_driver.rs` replaces embassy-stm32's USB driver, which does not work on some clones (`docs/clones.md`).
  Keep the counters it prints after a bus reset.
- A driver and the module of the same name in `src/sim/` have the same functions: change both.
  Nothing for the computer gets into the image of the firmware, and `src/sim/fpga.rs` is kept in step with `docs/fpga.md` and `docs/quirks.md`.
- Keep the documents in step with the code, in the same commit as the change:
  - [README.md](README.md) when a feature is added, removed or changes what the user sees ("Features", "Building", the short "Flashing", "Remote control", "Running without a scope").
  - [FLASHING.md](FLASHING.md) when the flasher, the flash layout, the build of the `.dfu` file or the way back to the stock firmware changes.
  - [SIMULATOR.md](SIMULATOR.md) when the virtual device's keys, signals, options, files or remote control change.
  - [MANUAL.md](MANUAL.md), the user's manual, when a key, a label, a message, a row of the settings list or a screen changes what it does or says, or a feature that the user reaches from the front panel is added or removed.
    Take new screenshots for it with the virtual device when a screen it shows looks different.
  - [ARCHITECTURE.md](ARCHITECTURE.md) when a module is added or changes what it does.
  - [docs/scpi.md](docs/scpi.md) when a SCPI command is added, removed, or changes its arguments, reply or limits in `src/scpi.rs`.

## Modules

One line each; the detail is in [ARCHITECTURE.md](ARCHITECTURE.md).

- `main.rs`: the list of the modules.
  `board.rs`: clocks (8 MHz HSE, 72 MHz), JTAG off to free PB4, starts the tasks.
  `build.rs`: the version from `git describe`.
- `console.rs`: `print!` on USART1 (PA9, 115200), the main debugging tool.
  `power.rs`: power key, `off()`, panic and fault handlers.
  `battery.rs`: battery voltage, off when empty; `adc.rs`: its pins.
- `port.rs`: the serial port without the wire.
  `usb.rs`: CDC ACM over USB and the cable's pins.
  `usb_driver.rs`: USB peripheral driver for clones.
  `scpi.rs`: the remote control.
- `keys.rs`: the keys; `matrix.rs`: their pins.
  `buzzer.rs`: key beep.
  `lcd.rs`: the LCD on the FSMC, DMA blits.
- `ui/`: the drawing loop (`mod.rs`), status bar and labels (`bars.rs`), traces in strips (`scope.rs`, `strip.rs`), settings list (`menu.rs`), multimeter (`meter.rs`, `functions.rs`) and generator (`generator.rs`) screens, their large text (`large.rs`), `theme.rs`, the small text (`text.rs`).
- `link.rs`: the SPI to the FPGA.
  `leds.rs`: the LEDs of `Run/Stop`.
  `fpga.rs`: the registers of the FPGA and the scope: settings, captures, auto set, zero calibration, generator.
  `timebase.rs`: the 34 time bases.
- `ufm.rs`: read-only UFM access on PB4; with the feature `fpga-readback`, reading the FPGA's IDs and configuration flash back.
  `calibration.rs`: the calibration record from the UFM, and the copy of the factory calibration in the flash that is used in place of it.
- `measure.rs`: measurements of a channel.
  `fft.rs`: the spectrum of 1024 samples, in fixed point.
  `reduce.rs`: fewer points for `WAV:POIN` and `WAV:ENV?`.
  `cursors.rs`: cursors without the hardware.
- `dmm.rs`: the multimeter (CS7721); `cs7721.rs`: its pins.
  `awg.rs`: the generator without the hardware.
  `arbitrary.rs`: the tables of its arbitrary waves.
- `storage.rs`: settings, zero calibration, the tables of the slots and the copy of the factory calibration in flash;
  `flash.rs`: the fourteen pages, the only writes of the flash, and the read of the stock firmware's copies of the factory calibration.
  `record.rs`: the form of those records.
- `mcu.rs`: which make of processor.
  `stack.rs`: stack use for `SYST:STAC?`.
  `time.rs`: `Instant::now` and `Timer::after` in one place, to keep the image small.
- `sim/`: the virtual device: the drivers of the computer, `sim/fpga.rs` the model of the FPGA, `sim/signal.rs` the inputs, `sim/window.rs` the window.
  `print.rs`: the macros `print!` and `println!`.
- `xo2/`: the decoded configuration of the FPGA on the computer:
  `design.rs` its nets, `sim.rs` the netlist and its run, `blocks.rs` the EFB and the block RAM, `pins.rs` what `xo2 trace` and `xo2 sim` print, `cdc.rs` what `xo2 cdc` and `xo2 select` print, `run.rs` the steps of `xo2 run`, `trial.rs` the check of the trial gateware.
  Not the model of the FPGA of the virtual device, which is `src/sim/fpga.rs`.
- `flasher/`: the flasher on the computer, `dfu` (the library), `cli` and `gui`.
  Never anything below `0x08005000`: `Layout::writable` in `flasher/dfu/src/layout.rs`, asked by `Dfu::erase` and `Dfu::write`, the only places an erase or a write is sent.

## Remote control: SCPI

SCPI over the CDC ACM port of `src/usb.rs`, not the vendor protocol of the stock firmware (`hanteker_lib` does not talk to it).
`docs/scpi.md` lists the commands;
names and reply formats follow OpenOSC (https://github.com/bve/OpenOSC/wiki/SCPI-Reference) where this firmware has the function, with its own `*IDN?`.
Trying the firmware on a device from the command line: [agents/scpi-testing.md](agents/scpi-testing.md).

## The docs

`docs/README.md` is the index, with the pin table, clocks, memory map and the stock start-up sequence; read the relevant file before writing a driver.
`docs/quirks.md` ends with what a new firmware must do about the FPGA link.

- Statements in the docs come from disassembly and emulation, untested on hardware unless the text says "seen on a device".
  Tables mark C (read from the code) and G (guessed).
  Keep that distinction, and say in commit messages whether something was run on a device.
- The docs were written in another repository (`../hanteker`).
  Links to `../README.md`, `FIRMWARE.md`, `firmware/`, `flash.py`, `dfu.py` and `hanteker_lib/` point there.
- Source comments refer to the docs by file and section name; keep those references in step when either side moves.
- `UNTESTED.md` lists what is in the code and was not run on a device.
  Add to it when something is committed untried; take an entry out when it was seen, and write what was seen in `HISTORY.md`.
- `HISTORY.md` has what was run on a device and what was seen there, by subject, the reviews that are closed and the plans that were carried out.
- `PLAN.md` lists what is to be done: before the first release, what is known and was put off, and what is planned.
  Take an entry out when it is in the code.

## Writing user-facing text

Text on the screen, SCPI replies and errors, and the README are read by people using a scope, often not native English speakers.
Write plain technical English, as in the manual of a commercial scope:

- Lead with what the control does or what the user should do, then the detail:
  "Hold F1 while turning the device on to enter DFU mode", not "DFU mode:
  F1 at power-on".
- Use the standard terms (Nyquist, aliasing, FFT length, peak-to-peak, RMS, rise time (10–90 %), V/div, time base, trigger, roll mode, coupling, probe attenuation), spelled the same everywhere.
- Normal grammar: articles, possessives ("the channel's scale"), verbs.
  Imperative for actions ("Reset the calibration"), short noun phrases for values ("Battery voltage").
  No contractions.
- One idea per sentence.
  The screen is 320 pixels wide: keep a message to a line or two, and shorten by leaving detail out, not by dropping articles and verbs.
  Scope abbreviations (CH1, Trig, Vpp, DC, AC) are fine in labels.
- Numbers with units and a space: "3.70 V", "1 kHz".
- Say when something is unavailable and what to do: "The battery is empty.
  Connect the charger".
- Name keys as printed on the front panel (`F1`, `Run/Stop`, `Auto`) and menu items as the screen shows them; in Markdown, in backticks.
- Rewording must not change what is claimed; check the code or the docs when in doubt.

The debug console, code comments, `docs/` and these notes are not bound by this, but the same plain style is welcome there.

## Line breaks in Markdown

In every Markdown file, each sentence goes on a line of its own, so that a diff shows the sentences that changed and not a whole paragraph.
A long sentence is broken after a `;` or a `:` between its parts, not inside parentheses or a code span.
Do not wrap at a fixed width: a word added at the start of a paragraph would move every line after it.
A continuation line in a list item is indented as the text of the item, and never starts with `-`, `+`, `*`, `>`, `#` or a number and a dot, which would start another block.
Tables stay one row to a line.
No line of a paragraph or a heading has more than 400 characters: split a longer sentence into several.
Before every commit that changes a Markdown file, run the check that CI runs, and commit only when it prints nothing:
`tools/semlines.py --check 400 $(git ls-files '*.md' ':!CLAUDE.md')`.
Where it names a file, run `tools/semlines.py <file>` and check again.
`tools/semlines.py` does this to a file without changing what Markdown renders;
check a large change with `git diff --word-diff`, which should show no changed word.
Files reformatted as a whole are listed by their commit in `.git-blame-ignore-revs`.
