# Flashing

How to write this firmware to a Hantek 2C42, 2C72, 2D42 or 2D72, and
how to go back to the stock firmware. Read the disclaimer in
[README.md](README.md) first.

The firmware is written through Hantek's bootloader, which stays on the
device. Put the device in DFU mode first: hold `F1` while turning it on.
It then shows up on USB as `0483:df11`, and the screen stays dark.

Do not unplug the device before the flasher or dfu-util says that it is
done.

## With the flasher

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

The firmware keeps its settings and its zero calibration in
`0x0805e000..0x08060000` across writes. To start from the default
settings and without a zero calibration, add `--erase-settings`: after the
write, the flasher erases those four pages, and only those (in the
window, tick the box in the question before the write). The stock
firmware's settings and the calibration of the scope are not touched:

    hantek-flash flash hantek2xx2-fw.dfu --erase-settings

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

## With dfu-util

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
