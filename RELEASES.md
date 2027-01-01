# Releases

The notes of each release, the newest first.
A pre-release, such as `v0.1.0-rc1`, has the notes of the release that it comes before.
The files are on the page [Releases](https://github.com/anarsoul/hantek2xx2-fw/releases).

## v0.1.1

A release with one correction of the remote control over USB.

### Changes

- The keys now stay locked in the remote mode when the USB host gives no power, as with the WiFi bridge hantek2xx2-wifi.
  Before, the first key ended the remote mode.
- The remote mode ends about 0.2 s after the USB cable is taken out.

The SCPI commands and their replies are the same as in v0.1.0.

### Before you install it

- If the scope has the stock firmware, back up its whole flash and keep the file.
  With the backup, you can go back to the stock firmware.
- [FLASHING.md](FLASHING.md) tells how to make the backup and how to write the firmware.
- Run `Zero calibration` from the settings list once after the first installation.
  An update from v0.1.0 keeps the settings and the zero calibration.
- Use this firmware at your own risk: read the [disclaimer](README.md#disclaimer).

### Known limits

- The firmware was tried on a 2C72 and on a 2D42.
  The 2C42 and the 2D72 were not tried.
- [UNTESTED.md](UNTESTED.md) lists what was not tried on a device.
- The zero calibration can fail now and then with nothing connected to the inputs.
  The scope then keeps the calibration that it had.
  Run `Zero calibration` again.
- The open gateware for the FPGA is experimental and off by default.

### Files

- `hantek2xx2-fw-*.dfu`: the firmware, for the flasher or dfu-util.
  The `.bin` file is the plain image, and the `.elf` file is for debugging.
- `hantek2xx2-fw-dejavu-*`: the same firmware with the text on the screen in DejaVu Sans.
- `hantek-flash-*`: the flasher, for Linux, Windows and macOS.
- `hantek2xx2-sim-*`: the virtual scope, this firmware on a computer, for the same systems.
- `SHA256SUMS`: the checksums of all the files.

## v0.1.0

The first release of an open firmware for the Hantek 2C42, 2C72, 2D42 and 2D72 handheld scopes.
It has an oscilloscope with a spectrum, a multimeter, a signal generator on the 2D42 and 2D72, and remote control over USB with SCPI commands.
[README.md](README.md#features) lists the features, and [MANUAL.md](MANUAL.md) tells how to use them.

### Before you install it

- Back up the whole flash of the scope and keep the file.
  With the backup, you can go back to the stock firmware.
- [FLASHING.md](FLASHING.md) tells how to make the backup and how to write the firmware.
- Run `Zero calibration` from the settings list once after the installation.
- Use this firmware at your own risk: read the [disclaimer](README.md#disclaimer).

### Known limits

- The firmware was tried on a 2C72 and on a 2D42.
  The 2C42 and the 2D72 were not tried.
- [UNTESTED.md](UNTESTED.md) lists what was not tried on a device.
- The zero calibration can fail now and then with nothing connected to the inputs.
  The scope then keeps the calibration that it had.
  Run `Zero calibration` again.
- The open gateware for the FPGA is experimental and off by default.

### Files

- `hantek2xx2-fw-*.dfu`: the firmware, for the flasher or dfu-util.
  The `.bin` file is the plain image, and the `.elf` file is for debugging.
- `hantek2xx2-fw-dejavu-*`: the same firmware with the text on the screen in DejaVu Sans.
- `hantek-flash-*`: the flasher, for Linux, Windows and macOS.
- `hantek2xx2-sim-*`: the virtual scope, this firmware on a computer, for the same systems.
- `SHA256SUMS`: the checksums of all the files.
