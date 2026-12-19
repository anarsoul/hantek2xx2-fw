#!/bin/sh
# Makes the plain image of an ELF, as it goes to 0x08005000, and checks
# that it fits. See docs/bootloader.md.
set -eu

[ $# -eq 2 ] || { echo "usage: $0 <elf> <bin>" >&2; exit 2; }
elf=$1
bin=$2
base=$((0x08005000))
limit=$((0x0807a000))

if command -v arm-none-eabi-objcopy >/dev/null; then
    objcopy=arm-none-eabi-objcopy
elif command -v rust-objcopy >/dev/null; then
    objcopy=rust-objcopy
else
    echo "$0: neither arm-none-eabi-objcopy nor rust-objcopy found" >&2
    exit 1
fi

"$objcopy" -O binary "$elf" "$bin"

size=$(wc -c < "$bin")
if [ "$size" -eq 0 ]; then
    echo "$0: $elf gives an empty image" >&2
    exit 1
fi
if [ $((base + size)) -gt "$limit" ]; then
    echo "$0: image of $size bytes reaches past $(printf 0x%08x "$limit")" >&2
    exit 1
fi
