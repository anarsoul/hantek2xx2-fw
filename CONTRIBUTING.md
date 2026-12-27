# Contributing to hantek2xx2-fw

Reports and changes are welcome, as [issues](https://github.com/anarsoul/hantek2xx2-fw/issues) and pull requests on GitHub.
For anything larger than a fix, open an issue first and say what you have in mind: it is cheaper to agree on it before it is written.

[ARCHITECTURE.md](ARCHITECTURE.md) tells how the code is laid out, and [AGENTS.md](AGENTS.md) the rules it relies on and what the hardware does that is not obvious.
The latter is written for agents, and is as true for people: read both before a change.
What is known of the hardware and of the stock firmware is in [docs/](docs/README.md);
read the file there on the part you change before writing a driver for it.

## Reporting a problem

A report needs enough to see the problem without the device that had it:

- the model, and the firmware version, the processor and the FPGA version, as the page `Info` of the settings list (`Menu`) shows them.
  Over USB, `*IDN?` gives the model and the firmware version;
- what was done, what came of it and what was expected.
  A photo of the screen, or `tools/scpi.py --screen screen.png` and a capture as CSV, say more than a description;
- what the device printed on its console, if you can connect a serial adapter to PA9 (115200 baud, 3.3 V).
  It prints the reason of the last reset at start, and a panic or a fault there before it turns off.
  Over USB, `SYST:LOG ON` sends the same lines to the serial port of the device once a program has it open;
- whether the stock firmware does the same, where that can be tried.

## Devices nobody tried

It was made with one 2C72, and was also tried on a 2D42 with its signal generator.
The 2C42 and the 2D72 were not tried; they should work too.
Many of these scopes have a clone of the STM32F103 that behaves differently in places (see [docs/clones.md](docs/clones.md)).
A report that one of them works, with what the settings list says of the processor, is as welcome as a report that it does not.
[UNTESTED.md](UNTESTED.md) lists what else waits to be tried on a device.

## Things that can brick a device

Read "Things that can brick a device" in [AGENTS.md](AGENTS.md) before any change that touches the FPGA's configuration port, the flash or the power pin.
In short:

- PB4 selects the FPGA's configuration port.
  The calibration in its UFM is read through it, and the same port can erase the FPGA's configuration.
  Copies of it exist, but putting one back on an erased FPGA was never tried: treat an erase as the end of the device.
  The firmware reads the UFM there, and with the setting `Open gateware` on, `src/gateware.rs` loads the open gateware into the SRAM of the FPGA.
  A change that writes to the UFM or to the flash of the FPGA, or sends any other command on that port, will not be taken.
- The firmware writes to its fourteen pages at the end of the flash (`0x08079000..0x08080000`) and nowhere else:
  the copy of the factory calibration, the arbitrary waveforms, the settings and the zero calibration.
  Hantek's bootloader is in the same flash, without write protection.
- PE1 keeps the board powered.
  Every failure path ends in `power::off()`, so that a hung device does not drain the battery.

## Working on it

`rust-toolchain.toml` names the toolchain and the target, and rustup installs them on the first build.
Flashing builds the flasher of `flasher/` on the first run; the scripts need `python3` and `arm-none-eabi-objcopy` or `rust-objcopy`.

    cargo run --release

builds the firmware and writes it to a device in DFU mode: hold `F1` while turning it on.
The bootloader is not touched, so DFU mode works whatever the firmware does, and [FLASHING.md](FLASHING.md) tells how to go back to the stock firmware.

`cargo test` cannot build for the target.
The tests run on the computer, all of them with the first command, or those of one module that does not need the others (`awg`, `cursors`, `fft`, `measure`, `record`, `reduce`) with the second:

    cargo test --target host-tuple
    rustc --edition 2024 --test src/measure.rs -o /tmp/measure && /tmp/measure

Before a change is sent, all of these pass, without warnings; the CI runs them on every push, with the warnings of clippy as errors:

    cargo clippy --release
    cargo build --release
    tools/size.sh
    tools/build-dfu.sh

and the host tests above.
The CI also runs clippy with each feature and for the computer, `tools/test-sim.py` on the virtual device, also with `--gateware`, the checks and tests of `flasher/`, and `tools/semlines.py --check 400` on the Markdown files.
[agents/scpi-testing.md](agents/scpi-testing.md) tells how to try a change on a device from the command line, without anyone at the keys.

## What a change brings with it

- Tests, where what changed can be tried without the hardware: keep that part in a module of its own, with no dependencies, as `measure.rs` is, and add it to the host tests of `.github/workflows/build.yml`.
- Whether it was tried on a device, in the pull request and in the commit message: on which model and which processor.
  What talks to the hardware can only be checked with one.
  A change that was not tried is not refused for it, but it has to be said, and it gets an entry in `UNTESTED.md`.
  An entry there goes once it was seen to work.
- A SCPI command for every new setting, so that it can be tested without the keys, and `docs/scpi.md` kept in step with `src/scpi.rs`.
- `README.md`, `MANUAL.md`, `FLASHING.md` and `SIMULATOR.md` kept true, when what the user sees changes.
- `ARCHITECTURE.md` and `AGENTS.md` kept true, when the layout changes or something new is learned of the hardware, and the file in `docs/` for what is learned of the hardware or the stock firmware.
  The docs mark what was read from the code (C), what is guessed (G) and what was seen on a device: keep the three apart.
- A new setting goes at the end of `record::Settings`, so that every build reads the settings saved by every other; `src/record.rs` has the rules.
- Room in the RAM: `tools/size.sh` fails when too little is left for the stack.
  There are 64 KB in all, and no frame buffer fits.
- A reason for every new dependency, in the commit message.

## Code

- Comments tell why, and what the hardware does.
  What the code does is in the code.
  A comment that relies on the docs names the file and the section.
- Facts about the hardware go next to the code that relies on them, and into `docs/`.
- Only `ui` draws on the screen; other tasks send it events.
- No floats where whole numbers do: numbers are kept in whole units of a power of ten.
- Everything in the repository is in English.
- Text the user sees (labels, messages, SCPI errors, the README) is plain technical English, as in a scope manual:
  standard terms, normal grammar, short sentences.
  [AGENTS.md](AGENTS.md#writing-user-facing-text) has the details.

## Commits

- One change, one commit, each building and passing its tests.
  A fix of an earlier commit of the same pull request is folded into it.
- The subject says what the change does, in a short sentence; `git log` has examples.
- The body tells what was wrong or missing and why the change is the answer to it, not what the diff already shows, and whether it was run on a device.

## Changes made with an agent

Much of this project was written with coding agents, and changes made with them are welcome.
Others are to know of it, though:

- Say in the pull request that an agent or another AI tool was used, which one, and for what: the code, the tests, the text.
- A commit an agent wrote, or wrote with you, has a `Co-Authored-By` trailer that names it, as the commits of this project have.
- The same holds for a report: say so if an AI found the problem or wrote the text, and what of it you have seen yourself.

Who sends a change answers for it all the same: read it, understand it, run it, and say what was tried and what was not.

## Licence

The firmware is under GPL-3.0-or-later, see [LICENSE](LICENSE), and the documentation in `docs/` under CC-BY-SA 4.0, see [docs/LICENSE](docs/LICENSE).
What you send is under the same, and you are to have the right to send it: say where code comes from that is not your own, and under which licence.
Do not send code or data copied out of Hantek's firmware; what is learned from it goes into `docs/` as a description.
