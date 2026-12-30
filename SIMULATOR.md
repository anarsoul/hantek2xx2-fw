# The virtual scope

The firmware also runs on a computer as a virtual scope: the same firmware, with simulated hardware.
Use it to see what the firmware does before you flash it, to write a program for the remote control, or to test a change.
It needs no scope.

Download the `hantek2xx2-sim-*` file of your system from the [releases](https://github.com/anarsoul/hantek2xx2-fw/releases).
For the newest build of `main`, open the latest run of "Build" under "Actions" on GitHub and download the artifact of the same name.
Nothing has to be installed:

- Linux (x86_64, aarch64): a `.tar.gz` with `hantek2xx2-sim`.
- Windows (x86_64): a `.zip` with `hantek2xx2-sim.exe`.
  A console window with the debug output of the firmware opens too.
  To end the program, close the window of the scope and not the console: if you close the console, the settings are not saved.
- macOS (Apple silicon, Intel): a `.zip` with `Hantek Virtual Scope.app`, and `hantek2xx2-sim` for the command line.
  The application is not signed by a developer: open it the first time with right click, `Open`.

Or build and start it yourself.
Install [rustup](https://rustup.rs), and in the folder of this repository, run:

    cargo sim

The first start takes a few minutes, because the program is built.

A window opens with the screen and the keys of the front panel, and the virtual scope starts to measure: a square wave of 1 kHz on CH1.

## Keys and signals

Click the keys with the mouse, or use the keyboard.
Hold a key down to repeat it, as on the scope.

| Front panel | Keyboard |
| --- | --- |
| `F1` to `F4` | F1 to F4 |
| `Scope`, `DMM`, `AWG`, `Menu` | S, D, G, M |
| Multi-function key | X |
| Arrows, `Enter` | Arrow keys, Enter |
| `Trig`, `Auto` | R, A |
| `Channel`, `Time` | C, T |
| `Run/Stop` | Space |

The red power key closes the program.
So does closing the window.
Both save the settings, the zero calibration and the signals at the inputs for the next start.

The inputs of the virtual device have the offsets of a real 2C72, which the firmware does not know until it is calibrated:
at the first start it shows `The scope is not calibrated.` Set both inputs to `dc,0` and run `Zero calibration` from the settings list, or `CAL:ZERO` over SCPI, once;
with `--headless` and no `--flash` it is not kept.
As on a scope, the 0 V level also moves a little at the time bases of 5 us/div and faster, which the zero calibration measures and the firmware corrects.

The virtual device is on USB power at start.
Clear `USB power` above the screen to put it on its battery, or start it with `--battery`.
As on a scope, the 0 V level of the inputs moves a little between the two supplies, which the firmware corrects (see "Zero calibration on USB power" in [MANUAL.md](MANUAL.md)).

Choose the signals at the inputs above the screen: a sine, square or triangle wave, noise, a DC voltage, ground, the output of the generator, or a recorded sound as a 4 Mbit/s PDM stream.
To change a number, drag it, or click it and enter a value, for example `2.5 kHz`.

## Options

Options follow the name of the program, or `--` after `cargo sim`:

    hantek2xx2-sim --ch1 sine,1000,2 --ch2 pdm
    cargo sim -- --ch1 sine,1000,2 --ch2 pdm

| Option | Function |
| --- | --- |
| `--ch1 SIGNAL`, `--ch2 SIGNAL` | Set the signal at an input. |
| `--no-generator` | Simulate a 2C72, which has no signal generator. Without this option it is a 2D72. |
| `--battery` | Start on the battery, not on USB power. |
| `--stock-flash` | A scope calibrated by an older stock firmware: the factory calibration and the serial number are in the flash of the processor and not in the FPGA. The firmware copies them at the first start; the page `Info` then shows `Flash`. |
| `--gateware` | Start with the setting `Open gateware` on. The model is then that of the open gateware, and not of the gateware from the factory. |
| `--flash FILE` | Keep what the firmware saves in the flash (the settings, the zero calibration, the arbitrary waveforms and the copy of the factory calibration) in this file and not in the usual folder. The signals at the inputs are not saved then. |
| `--no-flash` | Start with the default settings and signals, and do not save them. |
| `--headless` | Run without a window. Press Ctrl-C to end the program. Without `--flash`, the program starts with the default settings and saves nothing. With `--flash`, it reads all from the file, and saves the zero calibration, the arbitrary waveforms and the copy of the factory calibration, but not the settings. |
| `--listen ADDRESS` | Set the address and port for the remote control. The default is `127.0.0.1:5025`. With port `0` the program takes a free port and prints it in the line `SCPI on 127.0.0.1:PORT`. |
| `--origin URL` | Let web pages from this address connect, for example `https://example.com`, or `null` for a page opened from a file. Give the option once for each address. |
| `--quiet` | Do not print the debug output of the firmware. |
| `--no-waits` | Leave out the waits that the model of the FPGA does not need: for the inputs, the relays and the clock to settle, and for the start of a capture to be heard. The zero calibration then takes seconds, not a minute. `tools/test-sim.py` uses it. |
| `--help` | List all options. |

Without `--flash`, the files are in the folder `hantek2xx2-fw` in `~/.local/state` on Linux (or in `$XDG_STATE_HOME`), in `~/Library/Application Support` on macOS and in `%LOCALAPPDATA%` on Windows.
The 2D72 and the 2C72 have separate settings.
`--ch1` and `--ch2` replace the saved signals.
To go back to the defaults, delete the folder.
A file of the settings saved by an older build, from before the settings moved to the end of the flash, is not read:
the program starts with the default settings, and the zero calibration has to be run again.

Two windows of the same model use the same files, and the one closed last overwrites what the other one saved.
Start the second one with `--no-flash`, or with `--flash` and a file of its own.
It also needs another port: set it with `--listen`.

`SIGNAL` is one of these.
Frequencies are in Hz and voltages in V:

| Signal | Meaning |
| --- | --- |
| `sine,1000,2` | Sine wave: frequency, peak-to-peak voltage. `square` and `triangle` are written the same way. |
| `square,1000,2,1` | The same with an offset, here 1 V: a square wave from 0 V to 2 V. |
| `dc,1.5` | DC voltage. |
| `noise,0.1` | Noise: peak-to-peak voltage. |
| `pdm`, `pdm,1.8` | The PDM stream, from 0 V to 3.3 V or to the given voltage. |
| `out` | The output of the generator, or the test signal with `--no-generator`. |
| `off` | 0 V. |

## Remote control of the virtual scope

The virtual scope accepts the same SCPI commands as a scope, on a TCP port instead of USB.
One program can be connected at a time.
Its FPGA configuration port takes only the load of the open gateware:
built with the feature `fpga-readback`, it answers `DIAG:FPGA:ID?` with zeros and `DIAG:FPGA:CONF?` with error -230.

    tools/scpi.py -p socket://127.0.0.1:5025 '*IDN?' --screen screen.png

For a program that connects to a network address, such as hantek2xx2-gui, use `127.0.0.1:5025`.

A web page can connect too: the same port is a WebSocket, `ws://127.0.0.1:5025`.
Its messages have the bytes of the serial port.
The virtual scope accepts pages from a server on the same computer (`http://localhost`) and from `https://fyfar.github.io`, where OpenOSC Panel is.
Allow others with `--origin`.
The browser may ask whether the page may access devices on the local network: allow it.

## Limits

The inputs, the trigger and the generator are models, and the multimeter always shows the same reading for each function.
The virtual scope does not show how accurate or how fast a scope is, and a change that works in it can still fail on a scope.

To build the program without the window and its libraries, use `cargo sim --no-default-features`.
