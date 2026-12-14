#!/bin/sh
# Writes an ELF to the device through Hantek's DFU bootloader and starts
# it. Enter DFU mode first: hold F1 while turning the device on.
# See docs/bootloader.md.
set -eu

[ $# -eq 1 ] || { echo "usage: $0 <elf>" >&2; exit 2; }
elf=$1
bin=${elf}.bin

"$(dirname "$0")/elf2bin.sh" "$elf" "$bin"

exec dfu-util -d 0483:df11 -a 0 -s 0x08005000:leave -D "$bin"
