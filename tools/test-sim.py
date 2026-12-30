#!/usr/bin/env python3
"""Goes over the virtual device with SCPI commands, and checks what it
measures against the signals at its inputs.

    cargo build --profile sim --target host-tuple
    tools/test-sim.py [-j N] [-v] [PROGRAM] [TEST...]
    tools/test-sim.py --list
    tools/test-sim.py --gateware [PROGRAM] [TEST...]

PROGRAM is the one cargo built, if it is not given. Each test runs in a
process of its own with virtual devices of its own, each on a free port;
`calibrate` first, whose flash every device after it starts with, then
the others, N at a time (the number of processors if not given). A
line for each test, and its whole log when it failed or with -v. TEST
names the tests to run, all if none. With --gateware every virtual device
starts with the setting `Open gateware` on: the scope has to do the same with
that as with Hantek's design.
Needs pyserial. The exit status is
1 if a check failed.
"""

import argparse
import base64
import concurrent.futures
import hashlib
import math
import os
import re
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import time

import scpi

TOP = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# The checks that failed in this process, which runs one test.
failed = 0
# The flash of a virtual device whose zero calibration was done, which
# every device starts with: made by `calibrate`, in the folder that all
# the tests of a run share.
CALIBRATED = None
# How often `Down` goes from the first row of the settings list to
# `Zero calibration`, in the order of `menu::PAGES`.
ZERO_ROW = 5
# The same for `Open gateware`.
GATEWARE_ROW = 7
# Every device starts with the open gateware, see above.
GATEWARE = "TEST_SIM_GATEWARE" in os.environ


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

    def __init__(self, program, *options, waits=False):
        self.folder = tempfile.TemporaryDirectory()
        if CALIBRATED and "--flash" not in options and "--no-flash" not in options:
            flash = os.path.join(self.folder.name, "flash.bin")
            shutil.copyfile(CALIBRATED, flash)
            options += ("--flash", flash)
        if GATEWARE and "--gateware" not in options:
            options += ("--gateware",)
        self.log = os.path.join(self.folder.name, "log.txt")
        with open(self.log, "w") as log:
            self.process = subprocess.Popen(
                [program, "--headless", *(() if waits else ("--no-waits",)),
                 "--listen", "127.0.0.1:0", *options],
                stdout=log, stderr=subprocess.STDOUT)
        # The port it took: `SCPI on 127.0.0.1:PORT`. With the end of the
        # line, as the program can be in the middle of writing it.
        self.address = None
        for _ in range(200):
            found = re.search(r"^SCPI on (\S+)\n", self.read_log(), re.MULTILINE)
            if found:
                self.address = found.group(1)
                break
            if self.process.poll() is not None:
                break
            time.sleep(0.05)
        try:
            # CAL:ZERO took about 60 s here before --no-waits, past
            # 120 s on the runners of macOS in CI.
            self.scope = scpi.Scope("socket://%s" % self.address, 300)
        except (OSError, TypeError):
            log = self.read_log()
            self.close()
            raise RuntimeError("The program does not listen:\n" + log[-4000:])
        if "--gateware" in options:
            # The port is there before the FPGA is set up.
            for _ in range(200):
                if self.scope.query("SYST:GAT?") == "1,1":
                    break
                time.sleep(0.05)
            else:
                self.close()
                sys.exit("The open gateware was not loaded.")

    def __enter__(self):
        return self

    def __exit__(self, kind, *_):
        self.close(kind is not None)

    def read_log(self):
        with open(self.log, errors="replace") as log:
            return log.read()

    def close(self, show_log=False):
        self.process.kill()
        self.process.wait()
        if show_log:
            sys.stderr.write(self.read_log()[-4000:])
        self.folder.cleanup()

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

    def wait_log(self, text, start=0):
        """Waits for a line of the console after `start` characters."""
        for _ in range(2000):
            if text in self.read_log()[start:]:
                return
            time.sleep(0.01)
        raise TimeoutError("not on the console: " + text)

    def measure(self, item, ch=1):
        return self.scope.query("MEAS:ITEM? %s,CHAN%d" % (item, ch))

    def no_errors(self, what):
        check("errors of " + what, self.scope.errors(), [])


def help_text(program, folder):
    for option, start in (("--help", "Usage:"), ("--version", "hantek2xx2-fw ")):
        done = subprocess.run([program, option], capture_output=True, text=True)
        check(option, (done.returncode, done.stdout.startswith(start)), (0, True))


def calibrate(program, folder):
    """The zero calibration of both channels with the inputs at 0 V, which
    finds the offsets of the model of the inputs (`src/sim/ufm.rs`), not
    the nominal ones of the firmware. Its flash is that of the devices
    after it."""
    global CALIBRATED
    flash = os.path.join(folder, "calibrated.bin")
    with Device(program, "--ch1", "dc,0", "--ch2", "dc,0", "--flash", flash) as d:
        d.settle("*RST", "CHAN2:DISP ON")
        check("offsets before the zero calibration", d.scope.query("CAL:ZERO:OFFS?"),
              "NAN,NAN,NAN,NAN")
        d.scope.write("CAL:ZERO")
        d.no_errors("the zero calibration")
        # 500 mV/div, both on: 0 V at 33407 and 33365, four divisions
        # 528 and 522 more.
        found = [int(x) for x in d.scope.query("CAL:ZERO:OFFS?").split(",")]
        for what, value, expected, tolerance in (
                ("CH1 middle", found[0], 33407, 6), ("CH1 span", found[1], 528, 6),
                ("CH2 middle", found[2], 33365, 6), ("CH2 span", found[3], 522, 6)):
            check("zero calibration, " + what, value, expected, tolerance)
        d.settle("CHAN1:SCAL 2", "CHAN2:DISP OFF")
        found = [x for x in d.scope.query("CAL:ZERO:OFFS?").split(",")]
        check("zero calibration, CH1 alone at 2 V/div", found[:2], ["35135", "2080"])
        # With coupling GND the samples are 2 counts higher with a channel
        # on alone than with both (`ufm::GND_ALONE`).
        check("zero calibration, GND with a channel alone",
              d.scope.query("CAL:ZERO:GND?"), "-114,-109")
        d.settle("CHAN1:COUP GND")
        check("CH1 mean alone with coupling GND", d.measure("VAVG"), 0, 0.02)
        d.settle("CHAN2:DISP ON", "CHAN2:SCAL 2", "CHAN2:COUP GND")
        check("zero calibration, GND with both channels",
              d.scope.query("CAL:ZERO:GND?"), "-116,-111")
        for ch in (1, 2):
            check("CH%d mean with both and coupling GND" % ch,
                  d.measure("VAVG", ch), 0, 0.02)
        d.settle("CHAN1:COUP DC", "CHAN2:COUP DC", "CHAN2:DISP OFF")
        # 0 V stays at 0 V when it is moved: the span is that of the
        # model, 23 % short of the nominal one at this V/div.
        d.settle("CHAN1:OFFS 6")
        check("CH1 mean 3 divisions up at 2 V/div", d.measure("VAVG"), 0, 0.1)
        # At the fast clocks of the FPGA the model moves 0 V down by up to
        # 12 offset DAC steps and 1.5 counts (`ufm::fast_clock`), 3.9
        # counts at 10 mV/div: 1.6 mV without the correction. A count
        # is 0.4 mV.
        d.settle("CHAN1:OFFS 0", "CHAN1:SCAL 0.01", "CHAN2:SCAL 0.01", "ACQ:INT OFF")
        for channels in ("both", "CH1 alone"):
            d.settle("CHAN2:DISP %s" % ("ON" if channels == "both" else "OFF"))
            shifts = d.scope.query("CAL:ZERO:CLOC?").split(",")
            check("shifts at the fast clocks, %s" % channels,
                  "NAN" in shifts[:4 if channels != "both" else 8], False)
            for limit, scale, clock in (
                    ("2.5e8", "200e-9", "125 MHz"), ("2e8", "5e-6", "100 MHz"),
                    ("1.43e8", "1e-6", "71.4 MHz"), ("7.7e7", "2e-6", "38.5 MHz")):
                d.settle("ACQ:SRAT:MAX " + limit, "TIM:SCAL " + scale)
                for ch in ((1, 2) if channels == "both" else (1,)):
                    check("CH%d mean at %s, %s" % (ch, clock, channels),
                          d.measure("VAVG", ch), 0, 0.0002)
                # With coupling GND the model has them up to 1.8 counts
                # higher (`ufm::fast_clock_gnd`), kept in whole counts.
                d.settle("CHAN1:COUP GND", "CHAN2:COUP GND")
                for ch in ((1, 2) if channels == "both" else (1,)):
                    check("CH%d mean with coupling GND at %s, %s" % (ch, clock, channels),
                          d.measure("VAVG", ch), 0, 0.0002)
                d.settle("CHAN1:COUP DC", "CHAN2:COUP DC")
        # With the interleaved sampling the model has the samples with
        # coupling GND 3 counts higher (`ufm::GND_INTERLEAVED`), and the
        # halves 12 counts apart; at 0.5 V/div a count is 20 mV.
        d.settle("ACQ:INT ON", "CHAN2:DISP OFF", "CHAN1:COUP GND", "TIM:SCAL 200e-9")
        for scale, count in (("0.01", 0.0004), ("0.5", 0.02)):
            d.settle("CHAN1:SCAL " + scale)
            for limit, rate in (("2.5e8", "250"), ("2e8", "200"), ("1.43e8", "142.9"),
                                ("7.7e7", "76.9")):
                d.settle("ACQ:SRAT:MAX " + limit)
                check("CH1 mean with coupling GND, interleaved at %s MS/s, %s V/div"
                      % (rate, scale), d.measure("VAVG"), 0, count / 2)
        d.settle("CHAN1:COUP DC", "CHAN1:SCAL 0.01")
        d.settle("ACQ:SRAT:MAX 2e8", "TIM:SCAL 1e-3", "ACQ:INT ON")
    shutil.copyfile(flash, CALIBRATED)


def zero_power(program, folder):
    """The zero on the battery and on external power, which the model of
    the inputs moves by `ufm::POWER_SHIFT` (-20 and -26 offset DAC steps
    on external power): with the default shift of -23 after a zero
    calibration on external power alone, and with the one measured after
    another on the battery, also when the device is on external power
    again."""
    flash = os.path.join(folder, "power.bin")
    shutil.copyfile(CALIBRATED, flash)
    # 10 mV/div with both channels on: 4 counts are 1.6 mV, the shift
    # without a correction; 3 steps off are 0.24 mV.
    zero = ("*RST", "CHAN2:DISP ON", "CHAN1:SCAL 0.01", "CHAN2:SCAL 0.01")
    with Device(program, "--ch1", "dc,0", "--ch2", "dc,0", "--flash", flash,
                "--battery") as d:
        d.settle(*zero)
        check("supplies, calibrated on external power",
              d.scope.query("CAL:ZERO:POW?"), "BATT,EXT,NAN,NAN")
        for ch in (1, 2):
            check("CH%d mean on the battery, the default shift" % ch,
                  d.measure("VAVG", ch), 0, 0.0004)
        d.scope.write("CAL:ZERO")
        d.no_errors("the zero calibration on the battery")
        answer = d.scope.query("CAL:ZERO:POW?").split(",")
        check("supplies, calibrated on the battery", answer[:2], ["BATT", "BATT"])
        check("CH1 shift measured", answer[2], -20, 1)
        check("CH2 shift measured", answer[3], -26, 1)
    with Device(program, "--ch1", "dc,0", "--ch2", "dc,0", "--flash", flash) as d:
        d.settle(*zero)
        check("supplies on external power",
              d.scope.query("CAL:ZERO:POW?").split(",")[:2], ["EXT", "BATT"])
        for ch in (1, 2):
            check("CH%d mean on external power, the measured shift" % ch,
                  d.measure("VAVG", ch), 0, 0.0002)
        d.settle("CHAN1:SCAL 0.5", "CHAN2:SCAL 0.5")
        found = [int(x) for x in d.scope.query("CAL:ZERO:OFFS?").split(",")]
        check("CH1 middle on external power", found[0], 33407, 6)
        check("CH2 middle on external power", found[2], 33365, 6)


def middle(d):
    """What is on the screen inside the box of the message of the remote
    mode: 140 by 24 pixels."""
    time.sleep(0.5)
    picture = d.scope.block("DISP:DATA?")
    rows = picture[-2 * 320 * 240:]
    return [rows[2 * (320 * y + 90):2 * (320 * y + 230)] for y in range(112, 136)]


