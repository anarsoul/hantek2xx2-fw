#!/usr/bin/env python3
"""Compares a scope with gateware/third.v of hantek2xx2-gw in its FPGA with
the same scope with Hantek's design.

    tools/check-third.py [-p PORT] [-d FOLDER] [-n COUNT] PART...

For a build with the feature `fpga-diag`, and with the setting `Open gateware`
off. The parts open, signal1, signal2 and generator do without the feature, with
the gateware loaded at start by that setting. For a build with another fpga/third.bit give a FOLDER of its own, with
Hantek's results copied to it.
Do each part with Hantek's design, as the scope has it after it was turned
on, and with the gateware, in any order:

    load     loads the gateware, which erases the SRAM of the FPGA: read
             "Loading the SRAM" in docs/fpga.md, and take the probes off
    link     COUNT reads of the version and COUNT starts, 100000 if not
             given, each sent once: how many were not heard
    pattern  the gateware only: a known pattern in place of the ADC, whether
             the memory, the addresses and the way to the computer are right
    open     nothing at the inputs: 0 V at every V/div, moved by the offsets.
             A relay clicks between 200 mV/div and 500 mV/div
    signal1  the test signal at CH1, probe at 1X: V/div, frequency, the
             trigger, wrong codes at every clock of the ADC, and the time
             between its two halves with the interleaved sampling
    signal2  the same at CH2
    generator  a scope with a generator only, 2D42 or 2D72: its output at CH1
             by a cable, probe at 1X: off, amplitudes, offsets, frequencies,
             waves, how far a sine is from a sine, and many changes of the
             settings. See docs/generator-test.md

The results are kept in FOLDER, target/check-third if not given, a file for
each part and design. When the other design's is there too, the two are
compared: a line with `!` is one where they differ by more than they should,
or that is wrong by itself, and the exit status is 1 then. The scope is set to
*RST at the beginning of a part and its settings are lost. Turn it off and on
at the end: Hantek's design is there again. Needs pyserial.
"""

import argparse
import cmath
import json
import math
import os
import random
import statistics
import sys

import scpi

TOP = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RING = 6144
# Bits of register 16.
TURNED1, PATTERN, TURNED2 = 1, 2, 4
SCALES = (0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1, 2, 5, 10)
# A sample this far from both of its neighbours is a wrong code, or a spike.
SPIKE = 12
# The clocks of the ADC in MHz, and what `ACQ:SRAT:MAX` takes for them.
RATES = (("125", "2.5e8"), ("100", "2e8"), ("71.4", "1.43e8"), ("38.5", "7.7e7"))


class Results:
    """What was measured, by name: the value, how far the two designs may be
    apart, and the limits it has by itself."""

    def __init__(self):
        self.values = {}
        self.wrong = 0

    def add(self, name, value, near=None, low=-math.inf, high=math.inf):
        good = low <= value <= high
        self.wrong += not good
        self.values[name] = (value, near)
        print("%s %-46s %12.5g" % (" " if good else "!", name, value), flush=True)

    def compare(self, other, ours):
        print("\n  %-46s %12s %12s" % ("", "Hantek", "third"))
        for name, (value, near) in self.values.items():
            if name not in other or near is None:
                continue
            pair = (other[name][0], value) if ours else (value, other[name][0])
            good = abs(pair[0] - pair[1]) <= near
            self.wrong += not good
            print("%s %-46s %12.5g %12.5g" % (" " if good else "!", name, *pair))


def ask(scope, *lines):
    """Sends the lines, and stops if one was refused."""
    for line in lines:
        scope.write(line)
    errors = scope.errors()
    if errors:
        sys.exit("%s: %s" % (", ".join(lines), "; ".join(errors)))


def measure(scope, item, ch, captures=5):
    """The median of some new captures."""
    values = []
    for _ in range(captures):
        scope.write("WAV:SNAP")
        scope.query("WAV:SEQ?")
        values.append(float(scope.query("MEAS:ITEM? %s,CHAN%d" % (item, ch))))
    return statistics.median(values)


def raw(scope, ch):
    """The bytes of a new capture as the ADC gave them."""
    scope.write("WAV:SOUR CHAN%d" % ch)
    scope.write("WAV:SNAP")
    return scope.block("WAV:RAW?")


def third(scope):
    """Whether the gateware runs."""
    return scope.query("SYST:GAT?").endswith(",1")


def diagnostics(scope):
    """Whether the build has the feature `fpga-diag`."""
    scope.query("DIAG:FPGA:LOAD?")
    return not any(e.startswith("-113") for e in scope.errors())


