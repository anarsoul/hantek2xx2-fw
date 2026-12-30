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
- The FPGA's own configuration is in another repository, hantek2xx2-gw (<https://github.com/anarsoul/hantek2xx2-gw>), usually checked out beside this one:
  `tools/xo2unpack.py`, which decodes a copy of it, `xo2/`, which follows its routing and runs it on the computer, and the trial of a gateware of our own.
  What is found with them about Hantek's design goes into `docs/fpga.md` here.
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
  With `--gateware` each virtual device starts with the open gateware in place of Hantek's design, with a generator or without:
  run it after a change of `Fpga` in `src/fpga.rs`.
  The test `gateware` goes over the `DIAG:FPGA` commands too with a build with `--features fpga-diag`.
- `tools/check-third.py`: compares a scope with `gateware/third.v` with the same scope with Hantek's design, from a build with `--features fpga-diag` and with the setting `Open gateware` off;
  its parts `open`, `signal1`, `signal2` and `generator` also run on a usual build, with the setting on for the results of the gateware;
  its part `load` loads the gateware, so only when the user says so.
  Its part `generator` is for a 2D42 or 2D72 that somebody else has: [docs/generator-test.md](docs/generator-test.md).
- `tools/check-parts.py`: on a scope or a virtual device, whether the parts of a slow capture begin where the complete one does, and how long an auto sweep waits for a trigger.
- Host tests: `cargo test --target host-tuple`, those of `src/sim/` too.
  Or one module without its dependencies (`cargo test` cannot build for this `no_std` target):
  `rustc --edition 2024 --test src/<m>.rs -o /tmp/<m> && /tmp/<m>` for `awg`, `cursors`, `fft`, `measure`, `record`, `reduce`.

CI (`.github/workflows/build.yml`) runs the host tests, clippy with warnings as errors (also with the features `fpga-readback` and `fpga-diag`), the build, `tools/size.sh` and `tools/build-dfu.sh`, once more with the feature `dejavu` for a second artifact;
its job `sim` runs clippy and the tests for the computer, checks the SHA-256 of `fpga/third.bit`, and runs `tools/test-sim.py`, also with `--gateware`, and its test `gateware` with the feature `fpga-diag`;
its job `programs` builds the flasher and the virtual device for Linux, Windows and macOS, to download, and runs `tools/test-sim.py` on each;
its job `flasher-check` runs the formatter's check, clippy and the tests of `flasher/`.
Keep it in step when a module gets host tests or a build step is added.
It does not run for a push or a pull request that changes only documents, its `paths-ignore`:
take a file out of that list, in both places, when the build or a test starts to read it.
`.github/workflows/markdown.yml` runs for every push to `main` and every pull request: `tools/semlines.py --check 400` on the Markdown files.

## Releases

A tag `vX.Y.Z`, or `vX.Y.Z-rcN` for a pre-release, starts `.github/workflows/release.yml`:
all of `build.yml` and `markdown.yml`, then a draft of a release with its files.
Push a tag only when the user says so.

1. Set the version, `X.Y.Z` also for a pre-release, in `Cargo.toml` and `flasher/Cargo.toml`, and in both `Cargo.lock`.
2. Write the notes under `## vX.Y.Z` in [RELEASES.md](RELEASES.md); a pre-release has the same ones.
   List the changes of the remote control, those that break programs apart (see "Rules the code relies on").
3. Check with `tools/release-notes.py vX.Y.Z`, which prints the notes as GitHub gets them.
4. Push `main`, wait until its CI passes, then tag that commit and push the tag.
   When that commit changes only documents, look at the last run of `Build` too: it is of an earlier commit.
5. Try the `.dfu` file of the draft on a scope.
   The user publishes the draft on GitHub.

A run that is started again replaces its draft, and never a published release.
Do not move a tag whose release is published: make the next one.
The version in the firmware, in the flasher and in the names of the files is from `git describe` (`version.rs`, `tools/version.sh`: change both).
The tag of a pre-release counts only on its own commit.

