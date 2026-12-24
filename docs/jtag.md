# The JTAG port of the FPGA

Where the JTAG pins of the FPGA are on the board of a 2C72, and how to connect to them.
From photos of one 2C72 and a continuity check of its board, 2026-12-24.
**No JTAG adapter was connected yet**: everything under "Connecting an adapter" and "First steps" is untried.

Marks: **[M]** measured with a continuity tester, or read from the marking of a part.
**[C]** certain, from the pin list of Lattice or the decoded configuration of the FPGA.
**[G]** guessed.

This is the FPGA's port only.
The processor has its SWD on other pads, not on P2.

![The pads P2 and P3 and the JTAG pins of the FPGA](jtag-pads.jpg)

## P2: JTAG

Six holes without a connector, next to the FPGA.
Turn the board so that the square pad is at the bottom right, with U2 to the right of P2:

| Left row | Right row |
| --- | --- |
| 6: GND | 5: TDI |
| 4: TCK | 3: TDO |
| 2: TMS | 1 (square): VCC, +3.3 V, pin 100 of U2 |

All six **[M]**; that VCC is 3.3 V was not measured with the device on.
Only pad 1 is marked on the board, by its shape.
The other numbers are the usual ones of a header with two rows.

## P3: JTAG enable

| Pad | What |
| --- | --- |
| Left, round | JTAGENB, pin 82 of U2 **[M]** |
| Right, square | VCC, +3.3 V: connected to pad 1 of P2 **[M]** |

With the JTAG port on, which is the default of the MachXO2, JTAGENB is not needed.
The feature row of a 2C72 reads all zero, taken as that default ("Programming an erased FPGA from the ARM" in [fpga.md](fpga.md)), so P2 should work with P3 open **[G]**.

## The pins of U2

U2 is an LCMXO2-1200HC-4TG100C: TQFP100, speed grade -4 **[M]**.
The pins below are from Lattice's pin list for the TG100 **[C]**; the pads, as [fpga.md](fpga.md) names them, are from the database of prjtrellis, which agrees.

| Pin | Pad | Signal |
| --- | --- | --- |
| 95 | `PT10C` | TDO |
| 94 | `PT10D` | TDI |
| 91 | `PT11C` | TCK |
| 90 | `PT11D` | TMS |
| 82 | `PT15C` | JTAGENB |
| 81 | `PT15D` | PROGRAMN |
| 77 | `PT17C` | INITN |
| 76 | `PT17D` | DONE |
| 50, 100 | | VCC |
| 80, 93 | | VCCIO0, which sets the levels of the JTAG pins |
| 6, 22, 33, 44, 56, 72, 79, 92 | | GND |

What PROGRAMN, INITN and DONE are wired to was not checked.

## Connecting an adapter

For an FT2232H or an FT232H:

| Adapter | P2 |
| --- | --- |
| ADBUS0 | 4: TCK |
| ADBUS1 | 5: TDI |
| ADBUS2 | 3: TDO |
| ADBUS3 | 2: TMS |
| GND | 6: GND |
| VTref, if it has one | 1: VCC |

- The levels are 3.3 V.
- Pad 1 is for the adapter to sense the voltage.
  Do not supply the board through it: the scope runs from its own supply.
- Keep the wires to 10 to 15 cm.

## First steps

**Do not erase or write the flash, the UFM or the feature row of the FPGA over JTAG.**
The one exception is a load of the SRAM, which leaves them as they are, with the erase of the SRAM alone, `0e 01`:
see "Loading the first design over JTAG" in `gateware/README.md` of [hantek2xx2-gw](https://github.com/anarsoul/hantek2xx2-gw).
Its configuration can be read out and kept ("Reading the configuration back" in [fpga.md](fpga.md)), but writing it to an erased FPGA was never tried.
The UFM has the calibration and the serial number of the unit, which nothing can make again: keep a copy of it as well ([calibration.md](calibration.md)).

1. Turn the device on and measure 3.3 V at pad 1 of P2.
2. With P3 open, read the IDCODE, which writes nothing: `openFPGALoader -c ft2232 --detect`, or `-c ft232` for an FT232H.
   A 2C72 gave `012ba043` over SPI, and the same is expected here.
3. If nothing is found, connect the two pads of P3 through 1 kOhm and try again.
   Do not short them: a design can use pin 82 as an output, though that of Hantek does not have its pad among those it uses ("The pins of the FPGA" in [fpga.md](fpga.md)).
4. If only zeros or ones are read, check the ground, P3, and that TDI and TDO are not swapped, and lower the clock (`--freq 1000000`).

## Other parts on the board

U5, U6, U7, U8, U10, U11 and U600 are outside the photo.

![The ADC and the parts around it](jtag-adc.jpg)

| Part | What | Mark |
| --- | --- | --- |
| U2 | FPGA, Lattice LCMXO2-1200HC-4TG100C | M |
| U31 | ADC, Analog Devices AD9288BSTZ-40: two channels of 8 bits, 40 MS/s each | M |
| U3 | Oscillator, TXC, 25.000 MHz | M |
| | It is the reference clock of the PLL of the FPGA, pad `PL2C`, pin 1 | G |
| U33 | HEF4052BT, an analog switch | M |
| U1, U7, U600 | TSSOP16, perhaps 74HC595: shift registers of the input stages, see "The pins of the FPGA" in [fpga.md](fpga.md) | G |
| U5, U6, U8, U10, U11 | Four pins each, perhaps optocouplers or opto-relays | G |
| U12 | Not fitted, 28 pins: perhaps the place of the DAC of the generator of the D models | G |