def load(scope, results, _):
    if third(scope):
        sys.exit("The gateware runs already.")
    scope.write("DIAG:FPGA:LOAD")
    errors = scope.errors()
    if any(e.startswith("-113") for e in errors):
        sys.exit("The firmware was not built with the feature fpga-diag.")
    print(scope.query("DIAG:FPGA:LOAD?"))
    if errors or not third(scope):
        sys.exit("Not loaded. Turn the scope off and on. " + "; ".join(errors))


def link(scope, results, count):
    ask(scope, "*RST", "TIM:SCAL 1e-5")
    total = [0] * 6
    while total[0] < count:
        answer = scope.query("DIAG:FPGA:LINK? %d" % min(2000, count - total[0]))
        errors = scope.errors()
        if errors:
            sys.exit("DIAG:FPGA:LINK?: " + "; ".join(errors))
        total = [a + int(b) for a, b in zip(total, answer.split(","))]
    ours = third(scope)
    for name, value in zip(("reads", "reads not answered", "reads that were wrong", "starts",
                            "starts not heard", "captures not complete"), total):
        # Hantek's design does not hear some of them, see docs/quirks.md.
        fault = name not in ("reads", "starts")
        results.add(name, value, None, high=0 if fault and ours else math.inf)


def pattern(scope, results, _):
    if not third(scope):
        sys.exit("The pattern is one of the gateware. Load it first.")
    ring = bytes((a ^ a >> 8) & 0xFF for a in range(RING)) * 3
    ask(scope, "*RST", "TRIG:SWE AUTO")
    for name, channels, *lines in (
            ("CH1", (1,), "CHAN1:DISP ON", "CHAN2:DISP OFF", "TIM:SCAL 1e-5"),
            ("CH2", (2,), "CHAN2:DISP ON", "CHAN1:DISP OFF", "TIM:SCAL 1e-5"),
            ("both", (1, 2), "CHAN1:DISP ON", "CHAN2:DISP ON", "TIM:SCAL 1e-5"),
            ("both at 125 MS/s", (1, 2), "ACQ:SRAT:MAX 2.5e8", "TIM:SCAL 5e-8"),
            ("CH1 interleaved, 250 MS/s", (1,), "CHAN2:DISP OFF"),
            ("CH2 interleaved, 250 MS/s", (2,), "CHAN2:DISP ON", "CHAN1:DISP OFF")):
        ask(scope, *lines, "DIAG:FPGA:TEST %d" % PATTERN)
        wrong = 0
        step = len(channels)
        for _ in range(20):
            for ch in channels:
                data = raw(scope, ch)
                first = ch - 1 if step == 2 else 0
                # Where in the ring it begins is not told.
                wrong += len(data) != 3072 or not any(
                    data == ring[a:a + 3072 * step:step] for a in range(first, RING, 2))
        results.add("pattern, %s: wrong" % name, wrong, high=0)
    ask(scope, "DIAG:FPGA:TEST 0")


def open_inputs(scope, results, _):
    ask(scope, "*RST", "CHAN1:PROB 1", "CHAN2:PROB 1", "CHAN2:DISP ON", "TIM:SCAL 1e-3")
    for scale in SCALES:
        for divisions in (0, 3, -3):
            ask(scope, *("CHAN%d:%s" % (ch, line) for ch in (1, 2) for line in
                         ("SCAL %g" % scale, "OFFS %g" % (divisions * scale))))
            for ch in (1, 2):
                # In divisions; a count of the ADC is 0.04 of them.
                results.add("CH%d, %g V/div, moved by %+d div: 0 V" % (ch, scale, divisions),
                            measure(scope, "VAVG", ch) / scale, 0.12, -0.5, 0.5)
    ask(scope, *("CHAN%d:%s" % (ch, line) for ch in (1, 2)
                 for line in ("OFFS 0", "SCAL 0.01")))
    for ch in (1, 2):
        results.add("CH%d, 0.01 V/div: noise, Vpp" % ch, measure(scope, "VPP", ch), 0.0016)


def spikes(data):
    return sum(abs(b - sorted((a, b, c))[1]) > SPIKE for a, b, c in zip(data, data[1:], data[2:]))


def between_halves(data, period, step):
    """How much later than half their period the samples of the second half of
    the ADC are taken than those of the first, in ns, by a signal of which
    `period` samples of `step` ns are one period."""
    phases = [cmath.phase(sum((x - 128) * cmath.exp(-2j * math.pi * n / period)
                              for n, x in enumerate(data) if n % 2 == half))
              for half in (0, 1)]
    turn = (phases[1] - phases[0] + math.pi) % (2 * math.pi) - math.pi
    return turn / (2 * math.pi) * period * step