def scope_mode(program, folder):
    with Device(program, "--ch1", "sine,1000,2", "--ch2", "square,5000,1,0.5") as d:
        check("model", d.scope.query("*IDN?").split(",")[:2],
              ["hantek2xx2-fw", "2D72"])
        # The made-up record of src/sim/ufm.rs: the serial number in
        # CaliParam, and the flags of CaliParam, CaliResult and the
        # current factors.
        record = d.scope.block("DIAG:UFM?")
        check("calibration record, size", len(record), 768)
        check("calibration record, serial", record[688:702], b"VIRTUAL0001-70")
        check("calibration record, flags", list(record[756:759]), [1, 1, 0])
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
        # One count, 1/25 of a division, is 0.4 mV at 10 mV/div: the
        # level is answered in uV, not cut to whole mV.
        d.scope.write("CHAN1:SCAL 0.01")
        d.scope.write("TRIG:EDGE:LEV 0.0004")
        check("level of one count", d.scope.query("TRIG:EDGE:LEV?"), "4.0e-04")
        d.no_errors("the scope")

        # A line that is not executed answers NAN for each of its
        # queries, not nothing.
        for what, line, reply, error in (
            ("too long", b"*IDN?;" + b"*CLS;" * 30 + b"TIM:SCAL?", "NAN;NAN", "-223"),
            ("not UTF-8", b"*IDN?;CHAN1:SCAL? \xff;*OPC?", "NAN;NAN;NAN", "-101"),
        ):
            d.scope.port.write(line + b"\n")
            check("line " + what, d.scope.read_line(), reply)
            check("line " + what + ", error", [e.split(",")[0] for e in d.scope.errors()], [error])
        # Without a query, no reply: the next is that of SYST:ERR?.
        d.scope.port.write(b"*CLS;" * 30 + b"\n")
        check("line too long, no query, error",
              [e.split(",")[0] for e in d.scope.errors()], ["-223"])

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


def crossings(d):
    """How often the trace of CH1, yellow, crosses the middle of its
    height on the screen: the mean row of its pixels in each column,
    with a band in the middle that is not counted."""
    picture = d.scope.block("DISP:DATA?")[-2 * 320 * 240:]
    rows = []
    for x in range(320):
        ys = [y for y in range(20, 220)
              if picture[2 * (320 * y + x):2 * (320 * y + x) + 2] == b"\xe0\xff"]
        if ys:
            rows.append(sum(ys) / len(ys))
    middle, band = (max(rows) + min(rows)) / 2, (max(rows) - min(rows)) / 4
    count, side = 0, None
    for row in rows:
        now = 1 if row > middle + band else -1 if row < middle - band else None
        if now and side and now != side:
            count += 1
        side = now or side
    return count


def remote_stopped(program, folder):
    """When the remote mode ends while the scope is stopped, the capture
    it holds is drawn, not the traces of before the remote mode."""
    with Device(program, "--ch1", "sine,1000,2") as d:
        d.settle("*RST", "TRIG:EDGE:LEV 0", "TIM:SCAL 1e-4")
        d.scope.write("SYST:REM ON")
        d.scope.write("TIM:SCAL 1e-3")
        time.sleep(1)
        d.scope.write("STOP")
        time.sleep(0.5)
        d.scope.write("SYST:REM OFF")
        # At once: the traces are drawn before the next command.
        after = crossings(d)
        d.settle("RUN")
        d.scope.write("STOP")
        time.sleep(0.6)
        check("the held capture after the remote mode", after, crossings(d))
        d.no_errors("the remote mode while stopped")


def measurements(d):
    """The pixels inside the box of the two lines of measurements, at
    the bottom left of the screen: 96 by 22."""
    rows = d.scope.block("DISP:DATA?")[-2 * 320 * 240:]
    return [rows[2 * (320 * y + 16):2 * (320 * y + 112)] for y in range(28, 50)]


def remote_measurements(program, folder):
    """The measurements on the screen are those of the capture that is
    drawn when the remote mode ends, not of those of before it, also if
    the scope was stopped just before."""
    with Device(program, "--ch1", "square,1000,2") as d:
        d.settle("*RST", "TRIG:EDGE:LEV 0", "CHAN1:SCAL 1", "SYST:KEY Multi",
                 "SYST:KEY Multi")
        time.sleep(1.3)
        before = measurements(d)
        d.scope.write("SYST:REM ON")
        # The signal is over the range of the ADC: Vpp is another.
        d.scope.write("CHAN1:SCAL 0.1")
        time.sleep(1)
        d.scope.write("STOP")
        time.sleep(0.1)
        d.scope.write("SYST:REM OFF")
        after = measurements(d)
        check("other measurements after the remote mode", after != before, True)
        # A stopped scope measures what it holds anew for this.
        time.sleep(0.6)
        d.scope.write("TIM:OFFS 1e-4")
        check("they are of the held capture", measurements(d) == after, True)
        d.no_errors("the measurements after the remote mode")


def time_bases(program, folder):
    with Device(program, "--ch1", "sine,1e6,2", "--ch2", "pdm") as d:
        d.settle("*RST", "TRIG:EDGE:LEV 0")
        for scale in ("5e-9", "2e-7", "1e-6", "1e-5"):
            d.settle("TIM:SCAL " + scale)
            check("1 MHz at %s s/div" % scale, d.measure("FREQ"), 1e6, 5e3)
        d.settle("CHAN2:DISP ON", "CHAN2:SCAL 1")
        check("PDM", d.measure("VMAX", 2), 3.3, 0.15)
        d.no_errors("the time bases")


def sample_rates(program, folder):
    """The replies of ACQ:SRAT? and ACQ:SRAT:MAX? with nine digits, and
    the limit that a rate sets: a reply sent back sets the same one."""
    with Device(program, "--ch1", "sine,1e6,2") as d:
        d.settle("*RST")
        q = d.scope.query
        check("limit after *RST", q("ACQ:SRAT:MAX?"), "2.0e+08")
        for asked, reply in (
                ("250e6", "2.5e+08"), ("2.5e+08", "2.5e+08"),
                ("2.0e+08", "2.0e+08"), ("150e6", "1.42857143e+08"),
                ("1.42857143e+08", "1.42857143e+08"),
                ("1.428571e+08", "1.42857143e+08"),
                ("142.857e6", "1.42857143e+08"),
                ("142.8e6", "7.6923077e+07"), ("80e6", "7.6923077e+07"),
                ("7.6923077e+07", "7.6923077e+07"),
                ("7.692307e+07", "7.6923077e+07"),
                ("76.923e6", "7.6923077e+07"), ("1", "7.6923077e+07")):
            d.scope.write("ACQ:SRAT:MAX " + asked)
            check("ACQ:SRAT:MAX " + asked, q("ACQ:SRAT:MAX?"), reply)
        for limit, scale, rate in (
                ("250e6", "1e-7", "2.5e+08"),
                ("200e6", "1e-7", "2.0e+08"),
                ("142.857e6", "1e-7", "1.42857143e+08"),
                ("142.857e6", "1e-6", "7.14285714e+07"),
                ("76.923e6", "1e-7", "7.69230769e+07"),
                ("76.923e6", "1e-6", "3.84615385e+07"),
                ("76.923e6", "500", "2.0e-01")):
            d.scope.write("ACQ:SRAT:MAX " + limit)
            d.scope.write("TIM:SCAL " + scale)
            check("rate at %s s/div, limit %s" % (scale, limit),
                  q("ACQ:SRAT?"), rate)
        d.no_errors("the sample rates")


