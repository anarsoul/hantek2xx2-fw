#!/usr/bin/env python3
"""Reads the IDs and the configuration flash of the FPGA through a
firmware built with the feature fpga-readback. See "Reading the
configuration back" in docs/fpga.md.

    tools/fpga-readback.py                       # IDs and status only
    tools/fpga-readback.py --dump config.bin     # the configuration flash
    tools/fpga-readback.py --dump config.bin --compare hantek.bin

Only reads. Needs pyserial and tools/scpi.py next to it.
"""

import argparse
import hashlib
import sys

from scpi import Scope, find_port

# ufm::CHUNKS and ufm::CHUNK, pages of 16 bytes.
CHUNKS = 34
PAGE = 16

# The bits of the status register, FPGA-TN-02155-5.1, table 9.4.
STATUS_BITS = [
    (0, "transparent mode"),
    (4, "JTAG active"),
    (5, "password protected"),
    (6, "OTP"),
    (7, "decrypt enable"),
    (8, "DONE"),
    (9, "ISC enable"),
    (10, "write enable"),
    (11, "read enable"),
    (12, "busy"),
    (13, "fail"),
    (14, "feature row OTP"),
    (15, "decrypt only"),
    (16, "password enable"),
    (17, "UFM OTP"),
    (18, "ASSP"),
    (19, "SDM enable"),
    (20, "encrypt preamble"),
    (21, "standard preamble"),
    (22, "SPIm fail 1"),
]
TARGETS = {0: "SRAM", 1: "feature row", 4: "flash", 7: "UFM"}


def describe_status(value):
    names = [name for bit, name in STATUS_BITS if value >> bit & 1]
    target = value >> 1 & 7
    names.append("target %s" % TARGETS.get(target, "%d" % target))
    return ", ".join(names)


def ids(scope):
    reply = scope.query("DIAG:FPGA:ID?")
    print(reply)
    fields = dict(f.split(" ", 1) for f in reply.split(","))
    for name in ("STAT", "STAT_EN"):
        value = int(fields[name], 16)
        print("%-8s %08x: %s" % (name, value, describe_status(value)))
    enabled = int(fields["STAT_EN"], 16)
    if not enabled >> 11 & 1:
        print("Read enable is 0: the configuration flash is read-protected.")
    return fields


def dump(scope, path):
    data = bytearray()
    for chunk in range(CHUNKS):
        data += scope.block("DIAG:FPGA:CONF? %d" % chunk)
        print("\r%d of %d" % (chunk + 1, CHUNKS), end="", file=sys.stderr, flush=True)
    print(file=sys.stderr)
    with open(path, "wb") as f:
        f.write(data)
    used = len(data.rstrip(b"\0"))
    print("%s: %d bytes, %d pages, data to 0x%x, SHA-256 %s" % (
        path, len(data), len(data) // PAGE, used, hashlib.sha256(data).hexdigest()))
    if used == 0:
        print("All zeros: read-protected or blank.")
    elif all(b == 0xff for b in data):
        print("All 0xff: no answer.")
    return data


def compare(data, path):
    with open(path, "rb") as f:
        other = f.read()
    n = min(len(data), len(other))
    differ = [p for p in range(n // PAGE) if data[p * PAGE:(p + 1) * PAGE] != other[p * PAGE:(p + 1) * PAGE]]
    print("%s: %d bytes; of the first %d pages %d differ" % (path, len(other), n // PAGE, len(differ)))
    if differ:
        print("first that differ:", ", ".join(str(p) for p in differ[:16]))
    tail = data[n:] if len(data) > n else other[n:]
    if any(tail):
        print("the longer one has data past %d bytes" % n)


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("-p", "--port", help="the serial port; found by its USB IDs if not given")
    parser.add_argument("-t", "--timeout", type=float, default=5)
    parser.add_argument("--dump", metavar="FILE", help="read the configuration flash into FILE")
    parser.add_argument("--compare", metavar="FILE", help="compare the dump with FILE, page by page")
    args = parser.parse_args()
    if args.compare and not args.dump:
        parser.error("--compare needs --dump")

    scope = Scope(args.port or find_port(), args.timeout)
    ids(scope)
    if args.dump:
        data = dump(scope, args.dump)
        if args.compare:
            compare(data, args.compare)
    errors = scope.errors()
    for error in errors:
        print(error)
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
