#!/usr/bin/env python3
"""Talks SCPI to the firmware over its USB serial port. See docs/scpi.md.

    tools/scpi.py '*IDN?' 'TIM:SCAL 1e-3' 'TIM:SCAL?'
    tools/scpi.py --csv capture.csv            # one capture, all channels
    tools/scpi.py STOP --csv capture.csv RUN   # commands first, in order
    tools/scpi.py --screen screen.png          # the picture on the screen
    tools/scpi.py 'SYST:KEY Trig' --screen screen.png
    tools/scpi.py --ufm ufm.bin                # the calibration record
    tools/scpi.py --log                        # console output, until Ctrl-C

Every argument is one line. The reply of a line with a query in it is
printed. After the last one the error queue is read and printed, and the
exit status is 1 if there was an error in it or no capture for --csv.

Needs pyserial.
"""

import struct
import sys
import time
import zlib

import serial
from serial.tools import list_ports

# The IDs of src/usb.rs.
VID, PID = 0x1209, 0x0001


def find_port():
    ports = [p.device for p in list_ports.comports() if (p.vid, p.pid) == (VID, PID)]
    if not ports:
        sys.exit("No device %04x:%04x found. Give the port with -p." % (VID, PID))
    return ports[0]


class Scope:
    def __init__(self, port, timeout):
        # Also a URL: socket://127.0.0.1:5025 is the virtual device.
        self.port = serial.serial_for_url(port, timeout=timeout)
        self.port.reset_input_buffer()

    def write(self, line):
        self.port.write(line.encode("ascii") + b"\n")

    def read_line(self):
        line = self.port.readline()
        if not line.endswith(b"\n"):
            raise TimeoutError("no reply")
        return line.decode("ascii", "replace").strip()

    def query(self, line):
        self.write(line)
        return self.read_line()

    def block(self, line):
        """The bytes of a reply that is a block of IEEE 488.2."""
        self.write(line)
        head = self.port.read(2)
        if len(head) < 2:
            raise TimeoutError("no reply to " + line)
        if head[:1] != b"#":
            # "NAN": the reason is in the error queue.
            rest = self.port.readline()
            raise ValueError("%s: %s" % (line, (head + rest).decode("ascii", "replace").strip()))
        digits = int(head[1:2])
        size = int(self.port.read(digits))
        data = self.port.read(size)
        if len(data) != size:
            raise TimeoutError("%d bytes of %d" % (len(data), size))
        self.port.readline()
        return data

    def errors(self):
        found = []
        while True:
            error = self.query("SYST:ERR?")
            if error.startswith("0,"):
                return found
            found.append(error)

    def stopped(self):
        return self.query("TRIG:STAT?") == "STOP"

    def frame(self):
        """The times in s and, by channel, the voltages in V of all
        channels that are on, of one capture. The times are those of the
        samples of the first channel. The device takes the other one a
        little earlier or later, by its x origin: its voltages at these
        times are on the straight line between two samples. While the scope runs it is
        a whole one that is newer than the lines sent before, so that it
        has their settings: it is waited for while its points come, and
        as long as for a reply without any. Stopped, it is the capture
        that the scope holds. `None` if there is none."""
        # Every point; another session has this setting anew anyway.
        self.write("WAV:POIN 0")
        # A capture of before this, which was not sent yet, is not taken.
        self.write("WAV:SNAP")
        until = time.monotonic() + self.port.timeout
        seen = None
        while True:
            try:
                data = self.block("WAV:FRAM?")
            except ValueError:
                # "NAN", which is no error: nothing to send within 0.9 s.
                if self.stopped() or time.monotonic() >= until:
                    return None
                continue
            sequence, _, samples, _, record = data.split(b"\n", 1)[0].split(b",")[:5]
            # At 100 ms/div and slower a frame is the part of a capture
            # that exists: the next ones have more of it.
            if int(samples) >= int(record) or self.stopped():
                break
            if (sequence, samples) != seen:
                seen = (sequence, samples)
                until = time.monotonic() + self.port.timeout
            elif time.monotonic() >= until:
                return None
        head, data = data.split(b"\n", 1)
        times, channels, origins = None, {}, {}
        for _ in range(int(head.split(b",")[1])):
            line, data = data.split(b"\n", 1)
            name, *fields = line.decode("ascii").split(",")
            points = int(fields[2])
            x_increment, x_origin, x_reference = (float(f) for f in fields[4:7])
            y_increment, y_origin, y_reference = (float(f) for f in fields[7:10])
            if times is None:
                times = [x_origin + (i - x_reference) * x_increment for i in range(points)]
                first = x_origin
            # In points, how much later than the first channel.
            origins[int(name[4:])] = (x_origin - first) / x_increment
            channels[int(name[4:])] = (points, y_increment, y_origin + y_reference)
        # The points follow after the lines of all channels.
        for n, (points, increment, zero) in channels.items():
            volts = [(b - zero) * increment for b in data[:points]]
            channels[n] = at_times(volts, -origins[n])
            data = data[points:]
        return times, channels

    def waveform(self, channel):
        """The times in s and the voltages in V of a channel's capture.
        The preamble and the data can be of two captures while the scope
        runs; `frame` has them of one."""
        self.write("WAV:SOUR CHAN%d" % channel)
        # Every point; another session has this setting anew anyway.
        self.write("WAV:POIN 0")
        # The preamble is that of the whole capture, the data begins at
        # WAV:STAR.
        start = int(self.query("WAV:STAR?")) - 1
        preamble = self.query("WAV:PRE?")
        if preamble == "NAN":
            return None
        fields = preamble.split(",")
        x_increment, x_origin, x_reference = (float(f) for f in fields[4:7])
        y_increment, y_origin, y_reference = (float(f) for f in fields[7:10])
        data = self.block("WAV:DATA?")
        times = [x_origin + (start + i - x_reference) * x_increment for i in range(len(data))]
        volts = [(b - y_origin - y_reference) * y_increment for b in data]
        return times, volts