def signal(scope, results, ch):
    ask(scope, "*RST", "CHAN1:DISP ON", "CHAN2:DISP ON", "CHAN%d:PROB 1" % ch, "CHAN%d:SCAL 1" % ch,
        "TRIG:EDGE:SOUR CHAN%d" % ch, "TRIG:EDGE:LEV 1", "TIM:SCAL 1e-3")
    if measure(scope, "VPP", ch) < 1:
        sys.exit("CH%d has no test signal." % ch)

    # The low scales clip, and show whether the relay is where it should be: the
    # lower edge of an input that is overdriven so moves by itself.
    for scale in SCALES:
        ask(scope, "CHAN%d:SCAL %g" % (ch, scale))
        results.add("CH%d, %g V/div: Vpp in divisions" % (ch, scale),
                    measure(scope, "VPP", ch) / scale, 0.2 if scale > 0.2 else 1.5)
    ask(scope, "CHAN%d:SCAL 1" % ch, "TRIG:EDGE:LEV 1")
    for timebase, hz in ((1e-1, 10), (1e-3, 1000), (1e-5, 1e5), (2e-7, 1e6)):
        ask(scope, "SOUR:FREQ %d" % hz, "TIM:SCAL %g" % timebase)
        results.add("CH%d, %g s/div: frequency" % (ch, timebase),
                    measure(scope, "FREQ", ch, 3), hz * 0.02, hz * 0.97, hz * 1.03)

    ask(scope, "SOUR:FREQ 1000", "TIM:SCAL 1e-3")
    for duty in (10, 25, 50, 75, 90):
        ask(scope, "SOUR:PULS:DCYC %d" % duty)
        results.add("CH%d: duty cycle set to %d %%" % (ch, duty),
                    measure(scope, "PDUT", ch, 3), 1, duty - 2, duty + 2)
    ask(scope, "SOUR:PULS:DCYC 50")

    # The trigger: the level before the edge and after it.
    ask(scope, "SOUR:FREQ 1000", "TIM:SCAL 1e-4", "TRIG:SWE NORM", "WAV:SOUR CHAN%d" % ch)
    for slope, sign in (("POS", 1), ("NEG", -1)):
        ask(scope, "TRIG:EDGE:SLOP " + slope)
        bad = 0
        for _ in range(20):
            scope.write("WAV:SNAP")
            fields = scope.query("WAV:PRE?").split(",")
            data = scope.block("WAV:DATA?")
            at = round(-float(fields[5]) / float(fields[4]))
            before, after = (statistics.fmean(data[a:a + 20]) for a in (at - 30, at + 10))
            bad += (after - before) * sign < 20
        results.add("trigger on CH%d, %s: captures wrong" % (ch, slope), bad, high=0)
    ask(scope, "TRIG:SWE AUTO", "TRIG:EDGE:SLOP POS")

    # Every clock of the ADC: codes that change fast, at the other edge too. The
    # firmware knows which one is right, and the other is wrong at some.
    ours = third(scope)
    turns = ours and diagnostics(scope)
    ask(scope, "SOUR:FREQ 1000000", "TIM:SCAL 2e-7")
    for rate, limit in RATES:
        ask(scope, "ACQ:SRAT:MAX " + limit)
        for turned in (False, True) if turns else (False,):
            if turns:
                ask(scope, "DIAG:FPGA:TEST %d" % (TURNED1 | TURNED2 if turned else 0))
            found = sum(spikes(raw(scope, ch)) for _ in range(30))
            results.add("CH%d, %s MHz%s: wrong codes" % (ch, rate, ", other edge" if turned else ""),
                        found, None if turned else 5, high=math.inf if turned or not ours else 0)
    if turns:
        ask(scope, "DIAG:FPGA:TEST 0")

    # Periods in a capture: a number that has no factor in common with 3072, or
    # the harmonics of the square wave come out of each half of the samples at its
    # frequency too, and look like a time between the halves.
    periods = 65
    ask(scope, "TIM:SCAL 5e-8", "CHAN%d:DISP OFF" % (3 - ch), "CHAN%d:SCAL 0.5" % ch)
    for rate, limit in RATES:
        ask(scope, "ACQ:SRAT:MAX " + limit)
        samples = float(scope.query("ACQ:SRAT?"))
        ask(scope, "SOUR:FREQ %d" % round(samples * periods / 3072))
        times = [between_halves(raw(scope, ch), 3072 / periods, 1e9 / samples)
                 for _ in range(12)]
        # Longer or shorter than half a period of the clock.
        results.add("CH%d, %s MHz: between the halves, ns" % (ch, rate),
                    statistics.median(times), 0.5, -0.5, 0.5)


