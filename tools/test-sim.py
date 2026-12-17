#!/usr/bin/env python3
"""Goes over the virtual device with SCPI commands, and checks what it
measures against the signals at its inputs.

    cargo build --profile sim --target host-tuple
    tools/test-sim.py [PROGRAM]

PROGRAM is the one cargo built, if it is not given. Takes about 20 s.
Needs pyserial. The exit status is 1 if a check failed.
"""

import os
import socket
import subprocess
import sys
import tempfile
import time

import scpi

ADDRESS = "127.0.0.1:5026"
TOP = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

failed = 0


def check(what, value, expected, tolerance=None):
    global failed
    if tolerance is None:
        good = value == expected
    else:
        good = abs(float(value) - expected) <= tolerance
    failed += not good
    print("%s  %s: %s%s" % ("ok  " if good else "FAIL", what, value,
                            "" if good else ", not %s" % expected))


def find_program():
    for path, _, files in os.walk(os.path.join(TOP, "target")):
        if os.path.basename(path) == "sim" and "hantek2xx2-fw" in files:
            return os.path.join(path, "hantek2xx2-fw")
    sys.exit("Not built: cargo build --profile sim --target host-tuple")


class Device:
    """The program, and a connection to it."""

    def __init__(self, program, *options):
        self.log = tempfile.TemporaryFile("w+")
        self.process = subprocess.Popen(
            [program, "--headless", "--listen", ADDRESS, *options],
            stdout=self.log, stderr=subprocess.STDOUT)
        for _ in range(50):
            try:
                self.scope = scpi.Scope("socket://" + ADDRESS, 60)
                return
            except OSError:
                time.sleep(0.1)
        self.close()
        sys.exit("The program does not listen.")

    def __enter__(self):
        return self

    def __exit__(self, kind, *_):
        self.close()
        if kind:
            self.log.seek(0)
            sys.stderr.write(self.log.read()[-4000:])

    def close(self):
        self.process.kill()
        self.process.wait()

    def settle(self, *lines):
        """Sends the lines and waits for captures that have them."""
        for line in lines:
            self.scope.write(line)
        self.scope.query("*OPC?")
        start = int(self.scope.query("WAV:SEQ?"))
        for _ in range(500):
            if int(self.scope.query("WAV:SEQ?")) >= start + 3:
                return
            time.sleep(0.02)
        raise TimeoutError("no captures")

    def measure(self, item, ch=1):
        return self.scope.query("MEAS:ITEM? %s,CHAN%d" % (item, ch))

    def no_errors(self, what):
        check("errors of " + what, self.scope.errors(), [])


def help_text(program):
    for option, start in (("--help", "Usage:"), ("--version", "hantek2xx2-fw ")):
        done = subprocess.run([program, option], capture_output=True, text=True)
        check(option, (done.returncode, done.stdout.startswith(start)), (0, True))


def middle(d):
    """What is on the screen inside the box of the message of the remote
    mode: 140 by 24 pixels."""
    time.sleep(0.5)
    picture = d.scope.block("DISP:DATA?")
    rows = picture[-2 * 320 * 240:]
    return [rows[2 * (320 * y + 90):2 * (320 * y + 230)] for y in range(112, 136)]


def scope_mode(program):
    with Device(program, "--ch1", "sine,1000,2", "--ch2", "square,5000,1,0.5") as d:
        check("model", d.scope.query("*IDN?").split(",")[:2], ["hantek2xx2-fw", "2D72"])
        d.settle("*RST", "CHAN2:DISP ON", "TRIG:EDGE:LEV 0")
        check("status", d.scope.query("TRIG:STAT?"), "TD")
        check("CH1 frequency", d.measure("FREQ"), 1000, 5)
        check("CH1 Vpp", d.measure("VPP"), 2, 0.08)
        check("CH2 frequency", d.measure("FREQ", 2), 5000, 50)
        check("CH2 mean", d.measure("VAVG", 2), 0.5, 0.04)
        for coupling, top in (("AC", 0.5), ("GND", 0), ("DC", 1)):
            d.settle("CHAN2:COUP " + coupling)
            check("CH2 maximum, " + coupling, d.measure("VMAX", 2), top, 0.06)

        for slope, sign in (("POS", 1), ("NEG", -1)):
            d.settle("TRIG:EDGE:SLOP " + slope)
            d.scope.write("WAV:SNAP")
            times, volts = d.scope.waveform(1)
            at = min(range(len(times)), key=lambda i: abs(times[i]))
            check("level at the trigger, " + slope, volts[at], 0, 0.1)
            rises = volts[at + 10] > volts[at - 10]
            check("slope at the trigger, " + slope, 1 if rises else -1, sign)

        d.scope.write("TRIG:SWE NORM")
        d.scope.write("TRIG:EDGE:LEV 1.5")
        time.sleep(1)
        check("normal, no trigger", d.scope.query("TRIG:STAT?"), "WAIT")
        d.scope.write("TRIG:EDGE:LEV 0.5")
        d.scope.write("SING")
        check("single", d.scope.query("*OPC?"), "1")
        check("after it", d.scope.query("TRIG:STAT?"), "STOP")
        d.no_errors("the scope")

        picture = d.scope.block("DISP:DATA?")
        check("picture", picture[:2], b"BM")
        check("colours in it", len(set(picture[-50000:])) > 5, True)

        # The message of the remote mode, in the middle of the screen, is
        # there again after that of an auto set.
        d.scope.write("SYST:REM ON")
        before = middle(d)
        d.scope.write("AUT")
        check("auto set in the remote mode", d.scope.query("*OPC?"), "1")
        check("the message after it", middle(d) == before, True)
        d.scope.write("SYST:REM OFF")
        check("no message without it", middle(d) == before, False)
        d.no_errors("the remote mode")


