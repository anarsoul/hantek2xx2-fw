#!/usr/bin/env python3
"""Packs a plain firmware image into a .dfu file: ST's DfuSe format,
version 1, one target with one element, as Hantek's own updates are.
The layout is in docs/bootloader.md.
"""

import argparse
import struct
import sys
import zlib

APP_BASE = 0x08005000
APP_LIMIT = 0x0807A000
PAGE = 0x800


def pack(image, address, alt, name, vendor, product, device):
    element = struct.pack("<II", address, len(image)) + image
    target = (
        struct.pack("<6sBI255sII", b"Target", alt, 1, name, len(element), 1)
        + element
    )
    # The length in the prefix is that of the file without the suffix.
    prefix = struct.pack("<5sBIB", b"DfuSe", 1, 11 + len(target), 1)
    body = prefix + target
    suffix = struct.pack("<HHHH3sB", device, product, vendor, 0x011A, b"UFD", 16)
    crc = zlib.crc32(body + suffix) ^ 0xFFFFFFFF
    return body + suffix + struct.pack("<I", crc)


def number(text):
    return int(text, 0)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("image", help="plain binary image")
    parser.add_argument("dfu", help="file to write")
    parser.add_argument("--address", type=number, default=APP_BASE)
    parser.add_argument("--alt", type=number, default=0)
    parser.add_argument("--name", default="ST...", help="name of the target")
    # The ids of the bootloader. Hantek's own files have product 0, which
    # dfu-util then looks for and does not find.
    parser.add_argument("--vendor", type=number, default=0x0483)
    parser.add_argument("--product", type=number, default=0xDF11)
    parser.add_argument("--device", type=number, default=0x0000)
    args = parser.parse_args()

    with open(args.image, "rb") as f:
        image = f.read()

    name = args.name.encode("ascii")
    if not image:
        sys.exit("mkdfu: the image is empty")
    if len(name) > 254:
        sys.exit("mkdfu: the name is too long")
    if args.address % PAGE:
        sys.exit("mkdfu: the address is not on a 2 KB page")
    if args.address < APP_BASE:
        sys.exit("mkdfu: the address is inside the bootloader")
    if args.address + len(image) > APP_LIMIT:
        sys.exit(f"mkdfu: the image reaches past {APP_LIMIT:#010x}")

    data = pack(
        image, args.address, args.alt, name, args.vendor, args.product, args.device
    )
    with open(args.dfu, "wb") as f:
        f.write(data)
    print(
        f"{args.dfu}: {len(image)} bytes at {args.address:#010x}, "
        f"{len(data)} bytes in all"
    )


if __name__ == "__main__":
    main()
