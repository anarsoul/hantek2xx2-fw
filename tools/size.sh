#!/bin/sh
# Prints the sizes of the sections of the firmware and what is left of
# the RAM for the stack, as a table in Markdown: the workflow puts it
# into the summary of the run. Ends with 1 if the stack is too small.
#
# Usage: tools/size.sh [ELF]
set -eu

elf=${1:-$(dirname "$0")/../target/thumbv7m-none-eabi/release/hantek2xx2-fw}

# The RAM and the area of the application, of memory.x.
ram=65536
flash=286720
# The deepest use of the stack that was seen on a device and 1 KB more.
# The use is what is printed here as left for the stack, less what
# `SYST:STAC?` answers after every screen was opened and after the
# zero calibration (tools/stack.py): 6500 bytes, on 2026-12-15, with
# the interrupts on while `to_trace` runs; 6572 on 2026-12-16 after the
# cursors and the logarithmic scale of the spectrum; 6652 on 2026-12-16
# after the window and the average of the spectrum, with the cursors.
least=7676

arm-none-eabi-size -A "$elf" | awk -v ram=$ram -v flash=$flash -v least=$least '
    $1 ~ /^\.(vector_table|text|rodata|data|bss|uninit)$/ { size[$1] = $2 }
    END {
        if (!size[".text"] || !size[".bss"]) {
            print "no sections found" > "/dev/stderr"
            exit 1
        }
        image = size[".vector_table"] + size[".text"] + size[".rodata"] + size[".data"]
        stack = ram - size[".data"] - size[".bss"] - size[".uninit"]
        print "| Section | Bytes |"
        print "| --- | ---: |"
        print "| .text | " size[".text"] " |"
        print "| .rodata | " size[".rodata"] " |"
        print "| .data | " size[".data"] " |"
        print "| .bss | " size[".bss"] " |"
        print "| Image, of " flash " | " image " |"
        print "| Left for the stack, of " ram " of RAM | " stack " |"
        if (stack < least) {
            print "The stack is too small: " stack " bytes, " least " are needed." > "/dev/stderr"
            exit 1
        }
    }'
