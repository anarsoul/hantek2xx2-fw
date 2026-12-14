# Which model a device is

The 2C42, 2C72, 2D42 and 2D72 run one firmware, answer to one USB id,
`0483:2d42`, and call themselves `HT2xxLxx` there. The stock firmware
works the model out from two things that have nothing to do with each
other, and only for showing it. All of this is read from the code of the
application `2021090901`. `hanteker_lib` makes the name the same way from
what it reads over USB, and that was used with a 2C72 and a 2D42.

## The letter: C or D

D if the device has a generator. One byte holds that, `0x2000cd13`, set
once at start by `0x0801558c`:

1. Two bytes are read from the processor's flash at `0x0805d800`. If the
   first is 1 and the second 0, the device has no generator, whatever the
   hardware says. The stock firmware writes these two bytes on a USB
   command (`0x08033b2c`, writer `0x08015540`). The page is blank on the
   two devices whose dumps were looked at.
2. Otherwise the generator output is switched off (register `02` bit 6 of
   the FPGA), 10 ms pass, and the status of the FPGA is read (`a0 00`).
   **Bit 6 of the status set means that there is a generator.**

So the FPGA tells. Whether it knows from a pin strapped on the board, from
its own configuration, or from the DAC being there is not visible from
the processor. A hardware modification that others have published, which
turns a C model into a D, fits the DAC and the output amplifier and
removes one resistor, R315. That resistor may be the strap the FPGA looks
at. Guessed.

The byte is used in five places:

| Where | What for |
| --- | --- |
| `0x08036708` | At start: a device without a generator that was turned off in generator mode starts in scope mode. |
| `0x080369e4` | The key that switches to the generator: without one, the message `This model has no AWG` and nothing else. |
| `0x08032fc4` | The same for the USB command that switches the mode. |
| `0x08033d44` | USB device read "has a generator". |
| `0x08015ad0` | The model name in Sys Info. |

Without a generator the settings of it are forced at start: square, 1 kHz,
1.0 V, duty 0.5. A C model puts a square wave out of the same socket, for
probe compensation, and takes frequency and duty for it like a generator
would, in any wave type. See [fpga.md](fpga.md).

## The number: 42 or 72

From the serial number, and only from it. `0x08015aac` looks for the first
`-` in the serial number and takes the two characters after it:

| Characters | Model ends with |
| --- | --- |
| `70` | `72` |
| `40` | `42` |
| Anything else, or no `-`, or no serial number | `XX` |

A serial number looks like `CN19010072001598-70`. It is kept with the
calibration in the user flash of the FPGA, 52 bytes of text, see
[calibration.md](calibration.md), and is set over USB with device setting
`0x09`. A device may have none.

**Nothing else in the firmware depends on the number.** The serial number
is read in three places: this one, the USB read of it and the USB write of
it. No time base, no bandwidth limit, no sample rate, no menu item is
chosen by 40 or 70. So either the 40 MHz and 70 MHz models differ in the
analog parts alone, or they do not differ at all but for the label and the
serial number. The firmware cannot tell, and a new one cannot either.

## What the stock firmware shows

Sys Info, drawn by `0x08015aac` onwards: `MODEL:` and `Hantek`, `2C` or
`2D`, and `72`, `42` or `XX`; then the version of the FPGA from its
register `05`; the version of the firmware; and `PCB :` with the make of
the processor, see [clones.md](clones.md).

## For a new firmware

- Read status bit 6 of the FPGA once at start for the generator, with the
  output bit off and 10 ms before the read, as the stock code does, and
  with the read repeated if it comes back as `0xff`, see
  [quirks.md](quirks.md).
- Honour the override at `0x0805d800` only if going back and forth between
  the stock and the new firmware is to give the same answer. It is blank
  on the devices seen.
- Take the number from the serial number if a name is to be shown, and
  expect to find none.
- Over USB, `hanteker_lib` asks for "has a generator" and for the serial
  number and makes the name itself (`read_model`), the same way. A
  firmware that answers those two reads as the stock one does needs no
  model logic of its own for the host.
