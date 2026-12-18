#!/bin/sh
# Builds the firmware and packs it into a .dfu file for Hantek's
# bootloader: for the flasher of flasher/, ST's DfuSe Demo, or
#
#     hantek-flash flash target/hantek2xx2-fw.dfu
#     dfu-util -a 0 -D target/hantek2xx2-fw.dfu
#
# The device has to be in DFU mode: hold F1 while turning it on.
#
# The arguments go to `cargo build`, as in
#
#     tools/build-dfu.sh --features dejavu
set -eu

cd "$(dirname "$0")/.."
name=hantek2xx2-fw
elf=target/thumbv7m-none-eabi/release/$name

cargo build --release "$@"
tools/elf2bin.sh "$elf" "$elf.bin"
python3 tools/mkdfu.py "$elf.bin" "target/$name.dfu"