def fit(data, step):
    """The distance of the samples from the sine nearest to them, whose phase
    goes on by `step` a sample: its effective value and the greatest. And the
    amplitude of that sine, peak to peak."""
    rows = [(math.cos(n * step), math.sin(n * step), 1) for n in range(len(data))]
    matrix = [[sum(r[i] * r[j] for r in rows) for j in range(3)]
              + [sum(r[i] * x for r, x in zip(rows, data))] for i in range(3)]
    for i in range(3):
        matrix[i] = [x / matrix[i][i] for x in matrix[i]]
        for j in range(3):
            if j != i:
                matrix[j] = [x - matrix[j][i] * y for x, y in zip(matrix[j], matrix[i])]
    a, b, c = (row[3] for row in matrix)
    away = [abs(x - a * r[0] - b * r[1] - c) for r, x in zip(rows, data)]
    return math.sqrt(statistics.fmean(x * x for x in away)), max(away), 2 * math.hypot(a, b)


def show(scope, vpp, offset, hz):
    """Sets the scope so that such a signal fills the screen."""
    peak = vpp / 2 + abs(offset)
    volts = next(s for s in SCALES if s * 3.2 >= peak)
    times = [m * 10 ** e for e in range(-9, 0) for m in (1, 2, 5)]
    seconds = next(t for t in times if t >= 1e-8 and t * 12 * hz >= 3)
    ask(scope, "CHAN1:SCAL %g" % volts, "TRIG:EDGE:LEV %g" % offset, "TIM:SCAL %g" % seconds)
    return volts


