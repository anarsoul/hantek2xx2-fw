#!/usr/bin/env python3
"""Checks where the parts of a slow capture begin, and how long an auto
sweep waits for a trigger.

    tools/check-parts.py [-p PORT] [-n CAPTURES] [parts|both|free|wait]...

At 100 ms/div the firmware reads a capture while it is still taken. The
parts and the complete capture are the same bytes of the FPGA's memory,
noise and all, so the points of the last part are found again in the
complete one, and by how many samples they moved is exact. 0 is right:
see `Fpga::end_from` in src/fpga.rs.

    parts   with channel 1 alone
    both    with both channels
    free    with channel 1 alone, auto sweep, without a trigger
    wait    the time from one capture without a trigger to the next, at
            100 ms/div and 200 ms/div

All four if none is named. Connect the test signal to CH1. It begins
with *RST: the settings of the scope are lost. PORT is as for
tools/scpi.py; needs pyserial.
"""

import argparse
import collections
import statistics
import time

import scpi

# How far the points are looked for, in samples.
FARTHEST = 6
RECORD = 3072


def frame(scope):
    """The next frame: the number of its capture, the x origin and the
    points of each channel. `None` if there is none within 0.9 s."""
    try:
        data = scope.block("WAV:FRAM?")
    except ValueError:
        return None
    head, data = data.split(b"\n", 1)
    fields = head.split(b",")
    lines = []
    for _ in range(int(fields[1])):
        line, data = data.split(b"\n", 1)
        lines.append(line.decode("ascii").split(","))
    channels = []
    for line in lines:
        points = int(line[3])
        channels.append(data[:points])
        data = data[points:]
    return int(fields[0]), float(lines[0][6]), channels


def moves(part, whole):
    """By how many samples `part` lies later in `whole`: every distance at
    which all of its points are the same."""
    inner = part[FARTHEST:-FARTHEST]
    return {d for d in range(-FARTHEST, FARTHEST + 1)
            if whole[FARTHEST + d:][:len(inner)] == inner}


def parts(scope, captures, both, free):
    print("%s, 100 ms/div%s:" % ("Both channels" if both else "Channel 1 alone",
                                 ", no trigger" if free else ""))
    for line in ("*RST", "SOUR:FREQ 5", "TIM:SCAL 0.1",
                 "TRIG:EDGE:LEV -1" if free else "TRIG:SWE NORM",
                 "CHAN2:DISP " + ("ON" if both else "OFF")):
        scope.write(line)
    scope.query("*OPC?")
    found = collections.Counter()
    last, skipped = None, 0
    until = time.monotonic() + 30 + 8 * captures
    while sum(found.values()) < captures:
        if time.monotonic() > until:
            print("  Too few captures. Is the test signal on CH1?")
            break
        new = frame(scope)
        if new is None:
            continue
        number, origin, points = new
        if len(points[0]) == RECORD and last and last[0] == number and len(last[2][0]) < RECORD:
            # With both, the channels have moved alike.
            by = set.intersection(*(moves(a, b) for a, b in zip(last[2], points)))
            if len(by) == 1:
                moved = by.pop()
                found[moved] += 1
                print("  capture %d: part of %d points, moved by %+d, x origin %+.0f ms to %+.0f ms"
                      % (number, len(last[2][0]), moved, last[1] * 1e3, origin * 1e3), flush=True)
            else:
                skipped += 1
                print("  capture %d: %s" % (number, "not to tell" if by else "no such points"),
                      flush=True)
                if skipped > captures:
                    break
        last = new
    print("  moved by: " + (", ".join("%+d in %d" % f for f in sorted(found.items())) or "nothing found"))
    print("  left out: %d" % skipped)


def wait(scope, captures):
    print("No trigger, auto sweep:")
    for scale, rate in ((0.1, 1000), (0.2, 500)):
        # The test signal is 0 V to 2 V.
        for line in ("*RST", "TRIG:EDGE:LEV -1", "TIM:SCAL %g" % scale):
            scope.write(line)
        scope.query("*OPC?")
        times, number = [], None
        until = time.monotonic() + 30 + captures * 12000 / rate
        # The first two may come after a capture with a trigger.
        while len(times) < captures + 3 and time.monotonic() < until:
            new = frame(scope)
            if new and new[0] != number:
                number = new[0]
                times.append(time.monotonic())
        took = [b - a for a, b in zip(times[2:], times[3:])]
        if not took:
            print("  %g ms/div: no captures" % (scale * 1e3))
            continue
        middle = statistics.median(took)
        print("  %g ms/div: %s s from one to the next, median %.2f s: %.0f samples more than a capture"
              % (scale * 1e3, " ".join("%.2f" % t for t in took), middle, middle * rate - RECORD),
              flush=True)
    print("  2048 samples are expected, and 537 or 268 if the wait is 0.54 s.")


def main():
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("-p", "--port")
    parser.add_argument("-n", type=int, default=12, metavar="CAPTURES")
    parser.add_argument("what", nargs="*", metavar="parts|both|free|wait")
    args = parser.parse_args()
    every = ["parts", "both", "free", "wait"]
    what = args.what or every
    if set(what) - set(every):
        parser.error("not known: " + " ".join(sorted(set(what) - set(every))))
    scope = scpi.Scope(args.port or scpi.find_port(), 10)
    print(scope.query("*IDN?"))
    for step in what:
        if step == "wait":
            wait(scope, max(2, args.n // 4))
        else:
            parts(scope, args.n, step == "both", step == "free")
    for error in scope.errors():
        print("error: " + error)


if __name__ == "__main__":
    main()
