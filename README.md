# hantek2xx2-fw

An open firmware, in Rust on [embassy](https://embassy.dev), for the Hantek
2C42, 2C72, 2D42 and 2D72 handheld scopes. It replaces Hantek's application
and keeps Hantek's DFU bootloader, so the stock firmware can be put back.

It works as an oscilloscope and as a multimeter, and it can be controlled
from a computer over USB. [PLAN.md](PLAN.md) lists what was not tried on
a device and what is not done. [docs/](docs/README.md) describes the
hardware and the stock firmware.

[MANUAL.md](MANUAL.md) describes how to use the scope with this
firmware: the keys, the screens and the settings.

## Disclaimer

Use this firmware at your own risk. It is not made or supported by
Hantek, and it was written from reverse engineering, not from Hantek's
documents. Flashing it, or a fault in it, can damage the scope, make it
unusable, erase its calibration or void its warranty. You are
responsible for any damage to the scope or to anything connected to it.
The author accepts no responsibility for any damage or loss. The
firmware is provided without any warranty, as the
[license](LICENSE) says.

## Features

Oscilloscope:

- Two channels, 10 mV/div to 10 V/div, DC, AC or GND coupling, a 20 MHz
  bandwidth limit, and probe attenuation of 1X, 10X, 100X or 1000X.
- Time bases from 5 ns/div to 500 s/div, up to 200 MS/s with one channel
  and 100 MS/s with two. `Max sample rate` in the settings list allows
  250 MS/s and 125 MS/s, as the stock firmware uses. That is above the
  rated speed of the ADC, and flat parts of a signal can show spikes of
  2 or 3 counts. The ADC, an AD9288, is made in grades of 100, 80 and
  40 MS/s for each channel. For a scope with a slower grade, the same
  setting limits the rate to 142.9 MS/s with one channel and 71.4 MS/s
  with two (80 MS/s grade), or to 76.9 MS/s and 38.5 MS/s (40 MS/s
  grade). The scope scans from 100 ms/div on, and has a roll mode and
  an X-Y mode.
- Below 1 us/div a channel that is on alone is sampled by both halves of
  the ADC in turn, at twice the rate. The two halves differ a little in
  gain, which shows in the spectrum as an image of the signal, 36 to
  45 dB below it at 200 MS/s, at half the sample rate less its
  frequency. Set `Interleaved sampling` in the settings list to `Off` to
  sample with one half only, at half the rate and without the image.
- Spectrum (FFT) of one channel: press `F1` after `Time` until the label
  says `FFT`. The other channel is turned off. The spectrum is in dBV
  (the RMS of a sine) and starts at 0 Hz. The time base sets the
  sample rate, and a division is 1, 2 or 5 Hz times a power of ten, so
  that the screen shows up to half the sample rate. The status bar shows the
  level of the top grid line, dB/div in the field of the other channel,
  the frequency of a division, and the sweep of the trigger (`Auto`,
  `Normal` or `Single`): use `Single` for the spectrum of a burst. The
  trigger is on the channel of the spectrum; the label of `F1` after
  `Trig` shows its level, which `Up` and `Down` change. After
  `Channel`, `Up` and `Down` move the spectrum by a fifth of a division,
  and by 1 dB at least; `Enter` puts the top grid line just above a sine
  of four divisions at the channel's V/div. V/div does not move the
  spectrum: it changes the noise floor and the level at which the signal
  is clipped. When the signal goes beyond the range of the ADC, the
  channel's field in the status bar shows `Clipped` in red: the spectrum
  then has harmonics that the signal does not have. Press `Right` after
  `Channel` for a larger V/div. Press `F4` after `Channel` for 10, 5 or 2 dB/div, and `F2`
  for the spectrum of the other channel. Press `F2`
  after `Time` for a logarithmic frequency scale: from the first FFT bin
  to half the sample rate, 2.7 decades, with lines at each decade and at
  2 to 9 times it, and the frequency of each decade at the top of the
  grid. Hz/div in the status bar is gray after a change of the time base
  until a new spectrum is on the screen: while the scope is stopped, the
  grid and the cursors stay those of the spectrum on the screen. The FFT
  has 1024 points. Press `F3` after `Time` to choose the
  window: `Hann` (the default) for general use, `Flat top` for an
  accurate amplitude of a sine wherever it falls between two FFT bins,
  or `Rect` (rectangular) for the narrowest peak. Press `F4` after
  `Time` to average 4, 16 or 64 spectra, which makes the noise smoother
  and shows small signals in it. The average is of the levels in dB,
  so the noise floor is about 2.5 dB lower than without averaging; the
  level of a sine stays the same. Press `F4` once more for `Max hold`:
  each frequency shows the highest level since max hold began, which
  catches signals that come and go, such as a frequency sweep. A change
  of a setting that changes the signal, such as V/div or the time base,
  starts the average or max hold again. Running the scope in another
  mode does so too.
  The cursors read the spectrum:
  press the multi-function key, then `F1` to turn on the frequency
  cursors, the level cursors or both. The box at the top right shows
  the frequency of each frequency cursor and the level of the spectrum
  there, and the difference between them. `F4` moves cursor A to the
  highest peak, and pressed again, to the next lower peak. After cursor
  A was moved in another way, `F4` starts again at the highest peak.
  A program on the computer can read the spectrum with `WAV:SPEC?`.
- Edge trigger on either channel, rising or falling, with auto, normal
  and single sweep. `F4` forces a capture.
- `Auto` finds V/div, the vertical position, the time base and the
  trigger level for the signals at the inputs.
- Measurements: Vpp, maximum, minimum, mean, RMS, frequency, period, duty
  cycle, rise time and fall time (10 % to 90 %).
- Cursors: two for the time and two for the voltage, with the time, the
  frequency and the voltage between them. With the spectrum: two for
  the frequency and two for the level.
- Persistence of 1 s, 5 s or infinite.
- Zero calibration, started from the settings list. The factory
  calibration is read and never written.
- `Reset settings` in the settings list restores the default settings
  of the oscilloscope, the test signal, the cursors and the
  measurements. Press `Enter` twice to confirm.

Multimeter: DC and AC voltage, DC and AC current, resistance, continuity,
the diode test and capacitance, with hold, the relative mode, and the
minimum and maximum.

Test signal: a square wave from 0 V to 2 V at the generator's socket, with
a frequency and a duty cycle that you can set. On a 2D42 or 2D72 the same
screen sets the signal generator.

The firmware saves the settings when you turn the scope off with the
power key. It turns the scope off when the battery is empty: below
3.35 V on the cells, or below 3.1 V by the stock firmware's reading on
processors other than kind 3 (see `docs/clones.md`).

It has no arbitrary waveforms, and it does not talk to the programs
made for the stock firmware.

## Screenshots

Taken with `tools/scpi.py --screen` on the virtual device (`cargo sim`).

<table>
  <tr>
    <td width="50%"><img src="screenshots/scope.png" alt="The oscilloscope" width="320"></td>
    <td width="50%"><img src="screenshots/settings.png" alt="The settings list" width="320"></td>
  </tr>
  <tr>
    <td width="50%">The oscilloscope: a PDM stream of a recorded sound on CH1 (<code>--ch1 pdm</code>), persistence of 1 s, rise and fall time</td>
    <td width="50%">The settings list (<code>Menu</code>)</td>
  </tr>
  <tr>
    <td width="50%"><img src="screenshots/multimeter.png" alt="The multimeter" width="320"></td>
    <td width="50%"><img src="screenshots/generator.png" alt="The generator screen" width="320"></td>
  </tr>
  <tr>
    <td width="50%">The multimeter (<code>DMM</code>): DC voltage</td>
    <td width="50%">The generator screen (<code>AWG</code>): a 1 kHz sine</td>
  </tr>
</table>

## Building

Every commit on `main` is built by GitHub Actions
(`.github/workflows/build.yml`). The run's artifact `hantek2xx2-fw-*` has
the `.dfu` file, the plain image and the ELF file: open the run under
"Actions" on GitHub and download it. The artifact `hantek2xx2-fw-dejavu-*`
has the same files of the firmware with the text in DejaVu Sans (see below).
To build the firmware yourself:

Needs [rustup](https://rustup.rs); it installs the toolchain and the target
named in `rust-toolchain.toml` on the first build.

    cargo build --release

The text on the screen is in the fonts of embedded-graphics. To have it in
DejaVu Sans, which is smooth and wider, build with the feature `dejavu`.
The image is then 4.4 KB larger:

    cargo build --release --features dejavu

To try the firmware on the computer first, see
[Running without a scope](#running-without-a-scope).

## Flashing

The firmware is written through Hantek's bootloader, which stays on the
device. Put the device in DFU mode first: hold `F1` while turning it on.
It then shows up on USB as `0483:df11`, and the screen stays dark.

### With the flasher

`flasher/` has a flasher of this project for Linux, Windows and macOS:
`hantek-flash` on the command line and `hantek-flash-gui` in a window.
GitHub Actions builds both for each system: open a run under "Actions"
and download the `hantek-flash-*` artifact of your system. Nothing has
to be installed:

- Linux (x86_64, aarch64): a `.tar.gz` with both programs and the udev
  rule.
- Windows (x86_64): `hantek-flash.exe` and `hantek-flash-gui.exe`.
- macOS (Apple silicon, Intel): a `.zip` with `Hantek Flasher.app`, the
  window, and `hantek-flash`. The application is not signed by a
  developer: open it the first time with right click, `Open`.

Or build them yourself:

    cd flasher
    cargo build --release

The programs are then in `flasher/target/<target>/release/`.

The system has to let the programs open the device:

- Linux: install the udev rule `flasher/60-hantek2xx2-dfu.rules` (the
  file says how), then enter DFU mode again.
- Windows: install the WinUSB driver for the device once, with
  [Zadig](https://zadig.akeo.ie): in DFU mode, choose the device with
  the USB ID `0483` `DF11` ("List All Devices" in "Options" if it is not
  shown), WinUSB, and "Install Driver" or "Replace Driver". This
  replaces the driver of ST's DfuSe Demo if that was installed, which then
  no longer sees the device.
- macOS: nothing.

Before the first write, back up the whole flash and keep the file. The
flasher reads it twice and saves it only if both reads are the same:

    hantek-flash backup backup.bin

Then write the firmware. The flasher writes the pages that do not hold
it already, reads them back, and the device leaves DFU mode and starts it
(`--no-leave` to stay in DFU mode). A write of the whole firmware takes
about 50 s:

    hantek-flash flash hantek2xx2-fw.dfu

From the source, `cargo run --release` builds the firmware and writes
it the same way (`tools/flash.sh`): it builds the flasher from
`flasher/` on the first run, or takes the one that `HANTEK_FLASH` names.

It takes the `.dfu` file or the plain `.bin` image, and refuses one that
reaches outside `0x08005000..0x0804b000`. `hantek-flash check FILE` says
what a file would write without a device, `hantek-flash leave` starts the
firmware without writing, and `hantek-flash list` shows the devices in DFU
mode. In the window, the buttons `Back up the flash`, `Write firmware`,
`Restore a backup` and `Start the firmware` do the same.

The bootloader is never written: not by `flash`, and not by `restore`
either, which writes a backup back from `0x08005000` to the end. The
stock copy of the calibration at `0x0806f000` belongs to the scope it
was read from, so `restore` keeps the one in the device unless it is
given `--calibration` (in the window, tick the box in the question
before the restore). Use it only with a backup of the same scope.

### With dfu-util

Needs `dfu-util`, and `arm-none-eabi-objcopy` (or `rust-objcopy` from
cargo-binutils) for the plain image. dfu-util checks no address: what it
is told to write, it writes, the bootloader too.

Before the first write, read the whole flash into a file and keep it. Read
it twice and compare, the bootloader has no checksum of its own:

    dfu-util -d 0483:df11 -a 0 -s 0x08000000:0x80000 -U backup.bin
    dfu-util -d 0483:df11 -a 0 -s 0x08000000:0x80000 -U backup2.bin
    cmp backup.bin backup2.bin

Then write the firmware; the device leaves DFU mode and starts it:

    cargo build --release
    tools/elf2bin.sh target/thumbv7m-none-eabi/release/hantek2xx2-fw fw.bin
    dfu-util -d 0483:df11 -a 0 -s 0x08005000:leave -D fw.bin

`tools/build-dfu.sh` makes `target/hantek2xx2-fw.dfu` (needs `python3`),
for the flasher, for ST's DfuSe Demo on Windows or for
`dfu-util -a 0 -D target/hantek2xx2-fw.dfu`.

## Remote control

The scope accepts SCPI commands on its USB serial port. See
[docs/scpi.md](docs/scpi.md) for the commands. `tools/scpi.py` (needs
pyserial) sends them from the command line, saves a capture as CSV and
saves the screen as a PNG file:

    tools/scpi.py '*IDN?'
    tools/scpi.py SING '*OPC?' --csv capture.csv
    tools/scpi.py --screen screen.png

The USB port is not isolated from the inputs: the probe ground is
connected to the computer's ground through the cable.

## Running without a scope

The firmware also runs on a computer as a virtual scope: the same
firmware, with simulated hardware. Use it to see what the firmware does
before you flash it, to write a program for the remote control, or to test
a change. It needs no scope.

GitHub Actions builds the program for each system: open a run under
"Actions" and download the `hantek2xx2-sim-*` artifact of your system.
Nothing has to be installed:

- Linux (x86_64, aarch64): a `.tar.gz` with `hantek2xx2-sim`.
- Windows (x86_64): `hantek2xx2-sim.exe`. A console window with the debug
  output of the firmware opens too. To end the program, close the window of
  the scope and not the console: if you close the console, the settings are
  not saved.
- macOS (Apple silicon, Intel): a `.zip` with `Hantek Virtual Scope.app`,
  and `hantek2xx2-sim` for the command line. The application is not signed
  by a developer: open it the first time with right click, `Open`.

Or build and start it yourself. Install [rustup](https://rustup.rs), and in
the folder of this repository, run:

    cargo sim

The first start takes a few minutes, because the program is built.

A window opens with the screen and the keys of the front panel, and the
virtual scope starts to measure: a square wave of 1 kHz on CH1.

### Keys and signals

Click the keys with the mouse, or use the keyboard. Hold a key down to
repeat it, as on the scope.

| Front panel | Keyboard |
| --- | --- |
| `F1` to `F4` | F1 to F4 |
| `Scope`, `DMM`, `AWG`, `Menu` | S, D, G, M |
| Multi-function key | X |
| Arrows, `Enter` | Arrow keys, Enter |
| `Trig`, `Auto` | R, A |
| `Channel`, `Time` | C, T |
| `Run/Stop` | Space |

The red power key closes the program. So does closing the window. Both save
the settings, the zero calibration and the signals at the inputs for the
next start.

Choose the signals at the inputs above the screen: a sine, square or
triangle wave, noise, a DC voltage, ground, the output of the generator, or
a recorded sound as a 4 Mbit/s PDM stream. To change a number, drag it, or
click it and enter a value, for example `2.5 kHz`.

### Options

Options follow the name of the program, or `--` after `cargo sim`:

    hantek2xx2-sim --ch1 sine,1000,2 --ch2 pdm
    cargo sim -- --ch1 sine,1000,2 --ch2 pdm

| Option | Function |
| --- | --- |
| `--ch1 SIGNAL`, `--ch2 SIGNAL` | Set the signal at an input. |
| `--no-generator` | Simulate a 2C72, which has no signal generator. Without this option it is a 2D72. |
| `--flash FILE` | Keep the settings and the zero calibration in this file and not in the usual folder. The signals at the inputs are not saved then. |
| `--no-flash` | Start with the default settings and signals, and do not save them. |
| `--headless` | Run without a window. Press Ctrl-C to end the program. Without `--flash`, the program starts with the default settings and saves nothing. With `--flash`, it reads the settings from the file, but saves only the zero calibration. |
| `--listen ADDRESS` | Set the address and port for the remote control. The default is `127.0.0.1:5025`. |
| `--origin URL` | Let web pages from this address connect, for example `https://example.com`, or `null` for a page opened from a file. Give the option once for each address. |
| `--quiet` | Do not print the debug output of the firmware. |
| `--help` | List all options. |

Without `--flash`, the files are in the folder `hantek2xx2-fw` in
`~/.local/state` on Linux (or in `$XDG_STATE_HOME`), in
`~/Library/Application Support` on macOS and in `%LOCALAPPDATA%` on
Windows. The 2D72 and the 2C72 have separate settings. `--ch1` and `--ch2`
replace the saved signals. To go back to the defaults, delete the folder.

Two windows of the same model use the same files, and the one closed last
overwrites what the other one saved. Start the second one with `--no-flash`,
or with `--flash` and a file of its own. It also needs another port: set it
with `--listen`.

`SIGNAL` is one of these. Frequencies are in Hz and voltages in V:

| Signal | Meaning |
| --- | --- |
| `sine,1000,2` | Sine wave: frequency, peak-to-peak voltage. `square` and `triangle` are written the same way. |
| `square,1000,2,1` | The same with an offset, here 1 V: a square wave from 0 V to 2 V. |
| `dc,1.5` | DC voltage. |
| `noise,0.1` | Noise: peak-to-peak voltage. |
| `pdm`, `pdm,1.8` | The PDM stream, from 0 V to 3.3 V or to the given voltage. |
| `out` | The output of the generator, or the test signal with `--no-generator`. |
| `off` | 0 V. |

### Remote control of the virtual scope

The virtual scope accepts the same SCPI commands as a scope, on a TCP port
instead of USB. One program can be connected at a time.

    tools/scpi.py -p socket://127.0.0.1:5025 '*IDN?' --screen screen.png

For a program that connects to a network address, such as hantek2xx2-gui,
use `127.0.0.1:5025`.

A web page can connect too: the same port is a WebSocket,
`ws://127.0.0.1:5025`. Its messages have the bytes of the serial port. The
virtual scope accepts pages from a server on the same computer
(`http://localhost`) and from `https://fyfar.github.io`, where OpenOSC Panel
is. Allow others with `--origin`. The browser may ask whether the page may
access devices on the local network: allow it.

### Limits

The inputs, the trigger and the generator are models, and the multimeter
always shows the same reading for each function. The virtual scope does not
show how accurate or how fast a scope is, and a change that works in it can
still fail on a scope.

To build the program without the window and its libraries, use
`cargo sim --no-default-features`.

## Going back to the stock firmware

The bootloader checks F1 before it looks at the application, so DFU mode
works whatever this firmware does. This firmware takes
`0x08005000..0x0804b000`, and saves its own settings and its zero
calibration in `0x0805e000..0x08060000`, which the stock firmware leaves
blank. The settings saved by the stock application and the calibration
are outside of both and stay as they were.

In DFU mode, with the flasher: write the backup made above back. This
puts back the stock application with its saved settings, and leaves the
bootloader as it is:

    hantek-flash restore backup.bin

Or write a `.dfu` file from Hantek:

    hantek-flash flash HantekHTX2021090901.dfu

With dfu-util, from the backup made above:

    dd if=backup.bin of=stock_app.bin bs=1024 skip=20 count=280
    dfu-util -d 0483:df11 -a 0 -s 0x08005000:leave -D stock_app.bin

Or from a `.dfu` file from Hantek. ST's DfuSe Demo takes it as it is.
dfu-util does not (the file names product `0000`, the device is `df11`), so
take the image out of the file first:

    tail -c +294 firmware.dfu | head -c -16 > stock_app.bin
    dfu-util -d 0483:df11 -a 0 -s 0x08005000:leave -D stock_app.bin

Do not unplug the device before the flasher or dfu-util says that it is
done.

## Contributing

Reports and changes are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md)
for what a report needs and what to check before you send a change.

## License

The firmware is under GPL-3.0-or-later, see [LICENSE](LICENSE). The
documentation in `docs/` is under CC-BY-SA 4.0, see
[docs/LICENSE](docs/LICENSE). The fonts of the text on the screen,
`src/ui/fixed_large_font.rs` and `src/ui/fixed_small_font.rs`, are made
from the X11 fonts "misc-fixed" that come with embedded-graphics, which
are in the public domain. The fonts of the feature `dejavu`,
`src/ui/name_font.rs` and `src/ui/small_font.rs`, are made from DejaVu Sans
and are under its license, see
[src/ui/name_font-LICENSE.txt](src/ui/name_font-LICENSE.txt).
