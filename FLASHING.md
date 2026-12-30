# Flashing

How to write this firmware to a Hantek 2C42, 2C72, 2D42 or 2D72, and how to go back to the stock firmware.
Read the disclaimer in [README.md](README.md) first.

> [!TIP]
> Back up the whole flash before you write this firmware for the first time, and keep the file.
> This firmware overwrites the pages where the stock firmware keeps its settings and saved waveforms (`0x0804b000..0x0805e000`), and its copy of the self-calibration (`0x0806f000`).
> The backup brings the stock firmware back with all of it.
> Without one, only the settings and saved waveforms are lost: see [Going back to the stock firmware](#going-back-to-the-stock-firmware).
> A backup fits only the scope it was made on.
> How to make it: [in the window of the flasher](#in-the-window), [on the command line](#on-the-command-line) or [with dfu-util](#with-dfu-util).

The firmware is written through Hantek's bootloader, which stays on the device.
Put the device in DFU mode first: hold `F1` while turning it on.
It then shows up on USB as `0483:df11`, and the screen stays dark.

Do not unplug the device before the flasher or dfu-util says that it is done.

## With the flasher

`flasher/` has a flasher of this project for Linux, Windows and macOS, as two programs that do the same:

- `hantek-flash-gui`, with a window: see [In the window](#in-the-window).
- `hantek-flash`, for the command line: see [On the command line](#on-the-command-line).

### Getting the flasher ready

Download the `hantek-flash-*` file of your system from the [releases](https://github.com/anarsoul/hantek2xx2-fw/releases), where the firmware is too, `hantek2xx2-fw-*.dfu`.
For the newest build of `main`, open the latest run of "Build" under "Actions" on GitHub and download the artifact of the same name.
Unpack it; nothing has to be installed:

- Linux (x86_64, aarch64): a `.tar.gz` with both programs and the udev rule.
- Windows (x86_64): a `.zip` with `hantek-flash.exe` and `hantek-flash-gui.exe`.
- macOS (Apple silicon, Intel): a `.zip` with `Hantek Flasher.app`, the window, and `hantek-flash`.
  The application is not signed by a developer: open it the first time with right click, `Open`.

Or build them yourself:

    cd flasher
    cargo build --release

The programs are then in `flasher/target/<target>/release/`.

The system has to let the programs open the device:

- Linux: install the udev rule `60-hantek2xx2-dfu.rules` (in the `.tar.gz`, and in `flasher/` of the source; the file says how), then enter DFU mode again.
- Windows: install the WinUSB driver for the device once, with [Zadig](https://zadig.akeo.ie):
  in DFU mode, choose the device with the USB ID `0483` `DF11` ("List All Devices" in "Options" if it is not shown), WinUSB, and "Install Driver" or "Replace Driver".
  This replaces the driver of ST's DfuSe Demo if that was installed, which then no longer sees the device.
- macOS: nothing.

### In the window

To write the firmware for the first time:

1. Start `hantek-flash-gui` (`Hantek Flasher.app` on macOS).
2. Connect the scope to the computer with the USB cable, and put it in DFU mode: hold `F1` while turning it on.
   The window finds it within a second or two, and the first line changes from `No scope in DFU mode.` to `Scope in DFU mode at USB ...`.
   The buttons can be used only then.
   If more than one device is in DFU mode, choose the scope in the list on that line.
3. Click `Back up the flash`, and choose where to save the file.
   The flasher reads the flash twice, and saves the file only if both reads are the same.
   Wait for `Saved 524288 bytes to ... Keep this file.` in the log, the large area in the middle of the window.
   The flasher never overwrites a file: if one with this name exists, choose another name.
4. Click `Write firmware`, and choose the `hantek2xx2-fw-*.dfu` file.
   Nothing is written yet: the window shows the name of the file and asks first.
5. Click `Write`.
   The bar at the bottom shows the progress; the whole firmware takes about 50 s.
   Do not unplug the scope or turn it off meanwhile.
6. Wait for `The firmware was started.` in the log.
   The scope has left DFU mode and runs the new firmware, and the first line says again that there is no scope in DFU mode.

To update the firmware later, do the same without step 3.

| Control | What it does |
| --- | --- |
| `Back up the flash` | Reads the whole flash into a file. The scope stays in DFU mode. |
| `Write firmware` | Writes a firmware from a `.dfu` or `.bin` file, after a question. |
| `Restore a backup` | Writes a backup back, after a question: see [Going back to the stock firmware](#going-back-to-the-stock-firmware). |
| `Start the firmware` | Leaves DFU mode without writing anything. |
| `Start the firmware after a write` | On by default. Clear it to stay in DFU mode after `Write firmware` and `Restore a backup`. |
| `Also erase the settings and the zero calibration` | In the question of `Write firmware`, off each time. Tick it to start from the default settings: see [What is kept](#what-is-kept). |

The window shows a reminder to back up the flash until it has saved a backup.
Until then, the question before a write also warns that there is no backup, and its button is `Write without a backup` in place of `Write`.
That button writes anyway, and the window does not warn there again (the reminder stays).
A backup made with `hantek-flash` or dfu-util does not count: the window does not know of it.
The window keeps both in a file `hantek-flash-gui/config` in `~/.config` (or `$XDG_CONFIG_HOME`) on Linux, `~/Library/Application Support` on macOS and `%APPDATA%` on Windows.
Delete the file to be asked again.

If something does not work:

- The window does not find the scope: check that its screen is dark, as it is in DFU mode, and enter DFU mode again.
  Try another cable or USB port.
- An error in the log says that the device cannot be opened: do what [Getting the flasher ready](#getting-the-flasher-ready) says for your system.
- A write failed: the bootloader is still there.
  Click `Write firmware` again; if the window no longer finds the scope, enter DFU mode again first.
- The window does not open, or shows nothing: start it with `hantek-flash-gui --fallback-adapter`, which draws without the GPU.

### On the command line

Before the first write, back up the whole flash and keep the file: it is the only way back to the stock firmware with its settings.
The flasher reads it twice and saves it only if both reads are the same:

    hantek-flash backup backup.bin

Then write the firmware.
The flasher writes the pages that do not hold it already, reads them back, and the device leaves DFU mode and starts it (`--no-leave` to stay in DFU mode).
A write of the whole firmware takes about 50 s:

    hantek-flash flash hantek2xx2-fw.dfu

To start from the default settings and without a zero calibration, add `--erase-settings`:

    hantek-flash flash hantek2xx2-fw.dfu --erase-settings

`hantek-flash check FILE` says what a file would write without a device, `hantek-flash leave` starts the firmware without writing, and `hantek-flash list` shows the devices in DFU mode.

From the source, `cargo run --release` builds the firmware and writes it the same way (`tools/flash.sh`):
it builds the flasher from `flasher/` on the first run, or takes the one that `HANTEK_FLASH` names.

### What is kept

This is the same for the window and the command line.

The firmware keeps its copy of the factory calibration (`0x08079000..0x0807a000`, see below), the arbitrary waveforms saved in its slots (`0x0807a000..0x0807c000`), its settings and its zero calibration (`0x0807c000..0x08080000`) at the end of the flash, across writes.
With `--erase-settings`, or the box ticked in the window, the flasher erases those last eight pages after the write, and only those.
Run `Zero calibration` again afterwards.
The saved waveforms and the copy of the factory calibration stay; `SOUR:ARB:CLE` and `CAL:FACT:CLE` erase them.
The calibration of the scope is in the FPGA, not in this flash, and is not touched.

The flasher takes the `.dfu` file or the plain `.bin` image, and refuses one that reaches outside `0x08005000..0x08079000`.
A flasher of a build before this layout refuses an image past `0x0804b000`: update the flasher too.

The bootloader is never written: not by a write of the firmware, and not by a restore either, which writes a backup back from `0x08005000` to the end.
Restore only a backup of the same scope: the stock firmware keeps a copy of a part of the scope's calibration at `0x0806f000`, and a backup of another scope has that scope's copy.

## With dfu-util

Needs `dfu-util`, and `arm-none-eabi-objcopy` (or `rust-objcopy` from cargo-binutils) for the plain image. dfu-util checks no address:
what it is told to write, it writes, the bootloader too.

Before the first write, read the whole flash into a file and keep it.
Read it twice and compare, the bootloader has no checksum of its own:

    dfu-util -d 0483:df11 -a 0 -s 0x08000000:0x80000 -U backup.bin
    dfu-util -d 0483:df11 -a 0 -s 0x08000000:0x80000 -U backup2.bin
    cmp backup.bin backup2.bin

Then write the firmware; the device leaves DFU mode and starts it:

    cargo build --release
    tools/elf2bin.sh target/thumbv7m-none-eabi/release/hantek2xx2-fw fw.bin
    dfu-util -d 0483:df11 -a 0 -s 0x08005000:leave -D fw.bin

`tools/build-dfu.sh` makes `target/hantek2xx2-fw.dfu` (needs `python3`), for the flasher, for ST's DfuSe Demo on Windows or for `dfu-util -a 0 -D target/hantek2xx2-fw.dfu`.

## Going back to the stock firmware

The bootloader checks F1 before it looks at the application, so DFU mode works whatever this firmware does.
This firmware may take all of `0x08005000..0x08079000`, which includes the pages where the stock application saves its settings, captures and arbitrary waveforms (`0x0804b000..0x0805e000`) and its copy of a part of the calibration (`0x0806f000`).
It saves its copy of the factory calibration, its own waveforms, settings and zero calibration in `0x08079000..0x08080000`.
The calibration of the scope that the stock firmware uses first is in the FPGA and is not touched.

In DFU mode, with the flasher: write the backup made above back.
This puts back the stock application with its saved settings, and leaves the bootloader as it is.
This is the way back.
In the window, click `Restore a backup`, choose the backup, and click `Restore`.
On the command line:

    hantek-flash restore backup.bin

A `.dfu` file from Hantek puts back the stock application only.
The pages where it saves its settings may then hold a part of this firmware, which the stock application reads as its settings:
use it only if there is no backup.
What is lost without a backup:

- The stock firmware's settings, its saved waveforms and its kept capture.
- Its copy of the self-calibration at `0x0806f000`.
  The stock firmware reads the first copy from the FPGA, which this firmware does not touch, and its self-calibration makes the copy again.
- On a 2D42 or 2D72, the four arbitrary waveforms of the generator.
  They are the same on every device: they can be taken from a backup of another one, from `0x0805a000..0x0805c000`.
- On a scope calibrated at the factory by an older stock firmware, the factory calibration and the serial number may be only at `0x08059800` and not in the FPGA.
  The stock firmware reads them there when the FPGA has none.
  On such a scope, the backup is their only copy: nothing makes them again.
  This firmware copies them to its own pages at the first start and uses the copy, as long as its image is small enough not to cover them:
  `0x08059800` is 338 KB into the image area.
  A later version that is larger cannot do this on a scope that did not run a smaller one before.
  Then send them from the backup: `tools/scpi.py --factory-load backup.bin` (`CAL:FACT` in [docs/scpi.md](docs/scpi.md)).
  Without them, such a scope has no serial number in `*IDN?` and on USB.

In the window, click `Write firmware` and choose Hantek's file.
On the command line:

    hantek-flash flash HantekHTX2021090901.dfu

With dfu-util, from the backup made above, all of it from `0x08005000` to the end of the flash:

    dd if=backup.bin of=stock_app.bin bs=1024 skip=20
    dfu-util -d 0483:df11 -a 0 -s 0x08005000:leave -D stock_app.bin

Or from a `.dfu` file from Hantek.
ST's DfuSe Demo takes it as it is. dfu-util does not (the file names product `0000`, the device is `df11`), so take the image out of the file first:

    tail -c +294 firmware.dfu | head -c -16 > stock_app.bin
    dfu-util -d 0483:df11 -a 0 -s 0x08005000:leave -D stock_app.bin
