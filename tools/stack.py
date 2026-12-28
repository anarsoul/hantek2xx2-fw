#!/usr/bin/env python3
"""Goes through the screens of a running device over SCPI and prints how
much of the stack was used at the most since power-on, after each step.
See "SYST:STAC?" in docs/scpi.md and `least` in tools/size.sh.

    tools/stack.py                  # the screens, the auto set, frames
    tools/stack.py --zero           # and the zero calibration at the end
    tools/stack.py -p /dev/ttyACM1 --frames 500

Turn the device on anew before: `SYST:STAC?` counts from power-on, so a
step shows up only if it goes deeper than everything before it. The size
of the stack comes from the ELF of this tree (tools/size.sh), so flash
that build; the script warns if `*IDN?` gives another version.

The settings that the steps change are read first and set back at the
end: channels, time base, trigger, persistence, cursors, the set of
measurements, the multimeter's function, the test signal and the screen
(`SYST:MODE`). Not the mode the keys act on (the outline in the status
bar).

`--zero` runs `CAL:ZERO`, which replaces the saved zero calibration:
disconnect the probes from both inputs when the script asks.

Needs pyserial, and arm-none-eabi-size for tools/size.sh.
"""

import os
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import scpi  # noqa: E402

TOOLS = os.path.dirname(os.path.abspath(__file__))

# Read before the steps and sent back after them, in this order.
SETTINGS = [
    "TIM:MODE", "CHAN1:DISP", "CHAN2:DISP",
    "CHAN1:PROB", "CHAN2:PROB", "CHAN1:SCAL", "CHAN2:SCAL",
    "CHAN1:OFFS", "CHAN2:OFFS", "CHAN1:COUP", "CHAN2:COUP",
    "TIM:SCAL", "TIM:OFFS", "TRIG:EDGE:SOUR", "TRIG:EDGE:SLOP",
    "TRIG:EDGE:LEV", "TRIG:SWE", "DISP:PERS", "CURS:MODE",
]
# The sets of measurements that `F4` goes through, none included.
MEASUREMENT_SETS = 6


def stack_room():
    """What tools/size.sh prints as left for the stack."""
    out = subprocess.run([os.path.join(TOOLS, "size.sh")], capture_output=True, text=True)
    for line in out.stdout.splitlines():
        if line.startswith("| Left for the stack"):
            return int(line.split("|")[2])
    sys.exit("tools/size.sh did not give the size of the stack:\n" + out.stderr)


def build_version():
    out = subprocess.run(
        ["git", "describe", "--tags", "--always", "--dirty=+", "--abbrev=7"],
        capture_output=True, text=True, cwd=TOOLS,
    )
    return out.stdout.strip()


class Walk:
    def __init__(self, scope, room):
        self.scope = scope
        self.room = room
        self.most = 0

    def sync(self):
        """Waits until the lines before were done: the reply to a line
        comes after them, after AUT and CAL:ZERO too."""
        self.scope.query("*IDN?")

    def key(self, name, times=1, wait=0.3):
        for _ in range(times):
            self.scope.write("SYST:KEY " + name)
            self.sync()
            time.sleep(wait)

    def send(self, *lines, wait=0.3):
        for line in lines:
            self.scope.write(line)
        self.sync()
        time.sleep(wait)

    def report(self, step):
        used = self.room - int(self.scope.query("SYST:STAC?"))
        mark = " <- deeper" if used > self.most else ""
        self.most = max(self.most, used)
        print("%-38s %5d%s" % (step, used, mark), flush=True)