def at_times(volts, later):
    """The voltages `later` points after those of `volts`, less than one,
    or before with a negative number. At an end it is the last one."""
    if abs(later) < 1e-3:
        return volts
    others = volts[1:] + volts[-1:] if later > 0 else volts[:1] + volts[:-1]
    return [a + (b - a) * abs(later) for a, b in zip(volts, others)]


def write_csv(scope, path):
    """Saves the channels that are on, of one capture. Whether there was
    one."""
    frame = scope.frame()
    if frame is None:
        advice = "" if scope.stopped() else " Send STOP first to save the capture that the scope holds."
        print("No capture to save." + advice, file=sys.stderr)
        return False
    times, channels = frame
    out = sys.stdout if path == "-" else open(path, "w")
    try:
        out.write("time_s," + ",".join("ch%d_v" % n for n in channels) + "\n")
        for t, *volts in zip(times, *channels.values()):
            out.write("%.9g,%s\n" % (t, ",".join("%.6g" % v for v in volts)))
    finally:
        if out is not sys.stdout:
            out.close()
    if path != "-":
        print("%s: %d points of %s" % (path, len(times), ", ".join("CH%d" % n for n in channels)))
    return True


def write_screen(scope, path):
    """Saves the picture on the screen: the BMP file as it comes, or a PNG
    made of it if the name does not end in .bmp."""
    # What a key sent just before changes is drawn after its reply.
    time.sleep(0.3)
    bmp = scope.block("DISP:DATA?")
    start, width, height, bits = (
        struct.unpack_from("<I", bmp, 10)[0],
        struct.unpack_from("<i", bmp, 18)[0],
        struct.unpack_from("<i", bmp, 22)[0],
        struct.unpack_from("<H", bmp, 28)[0],
    )
    if bmp[:2] != b"BM" or bits != 16 or len(bmp) != start + 2 * width * height:
        raise ValueError("not the BMP file of a screen: %d bytes" % len(bmp))
    if path.lower().endswith(".bmp"):
        with open(path, "wb") as out:
            out.write(bmp)
    else:
        rows = bytearray()
        # The bottom row is the first of a BMP file.
        for y in reversed(range(height)):
            rows.append(0)
            for (pixel,) in struct.iter_unpack("<H", bmp[start + 2 * width * y :][: 2 * width]):
                r, g, b = pixel >> 11, pixel >> 5 & 0x3F, pixel & 0x1F
                rows += bytes((r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2))

        def chunk(kind, body):
            crc = struct.pack(">I", zlib.crc32(kind + body))
            return struct.pack(">I", len(body)) + kind + body + crc

        with open(path, "wb") as out:
            out.write(b"\x89PNG\r\n\x1a\n")
            out.write(chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)))
            out.write(chunk(b"IDAT", zlib.compress(bytes(rows))))
            out.write(chunk(b"IEND", b""))
    print("%s: %d by %d" % (path, width, height))


# The copy of the factory calibration of CAL:FACT: `CaliParam` and the
# factors of the current ranges after it. Where they are in the record
# of the UFM, and in a backup of the whole flash, which starts at
# 0x08000000; see docs/calibration.md.
PARAM_SIZE, CURRENT_SIZE = 236, 16
UFM_SIZE, UFM_PARAM, UFM_CURRENT = 768, 504, 740
FLASH_SIZE, FLASH_PARAM, FLASH_CURRENT = 0x80000, 0x59800, 0x5c000