def time_bases(program):
    with Device(program, "--ch1", "sine,1e6,2", "--ch2", "pdm") as d:
        d.settle("*RST", "TRIG:EDGE:LEV 0")
        for scale in ("5e-9", "2e-7", "1e-6", "1e-5"):
            d.settle("TIM:SCAL " + scale)
            check("1 MHz at %s s/div" % scale, d.measure("FREQ"), 1e6, 5e3)
        d.settle("CHAN2:DISP ON", "CHAN2:SCAL 1")
        check("PDM", d.measure("VMAX", 2), 3.3, 0.15)
        d.no_errors("the time bases")


def generator(program):
    with Device(program, "--ch1", "out") as d:
        d.settle("*RST", "SOUR:FUNC SIN", "SOUR:FREQ 10000", "SOUR:VOLT 1", "OUTP ON",
                 "TRIG:EDGE:LEV 0", "TIM:SCAL 1e-4")
        check("generator, frequency", d.measure("FREQ"), 10000, 50)
        check("generator, Vpp", d.measure("VPP"), 2, 0.1)
        d.settle("AUT")
        check("auto set, frequency", d.measure("FREQ"), 10000, 50)
        d.no_errors("the generator")
        d.scope.write("SYST:MODE DMM")
        d.scope.write("CONF:VOLT:DC")
        check("multimeter", d.scope.query("READ?"), 1.5, 0.001)
        d.no_errors("the multimeter")


def spectrum(program):
    """The peak of the Hann window between two bins, at 20.3 bins: from
    the amplitudes of three bins, where a parabola through their levels
    in dB is 0.016 bins off. The noise of the ADC moves it up to 0.003
    bins (50 captures), so 0.008 is allowed."""
    with Device(program, "--ch1", "sine,198242,1") as d:
        d.settle("*RST", "TIM:SCAL 1e-5", "TIM:MODE FFT", "DISP:FFT:WIND HANN",
                 "DISP:FFT:AVER OFF")
        d.scope.write("WAV:SNAP")
        head = d.scope.block("WAV:SPEC?").partition(b"\n")[0].decode().split(",")
        width, peak = float(head[3]), float(head[4])
        check("bin width", width, 9765.625, 0.001)
        check("Hann peak at 20.3 bins, in bins", (peak - 198242) / width, 0, 0.008)
        d.no_errors("the spectrum")


def connections(program):
    """A program that goes away while SCPI waits for a capture that does
    not come, with input left, does not keep the next one out."""
    host, port = ADDRESS.split(":")
    with Device(program, "--ch1", "off") as d:
        d.scope.port.close()
        # Few lines fit into the buffer of the port, many do not.
        for lines in (1, 40, 5000):
            with socket.create_connection((host, int(port)), 5) as s:
                s.sendall(b"*RST\nTRIG:SWE NORM\nTRIG:EDGE:LEV 1\nSING\n*WAI\n"
                          + b"TIM:SCAL 1e-3\n" * lines)
                time.sleep(0.5)
            d.scope = scpi.Scope("socket://" + ADDRESS, 5)
            try:
                reply = d.scope.query("*IDN?").split(",")[0]
            except TimeoutError as e:
                reply = str(e)
            check("connection after one with %d lines left" % lines, reply, "hantek2xx2-fw")
            d.scope.port.close()


def main():
    program = sys.argv[1] if len(sys.argv) > 1 else find_program()
    help_text(program)
    scope_mode(program)
    time_bases(program)
    generator(program)
    spectrum(program)
    connections(program)
    print("%d failed" % failed)
    sys.exit(1 if failed else 0)


main()