def main():
    port, zero, frames = None, False, 300
    args = sys.argv[1:]
    while args:
        arg = args.pop(0)
        if arg in ("-p", "--port") and args:
            port = args.pop(0)
        elif arg == "--frames" and args:
            frames = int(args.pop(0))
        elif arg == "--zero":
            zero = True
        else:
            sys.exit(__doc__)

    room = stack_room()
    scope = scpi.Scope(port or scpi.find_port(), 10)
    w = Walk(scope, room)
    device = scope.query("*IDN?").split(",")[-1]
    if device != build_version():
        print("warning: the device runs %s, the ELF here is %s: the size of the stack "
              "may be another" % (device, build_version()), file=sys.stderr)
    print("Stack: %d bytes. Bytes used at the most since power-on, after:" % room)

    # The steps begin on the scope; the device may have started on
    # another screen, which is set back at the end.
    screen = scope.query("SYST:MODE?")
    scope.write("SYST:MODE SCOP")
    saved = [(name, scope.query(name + "?")) for name in SETTINGS]
    function = scope.query("FUNC?")
    has_awg = scope.query("SYST:AWG:PRES?") == "1"
    test_signal = [scope.query("SOUR:FREQ?"), scope.query("SOUR:PULS:DCYC?")]
    w.send("SYST:BEEP:STAT OFF")
    w.report("start")

    try:
        w.key("Menu")
        w.key("Down", 16)
        w.key("F1", 2)
        w.key("Menu")
        w.report("settings list")

        w.send("CHAN1:DISP ON", "CHAN2:DISP ON", "CURS:MODE BOTH", "DISP:PERS INF", wait=1)
        # From another focus: pressed while the keys act on the
        # measurements already, `Multi` would go to the next set.
        w.key("Time")
        w.key("Multi")
        # Every set once, and back to the one there was.
        w.key("F4", MEASUREMENT_SETS, wait=0.8)
        w.send("DISP:PERS 1", wait=2)
        w.report("two channels, cursors, measurements")

        w.send("TIM:MODE XY", wait=2)
        w.send("TIM:MODE MAIN")
        w.report("X-Y")

        # Turns channel 2 off; at a fast and a slow time base.
        w.send("TIM:MODE FFT", wait=2)
        w.send("TIM:SCAL 1e-3", wait=2)
        w.send("TIM:MODE MAIN", "CHAN2:DISP ON")
        w.report("spectrum")

        w.send("TIM:SCAL 0.1", "ACQ:ROLL ON", wait=4)
        w.send("ACQ:ROLL OFF")
        w.report("roll")

        w.send("AUT", wait=1)
        w.report("auto set")

        w.key("DMM", wait=3)
        w.key("Menu", wait=1)
        w.key("Down", 3)
        w.key("Menu")
        for conf in ("VOLT:AC", "RES", "CONT", "DIOD", "CAP"):
            w.send("CONF:" + conf, wait=1.5)
        w.send("CONF:" + function)
        w.key("Scope", wait=1)
        w.report("multimeter, with its menu")

        if not has_awg:
            w.send("SYST:AWG:FORC ON")
        w.key("AWG", wait=1)
        w.key("Down", 4)
        w.key("Scope", wait=1)
        if not has_awg:
            w.send("SYST:AWG:FORC OFF")
        w.report("generator")

        # Without a signal the auto set leaves the time base of the roll,
        # where a capture can take longer than `WAV:FRAM?` waits.
        w.send("TIM:SCAL 5e-4")
        scope.write("SYST:REM ON")
        failed = 0
        for _ in range(frames):
            try:
                scope.block("WAV:FRAM?")
            except (TimeoutError, ValueError):
                failed += 1
        w.send("SYST:REM OFF")
        w.report("%d frames, %d failed" % (frames, failed))

        if zero:
            input("Disconnect the probes from both inputs, then press Enter. "
                  "The saved zero calibration is replaced. ")
            w.send("CHAN1:DISP ON", "CHAN2:DISP ON")
            scope.port.timeout = 120
            w.send("CAL:ZERO")
            scope.port.timeout = 10
            w.report("zero calibration")
    finally:
        # Back as it was.
        scope.write("SYST:REM OFF")
        for name, value in saved:
            scope.write("%s %s" % (name, value))
        if not has_awg:
            scope.write("SOUR:FREQ " + test_signal[0])
            scope.write("SOUR:PULS:DCYC " + test_signal[1])
        scope.write("SYST:MODE " + screen)
        w.sync()

    print("Deepest: %d bytes, %d left. tools/size.sh asks for %s." %
          (w.most, room - w.most, least()))
    errors = scope.errors()
    for error in errors:
        print("error: " + error, file=sys.stderr)


def least():
    with open(os.path.join(TOOLS, "size.sh")) as f:
        for line in f:
            if line.startswith("least="):
                return line.strip().split("=")[1]
    return "?"


if __name__ == "__main__":
    main()