## Things that can brick a device

- **PB4 is the chip select of the FPGA's configuration port.**
  The same SPI port that reads the calibration out of the FPGA's user flash (UFM) can erase the FPGA's configuration.
  Copies exist (Hantek's update file, what `fpga-readback` reads), but putting one back on an erased FPGA was never tried:
  treat an erase as the end of the device.
  The firmware may have code for reading the UFM on that port, and with the feature `fpga-readback` for the reads of `src/ufm.rs`'s `readback` (IDs, status, the configuration flash), and for nothing else:
  never an erase, a program or a refresh.
  The calibration and serial number live in that UFM, not in the processor's flash.
  See "Read this first" in `docs/README.md` and `docs/calibration.md`.
- **One exception, allowed on 2026-12-24 and in every build since 2026-12-26:
  `src/gateware.rs`**, which loads the open gateware into the SRAM of the FPGA and leaves its flash as it is.
  It does so at start and only with the setting `Open gateware` on, which is off by default: keep it off by default.
  Its frames are constants: `79 00 00`, `c6 00 00 00`, `0e 01 00 00`, `7a 00 00 00`, `26 00 00` and `ff ff ff ff`, beside those that ask.
  `0e 02`, `0e 04` and `0e 08` erase the feature row, the flash and the UFM: a bit in that constant is the difference.
  - The erase goes out only after the status says that the port works on the SRAM.
    Keep that check, and its tests, whatever a device answers.
  - With the setting off nothing goes to that port but the read of the UFM, and `79` if the open gateware still runs after a reset of the processor alone.
  - The gateware is `fpga/third.bit`, of the release of hantek2xx2-gw in `fpga/third.release`, whose SHA-256 CI checks.
    Change both only when the user says so, after that file was tried on a scope.
  - `build.rs` packs it into the image, and refuses one with a command that `src/bitstream.rs` does not know: nothing of it comes over USB.
  - With the gateware the firmware goes on as with Hantek's design, over PA4 and with the same frames;
    of its own registers it writes `13`, and `16`, three bits of it, and its wave table has other words (`awg::code_bytes`).
    It does so by the version that it reads: with any other the load has failed, and Hantek's design is loaded again.
  - No frame to that port takes a byte from anywhere else.
  - The feature `fpga-diag` adds SCPI commands for `tools/check-third.py`, a load while the scope runs among them, and is in no release and no artifact.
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
  no erase, program or refresh opcode there or anywhere but in `src/gateware.rs`, and no way to pass an opcode in.
  `ufm::Wires`, in the same file, sends the constant frames of `src/gateware.rs` and has no other user.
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
- No floats where whole numbers do: numbers are whole units of a power of ten.
- The version string (`FW_VERSION`, from `version.rs`) has to fit into a `Label`, 20 characters.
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
  `version.rs`: the version from `git describe`, for `build.rs` and the flasher.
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
- `ui/`: the drawing loop (`mod.rs`), status bar and labels (`bars.rs`), traces in strips (`scope.rs`, `strip.rs`), settings list (`menu.rs`), the time without a key (`idle.rs`), multimeter (`meter.rs`, `functions.rs`) and generator (`generator.rs`) screens, their large text (`large.rs`), `theme.rs`, the small text (`text.rs`).
- `link.rs`: the SPI to the FPGA.
  `leds.rs`: the LEDs of `Run/Stop`.
  `fpga.rs`: the registers of the FPGA and the scope: settings, captures, auto set, zero calibration, generator.
  `timebase.rs`: the 34 time bases.
- `gateware.rs`: loads the open gateware, `fpga/third.bit`, into the SRAM of the FPGA at start, with the setting `Open gateware` on;
  `unpack.rs` unpacks it on the way, and `bitstream.rs` is what `build.rs` checks and packs it with.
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
