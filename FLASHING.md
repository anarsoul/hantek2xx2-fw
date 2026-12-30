# Flashing

How to write this firmware to a Hantek 2C42, 2C72, 2D42 or 2D72, and how to go back to the stock firmware.
Read the disclaimer in [README.md](README.md) first.

The firmware is written over USB in DFU mode: hold `F1` while turning the scope on.
The screen stays dark in this mode.
DFU mode is a part of Hantek's bootloader, which this firmware does not replace, so it works whatever firmware is on the scope.

> [!IMPORTANT]
> Back up the whole flash before you write this firmware for the first time, and keep the file.
> The firmware overwrites the settings and the saved waveforms of the stock firmware, and only the backup brings them back.
> A backup fits only the scope it was made on.

Do not unplug the scope or turn it off before a write is done.

## With the flasher

The flasher of this project runs on Linux, Windows and macOS.
It has two programs that do the same: `hantek-flash-gui`, with a window, and `hantek-flash`, for the command line.

### Getting the flasher ready

1. Download the firmware, `hantek2xx2-fw-*.dfu`, and the `hantek-flash-*` file of your system from the [releases](https://github.com/anarsoul/hantek2xx2-fw/releases).
   Use the flasher of the same release as the firmware.
2. Unpack the flasher.
   It does not need to be installed.
3. Let it open the scope:
   - Linux: install the udev rule `60-hantek2xx2-dfu.rules` from the archive, as the file says, then enter DFU mode again.
   - Windows: in DFU mode, start [Zadig](https://zadig.akeo.ie), choose the device with the USB ID `0483` `DF11` and install the WinUSB driver.
     If the device is not shown, turn on "List All Devices" in "Options".
     ST's DfuSe Demo does not see the scope after this.
   - macOS: no driver is needed.
     The application is not signed: open it the first time with right click, `Open`.

To build the flasher from the source instead, run `cargo build --release` in `flasher/`.
The programs are then in `flasher/target/<target>/release/`.

### In the window

1. Start `hantek-flash-gui` (`Hantek Flasher.app` on macOS).
2. Connect the scope with the USB cable and put it in DFU mode.
   The first line changes to `Scope in DFU mode at USB ...`.
3. Before the first write, click `Back up the flash` and choose where to save the file.
   Wait for `Saved 524288 bytes to ... Keep this file.` in the log.
4. Click `Write firmware`, choose the `.dfu` file, and click `Write`.
   The button is `Write without a backup` if this program has not saved a backup yet.
5. Wait for `The firmware was started.` in the log.
   This takes about 50 s.

To start with the default settings, tick `Also erase the settings and the zero calibration` before you click `Write`.
To stay in DFU mode after a write, clear `Start the firmware after a write`; `Start the firmware` leaves DFU mode later.

If something does not work:

- The window does not find the scope: check that the screen of the scope is dark, and enter DFU mode again.
  Try another cable or USB port.
- The log says that the device cannot be opened: see step 3 of [Getting the flasher ready](#getting-the-flasher-ready).
- A write failed: click `Write firmware` again.
  If the window no longer finds the scope, enter DFU mode again first.
- The window does not open or is empty: start it with `hantek-flash-gui --fallback-adapter`, which draws without the GPU.

### On the command line

Put the scope in DFU mode, make a backup before the first write, then write the firmware:

    hantek-flash backup backup.bin
    hantek-flash flash hantek2xx2-fw.dfu

The scope then starts the new firmware.
Options of `flash`:

- `--erase-settings`: start with the default settings and without a zero calibration.
- `--no-leave`: stay in DFU mode after the write.

Other commands:

- `hantek-flash list`: show the devices in DFU mode.
- `hantek-flash check FILE`: show what a file would write; no device is needed.
- `hantek-flash leave`: start the firmware without writing.

From the source, `cargo run --release` builds the firmware and writes it with the flasher.

### After the first installation

Run `Zero calibration` from the settings list once, with nothing connected to the inputs.
See [MANUAL.md](MANUAL.md#settings-list).

### What is kept

An update keeps the settings, the zero calibration, the saved arbitrary waveforms and the copy of the factory calibration.
If you chose to erase the settings, the zero calibration is erased with them: run `Zero calibration` again.
The flasher never writes the bootloader.
The calibration in the FPGA is not touched either.

## Going back to the stock firmware

Put the scope in DFU mode and restore your backup.
This brings back the stock firmware with its settings and saved waveforms.

- In the window: click `Restore a backup`, choose the file, and click `Restore`.
- On the command line: `hantek-flash restore backup.bin`.

Without a backup, write a `.dfu` file from Hantek the same way as this firmware, for example `hantek-flash flash HantekHTX2021090901.dfu`.
The stock firmware may then read parts of this firmware as its settings, so do this only if there is no backup.
This is lost:

- The settings, the saved waveforms and the saved capture of the stock firmware.
- Its second copy of the self-calibration.
  The first one is in the FPGA, and a new self-calibration writes both.
- On a 2D42 or 2D72, the four arbitrary waveforms of the generator.
  They are the same on every device: a backup of another one has them at `0x0805a000..0x0805c000`.
- On some older scopes, the factory calibration and the serial number, which are then not in the FPGA.
  The backup may be their only copy.
  This firmware copies them at its first start if its image does not cover them.
  If the serial number is missing in this firmware, send them from the backup with `tools/scpi.py --factory-load backup.bin`.
  See "The copies in the flash of the MCU" in [docs/calibration.md](docs/calibration.md).

## With dfu-util

> [!WARNING]
> dfu-util does not check addresses: with a wrong one it overwrites the bootloader.

Back up the flash twice and compare the files, because the bootloader sends no checksum:

    dfu-util -d 0483:df11 -a 0 -s 0x08000000:0x80000 -U backup.bin
    dfu-util -d 0483:df11 -a 0 -s 0x08000000:0x80000 -U backup2.bin
    cmp backup.bin backup2.bin

Build the firmware and write it (needs `arm-none-eabi-objcopy` or `rust-objcopy`):

    cargo build --release
    tools/elf2bin.sh target/thumbv7m-none-eabi/release/hantek2xx2-fw fw.bin
    dfu-util -d 0483:df11 -a 0 -s 0x08005000:leave -D fw.bin

Or write a `.dfu` file, from the releases or from `tools/build-dfu.sh`; ST's DfuSe Demo on Windows takes it too:

    dfu-util -a 0 -D hantek2xx2-fw.dfu

To go back to the stock firmware, write the backup without its first 20 KB, the bootloader:

    dd if=backup.bin of=stock_app.bin bs=1024 skip=20
    dfu-util -d 0483:df11 -a 0 -s 0x08005000:leave -D stock_app.bin

ST's DfuSe Demo takes a `.dfu` file from Hantek directly.
With dfu-util, take the image out of the file first, because the file has another product ID:

    tail -c +294 firmware.dfu | head -c -16 > stock_app.bin
    dfu-util -d 0483:df11 -a 0 -s 0x08005000:leave -D stock_app.bin