def generator(scope, results, _):
    if scope.query("SYST:AWG:PRES?") != "1":
        sys.exit("This scope has no generator.")
    # Both channels, for a half of the ADC each: one alone is sampled by both,
    # and the difference of the halves would be taken for one of the generator.
    ask(scope, "*RST", "CHAN1:DISP ON", "CHAN2:DISP ON", "CHAN1:PROB 1", "CHAN1:COUP DC",
        "TRIG:EDGE:SOUR CHAN1", "SOUR:FUNC SIN", "SOUR:FREQ 1000", "SOUR:VOLT 2",
        "SOUR:VOLT:OFFS 0", "OUTP ON")
    show(scope, 2, 0, 1000)
    if measure(scope, "VPP", 1) < 1:
        sys.exit("CH1 has no signal of the generator: is the cable there?")

    ask(scope, "OUTP OFF")
    results.add("output off: mean, V", measure(scope, "VAVG", 1), 0.1)
    results.add("output off: Vpp", measure(scope, "VPP", 1), 0.1)
    ask(scope, "OUTP ON")

    for vpp in (0.1, 0.2, 0.5, 1, 2, 3, 4, 5):
        ask(scope, "SOUR:VOLT %g" % vpp)
        show(scope, vpp, 0, 1000)
        near = 0.03 * vpp + 0.02
        results.add("sine of 1 kHz, %g Vpp: Vpp" % vpp, measure(scope, "VPP", 1), near)
        results.add("sine of 1 kHz, %g Vpp: mean, V" % vpp, measure(scope, "VAVG", 1), near)
    ask(scope, "SOUR:VOLT 1")
    for offset in (-2, -1, -0.5, 0.5, 1, 2):
        ask(scope, "SOUR:VOLT:OFFS %g" % offset)
        show(scope, 1, offset, 1000)
        results.add("1 Vpp, offset %g V: mean, V" % offset, measure(scope, "VAVG", 1), 0.06)
        results.add("1 Vpp, offset %g V: Vpp" % offset, measure(scope, "VPP", 1), 0.08)
    ask(scope, "SOUR:VOLT:OFFS 0", "SOUR:VOLT 2")

    for hz in (10, 1000, 100_000, 1_000_000, 5_000_000, 10_000_000, 20_000_000, 25_000_000):
        ask(scope, "SOUR:FREQ %d" % hz)
        volts = show(scope, 2, 0, hz)
        results.add("sine of %g kHz: frequency, Hz" % (hz / 1000),
                    measure(scope, "FREQ", 1, 3), hz * 0.02, hz * 0.97, hz * 1.03)
        step = 2 * math.pi * hz / float(scope.query("ACQ:SRAT?"))
        noise, farthest, counts = (statistics.median(column) for column in
                                   zip(*(fit(raw(scope, 1), step) for _ in range(5))))
        # 125 MHz and not 250 MHz: the sine is up to 5 % smaller at 25 MHz. 25
        # counts of the ADC are a division, without the calibration of the gain.
        results.add("sine of %g kHz: Vpp" % (hz / 1000), counts / 25 * volts,
                    0.05 if hz < 5e6 else 0.2)
        # A code that the DAC takes wrong is a spike of 8 ns.
        results.add("sine of %g kHz: noise and spurs, counts" % (hz / 1000), noise, 1)
        results.add("sine of %g kHz: farthest from it, counts" % (hz / 1000), farthest, 5)

    ask(scope, "SOUR:FREQ 1000")
    show(scope, 2, 0, 1000)
    for name, *lines in (("square, 20 %", "SOUR:FUNC SQU", "SOUR:PULS:DCYC 20"),
                         ("square, 75 %", "SOUR:PULS:DCYC 75"),
                         ("ramp, 80 %", "SOUR:FUNC RAMP", "SOUR:FUNC:RAMP:SYMM 80"),
                         ("trapezoid", "SOUR:FUNC TRAP"),
                         *(("arbitrary %d" % n, "SOUR:FUNC ARB%d" % n) for n in (1, 2, 3, 4))):
        ask(scope, *lines)
        for item, near in (("VPP", 0.1), ("VAVG", 0.05), ("PDUT", 1.5)):
            # These have no clean edge at their middle.
            if item == "PDUT" and name.startswith("arbitrary"):
                continue
            results.add("%s: %s" % (name, item), measure(scope, item, 1), near)

    # The table is written while the DAC plays it: what is there at the end is
    # to be right after any change.
    ask(scope, "SOUR:FUNC SIN")
    wrong, chance = 0, random.Random(1)
    for _ in range(40):
        vpp, offset = chance.choice((1, 1.5, 2, 3)), chance.choice((-0.5, 0, 0.5))
        hz = chance.choice((1000, 20_000, 300_000))
        lines = ["SOUR:VOLT %g" % vpp, "SOUR:VOLT:OFFS %g" % offset, "SOUR:FREQ %d" % hz,
                 "OUTP OFF", "OUTP ON"]
        chance.shuffle(lines)
        ask(scope, *lines, "OUTP ON")
        show(scope, vpp, offset, hz)
        got = [measure(scope, item, 1, 1) for item in ("VPP", "VAVG", "FREQ")]
        # The mean is not of whole periods.
        good = (abs(got[0] - vpp) <= 0.1 * vpp + 0.05 and abs(got[1] - offset) <= 0.1 * vpp + 0.05
                and abs(got[2] - hz) <= 0.03 * hz)
        if not good:
            print("  %g Vpp, %g V, %d Hz: %s" % (vpp, offset, hz, got))
        wrong += not good
    results.add("40 changes of the settings: wrong", wrong, None, high=0)
    ask(scope, "OUTP OFF")


PARTS = {"generator": generator, "load": load, "link": link, "pattern": pattern, "open": open_inputs,
         "signal1": lambda scope, results, _: signal(scope, results, 1),
         "signal2": lambda scope, results, _: signal(scope, results, 2)}


def main():
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("-p", "--port")
    parser.add_argument("-d", "--folder", default=os.path.join(TOP, "target", "check-third"))
    parser.add_argument("-n", "--count", type=int, default=100000)
    parser.add_argument("parts", nargs="+", choices=PARTS, metavar="PART")
    args = parser.parse_args()
    os.makedirs(args.folder, exist_ok=True)
    scope = scpi.Scope(args.port or scpi.find_port(), 30)
    print(scope.query("*IDN?"))
    scope.errors()
    wrong = 0
    for part in args.parts:
        results = Results()
        print("\n%s, %s:" % (part, "the third gateware" if third(scope) else "Hantek's design"))
        PARTS[part](scope, results, args.count)
        if part != "load":
            ours = third(scope)
            this, other = (os.path.join(args.folder, "%s-%s.json" % (part, name))
                           for name in (("third", "Hantek") if ours else ("Hantek", "third")))
            with open(this, "w", encoding="utf-8") as out:
                json.dump(results.values, out, indent=1)
            if os.path.exists(other) and part in ("open", "signal1", "signal2", "generator"):
                with open(other, encoding="utf-8") as kept:
                    results.compare(json.load(kept), ours)
        wrong += results.wrong
    ask(scope, "*RST")
    print("\n%d lines with !" % wrong)
    sys.exit(1 if wrong else 0)


if __name__ == "__main__":
    main()