def generator(program, folder):
    with Device(program, "--ch1", "out") as d:
        d.settle("*RST", "SOUR:FUNC SIN", "SOUR:FREQ 10000", "SOUR:VOLT 2", "OUTP ON",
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


def labels(d):
    """The pixels of the labels of `F1` to `F4`, at the bottom of the
    screen."""
    time.sleep(0.5)
    rows = d.scope.block("DISP:DATA?")[-2 * 320 * 240:]
    return rows[2 * 320 * 2:2 * 320 * 22]


def list_keys(program, folder):
    """`Scope`, `DMM` and `AWG` close the settings list: the key of what
    is on the screen as `Menu` does, that of another for its screen."""
    with Device(program, "--ch1", "sine,1000,2") as d:
        d.settle("*RST", "SYST:KEY Trig")
        shown = {}
        for key in ("Scope", "DMM", "AWG"):
            d.scope.write("SYST:KEY " + key)
            shown[key] = labels(d)
            d.scope.write("SYST:KEY Menu")
            opened = labels(d)
            check("the list over the screen of %s" % key, opened != shown[key], True)
            d.scope.write("SYST:KEY " + key)
            check("%s closes the list" % key, labels(d) == shown[key], True)
            d.scope.write("SYST:KEY " + key)
            check("%s again leaves it closed" % key, labels(d) == shown[key], True)
        for key in ("Scope", "DMM", "AWG", "Scope"):
            d.scope.write("SYST:KEY Menu")
            d.scope.write("SYST:KEY " + key)
            check("%s from the list of another" % key, labels(d) == shown[key], True)
        d.no_errors("the keys with the list open")


def bar(d):
    """How many pixels of the bar of the progress under the message of the
    zero calibration are filled: row 135 of the screen, whose rows come
    from the bottom, in the colour of the text."""
    rows = d.scope.block("DISP:DATA?")[-2 * 320 * 240:]
    row = struct.unpack("<320H", rows[2 * 320 * (239 - 135):][:2 * 320])
    return row.count(0xd69a)


def locked_keys(d, what, keys, runs, over, during=None):
    """Starts something with the keys, and checks that the keys do nothing
    until it is over, and work again after it. With the keys, since
    `CAL:ZERO` and `AUT` keep the remote control until they are over.
    `runs` and `over` are what the console says at its start and end;
    `during` is called while it runs."""
    d.settle("*RST", "SYST:KEY Trig")
    shown = labels(d)
    start = len(d.read_log())
    for key in keys:
        d.scope.write("SYST:KEY " + key)
    d.wait_log(runs, start)
    for key in ("Channel", "Menu", "AWG", "DMM"):
        d.scope.write("SYST:KEY " + key)
    check("the screen during " + what, d.scope.query("SYST:MODE?"), "SCOP")
    if during:
        during()
    check("%s is over before the keys" % what, over in d.read_log()[start:], False)
    d.wait_log(over, start)
    check("the labels after %s are those of before" % what, labels(d) == shown, True)
    check("the screen after " + what, d.scope.query("SYST:MODE?"), "SCOP")
    d.scope.write("SYST:KEY Channel")
    check("a key works after " + what, labels(d) != shown, True)
    d.no_errors("the keys during " + what)


def zero_locks(program, folder):
    """The keys during the zero calibration, from the settings list, which
    it closes, and the bar of its progress."""
    with Device(program, "--ch1", "dc,0", "--ch2", "dc,0") as d:
        def progress():
            filled = [bar(d)]
            for _ in range(3):
                time.sleep(0.7)
                filled.append(bar(d))
            check("the bar grows, pixels %s" % filled,
                  all(a < b for a, b in zip(filled, filled[1:])), True)

        locked_keys(d, "the zero calibration", ["Menu"] + ["Down"] * ZERO_ROW + ["Enter"],
                    "scope: zero calibration\n", "scope: zero calibration done", progress)


def auto_locks(program, folder):
    """The keys during the auto set, with the waits of a scope: without
    them it is over before a key comes."""
    with Device(program, "--ch1", "sine,1000,2", "--ch2", "dc,0", waits=True) as d:
        locked_keys(d, "the auto set", ["Auto"],
                    "scope: auto set\n", "scope: auto set: trigger on")


def auto_set(program, folder):
    """Signals at a multiple of 50 kHz, the sample rate of 2 ms/div,
    where a capture of them is a flat line: the auto set looks for the
    levels at another rate, see `AUTO_LEVELS_CLOCK` in src/fpga.rs."""
    for hertz, scale in ((100000, 5e-6), (1000000, 5e-7)):
        with Device(program, "--ch1", "square,%d,2" % hertz) as d:
            what = "auto set at %d kHz" % (hertz // 1000)
            d.settle("*RST", "CHAN1:SCAL 5", "TIM:SCAL 1e-3")
            d.settle("AUT")
            check(what + ", V/div", d.scope.query("CHAN1:SCAL?"), 0.5, 1e-6)
            check(what + ", time base", d.scope.query("TIM:SCAL?"), scale, scale / 1e3)
            check(what + ", frequency", d.measure("FREQ"), hertz, hertz / 200)
            d.no_errors(what)


ZERO_QUERIES = ("CAL:ZERO:OFFS?", "CAL:ZERO:GND?", "CAL:ZERO:INT?", "CAL:ZERO:CLOC?",
                "CAL:ZERO:POW?")


def zero_kept(d, what):
    """A zero calibration that fails, and leaves all of the zero
    calibration of both channels as it was."""
    before = [d.scope.query(q) for q in ZERO_QUERIES]
    d.scope.write("CAL:ZERO")
    check("zero calibration " + what, d.scope.errors(), ['-340,"Calibration failed"'])
    for query, was in zip(ZERO_QUERIES, before):
        check("%s after it %s" % (query, what), d.scope.query(query), was)


def zero_failed(program, folder):
    """A zero calibration with a signal at an input fails, and leaves the
    zero of both channels as it was, also at the V/div where the signal is
    small enough to pass for 0 V: seen on a device, which kept its mean
    there."""
    with Device(program, "--ch1", "square,1000,0.2,0.1", "--ch2", "dc,0") as d:
        scales = ("0.2", "0.5", "1")
        means = {}
        d.settle("*RST")
        for scale in scales:
            d.settle("CHAN1:SCAL " + scale)
            means[scale] = float(d.measure("VAVG"))
        zero_kept(d, "with a signal")
        for scale in scales:
            d.settle("CHAN1:SCAL " + scale)
            check("mean at %s V/div after it" % scale, d.measure("VAVG"),
                  means[scale], float(scale) / 25)
        d.no_errors("the zero calibration")
    # A quiet input that is not at 0 V: two divisions at 10 mV/div. CH2,
    # which is off, is off again after it.
    with Device(program, "--ch1", "dc,0.02", "--ch2", "dc,0") as d:
        d.settle("*RST")
        zero_kept(d, "with 20 mV")
        check("CH2 after the zero calibration", d.scope.query("CHAN2:DISP?"), "0")
        d.no_errors("the zero calibration with 20 mV")


def zero_noisy(program, folder):
    """The zero calibration is made with the probes off. An input at 0 V
    but noisy, as one shorted with clip leads (issue 9): at 10 mV/div
    this noise has a standard deviation of 13 counts, an open input less
    than 2. It is a probe on the input: the run fails, and nothing
    changes. Not a hum of 50 Hz of 4 mV peak to peak, which looks flat
    at 200 ns/div: whether the run fails with it depends on the phase of
    the hum at the captures, which runs on the computer's clock (PLAN.md,
    "Known and not done"), and in CI it mostly passed."""
    for signal in ("noise,0.018",):
        with Device(program, "--ch1", signal, "--ch2", "dc,0") as d:
            d.settle("*RST")
            zero_kept(d, "with " + signal)
            d.no_errors("the zero calibration with " + signal)


def ch2_pixels(d):
    """The pixels of the screen in the colour of CH2 (`CHANNEL_COLOURS`
    in src/ui/theme.rs): a trace has hundreds, its label in the status
    bar and its mark fewer than 150."""
    time.sleep(0.6)
    rows = d.scope.block("DISP:DATA?")[-2 * 320 * 240:]
    return sum(1 for i in range(0, len(rows), 2) if rows[i:i + 2] == b"\x9f\x44")


def after_spectrum(program, folder):
    """The trace of the channel that the spectrum turned off is drawn
    again in Y-T: its columns held the levels of the spectrum, and were
    taken for those still. Seen on a 2C72 after tools/stack.py."""
    with Device(program, "--ch2", "sine,3000,1") as d:
        d.settle("*RST", "CHAN2:DISP ON", "CHAN2:OFFS -1")
        check("CH2 drawn before the spectrum", ch2_pixels(d) > 300, True)
        d.settle("TIM:MODE FFT")
        time.sleep(0.5)
        d.settle("TIM:MODE MAIN", "CHAN2:DISP ON", "CHAN2:OFFS -1")
        check("CH2 drawn after the spectrum", ch2_pixels(d) > 300, True)
        d.no_errors("Y-T after the spectrum")


def spectrum(program, folder):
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


def arbitrary(program, folder):
    """A table loaded over SCPI, put out at CH1, refused without one;
    the four built-in waves."""
    def load(raw):
        d.scope.port.write(b"SOUR:ARB:DATA " + raw + b"\n")
        return [e.split(",")[0] for e in d.scope.errors()]

    with Device(program, "--ch1", "out") as d:
        d.scope.write("*RST")
        check("points, none", d.scope.query("SOUR:ARB:POIN?"), "0")
        d.scope.write("SOUR:FUNC ARB")
        check("ARB without a table", [e.split(",")[0] for e in d.scope.errors()], ["-221"])
        check("block of no length", load(b"#0\x01\x02"), ["-161"])
        # The low byte of the first code is an LF, which ends no line in
        # a block.
        codes = struct.pack("<2H", 10, 4095)
        codes_block = b"#14" + codes
        check("table of 2 codes", load(b"#14" + codes), [])
        check("points", d.scope.query("SOUR:ARB:POIN?"), "2")
        check("table read back", d.scope.block("SOUR:ARB:DATA?"), codes)
        d.settle("SOUR:FUNC ARB", "SOUR:FREQ 10000", "SOUR:VOLT 2", "OUTP ON",
                 "TRIG:EDGE:LEV 0", "TIM:SCAL 2e-5")
        check("arbitrary, frequency", d.measure("FREQ"), 10000, 50)
        check("arbitrary, Vpp", d.measure("VPP"), 2, 0.1)
        d.no_errors("the arbitrary wave")

        # The built-in waves: all four there, the first eight steps up
        # from the least to the greatest.
        for wave in ("ARB4", "ARB3", "ARB2"):
            d.scope.write("SOUR:FUNC " + wave)
            check("built-in wave", d.scope.query("SOUR:FUNC?"), wave)
        d.settle("SOUR:FUNC ARB1")
        check("built-in wave", d.scope.query("SOUR:FUNC?"), "ARB1")
        check("built-in wave, frequency", d.measure("FREQ"), 10000, 50)
        check("built-in wave, Vpp", d.measure("VPP"), 2, 0.1)
        check("built-in wave, mean", d.measure("VAVG"), 0, 0.1)
        d.settle("SOUR:FUNC ARB")
        d.no_errors("the built-in waves")

        # A table loaded while it plays is put out at once.
        check("table of 4 codes", load(b"#18" + struct.pack("<4H", 0, 4095, 2048, 2048)), [])
        d.settle()
        check("new table, Vpp", d.measure("VPP"), 2, 0.1)
        check("new table, mean", d.measure("VAVG"), 0, 0.1)

        # Every refused block empties the table, and the output goes to
        # the offset, 0 V, with the arbitrary wave selected.
        refused = (
            ("odd length", b"#13abc", "-223"),
            ("one code", b"#12\x05\x00", "-223"),
            ("code 4096", b"#14\x00\x00\x00\x10", "-222"),
            ("block of no length", b"#0\x01\x02", "-161"),
            ("length digit not a digit", b"#2x", "-161"),
            ("two blocks", codes_block + b";SOUR:ARB:DATA " + codes_block, "-161"),
        )
        for what, raw, error in refused:
            check("table again before " + what, load(codes_block), [])
            check(what, load(raw), [error])
            check(what + ", points", d.scope.query("SOUR:ARB:POIN?"), "0")
            d.settle()
            check(what + ", Vpp", d.measure("VPP"), 0, 0.1)

        # A block whose bytes stop: after 2 s the line is dropped.
        check("table again before a block cut short", load(codes_block), [])
        d.scope.port.write(b"OUTP?;SOUR:ARB:DATA #42048" + bytes(100))
        time.sleep(2.5)
        check("block cut short, query before it", d.scope.read_line(), "NAN")
        check("block cut short", [e.split(",")[0] for e in d.scope.errors()], ["-161"])
        check("block cut short, points", d.scope.query("SOUR:ARB:POIN?"), "0")
        d.settle()
        check("block cut short, Vpp", d.measure("VPP"), 0, 0.1)
        d.no_errors("the refused blocks")

        # A block whose line does not run: the table is not what the
        # generator plays, so there is none, and the output is at the
        # offset. A block, taken or refused, before a program that opens
        # the port anew; and a line with a byte that is not UTF-8.
        for what, raw in (("a block", codes_block), ("a refused block", b"#12\x05\x00")):
            check("table again before %s, then another program" % what, load(codes_block), [])
            d.scope.port.write(b"SOUR:ARB:DATA " + raw)
            time.sleep(0.3)
            d.scope.port.close()
            d.scope = scpi.Scope("socket://" + d.address, 60)
            check("%s, then another program, points" % what,
                  d.scope.query("SOUR:ARB:POIN?"), "0")
            d.settle()
            check("%s, then another program, Vpp" % what, d.measure("VPP"), 0, 0.1)
        check("table again before a byte not UTF-8", load(codes_block), [])
        check("a byte not UTF-8", load(codes_block + b" \xff"), ["-101"])
        check("a byte not UTF-8, points", d.scope.query("SOUR:ARB:POIN?"), "0")
        d.settle()
        check("a byte not UTF-8, Vpp", d.measure("VPP"), 0, 0.1)

        # A block past the 128 bytes of a line: still a block, and none
        # of its bytes are commands.
        check("table again before a long line", load(codes_block), [])
        data = b"\nOUTP OFF\n\x00\x00"
        d.scope.port.write(b"*OPC;" * 30 + b"SOUR:ARB:DATA #212" + data + b"\n")
        check("block past 128 bytes", [e.split(",")[0] for e in d.scope.errors()], ["-223"])
        check("block past 128 bytes, output", d.scope.query("OUTP?"), "1")
        check("block past 128 bytes, points", d.scope.query("SOUR:ARB:POIN?"), "0")
        # A block of no length: its line is not executed, so that what
        # comes after the `#0` is no command.
        check("table again before #0 with a command", load(codes_block), [])
        check("#0 with a command", load(b"#0;OUTP OFF"), ["-161"])
        check("#0 with a command, output", d.scope.query("OUTP?"), "1")
        check("#0 with a command, points", d.scope.query("SOUR:ARB:POIN?"), "0")
        d.scope.port.write(b"SOUR:ARB:DATA #0;OUTP?\n")
        check("#0 with a query", d.scope.read_line(), "NAN")
        check("#0 with a query, error", [e.split(",")[0] for e in d.scope.errors()], ["-161"])
        d.no_errors("the lines that do not run")

    # A model without a generator takes no table.
    with Device(program, "--no-generator") as d:
        check("no generator, table", load(codes_block), ["-241"])
        check("no generator, points", d.scope.query("SOUR:ARB:POIN?"), "0")
        # Nor has it a slot to read.
        d.scope.port.write(b"SOUR:ARB:DATA? 1\n")
        check("no generator, slot read", d.scope.read_line(), "NAN")
        check("no generator, slot read, error",
              [e.split(",")[0] for e in d.scope.errors()], ["-241"])
        for line in ("SOUR:ARB:SAVE 1", "SOUR:ARB:LOAD 1", "SOUR:ARB:CLE 1"):
            d.scope.write(line)
            check("no generator, " + line,
                  [e.split(",")[0] for e in d.scope.errors()], ["-241"])


def shape_error(codes, times, volts, frequency, amplitude):
    """How far a capture of the generator is from a table of codes that
    is one period, in V: the mean over the points, at the phase where it
    is the least."""
    points = len(codes)
    table = [(2 * code - 4095) / 4095 * amplitude for code in codes]
    at = [t * frequency * points for t in times]
    return min(sum(abs(v - table[math.floor(a + shift) % points]) for a, v in zip(at, volts))
               for shift in range(points)) / len(volts)


def slots(program, folder):
    """Tables saved in the slots of ARB1 to ARB4, played in place of the
    shape, kept after a restart, loaded back and erased."""
    flash = os.path.join(folder, "slots.bin")
    shutil.copyfile(CALIBRATED, flash)
    output = ("SOUR:FREQ 10000", "SOUR:VOLT 2", "OUTP ON", "TRIG:EDGE:LEV 0",
              "TIM:SCAL 2e-5")
    # Three quarters of the period high: a mean of 0.5 V, where the
    # shapes of the slots have 0 V.
    codes = struct.pack("<4H", 4095, 4095, 4095, 0)

    def errors(d, line):
        d.scope.port.write((line if isinstance(line, bytes) else line.encode()) + b"\n")
        return [e.split(",")[0] for e in d.scope.errors()]

    with Device(program, "--ch1", "out", "--flash", flash) as d:
        d.scope.write("*RST")
        check("slots, none", d.scope.query("SOUR:ARB:CAT?"), "0,0,0,0")
        check("save without a table", errors(d, "SOUR:ARB:SAVE 1"), ["-221"])
        check("load of a slot without a table", errors(d, "SOUR:ARB:LOAD 1"), ["-221"])
        for line in ("SOUR:ARB:SAVE 0", "SOUR:ARB:SAVE 5", "SOUR:ARB:CLE 9"):
            check(line, errors(d, line), ["-222"])
        check("save without a slot", errors(d, "SOUR:ARB:SAVE"), ["-109"])
        # A slot without a table is read as its shape, in 512 codes: the
        # ones that CH1 has, and no other slot's.
        d.settle(*output)
        shapes = []
        for n in range(1, 5):
            shape = d.scope.block("SOUR:ARB:DATA? %d" % n)
            check("shape of slot %d read, bytes" % n, len(shape), 1024)
            shapes.append(struct.unpack("<512H", shape))
            check("shape of slot %d read, greatest code" % n, max(shapes[-1]) <= 4095, True)
        for n in range(1, 5):
            d.settle("SOUR:FUNC ARB%d" % n)
            d.scope.write("WAV:SNAP")
            times, volts = d.scope.waveform(1)
            off = [shape_error(shape, times, volts, 10000, 1) for shape in shapes]
            check("shape of slot %d read, from CH1 in V" % n, off[n - 1], 0, 0.05)
            check("shape of slot %d read, the nearest" % n, off.index(min(off)), n - 1)
        check("shapes read, no table loaded", d.scope.query("SOUR:ARB:POIN?"), "0")
        check("shapes read, slots", d.scope.query("SOUR:ARB:CAT?"), "0,0,0,0")
        d.settle("SOUR:FUNC ARB2")
        check("ARB2 shape, mean", d.measure("VAVG"), 0, 0.1)
        check("table", errors(d, b"SOUR:ARB:DATA #18" + codes), [])
        # Saved while ARB2 plays: the output changes.
        d.settle("SOUR:ARB:SAVE 2")
        check("ARB2 saved, mean", d.measure("VAVG"), 0.5, 0.1)
        check("slots, one", d.scope.query("SOUR:ARB:CAT?"), "0,4,0,0")
        check("slot read back", d.scope.block("SOUR:ARB:DATA? 2"), codes)
        check("slot with its shape read back, the same",
              d.scope.block("SOUR:ARB:DATA? 1") == struct.pack("<512H", *shapes[0]), True)
        d.no_errors("saving a slot")
        for slot in ("0", "5"):
            check("slot %s read back" % slot, d.scope.query("SOUR:ARB:DATA? " + slot), "NAN")
            check("slot %s read back, error" % slot,
                  [e.split(",")[0] for e in d.scope.errors()], ["-222"])
    with Device(program, "--ch1", "out", "--flash", flash) as d:
        check("slots after a restart", d.scope.query("SOUR:ARB:CAT?"), "0,4,0,0")
        check("no table after a restart", d.scope.query("SOUR:ARB:POIN?"), "0")
        check("slot read after a restart", d.scope.block("SOUR:ARB:DATA? 2"), codes)
        check("slot read, not loaded", d.scope.query("SOUR:ARB:POIN?"), "0")
        d.settle("SOUR:FUNC ARB2", *output)
        check("ARB2 after a restart, mean", d.measure("VAVG"), 0.5, 0.1)
        d.scope.write("SOUR:ARB:LOAD 2")
        check("loaded from the slot", d.scope.block("SOUR:ARB:DATA?"), codes)
        # The slot is read, not the loaded table.
        check("another table", errors(d, b"SOUR:ARB:DATA #14" + codes[:4]), [])
        check("slot read, another table loaded", d.scope.block("SOUR:ARB:DATA? 2"), codes)
        check("the other table kept", d.scope.block("SOUR:ARB:DATA?"), codes[:4])
        d.settle("SOUR:ARB:CLE 2")
        check("ARB2 erased, mean", d.measure("VAVG"), 0, 0.1)
        check("slots, erased", d.scope.query("SOUR:ARB:CAT?"), "0,0,0,0")
        check("erased slot read", len(d.scope.block("SOUR:ARB:DATA? 2")), 1024)
        d.scope.write("SOUR:ARB:CLE 2")
        d.no_errors("the slots")


def factory(program, folder):
    """The copy of the factory calibration in the flash: sent, kept,
    used in place of that of the UFM after a restart, erased; and made
    at the start of a device that has the calibration where an older
    stock firmware kept it, not in the UFM."""
    flash = os.path.join(folder, "factory.bin")
    shutil.copyfile(CALIBRATED, flash)
    signal = ("--ch1", "square,1000,2,0", "--ch2", "dc,0")
    blank = bytes([0xff]) * 16

    def errors(d, line):
        d.scope.port.write(line + b"\n")
        return [e.split(",")[0] for e in d.scope.errors()]

    def send(copy):
        return b"CAL:FACT #3%d" % len(copy) + copy

    def no_block(d, query):
        try:
            d.scope.block(query)
        except ValueError:
            return [e.split(",")[0] for e in d.scope.errors()]
        return "a block"

    with Device(program, *signal, "--flash", flash) as d:
        d.settle("*RST")
        vpp = float(d.measure("VPP"))
        check("Vpp with the gains of the UFM", vpp, 2, 0.1)
        ufm = d.scope.block("DIAG:UFM?")
        check("no copy", no_block(d, "CAL:FACT?"), ["-230"])
        check("nothing of the stock firmware", d.scope.block("CAL:FACT:STOC?"),
              bytes([0xff]) * 252)
        # The gains of the UFM, 1.05, made 1.155: the samples are taken
        # to be 1.1 times as large.
        param = bytearray(ufm[504:740])
        for n in range(40):
            gain, = struct.unpack_from("<f", param, 4 + 4 * n)
            struct.pack_into("<f", param, 4 + 4 * n, gain * 1.1)
        copy = bytes(param) + blank
        for what, line, expected in (
                ("no block", b"CAL:FACT", ["-104"]),
                ("too short", send(copy[:-2]), ["-161"]),
                ("too long", send(copy + b"\0\0"), ["-161"]),
                ("blank", send(bytes([0xff]) * 252), ["-222"]),
                ("zeros", send(bytes(252)), ["-222"]),
                ("a gain of 1.5", send(copy[:8] + struct.pack("<f", 1.5) + copy[12:]), ["-222"]),
                ("a table for the copy", b"CAL:FACT #14" + bytes(4), ["-161"]),
                # A block is left for the command of its kind.
                ("a copy for the table", b"SOUR:ARB:DATA;" + send(bytes(252)), ["-104", "-222"]),
        ):
            check("CAL:FACT, " + what, errors(d, line), expected)
        check("no copy after those", no_block(d, "CAL:FACT?"), ["-230"])
        codes = struct.pack("<4H", 0, 1000, 2000, 3000)
        check("CAL:FACT without a block before a table",
              errors(d, b"CAL:FACT;SOUR:ARB:DATA #18" + codes), ["-104"])
        check("the table after it", d.scope.block("SOUR:ARB:DATA?"), codes)
        check("CAL:FACT", errors(d, send(copy)), [])
        check("the copy read back", d.scope.block("CAL:FACT?"), copy)
        check("the UFM as it was", d.scope.block("DIAG:UFM?"), ufm)
        d.settle()
        check("Vpp before a restart", float(d.measure("VPP")), vpp, 0.02)
    with Device(program, *signal, "--flash", flash) as d:
        d.settle("*RST")
        check("Vpp with the gains of the copy", float(d.measure("VPP")), vpp * 1.1, 0.03)
        check("the copy after a restart", d.scope.block("CAL:FACT?"), copy)
        check("CAL:FACT:CLE", errors(d, b"CAL:FACT:CLE"), [])
        check("no copy after CAL:FACT:CLE", no_block(d, "CAL:FACT?"), ["-230"])
        check("CAL:FACT:CLE again", errors(d, b"CAL:FACT:CLE"), [])
        # Until a restart no factory calibration is used: not the copy
        # that was erased, and not one saved to its place after it.
        d.settle()
        check("Vpp after CAL:FACT:CLE", float(d.measure("VPP")), vpp / 1.05, 0.02)
        check("CAL:FACT after CAL:FACT:CLE", errors(d, send(copy)), [])
        d.settle()
        check("Vpp with a copy saved after CAL:FACT:CLE", float(d.measure("VPP")), vpp / 1.05, 0.02)
        check("CAL:FACT:CLE of that copy", errors(d, b"CAL:FACT:CLE"), [])
    with Device(program, *signal, "--flash", flash) as d:
        d.settle("*RST")
        check("Vpp without the copy", float(d.measure("VPP")), vpp, 0.02)
        d.no_errors("the copy of the factory calibration")

    # The calibration where an older stock firmware kept it.
    shutil.copyfile(CALIBRATED, flash)
    for start in ("first", "second"):
        with Device(program, *signal, "--flash", flash, "--stock-flash") as d:
            d.settle("*RST")
            check("stock flash, %s start: no CaliParam in the UFM" % start,
                  d.scope.block("DIAG:UFM?")[756], 0)
            check("stock flash, %s start: the copy" % start,
                  d.scope.block("CAL:FACT?"), ufm[504:740] + blank)
            check("stock flash, %s start: what the stock firmware left" % start,
                  d.scope.block("CAL:FACT:STOC?"), ufm[504:740] + blank)
            check("stock flash, %s start: serial number" % start,
                  d.scope.query("*IDN?").split(",")[2], "VIRTUAL0001-70")
            check("stock flash, %s start: Vpp" % start, float(d.measure("VPP")), vpp, 0.02)
            d.no_errors("the stock flash")


def generator_snap(program, folder):
    """`WAV:SNAP` after a change of the generator gives a capture of the
    new signal. Without the fix, the capture that was under way when the
    generator changed was taken, and its frequency could be the old one.
    The same for a new table of the arbitrary wave that plays, which
    changes the output and none of the settings.

    On the virtual device only the `MEAS:ITEM? FREQ` halves catch that:
    without the fix up to 5 of 10 are wrong, but not in every run: one run
    of eight had none wrong. The spectrum half was almost never wrong
    here, though on a 2D42 it was wrong every time; it is kept to catch
    new errors."""
    with Device(program, "--ch1", "out") as d:
        d.settle("*RST", "SOUR:FUNC SIN", "SOUR:FREQ 2000", "SOUR:VOLT 2", "OUTP ON",
                 "TRIG:EDGE:LEV 0", "TIM:SCAL 1e-3")
        frequencies = (3000, 2000) * 5
        wrong = 0
        for f in frequencies:
            d.scope.write("SOUR:FREQ %d" % f)
            d.scope.write("WAV:SNAP")
            wrong += abs(float(d.measure("FREQ")) - f) > 20
        check("MEAS:ITEM? FREQ after SOUR:FREQ and WAV:SNAP, wrong of %d" % len(frequencies),
              wrong, 0)
        d.settle("TIM:MODE FFT", "DISP:FFT:WIND HANN", "DISP:FFT:AVER OFF")
        wrong = 0
        for f in frequencies:
            d.scope.write("SOUR:FREQ %d" % f)
            d.scope.write("WAV:SNAP")
            head = d.scope.block("WAV:SPEC?").partition(b"\n")[0].decode().split(",")
            width, peak = float(head[3]), float(head[4])
            wrong += abs(peak - f) > width
        check("WAV:SPEC? peak after SOUR:FREQ and WAV:SNAP, wrong of %d" % len(frequencies),
              wrong, 0)
        # A new table while the arbitrary wave plays changes the output
        # but none of the settings: one period of a square wave in the
        # table, then two, at 2000 Hz.
        tables = {2000: struct.pack("<2H", 0, 4095), 4000: struct.pack("<4H", 0, 4095, 0, 4095)}
        d.scope.port.write(b"SOUR:ARB:DATA #14" + tables[2000] + b"\n")
        d.settle("TIM:MODE MAIN", "SOUR:FREQ 2000", "SOUR:FUNC ARB")
        wrong = 0
        frequencies = (4000, 2000) * 5
        for f in frequencies:
            d.scope.port.write(b"SOUR:ARB:DATA #1%d" % len(tables[f]) + tables[f] + b"\n")
            d.scope.write("WAV:SNAP")
            wrong += abs(float(d.measure("FREQ")) - f) > 40
        check("MEAS:ITEM? FREQ after SOUR:ARB:DATA and WAV:SNAP, wrong of %d" % len(frequencies),
              wrong, 0)
        d.no_errors("WAV:SNAP after the generator")


def connections(program, folder):
    """A program that goes away while SCPI waits for a capture that does
    not come, with input left, does not keep the next one out."""
    with Device(program, "--ch1", "off") as d:
        host, port = d.address.split(":")
        d.scope.port.close()
        # Few lines fit into the buffer of the port, many do not.
        for lines in (1, 40, 5000):
            with socket.create_connection((host, int(port)), 5) as s:
                s.sendall(b"*RST\nTRIG:SWE NORM\nTRIG:EDGE:LEV 1\nSING\n*WAI\n"
                          + b"TIM:SCAL 1e-3\n" * lines)
                time.sleep(0.5)
            d.scope = scpi.Scope("socket://" + d.address, 5)
            try:
                reply = d.scope.query("*IDN?").split(",")[0]
            except TimeoutError as e:
                reply = str(e)
            check("connection after one with %d lines left" % lines, reply, "hantek2xx2-fw")
            d.scope.port.close()

        # What the program that went away left of its line, and the lines
        # read with it, are not executed for the next one: the wait ends
        # when the port is opened anew. Without the fix the scale was 2 V
        # and the output on.
        cases = (("line", b"SING;*WAI;CHAN1:SCAL 2;OUTP ON\n"),
                 ("packet", b"SING;*WAI\nCHAN1:SCAL 2\nOUTP ON\n"))
        for what, left in cases:
            with socket.create_connection((host, int(port)), 5) as s:
                s.sendall(b"*RST\nTRIG:SWE NORM\nTRIG:EDGE:LEV 1\n")
                time.sleep(0.3)
                s.sendall(left)
                time.sleep(0.5)
            d.scope = scpi.Scope("socket://" + d.address, 5)
            what = "rest of the %s of a program that went away" % what
            check(what + ", scale", float(d.scope.query("CHAN1:SCAL?")), 0.5)
            check(what + ", output", d.scope.query("OUTP?"), "0")
            d.no_errors(what)
            d.scope.port.close()

        # A line read with the one that was cut short is dropped, not
        # read: its block does not get into the table, which keeps the
        # waveform loaded before.
        table = b"\x00\x00\xff\x0f"
        with socket.create_connection((host, int(port)), 5) as s:
            s.sendall(b"*RST\nTRIG:SWE NORM\nTRIG:EDGE:LEV 1\nSOUR:ARB:DATA #14" + table + b"\n")
            time.sleep(0.3)
            s.sendall(b"SING;*WAI\nSOUR:ARB:DATA #14\x00\x00\x00\x00\n")
            time.sleep(0.5)
        d.scope = scpi.Scope("socket://" + d.address, 5)
        d.scope.port.write(b"SOUR:ARB:DATA?\n")
        check("table after a block of a program that went away",
              d.scope.port.read(8), b"#14" + table + b"\n")
        d.no_errors("a block of a program that went away")
        d.scope.port.close()

        # The errors of the program that went away are not for the next
        # one, and neither is the rest of the time it holds a key for.
        with socket.create_connection((host, int(port)), 5) as s:
            s.sendall(b"*RST\nNONE\nSYST:KEY Time,10000\n")
            time.sleep(0.5)
        d.scope = scpi.Scope("socket://" + d.address, 5)
        try:
            reply = d.scope.query("*IDN?").split(",")[0]
        except TimeoutError as e:
            reply = str(e)
        check("connection after one that holds a key", reply, "hantek2xx2-fw")
        check("event register after a program that went away", d.scope.query("*ESR?"), "0")
        d.no_errors("a program that went away")
        d.scope.port.close()

        # Nor is its window: `WAV:FRAM?` would answer `NAN` without an
        # error to a program that does not know `WAV:STAR`.
        with socket.create_connection((host, int(port)), 5) as s:
            s.sendall(b"*RST\nWAV:STAR 5000\nWAV:STOP 100\n")
            time.sleep(0.5)
        d.scope = scpi.Scope("socket://" + d.address, 5)
        check("window after a program that went away",
              (d.scope.query("WAV:STAR?"), d.scope.query("WAV:STOP?")), ("1", "3072"))
        d.scope.port.close()


class WebSocket:
    """The same port as a web page uses it."""

    def __init__(self, address, origin):
        host, port = address.split(":")
        self.socket = socket.create_connection((host, int(port)), 10)
        self.stream = self.socket.makefile("rb")
        key = base64.b64encode(os.urandom(16)).decode()
        self.socket.sendall((
            "GET /scpi HTTP/1.1\r\nHost: %s\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
            "Origin: %s\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: %s\r\n\r\n"
            % (address, origin, key)).encode())
        self.status = int(self.stream.readline().split()[1])
        headers = iter(lambda: self.stream.readline().strip(), b"")
        headers = dict(line.split(b": ", 1) for line in headers)
        digest = hashlib.sha1((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()
        self.accepted = headers.get(b"Sec-WebSocket-Accept") == base64.b64encode(digest)

    def close(self):
        # The socket stays open as long as the stream is.
        self.stream.close()
        self.socket.close()

    def send(self, opcode, data):
        mask = os.urandom(4)
        self.socket.sendall(bytes([0x80 | opcode, 0x80 | len(data)]) + mask
                            + bytes(b ^ mask[i % 4] for i, b in enumerate(data)))

    def receive(self):
        opcode, size = self.stream.read(2)
        if size == 126:
            size, = struct.unpack(">H", self.stream.read(2))
        elif size == 127:
            size, = struct.unpack(">Q", self.stream.read(8))
        return opcode & 15, self.stream.read(size)

    def read(self, size):
        data = b""
        while len(data) < size:
            data += self.receive()[1]
        return data


def post(address, wait):
    """What a page gets that sends a command without a WebSocket, as it
    can to any address. `wait` is the time from the connection to it."""
    host, port = address.split(":")
    reply = b""
    with socket.create_connection((host, int(port)), 5) as s:
        time.sleep(wait)
        s.sendall(b"POST / HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: https://example.org\r\n"
                  b"Content-Type: text/plain\r\nContent-Length: 6\r\n\r\n*IDN?\n")
        try:
            while data := s.recv(4096):
                reply += data
        except ConnectionResetError:
            pass
        except TimeoutError:
            reply += b"not closed"
    return reply


def web_pages(program, folder):
    with Device(program, "--origin", "https://example.com") as d:
        d.scope.port.close()
        for origin, status in (("http://localhost:5173", 101), ("https://fyfar.github.io", 101),
                               ("https://example.com", 101), ("https://example.org", 403),
                               ("null", 403)):
            web = WebSocket(d.address, origin)
            check("page from " + origin, (web.status, web.accepted), (status, status == 101))
            web.close()

        reply = post(d.address, 0)
        check("POST from a page", (reply[:13], b"2D72" in reply), (b"HTTP/1.1 426 ", False))
        reply = post(d.address, 0.5)
        check("late POST from a page", b"2D72" in reply or b"not closed" in reply, False)

        web = WebSocket(d.address, "http://localhost:5173")
        # A line in two messages, as the bytes may be divided anywhere.
        web.send(2, b"*ID")
        web.send(2, b"N?\n")
        reply = b""
        while not reply.endswith(b"\n"):
            reply += web.receive()[1]
        check("*IDN? from a page", reply.split(b",")[0], b"hantek2xx2-fw")
        web.send(9, b"ping")
        check("ping", web.receive(), (10, b"ping"))
        web.send(2, b"DISP:DATA?\n")
        size = 320 * 240 * 2 + 66
        picture = web.read(11 + size + 1)
        check("picture for a page", (picture[:13], len(picture)), (b"#9%09dBM" % size, 11 + size + 1))
        web.send(8, struct.pack(">H", 1000))
        check("close", web.receive(), (8, struct.pack(">H", 1000)))
        web.close()

        d.scope = scpi.Scope("socket://" + d.address, 5)
        check("a program after a page", d.scope.query("*IDN?").split(",")[0], "hantek2xx2-fw")


def frame_lines(d):
    """The lines of a reply to `WAV:FRAM?`, asked again while the reply is
    `NAN`: there was no capture to send within a second."""
    for _ in range(20):
        try:
            return d.scope.block("WAV:FRAM?").split(b"\n")
        except ValueError:
            pass
    raise ValueError("WAV:FRAM?: NAN 20 times")


def frame(d):
    """A reply to `WAV:FRAM?`: the number of the capture, and of its first
    channel the points, the x increment and the x origin."""
    head = frame_lines(d)
    fields = head[1].decode().split(",")
    return int(head[0].split(b",")[0]), int(fields[3]), float(fields[5]), float(fields[6])


def frame_points(d):
    """A reply to `WAV:FRAM?` with one channel on: the number of the
    capture, the number of points and the points."""
    head, preamble, points = b"\n".join(frame_lines(d)).split(b"\n", 2)
    return int(head.split(b",")[0]), int(preamble.split(b",")[3]), points


def frame_head(d):
    """The first line of a reply to `WAV:FRAM?`: the number of the
    capture, the channels, the samples it has so far, the time between
    two of them and the samples of a complete capture."""
    fields = frame_lines(d)[0].decode().split(",")
    return (int(fields[0]), int(fields[1]), int(fields[2]), float(fields[3]), int(fields[4]))


def no_frame(d):
    """`NAN` if `WAV:FRAM?` answers that and not a block, and how long
    the reply took in s."""
    began = time.monotonic()
    try:
        d.scope.block("WAV:FRAM?")
        reply = "a block"
    except ValueError as error:
        reply = str(error).rpartition(" ")[2]
    return reply, time.monotonic() - began


def contract(program, folder):
    """What OpenOSC Panel's `COMMANDS.md` asks for, as of 2026-12-21: the
    fields of `SYST:CAP?`, the first line of a frame, the parts of a
    capture that is still taken under one number, the x origin of a
    capture without a trigger, `WAV:STOP` after the end, `NAN` without an
    error within a second and `SOUR:VOLT` peak to peak."""
    with Device(program, "--no-generator") as d:
        fields = dict(f.split("=") for f in d.scope.query("SYST:CAP?").split(","))
        check("fields without a generator",
              [fields.get(k) for k in ("MODEL", "GENF", "DUTY", "GENLEV", "GENOFF")],
              ["2C72", "SQU:1..1e7", "0..100:1", None, None])
        check("level of the test signal", d.scope.query("SOUR:VOLT?"), "2.0e+00")
        # They follow `SYST:AWG:FORC`.
        d.scope.write("SYST:AWG:FORC ON")
        check("fields with a generator forced", "GENLEV=" in d.scope.query("SYST:CAP?"), True)
        check("model with a generator forced", d.scope.query("*IDN?").count("2C72"), 1)
        d.no_errors("the fields")
    # No edge at the input: every capture is without a trigger.
    with Device(program, "--ch1", "dc,1") as d:
        fields = dict(f.split("=") for f in d.scope.query("SYST:CAP?").split(","))
        for key, value in (
                ("DATA", "WIN;SHOT;MEAS;WAVE;ENV;FRAM;SPEC"), ("ROLL", "0.1"),
                ("TRIG", "FORCE"), ("SCOPE", "AUTO;HOFF"),
                ("DMMF", "VDC;VAC;RES;CONT;DIOD;CAP;ADC;AAC;MVDC;MADC;MAAC"),
                ("DMMX", "HOLD;REL"), ("MODE", "1"),
                ("GENF", "SIN:1..2.5e7;SQU:1..1e7;RAMP:1..1e6"), ("DUTY", "0..100:1"),
                ("GENLEV", "0..5:0.002"), ("GENOFF", "-2.5..2.5:0.001")):
            check("field " + key, fields.get(key), value)

        # The model is by the generator that is there, forced or not.
        d.scope.write("SYST:AWG:FORC ON")
        check("model with its own generator forced", d.scope.query("*IDN?").count("2D72"), 1)
        d.scope.write("SYST:AWG:FORC OFF")

        # `*RST` leaves the errors and the event register to `*CLS`.
        d.scope.write("NONE")
        d.scope.write("*RST")
        check("errors after *RST", [e.split(",")[0] for e in d.scope.errors()], ["-113"])
        check("event register after *RST", int(d.scope.query("*ESR?")) & 32, 32)

        # Peak to peak: half of it and the offset are 2.5 V at the most.
        d.scope.write("*RST")
        for line, level, errors in (
                ("SOUR:VOLT 2", "2.0e+00", []), ("SOUR:VOLT 5", "5.0e+00", []),
                ("SOUR:VOLT 5.002", "5.0e+00", ["-222"]), ("SOUR:VOLT -1", "5.0e+00", ["-222"]),
                ("SOUR:VOLT 3;SOUR:VOLT:OFFS 1", "3.0e+00", []),
                ("SOUR:VOLT 3.2", "3.0e+00", ["-222"]), ("SOUR:VOLT 0.003", "4.0e-03", [])):
            d.scope.write(line)
            check(line, (d.scope.query("SOUR:VOLT?"),
                         [e.split(",")[0] for e in d.scope.errors()]), (level, errors))

        d.settle("*RST")
        d.scope.write("WAV:STOP 5000")
        check("WAV:STOP after the end", d.scope.query("WAV:STOP?"), "3072")
        d.scope.write("WAV:STOP 0")
        check("WAV:STOP 0", [e.split(",")[0] for e in d.scope.errors()], ["-222"])
        d.scope.write("WAV:POIN 10")
        check("WAV:POIN 10", frame(d)[1], 10)
        d.scope.write("WAV:POIN 0")

        # The auto sweep without a trigger: the time is counted from
        # the first sample of the capture.
        time.sleep(1.2)
        check("state without a trigger", d.scope.query("TRIG:STAT?"), "AUTO")
        check("x origin without a trigger", frame(d)[1:], (3072, 1e-5, 0))
        check("x origin of WAV:PRE?", d.scope.query("WAV:PRE?").split(",")[5], "0.0e+00")
        d.scope.write("WAV:STAR 101")
        check("x origin from point 101", frame(d)[1:], (2972, 1e-5, 1e-3))
        # The first line is of the capture, not of the points sent.
        d.scope.write("WAV:POIN 320")
        check("the first line", frame_head(d)[1:], (1, 3072, 1e-5, 3072))
        d.scope.write("WAV:POIN 0")
        # Nothing to send is `NAN` and no error: a first sample after
        # the end of the capture. One channel is always on.
        d.scope.write("WAV:STAR 5000")
        check("WAV:STAR after the end", d.scope.query("WAV:STAR?"), "5000")
        check("no sample from there", no_frame(d)[0], "NAN")
        d.scope.write("WAV:STAR 16777217")
        check("WAV:STAR above the last sample",
              [e.split(",")[0] for e in d.scope.errors()], ["-222"])
        d.scope.write("WAV:STAR 1")
        # No capture comes in the normal sweep without an edge: `NAN`
        # within a second, and a `STOP` behind it is not held up longer.
        d.scope.write("TRIG:SWE NORM")
        d.scope.query("*OPC?")
        waits = [no_frame(d) for _ in range(3)]
        check("no new capture", waits[-1][0], "NAN")
        check("within a second", 0.5 < waits[-1][1] < 1.3, True)
        began = time.monotonic()
        d.scope.write("WAV:FRAM?")
        d.scope.write("STOP")
        # The reply of the frame comes first.
        replies = [d.scope.query("TRIG:STAT?"), d.scope.port.readline().decode().strip()]
        check("a STOP behind the wait", replies, ["NAN", "STOP"])
        check("is done within a second", time.monotonic() - began < 1.3, True)
        d.no_errors("NAN of WAV:FRAM?")
        d.scope.write("TRIG:SWE AUTO")
        d.scope.write("RUN")
        d.scope.query("*OPC?")

        # A slow acquisition: its parts have one number and more points
        # each, the next capture another number.
        d.scope.write("TIM:SCAL 0.1")
        d.scope.query("*OPC?")
        # The capture of before may not have been sent yet.
        parts = []
        while len(parts) < 30 and not (parts and parts[-1][0] != parts[0][0]):
            part = frame(d)
            if part[2] == 1e-3:
                parts.append(part)
        first = [p for p in parts if p[0] == parts[0][0]]
        check("the parts of the slow capture", len(first) > 5, True)
        check("each part with more points",
              all(a[1] < b[1] for a, b in zip(first, first[1:])), True)
        check("the last part is whole", first[-1][1], 3072)
        check("x origin of the parts", {p[3] for p in first}, {0})
        check("the capture after it", parts[-1][0], first[0][0] + 1)
        # A part that has more samples after `WAV:STOP` alone is sent
        # too: its first line tells how far the capture is.
        d.scope.write("WAV:STOP 700")
        # Up to the third such part of one capture, wherever in a capture
        # the first reply is: about twelve parts make one. The capture
        # then goes on, for the check of a part up to `WAV:STOP`.
        heads, after = [], []
        while len(heads) < 30 and len(after) < 3:
            heads.append(frame_head(d))
            after = [h for h in heads if h[0] == heads[-1][0] and h[2] > 700]
        check("parts after WAV:STOP", len(after) > 2, True)
        check("each with more samples",
              all(a[2] < b[2] for a, b in zip(after, after[1:])), True)
        check("of a capture of 3072", {h[4] for h in heads}, {3072})
        check("a part up to WAV:STOP", frame(d)[1], 700)
        d.scope.write("WAV:STOP 3072")

        # The roll: one capture while it grows, from 0 s; then each
        # part is another capture.
        d.scope.write("ACQ:ROLL ON")
        d.scope.query("*OPC?")
        parts = [frame(d) for _ in range(6)]
        check("state in the roll", d.scope.query("TRIG:STAT?"), "RUN")
        check("the roll grows under one number", len({p[0] for p in parts[1:]}), 1)
        check("with more points", all(a[1] < b[1] for a, b in zip(parts[1:], parts[2:])), True)
        check("x origin in the roll", {p[3] for p in parts[1:]}, {0})
        parts = [frame_points(d) for _ in range(2)]
        while parts[-1][1] < 3072:
            parts.append(frame_points(d))
        # The part that fills the capture has another number if it has
        # dropped samples, and the same one if it fills it to the sample.
        # That is not rare: the roll starts in step with the reads, and
        # twelve of them 256 ms apart, as on a slow computer, are 3072
        # samples. The noise tells whether it begins where the part
        # before did.
        before, full = parts[-2:]
        check("points of the part before the full roll", 0 < before[1] < 3072, True)
        check("the full roll has the number of the part before only if it begins with it",
              full[0] == before[0], full[2][:before[1]] == before[2])
        parts = [frame(d) for _ in range(3)]
        check("the full roll", [p[1] for p in parts], [3072] * 3)
        check("is another capture each time", len({p[0] for p in parts}), 3)
        check("the first line in the full roll", frame_head(d)[2:], (3072, 1e-3, 3072))
        d.no_errors("the contract")


def contract_parts(program, folder):
    """The parts of a capture that has a trigger, as OpenOSC Panel's
    `COMMANDS.md` has them: the x origin of each, and `WAV:SNAP`,
    `WAV:ENV?` and the wait for a spectrum, which tell them by their
    points."""
    with Device(program, "--ch1", "square,5,2") as d:
        d.scope.write("*RST")
        d.scope.write("TRIG:EDGE:LEV 0")
        d.scope.write("TIM:MODE FFT")
        d.scope.write("TIM:SCAL 0.1")
        d.scope.query("*OPC?")
        # A whole capture, and the first part of the next.
        parts = []
        while len(parts) < 40 and len({p[0] for p in parts}) < 3:
            part = frame(d)
            if part[2] == 1e-3:
                parts.append(part)
        numbers = sorted({p[0] for p in parts})
        whole = [p for p in parts if p[0] == numbers[1]]
        check("the parts of the capture", len(whole) > 5, True)
        check("each part with more points",
              all(a[1] < b[1] for a, b in zip(whole, whole[1:])), True)
        check("the last part is whole", whole[-1][1], 3072)
        check("one x origin for the parts", len({p[3] for p in whole}), 1)
        check("x origin before the trigger", whole[0][3], -0.63, 0.02)
        number, points = parts[-1][:2]
        check("the capture after it", number, numbers[1] + 1)

        def held():
            reply = d.scope.query("WAV:SEQ?;WAV:PRE?")
            return int(reply.split(";")[0]), int(reply.split(",")[2])

        # The spectrum is of 1024 samples about the trigger: the part
        # that has them comes after this one, in the same capture.
        check("a part without the samples of the spectrum", points < 1100, True)
        d.scope.write("WAV:SNAP")
        d.scope.block("WAV:SPEC?")
        after = held()
        check("the spectrum of a later part", (after[0], after[1] > points), (number, True))
        # A later part is newer than `WAV:SNAP`.
        for name in ("WAV:SNAP", "WAV:SNAP again"):
            before = after
            d.scope.write("WAV:SNAP")
            after = held()
            check(name, (after[0], after[1] > before[1]), (number, True))
        # `WAV:ENV?` sends each part once: the time they cover grows.
        covered = []
        for _ in range(2):
            head = d.scope.block("WAV:ENV?").split(b"\n")
            fields = head[1].decode().split(",")
            covered.append((int(head[0].split(b",")[0]), int(fields[3]) * float(fields[5])))
        check("WAV:ENV? of the capture", [c[0] for c in covered], [number] * 2)
        check("WAV:ENV? with more of it", covered[0][1] < covered[1][1], True)
        d.no_errors("the parts")


class LateScope(scpi.Scope):
    """Waits before each line, so that a scope that runs has another
    capture for each."""

    def write(self, line):
        time.sleep(0.1)
        super().write(line)


def read_csv(path):
    """The names of the columns, and the columns."""
    with open(path) as file:
        names = file.readline().strip().split(",")
        return names, [list(c) for c in zip(*([float(f) for f in r.split(",")] for r in file))]


def csv_export(program, folder):
    """`--csv` of `tools/scpi.py`: both channels are of one capture while
    the scope runs. Both inputs have the same sine and nothing triggers,
    so every capture begins at another phase: the channels are the same
    at each sample of one capture, whatever its phase, and not in two."""
    path = os.path.join(folder, "capture.csv")
    with Device(program, "--ch1", "sine,1000,2", "--ch2", "sine,1000,2") as d:
        d.settle("*RST", "CHAN2:DISP ON", "CHAN2:SCAL 0.5", "TRIG:EDGE:LEV 1.8")
        check("state without a trigger", d.scope.query("TRIG:STAT?"), "AUTO")
        d.scope = LateScope("socket://" + d.address, 10)
        for n in range(1, 4):
            scpi.write_csv(d.scope, path)
            names, (times, ch1, ch2) = read_csv(path)
            check("columns, %d" % n, names, ["time_s", "ch1_v", "ch2_v"])
            check("points, %d" % n, len(times), 3072)
            check("CH1 peak to peak, %d" % n, max(ch1) - min(ch1), 2, 0.1)
            # 0.15 V are 7.5 counts; the noise and the zero are 2 or 3.
            check("greatest difference of the channels in V, %d" % n,
                  max(abs(a - b) for a, b in zip(ch1, ch2)), 0, 0.15)

        # A capture of the time base set just before, not one of before
        # that was not sent yet, and a whole one at 100 ms/div, where it
        # comes in parts.
        for scale, step in ((1e-4, 1e-6), (1e-3, 1e-5), (0.1, 1e-3), (1e-3, 1e-5)):
            d.scope.write("TIM:SCAL %g" % scale)
            scpi.write_csv(d.scope, path)
            times = read_csv(path)[1][0]
            check("points at %g s/div" % scale, len(times), 3072)
            check("time between two points at %g s/div" % scale,
                  times[1] - times[0], step, step / 1000)

        # The capture that is held, with a scale and a position of its
        # own for each channel, is that of WAV:PRE? and WAV:DATA?.
        d.settle("CHAN2:SCAL 1", "CHAN2:OFFS 1", "TRIG:EDGE:LEV 0")
        d.scope.write("STOP")
        check("stopped", d.scope.query("TRIG:STAT?"), "STOP")
        for n in (1, 2):
            check("saved while stopped, %d" % n, scpi.write_csv(d.scope, path), True)
            columns = read_csv(path)[1]
            for ch in (1, 2):
                times, volts = d.scope.waveform(ch)
                check("points of CH%d, %d" % (ch, n), len(columns[ch]), len(volts))
                check("times as of WAV:PRE? of CH%d, %d" % (ch, n),
                      max(abs(a - b) for a, b in zip(columns[0], times)), 0, 1e-9)
                check("volts as of WAV:DATA? of CH%d, %d" % (ch, n),
                      max(abs(a - b) for a, b in zip(columns[ch], volts)), 0, 1e-5)
        d.scope.write("CHAN1:DISP OFF")
        d.scope.write("RUN")
        d.settle()
        scpi.write_csv(d.scope, path)
        check("CH2 alone", read_csv(path)[0], ["time_s", "ch2_v"])

        # No trigger in the normal sweep: once the capture that is held
        # was sent, there is none to save.
        d.scope.write("CHAN1:DISP ON")
        d.settle()
        d.scope.write("TRIG:SWE NORM")
        d.scope.write("TRIG:EDGE:LEV 1.8")
        d.no_errors("saving")
        for _ in range(10):
            if no_frame(d)[0] == "NAN":
                break
        os.remove(path)
        # The device serves one connection at a time.
        d.scope.port.close()
        done = subprocess.run(
            [sys.executable, os.path.join(TOP, "tools", "scpi.py"), "-p",
             "socket://" + d.address, "-t", "2", "--csv", path],
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, encoding="utf-8")
        check("no capture, exit status", done.returncode, 1)
        check("no capture, message", done.stderr.strip(),
              "No capture to save. Send STOP first to save the capture that the scope holds.")
        check("no capture, file", os.path.exists(path), False)


def phase(times, values, frequency):
    """Where in its period a sine is at the time 0, in s."""
    turns = [2 * math.pi * frequency * t for t in times]
    mean = sum(values) / len(values)
    sine = sum((v - mean) * math.sin(a) for v, a in zip(values, turns))
    cosine = sum((v - mean) * math.cos(a) for v, a in zip(values, turns))
    return math.atan2(cosine, sine) / (2 * math.pi * frequency)


def x_origins(d, cases):
    """The x origins of the two channels with the trigger on each."""
    d.settle("*RST", "CHAN2:DISP ON", "CHAN1:SCAL 1", "CHAN2:SCAL 1", "TRIG:EDGE:LEV 0")
    for limit, scale, half in cases:
        for source in (1, 2):
            what = "%s, %g s/div, trigger on CH%d" % (limit, scale, source)
            d.settle("ACQ:SRAT:MAX " + limit, "TIM:SCAL %g" % scale,
                     "TRIG:EDGE:SOUR CHAN%d" % source, "TRIG:EDGE:LEV 0")
            heads = [line.decode().split(",") for line in frame_lines(d)[1:3]]
            step, first = float(heads[0][5]), [float(head[6]) for head in heads]
            own, other = first[source - 1], first[2 - source]
            later = -half if source == 1 else half
            check("triggered, " + what, own < -1000 * step, True)
            check("the channel of the trigger, off a sample, " + what,
                  own / step - round(own / step), 0, 1e-3)
            check("the other channel later in ns, " + what, (other - own) * 1e9, later, 0.01)
            # The capture of a query of its own may have its trigger at
            # another sample.
            d.scope.write("WAV:SOUR CHAN%d" % (3 - source))
            samples = (float(d.scope.query("WAV:PRE?").split(",")[5]) - later * 1e-9) / step
            check("WAV:PRE? of the other channel, off that, " + what,
                  samples - round(samples), 0, 1e-3)


def channel_times(program, folder):
    """The same fast sine at both channels: they lie on each other on the
    screen, in X-Y and by the x origins over SCPI, although the ADC takes
    channel 2 half a period of its clock before channel 1. The channel of
    the trigger is the one that stays."""
    path = os.path.join(folder, "times.csv")
    hz = 9.7e6
    # The limit of the rate, s/div, and half a period of the clock of the
    # ADC in ns; 0 where the shift is too little to be told.
    with Device(program, "--ch1", "sine,7e5,2", "--ch2", "sine,7e5,2") as d:
        x_origins(d, (("200e6", 2e-6, 5), ("200e6", 5e-6, 5), ("200e6", 2e-5, 50),
                      ("200e6", 2e-4, 0)))
        d.no_errors("the times of the channels at the slow time bases")
    sine = "sine,%g,2" % hz
    with Device(program, "--ch1", sine, "--ch2", sine) as d:
        x_origins(d, (("250e6", 2e-8, 4), ("200e6", 2e-8, 5), ("142.9e6", 2e-8, 7),
                      ("76.9e6", 2e-8, 13)))
        for source in (1, 2):
            d.settle("ACQ:SRAT:MAX 200e6", "TIM:SCAL 2e-8", "TRIG:EDGE:SOUR CHAN%d" % source,
                     "TRIG:EDGE:LEV 0", "CHAN1:OFFS 2", "CHAN2:OFFS -2")
            scpi.write_csv(d.scope, path)
            times, ch1, ch2 = read_csv(path)[1]
            check("CH2 later in the CSV file in ns, trigger on CH%d" % source,
                  (phase(times, ch1, hz) - phase(times, ch2, hz)) * 1e9, 0, 0.3)
            time.sleep(0.6)
            rows = trace_rows(d)
            both = [(a, b) for a, b in zip(*rows) if a is not None and b is not None]
            check("columns with both traces, trigger on CH%d" % source, len(both) > 200, True)
            apart = sum(b - a for a, b in both) / len(both)
            # 1.3 rows a column at the steepest: 6 columns are 8 rows.
            check("greatest distance of the traces on the screen, trigger on CH%d" % source,
                  max(abs(b - a - apart) for a, b in both), 0, 3.5)

        # No time of a trigger: from the first point on for both.
        d.settle("TRIG:EDGE:LEV 1.8", "TRIG:SWE AUTO")
        check("no trigger", d.scope.query("TRIG:STAT?"), "AUTO")
        heads = [line.decode().split(",") for line in frame_lines(d)[1:3]]
        check("x origins without a trigger", [float(head[6]) for head in heads], [0, 0])

        # A line and no loop, which is 8 counts off it at the widest.
        d.settle("TRIG:EDGE:LEV 0", "CHAN1:OFFS 0", "CHAN2:OFFS 0", "TIM:MODE XY")
        time.sleep(0.6)
        check("mean distance from the diagonal in X-Y", off_diagonal(d), 0, 2.5)
        d.no_errors("the times of the channels")


def screen(d):
    """The colours of the screen by row, from the top, and column."""
    data = d.scope.block("DISP:DATA?")[-2 * 320 * 240:]
    return [[data[2 * (320 * y + x):2 * (320 * y + x) + 2] for x in range(320)]
            for y in reversed(range(240))]


def trace_rows(d):
    """The mean row of the trace of each channel by column, `None` where
    there is none (`CHANNEL_COLOURS` in src/ui/theme.rs)."""
    picture = screen(d)
    result = []
    for colour in (b"\xe0\xff", b"\x9f\x44"):
        rows = [[y for y in range(24, 216) if picture[y][x] == colour] for x in range(12, 308)]
        result.append([(ys[0] + ys[-1]) / 2 if ys else None for ys in rows])
    return result


def off_diagonal(d):
    """How far from their line the points of X-Y are in the mean, in counts
    along Y, with the same signal at both channels. In a box in the
    middle, without the marks."""
    picture = screen(d)
    sums = [x + y for y in range(80, 161) for x in range(120, 201)
            if picture[y][x] in (b"\xe0\xff", b"\x9f\x44")]
    middle = sum(sums) / max(len(sums), 1)
    return sum(abs(s - middle) for s in sums) / len(sums) if len(sums) > 40 else math.inf


# In the order of the runs of before, which the lines follow when one
# test runs at a time. `calibrate` makes the flash of the others, and
# `help_text` starts no device.
def open_gateware(d):
    """The scope with the open gateware. All of the tests with it:
    --gateware."""
    d.scope.write("*RST")
    for scale, hz in (("2e-7", 1e6), ("1e-3", 1000), ("1e-1", 10)):
        d.settle("SOUR:FREQ %d" % hz, "TIM:SCAL " + scale)
        check("frequency of the test signal at %s s/div" % scale,
              d.measure("FREQ"), hz, hz * 0.02)
        check("trigger at %s s/div" % scale, d.scope.query("TRIG:STAT?"), "TD")
    d.settle("TIM:SCAL 1e-3", "SOUR:FREQ 1000")
    for duty in (20, 75, 50):
        d.settle("SOUR:PULS:DCYC %d" % duty)
        check("duty cycle of the test signal", d.measure("PDUT"), duty, 1)
    d.no_errors("the open gateware")


def gateware_diagnostics(d):
    """The commands of the feature `fpga-diag`, on a scope that runs with
    Hantek's design at first."""
    def errors(line):
        d.scope.write(line)
        return [e.split(",")[0] for e in d.scope.errors()]

    check("DIAG:FPGA:TEST before a load", errors("DIAG:FPGA:TEST 0"), ["-221"])
    ufm = d.scope.block("DIAG:UFM?")
    d.settle("*RST", "TIM:SCAL 1e-3", "SOUR:FREQ 1000")
    for line, outcome, version, runs in (
            ("DIAG:FPGA:REFR", "REFRESHED", "0200", "0"),
            ("DIAG:FPGA:LOAD", "LOADED", "475703010000F300", "1"),
            ("DIAG:FPGA:REFR", "REFRESHED", "0200", "0"),
            ("DIAG:FPGA:LOAD", "LOADED", "475703010000F300", "1")):
        check(line, errors(line), [])
        answer = d.scope.query("DIAG:FPGA:LOAD?").split(",")
        check("outcome of " + line, answer[0], outcome)
        fields = dict(f.split(" ") for f in answer[1:])
        check("IDCODE after " + line, fields["ID"], "012BA043")
        check("reads before the version after " + line, fields["WAIT"], "0")
        check("loads for " + line, fields["TRY"], "1" if outcome == "LOADED" else "0")
        check("version after " + line, fields["VERS"][:len(version)], version)
        check("SYST:GAT? after " + line, d.scope.query("SYST:GAT?"), "0," + runs)
        # The scope goes on with either.
        d.settle()
        check("frequency after " + line, d.measure("FREQ"), 1000, 20)
    d.scope.write("STOP")
    check("a load while stopped", errors("DIAG:FPGA:LOAD"), [])
    check("state after it", d.scope.query("TRIG:STAT?"), "STOP")
    d.settle("RUN")
    check("frequency after it", d.measure("FREQ"), 1000, 20)
    d.scope.write("DIAG:FPGA:TEST 2")
    d.scope.write("WAV:SNAP")
    pattern = bytes((a ^ a >> 8) & 255 for a in range(6144)) * 2
    data = d.scope.block("WAV:RAW?")
    check("the pattern", len(data) == 3072 and data in pattern, True)
    d.scope.write("DIAG:FPGA:TEST 0")
    d.settle()
    check("frequency without the pattern", d.measure("FREQ"), 1000, 20)
    check("DIAG:FPGA:TEST 8", errors("DIAG:FPGA:TEST 8"), ["-222"])
    d.settle("TIM:SCAL 1e-5")
    check("DIAG:FPGA:LINK?", d.scope.query("DIAG:FPGA:LINK? 200"), "200,0,0,200,0,0")
    # A capture there is too short, or too long.
    for scale in ("1e-7", "1e-3"):
        d.settle("TIM:SCAL " + scale)
        d.scope.query("DIAG:FPGA:LINK? 200")
        check("DIAG:FPGA:LINK? at %s s/div" % scale,
              [e.split(",")[0] for e in d.scope.errors()], ["-221"])
    check("the UFM as it was", d.scope.block("DIAG:UFM?"), ufm)


def open_generator(d):
    """The generator with the open gateware, whose table has the amplitude and
    the offset in it: each of them changed alone."""
    ask = ("VAVG", "VPP", "FREQ")
    d.settle("*RST", "TRIG:EDGE:LEV 0", "TIM:SCAL 1e-4", "SOUR:FUNC SIN", "SOUR:FREQ 10000",
             "SOUR:VOLT 2", "OUTP ON")
    for line, *want in (("SOUR:VOLT 2", 0, 2, 10000), ("SOUR:VOLT 3", 0, 3, 10000),
                        ("SOUR:VOLT:OFFS 0.5", 0.5, 3, 10000), ("SOUR:VOLT 1", 0.5, 1, 10000),
                        ("SOUR:FREQ 20000", 0.5, 1, 20000), ("SOUR:VOLT:OFFS -0.5", -0.5, 1, 20000)):
        d.settle(line, "TRIG:EDGE:LEV %g" % want[0])
        for item, value in zip(ask, want):
            check("%s after %s" % (item, line), d.measure(item), value,
                  0.1 if item != "FREQ" else value * 0.01)
    d.settle("OUTP OFF")
    check("VPP after OUTP OFF", d.measure("VPP"), 0, 0.1)
    d.settle("OUTP ON", "SOUR:FUNC SQU", "SOUR:PULS:DCYC 20", "SOUR:VOLT 2", "SOUR:VOLT:OFFS 0",
             "TRIG:EDGE:LEV 0", "SOUR:FREQ 1000", "TIM:SCAL 1e-3")
    check("VPP after OUTP ON", d.measure("VPP"), 2, 0.2)
    check("duty cycle", d.measure("PDUT"), 20, 1)
    d.no_errors("the generator with the open gateware")


def gateware(program, folder):
    """The setting `Open gateware`: off at first, and for the next start
    only."""
    with Device(program, "--no-generator", "--ch1", "out") as d:
        d.settle()
        check("SYST:GAT? at first", d.scope.query("SYST:GAT?"), "0,0")
        check("GATE in SYST:CAP?", "GATE=1" in d.scope.query("SYST:CAP?").split(","), True)
        for line, answer in (("SYST:GAT ON", "1,0"), ("*RST", "1,0"), ("SYST:GAT OFF", "0,0")):
            d.scope.write(line)
            check("SYST:GAT? after " + line, d.scope.query("SYST:GAT?"), answer)
        # In the settings list, and `Reset settings` below it.
        d.scope.write("SYST:KEY Menu")
        for _ in range(GATEWARE_ROW):
            d.scope.write("SYST:KEY Down")
        for keys, answer in ((("Enter",), "1,0"), (("Left",), "0,0"), (("Right",), "1,0"),
                             (("Down", "Enter"), "1,0"), (("Enter",), "0,0")):
            for key in keys:
                d.scope.write("SYST:KEY " + key)
            time.sleep(0.5)
            check("SYST:GAT? after " + ", ".join(keys), d.scope.query("SYST:GAT?"), answer)
        d.scope.write("SYST:KEY Menu")
        d.no_errors("the setting")
        d.scope.query("DIAG:FPGA:LOAD?")
        diagnostics = [e.split(",")[0] for e in d.scope.errors()] != ["-113"]
        if diagnostics:
            gateware_diagnostics(d)
    with Device(program, "--no-generator", "--ch1", "out", "--gateware") as d:
        open_gateware(d)
        d.scope.write("SYST:GAT OFF")
        check("SYST:GAT? after SYST:GAT OFF", d.scope.query("SYST:GAT?"), "0,1")
    with Device(program, "--ch1", "out", "--gateware") as d:
        open_generator(d)


def turn_page(d, count):
    """The settings list at its page `count` after the first."""
    d.scope.write("SYST:KEY Menu")
    for _ in range(count):
        d.scope.write("SYST:KEY F1")


def backlight_timer(program, folder):
    """`Backlight timer`: `DISP:BRIG:TIM`, the row on the page `Power`,
    and that the screen is dimmed after the time and comes back."""
    with Device(program) as d:
        d.settle()
        ask = lambda: d.scope.query("DISP:BRIG:TIM?")
        check("DISP:BRIG:TIM? at first", ask(), "OFF")
        for value in ("60", "120", "300", "OFF", "30"):
            d.scope.write("DISP:BRIG:TIM " + value)
            check("DISP:BRIG:TIM? after " + value, ask(), value)
        d.no_errors("DISP:BRIG:TIM")
        for value in ("31", "INF", "-30"):
            d.scope.write("DISP:BRIG:TIM " + value)
            check("errors of DISP:BRIG:TIM " + value, len(d.scope.errors()), 1)
        check("DISP:BRIG:TIM? after wrong ones", ask(), "30")
        d.scope.write("*RST")
        check("DISP:BRIG:TIM? after *RST", ask(), "30")
        turn_page(d, 1)
        for key, value in (("Left", "OFF"), ("Left", "OFF"), ("Enter", "30"), ("Right", "60"),
                           ("Right", "120"), ("Right", "300"), ("Right", "300"),
                           ("Enter", "OFF"), ("Up", "OFF"), ("Up", "OFF"), ("Right", "30")):
            d.scope.write("SYST:KEY " + key)
            d.scope.query("*OPC?")
            time.sleep(0.2)
            check("DISP:BRIG:TIM? after " + key, ask(), value)
        # A key begins the time anew, commands that only ask do not.
        time.sleep(6)
        start = time.monotonic()
        at = len(d.read_log())
        d.scope.write("SYST:KEY Menu")
        while "backlight: dimmed" not in d.read_log()[at:] and time.monotonic() < start + 40:
            d.scope.query("MEAS:ITEM? VPP,CHAN1")
            time.sleep(0.1)
        check("seconds until dimmed", time.monotonic() - start, 30, 1.5)
        check("DISP:BRIG? while dimmed", d.scope.query("DISP:BRIG?"), "100")
        for line in ("SYST:KEY Time", "DISP:BRIG 50"):
            d.scope.write(line)
        d.wait_log("backlight: back", at)
        check("DISP:BRIG? after it", d.scope.query("DISP:BRIG?"), "50")
        d.no_errors("the timer")


def auto_off(program, folder):
    """`Auto power off`: `SYST:POW:TIM` and the row on the page `Power`.
    Its shortest time is 5 min, too long for a test here: the time is
    tested in `src/ui/idle.rs`."""
    with Device(program, "--battery") as d:
        d.settle()
        ask = lambda: d.scope.query("SYST:POW:TIM?")
        check("SYST:POW:TIM? at first", ask(), "OFF")
        for value in ("300", "600", "1200", "1800", "OFF"):
            d.scope.write("SYST:POW:TIM " + value)
            check("SYST:POW:TIM? after " + value, ask(), value)
        d.no_errors("SYST:POW:TIM")
        for value in ("30", "INF"):
            d.scope.write("SYST:POW:TIM " + value)
            check("errors of SYST:POW:TIM " + value, len(d.scope.errors()), 1)
        turn_page(d, 1)
        for key, value in (("Down", "OFF"), ("Right", "300"), ("Left", "OFF"), ("Left", "OFF"),
                           ("Enter", "300"), ("Right", "600"), ("Right", "1200"),
                           ("Right", "1800"), ("Right", "1800"), ("Enter", "OFF"),
                           ("Enter", "300"), ("Up", "300"), ("Right", "300")):
            d.scope.write("SYST:KEY " + key)
            d.scope.query("*OPC?")
            time.sleep(0.2)
            check("SYST:POW:TIM? after " + key, ask(), value)
        check("DISP:BRIG:TIM? in the row above", d.scope.query("DISP:BRIG:TIM?"), "30")
        d.scope.write("*RST")
        check("SYST:POW:TIM? after *RST", ask(), "300")
        d.no_errors("the auto power off")


def late_trigger(program, folder):
    """The place of the edge when the signal does not reach the threshold
    on the other side of the level: the FPGA triggers at the threshold
    after the level then, and the firmware finds the crossing of the level
    before that. 1 MHz, 22 counts high at 2 V/div, with the threshold
    10 counts from the level."""
    with Device(program, "--ch1", "sine,1e6,1.76,0.88") as d:
        for other in ("OFF", "ON"):
            for rate in ("76.9e6", "250e6"):
                d.settle("*RST", "CHAN2:DISP " + other, "CHAN1:SCAL 2", "TIM:SCAL 2e-7",
                         "ACQ:SRAT:MAX " + rate)
                for slope, level in (("NEG", 1.12), ("POS", 0.64)):
                    d.settle("TRIG:EDGE:SLOP " + slope, "TRIG:EDGE:LEV %g" % level)
                    times, channels = d.scope.frame()
                    volts = channels[1]
                    # The noise gives an edge more than one crossing.
                    # Of 960 captures none was more than 52 ns off, a few
                    # counts of noise on this slope. With 16 samples looked
                    # at before the trigger, all at 250 MS/s were off by
                    # more than 110 ns.
                    passed = [times[i] for i in range(1, len(times))
                              if (volts[i] < level) != (volts[i - 1] < level)
                              and (volts[i + 10 if i + 10 < len(volts) else -1] > level)
                              == (slope == "POS")]
                    check("%s at %s Sa/s, CH2 %s: the edge from 0 s in ns" % (slope, rate, other),
                          round(1e9 * min(passed, key=abs, default=float("inf")), 1), 0, 80)
        d.no_errors("the late trigger")


TESTS = (help_text, calibrate, zero_power, scope_mode, remote_stopped, remote_measurements,
         time_bases, sample_rates, generator, auto_set, zero_locks, auto_locks,
         zero_failed, zero_noisy, spectrum,
         after_spectrum, arbitrary, slots, factory, generator_snap, list_keys, connections,
         web_pages, contract, contract_parts, csv_export, channel_times, late_trigger, gateware,
         backlight_timer, auto_off)
NAMES = {test.__name__: test for test in TESTS}
ALONE = ("help_text", "calibrate")
# Not with --gateware: they begin without it.
LOADS = ("gateware",)


def child(name, program, shared):
    """Runs one test, in a process of its own: what it prints is its
    log, and the last line the number of checks that failed."""
    global CALIBRATED
    CALIBRATED = os.path.join(shared, "calibrated.bin")
    if name != "calibrate" and not os.path.exists(CALIBRATED):
        CALIBRATED = None
    folder = os.path.join(shared, name)
    os.mkdir(folder)
    NAMES[name](program, folder)
    print("%d failed" % failed)
    sys.exit(1 if failed else 0)


def run(name, program, shared):
    """Runs a test in a process of its own: its number of failed checks,
    taken as 1 if it ended before it counted them, its log and the time
    it took."""
    start = time.monotonic()
    done = subprocess.run(
        [sys.executable, "-u", os.path.abspath(__file__), "--child", name, "--shared", shared,
         program], stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
        env=dict(os.environ, PYTHONIOENCODING="utf-8"), encoding="utf-8", errors="replace")
    found = re.search(r"^(\d+) failed\s*\Z", done.stdout, re.MULTILINE)
    count = int(found.group(1)) if found else 1
    if done.returncode and not count:
        count = 1
    return count, done.stdout, time.monotonic() - start


def main():
    parser = argparse.ArgumentParser(description="Tests of the virtual device over SCPI.")
    parser.add_argument("-j", "--jobs", type=int, default=os.cpu_count() or 1,
                        help="tests run at the same time, default the number of processors")
    parser.add_argument("-v", "--verbose", action="store_true",
                        help="print the log of every test, not only of those that failed")
    parser.add_argument("--gateware", action="store_true",
                        help="start every virtual device with the open gateware")
    parser.add_argument("--list", action="store_true", help="print the names of the tests")
    parser.add_argument("--child", help=argparse.SUPPRESS)
    parser.add_argument("--shared", help=argparse.SUPPRESS)
    parser.add_argument("arguments", nargs="*", metavar="PROGRAM|TEST",
                        help="the program, if not the one cargo built, and the tests to run")
    options = parser.parse_args()
    if options.list:
        print("\n".join(NAMES))
        return
    names = [a for a in options.arguments if a in NAMES]
    programs = [a for a in options.arguments if a not in NAMES]
    if len(programs) > 1:
        parser.error("one program, and tests of %s" % ", ".join(NAMES))
    program = os.path.abspath(programs[0]) if programs else find_program()
    if options.child:
        child(options.child, program, options.shared)
    if options.gateware:
        os.environ["TEST_SIM_GATEWARE"] = "1"
    names = names or [n for n in NAMES if not (options.gateware and n in LOADS)]
    # The others start with the flash that it makes.
    if any(n not in ALONE for n in names) and "calibrate" not in names:
        names.insert(0, "calibrate")

    shared = tempfile.TemporaryDirectory()
    total, start = 0, time.monotonic()

    def report(name, result):
        nonlocal total
        count, log, seconds = result
        total += count
        print("%s  %s, %.1f s" % ("ok  " if not count else "FAIL", name, seconds), flush=True)
        if count or options.verbose:
            print("    " + log.rstrip().replace("\n", "\n    "), flush=True)

    with concurrent.futures.ThreadPoolExecutor(max(1, options.jobs)) as pool:
        first = [n for n in names if n in ALONE]
        for name, result in zip(first, pool.map(lambda n: run(n, program, shared.name), first)):
            report(name, result)
        rest = [n for n in names if n not in ALONE]
        if rest and not os.path.exists(os.path.join(shared.name, "calibrated.bin")):
            print("No calibrated flash: the other tests are not run.")
            total += len(rest)
            rest = []
        running = {pool.submit(run, n, program, shared.name): n for n in rest}
        for done in concurrent.futures.as_completed(running):
            report(running[done], done.result())
    shared.cleanup()
    print("%d failed, %.0f s" % (total, time.monotonic() - start))
    sys.exit(1 if total else 0)


if __name__ == "__main__":
    main()
