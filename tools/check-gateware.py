#!/usr/bin/env python3
"""Captures with gateware/second.v of hantek2xx2-gw in the SRAM of the FPGA.

    tools/check-gateware.py [-p PORT] [--load] [--save FOLDER]

For a build with the feature `fpga-load` and FPGA_LOAD_BIT=fpga/second.bit.
With --load it loads the gateware first, which erases the SRAM of the FPGA:
read "Loading the SRAM" in docs/fpga.md, and take the probes off. Without
it the gateware has to run already. Turn the scope off and on afterwards:
Hantek's design is there again.

It looks at three things:

    pattern   the FPGA writes a known pattern in place of the ADC: whether
              the memory and the way to the computer are right
    offset    the mean code against the offset DAC of channel 1, with both
              edges of the clock of the ADC: whether the ADC is read at all
    edges     captures around the code 128, where all bits change at once.
              Both inputs are at GND, so a code far from the others is a
              bit that was taken too early or too late. The edge with no
              such codes is the right one.

The exit status is 1 if the pattern is wrong. Needs pyserial.
"""

import argparse
import collections
import os
import statistics
import sys

import scpi

RING = 6144
# Bits of register 16.
INVERTED, PATTERN = 1, 2
# Codes further than this from the median of a capture are counted as wrong.
NEAR = 6
# The captures around the middle, and the offset from one to the next.
CAPTURES, STEP = 24, 32


def capture(scope, offset, test, save=None):
    scope.write("DIAG:FPGA:CAPT %d,%d" % (offset, test))
    data = b"".join(scope.block("DIAG:FPGA:CAPT? %d" % half) for half in (0, 1))
    errors = scope.errors()
    if errors or len(data) != RING:
        sys.exit("No capture: %d bytes, %s" % (len(data), "; ".join(errors)))
    if save:
        with open(os.path.join(save, "offset%05d-test%d.bin" % (offset, test)), "wb") as out:
            out.write(data)
    return data


def pattern(scope, save):
    want = bytes((a ^ a >> 8) & 0xFF for a in range(RING))
    right = True
    for test in (PATTERN, PATTERN | INVERTED):
        got = capture(scope, 32768, test, save)
        wrong = [a for a in range(RING) if got[a] != want[a]]
        print("pattern, register 16 %d: %s" % (test, "right" if not wrong else
              "%d bytes wrong, the first at %d: %02x and not %02x"
              % (len(wrong), wrong[0], got[wrong[0]], want[wrong[0]])))
        right &= not wrong
    return right


def far(data):
    middle = statistics.median_low(data)
    return [code for code in data if abs(code - middle) > NEAR]


def sweep(scope, save):
    """The mean code at a few offsets. Returns the offset for the code 128
    with each edge, `None` if there is none."""
    offsets = [0, *range(4096, 65536, 4096), 65535]
    found = []
    print("offset: mean code (lowest..highest, codes far from the median)")
    rows = []
    for test in (0, INVERTED):
        means = []
        for offset in offsets:
            data = capture(scope, offset, test, save)
            means.append(statistics.fmean(data))
            rows.append("%6.1f (%3d..%3d, %4d)" % (means[-1], min(data), max(data), len(far(data))))
        place = None
        for (a, low), (b, high) in zip(zip(offsets, means), zip(offsets[1:], means[1:])):
            if (low - 128) * (high - 128) <= 0 and low != high:
                place = round(a + (128 - low) / (high - low) * (b - a))
        found.append(place)
    for n, offset in enumerate(offsets):
        print("  %5d: %s   inverted %s" % (offset, rows[n], rows[n + len(offsets)]))
    return found


def edges(scope, places, save):
    for test, place in enumerate(places):
        name = "clock inverted" if test else "clock as it is"
        if place is None:
            print("edges, %s: the code 128 was not found" % name)
            continue
        codes = collections.Counter()
        wrong = collections.Counter()
        for n in range(CAPTURES):
            offset = place + (n - CAPTURES // 2) * STEP
            data = capture(scope, min(max(offset, 0), 65535), test, save)
            codes.update(data)
            wrong.update(far(data))
        total = CAPTURES * RING
        print("edges, %s, around offset %d: %d codes of %d far from the median%s"
              % (name, place, sum(wrong.values()), total,
                 ": " + " ".join("%d*%d" % c for c in wrong.most_common(8)) if wrong else ""))
        print("  the codes: " + " ".join("%d*%d" % c for c in sorted(codes.most_common(12))))


def main():
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("-p", "--port")
    parser.add_argument("--load", action="store_true")
    parser.add_argument("--save", metavar="FOLDER", help="keep every capture there")
    args = parser.parse_args()
    if args.save:
        os.makedirs(args.save, exist_ok=True)
    scope = scpi.Scope(args.port or scpi.find_port(), 10)
    print(scope.query("*IDN?"))
    scope.errors()
    if args.load:
        scope.write("DIAG:FPGA:LOAD")
    answer = scope.query("DIAG:FPGA:LOAD?")
    print(answer)
    errors = scope.errors()
    if errors or "VERS 475702" not in answer:
        sys.exit("gateware/second.v does not run. " + "; ".join(errors))
    right = pattern(scope, args.save)
    edges(scope, sweep(scope, args.save), args.save)
    sys.exit(0 if right else 1)


if __name__ == "__main__":
    main()
