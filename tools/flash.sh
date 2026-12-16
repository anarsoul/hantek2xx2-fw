#!/bin/sh
# Writes an ELF to the device through Hantek's DFU bootloader with the
# flasher of flasher/, and starts it. Enter DFU mode first: hold F1 while
# turning the device on. See "Flashing" in README.md.
#
# HANTEK_FLASH names a hantek-flash to use instead of the one built from
# flasher/, as one of the builds of GitHub Actions.
set -eu

[ $# -eq 1 ] || { echo "usage: $0 <elf>" >&2; exit 2; }
elf=$1
bin=${elf}.bin
root=$(cd "$(dirname "$0")/.." && pwd)

"$root/tools/elf2bin.sh" "$elf" "$bin"
# The flasher runs from flasher/, where it is built for the computer.
bin=$(cd "$(dirname "$bin")" && pwd)/$(basename "$bin")

if [ -n "${HANTEK_FLASH:-}" ]; then
    exec "$HANTEK_FLASH" flash "$bin"
fi
# From flasher/: its .cargo/config.toml builds for the computer, the one
# at the top for the scope.
cd "$root/flasher"
exec cargo run --quiet --release --locked -p hantek2xx2-flash --bin hantek-flash -- flash "$bin"
