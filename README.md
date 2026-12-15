# hantek2xx2-fw

An open firmware, in Rust on [embassy](https://embassy.dev), for the Hantek
2C42, 2C72, 2D42 and 2D72 handheld scopes. It replaces Hantek's application
and keeps Hantek's DFU bootloader, so the stock firmware can be put back.

It is a skeleton so far: it does not work as a scope yet. [docs/](docs/README.md)
describes the hardware and the stock firmware.

## Building

Every commit on `main` is built by GitHub Actions
(`.github/workflows/build.yml`). The run's artifact has the `.dfu` file,
the plain image and the ELF file: open the run under "Actions" on GitHub
and download it. To build the firmware yourself:

Needs [rustup](https://rustup.rs); it installs the toolchain and the target
named in `rust-toolchain.toml` on the first build.

    cargo build --release

## Flashing

Needs `dfu-util` and `arm-none-eabi-objcopy` (or `rust-objcopy` from
cargo-binutils).

Put the device in DFU mode: hold F1 while turning it on. It then shows up
on USB as `0483:df11`.

Before the first write, read the whole flash into a file and keep it. Read
it twice and compare, the bootloader has no checksum of its own:

    dfu-util -d 0483:df11 -a 0 -s 0x08000000:0x80000 -U backup.bin
    dfu-util -d 0483:df11 -a 0 -s 0x08000000:0x80000 -U backup2.bin
    cmp backup.bin backup2.bin

Then write the firmware; the device leaves DFU mode and starts it:

    cargo run --release

`tools/build-dfu.sh` makes `target/hantek2xx2-fw.dfu` instead (needs
`python3`), for ST's DfuSe Demo on Windows or for
`dfu-util -a 0 -D target/hantek2xx2-fw.dfu`.

## Remote control

The scope accepts SCPI commands on its USB serial port. See
[docs/scpi.md](docs/scpi.md) for the commands. `tools/scpi.py` (needs
pyserial) sends them from the command line and saves a capture as CSV:

    tools/scpi.py '*IDN?'
    tools/scpi.py SING '*OPC?' --csv capture.csv

## Going back to the stock firmware

The bootloader checks F1 before it looks at the application, so DFU mode
works whatever this firmware does. This firmware writes only
`0x08005000..0x0804b000`; the settings saved by the stock application and
the calibration are outside of that and stay as they were.

In DFU mode, from the backup made above:

    dd if=backup.bin of=stock_app.bin bs=1024 skip=20 count=280
    dfu-util -d 0483:df11 -a 0 -s 0x08005000:leave -D stock_app.bin

Or from a `.dfu` file from Hantek. ST's DfuSe Demo takes it as it is.
dfu-util does not (the file names product `0000`, the device is `df11`), so
take the image out of the file first:

    tail -c +294 firmware.dfu | head -c -16 > stock_app.bin
    dfu-util -d 0483:df11 -a 0 -s 0x08005000:leave -D stock_app.bin

Do not unplug the device before dfu-util reports "File downloaded
successfully".

## License

The firmware is under GPL-3.0-or-later, see [LICENSE](LICENSE). The
documentation in `docs/` is under CC-BY-SA 4.0, see
[docs/LICENSE](docs/LICENSE).