def factory_copy(data):
    """The 252 bytes for CAL:FACT of a file: such a copy, a record of
    the UFM (--ufm) or a backup of the whole flash."""
    places = {UFM_SIZE: (UFM_PARAM, UFM_CURRENT), FLASH_SIZE: (FLASH_PARAM, FLASH_CURRENT)}
    if len(data) == PARAM_SIZE + CURRENT_SIZE:
        return data
    if len(data) not in places:
        return None
    param, current = places[len(data)]
    return data[param:param + PARAM_SIZE] + data[current:current + CURRENT_SIZE]


def load_factory(scope, path):
    """Sends a copy of the factory calibration for the device to save;
    it is used after the device is turned off and on."""
    with open(path, "rb") as file:
        copy = factory_copy(file.read())
    if copy is None:
        sys.exit("%s: not a copy of 252 bytes, a record of the UFM of 768 bytes "
                 "or a backup of the flash of 524288 bytes" % path)
    scope.port.write(b"CAL:FACT #3%d" % len(copy) + copy + b"\n")
    print("%s: %d bytes sent" % (path, len(copy)))


def write_block(scope, query, path):
    """Saves the block that the device answers `query` with: DIAG:UFM?,
    the calibration record read from the UFM at start-up, 768 bytes;
    CAL:FACT? and CAL:FACT:STOC?, 252 bytes; see docs/calibration.md."""
    try:
        record = scope.block(query)
    except ValueError:
        # The reason is in the error queue, printed at the end.
        print("%s: not saved" % path, file=sys.stderr)
        return
    with open(path, "wb") as out:
        out.write(record)
    print("%s: %d bytes" % (path, len(record)))


def log(scope):
    scope.write("SYST:LOG ON")
    scope.port.timeout = 0.2
    try:
        while True:
            data = scope.port.read(4096)
            sys.stdout.write(data.decode("ascii", "replace"))
            sys.stdout.flush()
    except KeyboardInterrupt:
        pass
    finally:
        scope.write("SYST:LOG OFF")


USAGE = """usage: scpi.py [-p PORT] [-t SECONDS] [--log] [LINE | --csv FILE | --screen FILE | --ufm FILE
                | --factory FILE | --factory-stock FILE | --factory-load FILE]...

  LINE          a line to send; its reply is printed if it has a query in it
  --csv FILE    save one capture of all channels that are on: a whole one
                taken after the lines before it while the scope runs,
                the one it holds while it is stopped; - is the standard
                output
  --screen FILE save the picture on the screen: a BMP file if the name
                ends in .bmp, a PNG otherwise
  --ufm FILE    save the calibration record that the device read from
                the FPGA's UFM at start-up, 768 bytes
  --factory FILE
                save the copy of the factory calibration that the device
                keeps in its flash, 252 bytes
  --factory-stock FILE
                save what an older stock firmware left of the factory
                calibration in the flash, 252 bytes
  --factory-load FILE
                send a copy of the factory calibration for the device to
                keep and use in place of that of the FPGA, after it is
                turned off and on. FILE is such a copy, a record saved
                with --ufm, or a backup of the whole flash
  -p PORT       the serial port; found by its USB IDs if not given.
                socket://127.0.0.1:5025 is the virtual device (cargo sim)
  -t SECONDS    how long to wait for a reply (5)
  --log         after everything else, print the console output until Ctrl-C

Lines and the options with a FILE are done in the order given.
"""


def main():
    port, timeout, show_log, steps = None, 5.0, False, []
    args = sys.argv[1:]
    while args:
        arg = args.pop(0)
        if arg in ("-h", "--help"):
            sys.exit(USAGE)
        elif arg in ("-p", "--port", "-t", "--timeout", "--csv", "--screen", "--ufm",
                     "--factory", "--factory-stock", "--factory-load"):
            if not args:
                sys.exit("%s needs a value.\n\n%s" % (arg, USAGE))
            value = args.pop(0)
            if arg in ("-p", "--port"):
                port = value
            elif arg not in ("-t", "--timeout"):
                steps.append((arg[2:], value))
            else:
                timeout = float(value)
        elif arg == "--log":
            show_log = True
        else:
            steps.append(("line", arg))

    scope = Scope(port or find_port(), timeout)
    saved = True
    for kind, value in steps:
        if kind == "csv":
            saved = write_csv(scope, value) and saved
        elif kind == "screen":
            write_screen(scope, value)
        elif kind == "ufm":
            write_block(scope, "DIAG:UFM?", value)
        elif kind == "factory":
            write_block(scope, "CAL:FACT?", value)
        elif kind == "factory-stock":
            write_block(scope, "CAL:FACT:STOC?", value)
        elif kind == "factory-load":
            load_factory(scope, value)
        elif "?" in value:
            print(scope.query(value))
        else:
            scope.write(value)
    errors = scope.errors()
    for error in errors:
        print("error: " + error, file=sys.stderr)
    if show_log:
        log(scope)
    sys.exit(1 if errors or not saved else 0)


if __name__ == "__main__":
    main()
