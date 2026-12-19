#!/bin/sh
# Prints the sizes of the sections of the firmware and what is left of
# the RAM for the stack, as a table in Markdown: the workflow puts it
# into the summary of the run. Ends with 1 if the stack is too small,
# if .data is too large or if one function has too large a stack frame.
# Tells, without failing, when the image has grown over the places where
# an older stock firmware kept the calibration of the factory.
#
# Usage: tools/size.sh [ELF]
set -eu

elf=${1:-$(dirname "$0")/../target/thumbv7m-none-eabi/release/hantek2xx2-fw}

# The RAM and the area of the application, of memory.x.
ram=65536
flash=475136
# The deepest use of the stack that was seen on a device and 1 KB more.
# The use is what is printed here as left for the stack, less what
# `SYST:STAC?` answers after every screen was opened and after the
# zero calibration (tools/stack.py): 6500 bytes, on 2026-12-15, with
# the interrupts on while `to_trace` runs; 6572 on 2026-12-16 after the
# cursors and the logarithmic scale of the spectrum; 6652 on 2026-12-16
# after the window and the average of the spectrum, with the cursors;
# 6716 on 2026-12-17 after the rows of the afterglow left `Scope`;
# 6796 on 2026-12-17 on a 2C72, not in a step of tools/stack.py, which
# ended at 6516: with the scope running, no key and no command, while
# the probe was moved from a short to the test signal. Which part of
# the code went that deep is not known.
# 6564 on 2026-12-18 on a 2D42 with DejaVu Sans, after the settings
# list on two pages, deepest at its step of tools/stack.py.
least=7820
# The most of .data, whose initial values are in the flash as well as
# in the RAM. A static that starts all zero is in .bss instead; one
# byte that is not zero puts all of it here, as `Settings::START` and
# the `None` of an `Option` (often the niche of an enum within, not 0)
# did with 4.5 KB of `fpga::WAVEFORM` and `fpga::SCREEN`: see
# `fpga::ZeroOption`. 600 bytes on 2026-12-17.
data=1024

arm-none-eabi-size -A "$elf" | awk -v ram=$ram -v flash=$flash -v least=$least -v data=$data '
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
        if (size[".data"] > data) {
            print ".data is too large: " size[".data"] " bytes, at most " data "." > "/dev/stderr"
            exit 1
        }
    }'

# Where the image ends, as `flash::image_end` has it, and what is left
# before the two places where an older stock firmware kept the
# calibration of the factory: the firmware takes it from there for a
# device that has none in the UFM, as long as its image does not reach
# them (`flash::stock`). Not an error when it does: a notice, in the
# table and for the run.
symbol() {
    arm-none-eabi-nm "$elf" | awk -v name="$1" '$3 == name { print $1 }'
}
sidata=$(symbol __sidata)
sdata=$(symbol __sdata)
edata=$(symbol __edata)
if [ -z "$sidata" ] || [ -z "$sdata" ] || [ -z "$edata" ]; then
    echo "no symbols found" >&2
    exit 1
fi
end=$((0x$sidata + 0x$edata - 0x$sdata))
printf '| Image ends at | 0x%08x |\n' "$end"
stock() {
    if [ "$end" -le "$(($2))" ]; then
        printf '| Left before the stock %s at %s | %d |\n' "$1" "$2" "$(($2 - end))"
    else
        printf '| Left before the stock %s at %s | none: no longer read |\n' "$1" "$2"
        printf '::warning title=Stock calibration::The image ends at 0x%08x, past the stock %s at %s: this build no longer reads it from the flash of the processor.\n' \
            "$end" "$1" "$2" >&2
    fi
}
stock CaliParam 0x08059800
stock "current ranges" 0x0805c000

# The largest stack frame of one function, which the prologue makes
# room for with `sub sp`. The deepest use above is of the build that ran
# on the device; a frame that grows that much with another compiler or
# opt-level is not seen there. With `opt-level = "z"` the frame of
# `ui::run` was 17 KB, as `Scope::new` was made on the stack before it
# was moved into the future: more than there is, and it overwrote the
# tasks in .bss. The largest are about 3 KB.
frame=4096

arm-none-eabi-objdump -d -C --no-show-raw-insn "$elf" | awk -F '\t' -v frame=$frame '
    function number(s) {
        sub(/^#/, "", s)
        return s + 0
    }
    /^[0-9a-f]+ <.*>:$/ {
        name = substr($0, index($0, "<") + 1)
        sub(/>:$/, "", name)
        n = 0
        size = 0
        delete reg
        next
    }
    # The prologue: the first instructions of a function.
    ++n > 16 { next }
    $2 ~ /^(movw|mov\.w|mov)$/ && $3 ~ /^[a-z0-9]+, #[0-9]+/ {
        split($3, op, ", ")
        reg[op[1]] = number(op[2])
    }
    $2 ~ /^(sub|subw|sub\.w)$/ && $3 ~ /^sp, / {
        k = split($3, op, ", ")
        last = op[k]
        sub(/[ \t].*/, "", last)
        size += last ~ /^#/ ? number(last) : reg[last]
        if (size > largest) {
            largest = size
            largest_name = name
        }
    }
    END {
        print "| Largest stack frame, of at most " frame " | " largest " |"
        if (largest > frame) {
            print "A stack frame is too large: " largest " bytes, in " largest_name "." > "/dev/stderr"
            exit 1
        }
    }'
