# hantek2xx2-fw

An open firmware, in Rust on [embassy](https://embassy.dev), for the Hantek 2C42, 2C72, 2D42 and 2D72 handheld scopes.
It replaces Hantek's application and keeps Hantek's DFU bootloader, so the stock firmware can be put back.

It works as an oscilloscope, a multimeter and a signal generator, and it can be controlled from a computer over USB.
It does not work with the programs made for the stock firmware.
[UNTESTED.md](UNTESTED.md) lists what was not tried on a device and [PLAN.md](PLAN.md) what is not done.
[docs/](docs/README.md) describes the hardware and the stock firmware.

- [MANUAL.md](MANUAL.md): how to use the scope with this firmware: the keys, the screens and the settings.
- [FLASHING.md](FLASHING.md): how to write the firmware, and how to go back to the stock firmware.
- [SIMULATOR.md](SIMULATOR.md): the virtual scope, this firmware on a computer.
- [docs/scpi.md](docs/scpi.md): the commands of the remote control.

> [!TIP]
> Back up the whole flash of the scope before you write this firmware for the first time, and keep the file.
> With the backup, the stock firmware comes back with its settings.
> See [FLASHING.md](FLASHING.md).

## Disclaimer

Use this firmware at your own risk.
It is not made or supported by Hantek, and it was written from reverse engineering, not from Hantek's documents.
Flashing it, or a fault in it, can damage the scope, make it unusable, erase its calibration or void its warranty.
You are responsible for any damage to the scope or to anything connected to it.
The author accepts no responsibility for any damage or loss.
The firmware is provided without any warranty, as the [license](LICENSE) says.

## Features

- Oscilloscope: two channels, 10 mV/div to 10 V/div, 5 ns/div to 500 s/div, up to 200 MS/s with one channel, with scan, roll and X-Y modes.
- Edge trigger with auto, normal and single sweep, and `Auto` to find the settings for a signal.
- Measurements, cursors and persistence.
- Spectrum (FFT) of one channel, with averaging, max hold and a peak search.
- Multimeter: voltage, current, resistance, continuity, diode test and capacitance.
- Signal generator on a 2D42 or 2D72: square, ramp, sine, trapezoid and arbitrary waveforms.
  A 2C42 or 2C72 has a square test signal.
- Zero calibration by the scope itself.
- Remote control over USB with SCPI commands.

[MANUAL.md](MANUAL.md) describes each of them.

## Screenshots

Taken with `tools/scpi.py --screen` on the virtual device (`cargo sim`).

<table>
  <tr>
    <td width="50%"><img src="screenshots/scope.png" alt="The oscilloscope" width="320"></td>
    <td width="50%"><img src="screenshots/settings.png" alt="The settings list" width="320"></td>
  </tr>
  <tr>
    <td width="50%">The oscilloscope, with persistence of 1 s</td>
    <td width="50%">The settings list (<code>Menu</code>)</td>
  </tr>
  <tr>
    <td width="50%"><img src="screenshots/multimeter.png" alt="The multimeter" width="320"></td>
    <td width="50%"><img src="screenshots/generator.png" alt="The generator screen" width="320"></td>
  </tr>
  <tr>
    <td width="50%">The multimeter (<code>DMM</code>)</td>
    <td width="50%">The signal generator (<code>AWG</code>)</td>
  </tr>
</table>

## Flashing

Download the firmware and the flasher, for Linux, Windows or macOS, from the [releases](https://github.com/anarsoul/hantek2xx2-fw/releases).
Then follow [FLASHING.md](FLASHING.md): it describes the backup, the writing of the firmware and the way back to the stock firmware.
After the first installation, run `Zero calibration` from the settings list once.

## Building

Install [rustup](https://rustup.rs): it installs the toolchain on the first build.

    cargo build --release

`cargo run --release` builds the firmware and writes it to a scope in DFU mode.
`tools/build-dfu.sh` makes the `.dfu` file.

Optional features, for example `cargo build --release --features dejavu`:

- `dejavu`: the text on the screen in DejaVu Sans, which is smooth and wider.
- `fpga-readback`: remote control commands that read the configuration of the FPGA, see "Reading the configuration back" in [docs/fpga.md](docs/fpga.md).
- `fpga-diag`: remote control commands for tests of the open gateware.

GitHub Actions also builds each change of the code on `main`: open the latest run of "Build" under "Actions" and download its artifacts.

### The open gateware

The firmware includes an open gateware for the FPGA, from [hantek2xx2-gw](https://github.com/anarsoul/hantek2xx2-gw).
It is experimental and off by default, and it does not replace the gateware from the factory in the flash of the FPGA.
See `Open gateware` in the [settings list](MANUAL.md#settings-list), and "Loading the SRAM" in [docs/fpga.md](docs/fpga.md).
[docs/generator-test.md](docs/generator-test.md) describes how to test its signal generator on a 2D42 or 2D72.

## Remote control

The scope accepts SCPI commands on its USB serial port, see [docs/scpi.md](docs/scpi.md).
`tools/scpi.py` (needs pyserial) sends them from the command line, and saves captures and the screen:

    tools/scpi.py '*IDN?'
    tools/scpi.py SING '*OPC?' --csv capture.csv
    tools/scpi.py --screen screen.png

> [!WARNING]
> The USB port is not isolated from the inputs: the probe ground is connected to the computer's ground through the cable.

## Running without a scope

The firmware also runs on a computer as a virtual scope, with simulated hardware.
Download the `hantek2xx2-sim-*` file of your system from the [releases](https://github.com/anarsoul/hantek2xx2-fw/releases), or start it from the source with `cargo sim`.
See [SIMULATOR.md](SIMULATOR.md).

## Contributing

Reports and changes are welcome.
See [CONTRIBUTING.md](CONTRIBUTING.md) for what a report needs and what to check before you send a change.

## License

The firmware is under GPL-3.0-or-later, see [LICENSE](LICENSE).
The documentation in `docs/` is under CC-BY-SA 4.0, see [docs/LICENSE](docs/LICENSE).
The fonts of the text on the screen are made from the X11 fonts "misc-fixed", which are in the public domain.
Those of the feature `dejavu` are made from DejaVu Sans and are under [its license](src/ui/name_font-LICENSE.txt).
