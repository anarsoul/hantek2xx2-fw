# The FPGA: registers, capture, generator

The scope and the generator are in the FPGA, a Lattice MachXO2-1200HC (IDCODE `012ba043`, seen on a device; the 640UHC, the same die, has the same IDCODE).
That of a 2C72 is marked LCMXO2-1200HC-4TG100C, see [jtag.md](jtag.md).
The processor sets registers over SPI and reads samples back.
This is what the stock firmware sends, read from its code.

Marks: **[C]** certain, read from the code.
**[G]** guessed from how a value is used.
Addresses are of the stock application `2021090901` unless they start with `0x2000`, which are its variables.
Nothing here was tried on a device unless it says so.

## The link

### Wires

| Pin | What | Mark |
| --- | --- | --- |
| PA5, PA6, PA7 | SPI1 SCK, MISO, MOSI (alternate function push-pull, 50 MHz) | C |
| PA4 | Chip select of the FPGA's own logic (the registers below), active low, idle high | C |
| PB4 | Chip select of the MachXO2 configuration port (slave SPI of sysCONFIG), active low. Needs JTAG off: `AFIO_MAPR = 0x02000000` (SWD only) | C |
| PC0 | Set high once at start-up, just before the first register write (`0x0801806e` from the scope init). Never touched again in the scope path | C that it is set, G: the charge current, see [power.md](power.md); the FPGA works without it |
| PE3, PE5 | Run: PE5 high, PE3 low. Stop: PE5 low, PE3 high (`0x08013210`) | C, G: the two colours of the Run/Stop LED |

No interrupt and no ready line from the FPGA: the MCU polls the status register over SPI.
**[C]** (no EXTI is set up for it, and every wait is a loop on `0x0801e6a4`).

SPI1 set-up (`0x0801e092`, register writes seen in the trace):
master, 8 bit, MSB first, CPOL 0, CPHA 0, software NSS, `CR1 = 0x034c`:
baud rate PCLK2/4, 18 MHz.
**[C]** One byte is sent and one received by `0x0801cac0`, which gives up after 200 polls of the flag;
`0x0801cb16` writes a buffer, `0x0801cb32` reads one by sending `0xff`.

### Framing on PA4

All with PA4 low for the whole transfer.
**[C]**

| Transfer | Bytes |
| --- | --- |
| Write a register | `a8`, register, 1 to 4 bytes of value, low byte first |
| Read a register | `a0`, register, one more byte that is ignored (the code sends `a0` again), then N bytes read while sending `ff` |
| Read samples | `a4 01`, address low, address high, four more bytes that are ignored (the code sends the first two twice), then the samples, read while sending `ff` |
| Clock divider | `c8`, register (only 7 is used), one byte: a write to a register of the EFB, see "The clocks of the FPGA" |
| Wave table of the generator | `50 00`, then 1024 bytes: 512 samples of 16 bits |

The address of a sample read is in bytes, 0 to 6143.
The MCU never starts a second read when a read runs over the end of the memory, so the FPGA wraps the address itself.
**[G]**

The firmware keeps the last value written to each register in RAM, from `0x2000ccdf` on, and changes single bits of that copy.

### Registers written

| Reg | Bytes | Function | RAM copy | What |
| --- | --- | --- | --- | --- |
| `00` | 1 | `0x0801e20e` | `0x2000ccdf` | Input stage of channel 1, see below |
| `01` | 1 | `0x0801e274` | `0x2000cce0` | Input stage of channel 2 |
| `02` | 1 | `0x0801e2d4` | `0x2000cce1` | Trigger and control, see below |
| `03` | 3 | `0x0801e30a` | `0x2000cce2..4` | Trigger level: low threshold, level, high threshold |
| `06` | 2 | `0x0801e35c` | `0x2000cce5..6` | Samples to take before the trigger ("pre") |
| `08` | 2 | `0x0801e39e` | `0x2000cce7..8` | Samples to take after the trigger ("bak") |
| `0a` | 2 | `0x0801e3e8` | `0x2000cce9..a` | Offset DAC of channel 1, 16 bit |
| `0c` | 2 | `0x0801e42a` | `0x2000cceb..c` | Offset DAC of channel 2, 16 bit |
| `0e` | 1 | `0x0801e46c` | `0x2000cced` | Acquisition mode, see below |
| `0f` | 4 | `0x0801e4a8` | `0x2000ccee..f1` | Sample clock divider less 1, 32 bit |
| `17` | 1 | `0x0801e53a` | `0x2000ccf2` | Auto sweep and roll, and the write that starts an acquisition |
| `18` | 4 | `0x0801e5c2` | `0x2000ccf3..6` | Generator: phase increment, 32 bit |
| `1c` | 2 | `0x0801e624` | `0x2000ccf7..8` | Generator: amplitude |
| `1e` | 2 | `0x0801e664` | `0x2000ccf9..a` | Generator: offset |
| `c8 07` | 1 | `0x0801e50a` | none | Divider of the 500 MHz clock, less 1: the divider of the PLL for the clock of the capture, see "The clocks of the FPGA" |
| `50 00` | 1024 | `0x0801e56e` | none | Generator: one period, 512 samples of 16 bit, high byte first |

**Registers 00 and 01, input stage [C]** (built in `0x0800ed9e`, `0x0800ef2c`, `0x0800ef66`, `0x0800efa2`, `0x0800efce`, `0x0800ec52`):

| Bits | What |
| --- | --- |
| 0 | Relay coil for the scales 10 mV to 200 mV (index 0 to 4) |
| 3 | Relay coil for the scales 500 mV to 10 V (index 5 to 9) |
| 1 | Set while the channel is off |
| 2 | Bandwidth limit on (seen on a device, below) |
| 4 | Set for coupling 1, DC, clear for coupling 0, AC (seen on a device, below). Coupling 2 (GND) leaves it and sets bits 5 to 7 |
| 5 to 7 | Gain code by scale index 0 to 9: `80 c0 20 00 60 80 c0 40 00 60`. `e0` for GND |

A write of one of these is always the pair of `0x0801e20e`: the byte with its coil bit, 50 ms, the byte with bits 0 and 3 cleared (`& 0xf6`), 50 ms.
The relay is a latching one: the coil is only pulsed.
**[C]** for the sequence, **[G]** for latching.

Seen on a device, a 2C72, with the open firmware, for bit 2: the test signal at 10 MHz on channel 1, 500 mV/div, 20 ns/div, is 0.40 V and 0.42 V peak to peak with the bit clear and 0.36 V with it set, in two captures of each, and its RMS without the mean 118 mV and 116 mV against 108 mV.
That is 8 % less, where one pole at 20 MHz takes 11 % off a sine wave of 10 MHz.
At 1 MHz nothing differs.
On a 2D42 (2026-12-18), a sine wave of 25 MHz from the generator at 50 ns/div, the mean of five captures each:
2.42 V peak to peak with the bit clear and 1.66 V with it set, 0.69 of it, where one pole at 20 MHz gives 0.62.
On channel 2 of the same 2D42 at 20 ns/div, twice each: 2.80 V and 3.11 V with the bit clear, 1.98 V and 1.83 V with it set, 0.64 of it.

Seen on a device, a 2C72, with the open firmware: channel 1 alone, coupling 1, 1 ms/div, the test signal of 0 V to 2 V on the input, and each scale set with the byte of the table, its coil pulsed for 50 ms, and `bias_zero` of the scale as the offset.
The samples as they come from the FPGA:

| Scale | Least | Greatest | Expected at 25 counts a division |
| --- | --- | --- | --- |
| 500 mV | 128, 129 | 225, 226 | 100 counts |
| 1 V | 128 | 177 | 50 |
| 2 V, both channels on | 128, 129 | 154, 155 | 25 |
| 5 V | 128 | 139, 140 | 10 |
| 10 V | 128 | 135, 136 | 5 |
| 20 mV to 200 mV | 127 to 135 | 255 | off the top |
| 10 mV | 115 | 255 | off the top |
| 100 mV, both channels on, probe at 10x | 126 to 130 | 178 to 181 | 50 |
| 50 mV, the same | 125 to 132 | 226 to 231 | 100 |
| 200 mV, the same | 128, 129 | 154, 155 | 25 |

So the gain codes and the coil of the scales from 500 mV up are right, a division is a little under 25 counts before the gain correction (97 counts for 2 V at 500 mV/div, times the 1.0566 of this unit: 102), and 0 V is at 128.
Of the scales below 500 mV the test signal as it is shows only that 2 V is off the top and 0 V near the middle.
With the probe at 10x, 0.2 V at the input, 50, 100 and 200 mV/div show it at the size expected, so the low coil and the gain codes of those three are right too;
10 and 20 mV/div were not tried with a signal that fits.
At 50 mV/div the low level is some 3 counts above the middle, 6 mV at the input; whether that is the offset or the signal was not found out.
2 V/div was read in a later run, with channel 2 on too and the gain of that mode, 1.0771.
The greatest values from 2 V/div up have the noise in them, some 3 counts.
A relay is heard on the step between 200 mV and 500 mV, either way, and on no other step:
the two coils are those of one relay, which stays where the last pulse put it, and the other steps are done by the gain code alone.

The coupling, seen on the same device, channel 1 alone with the test signal of 0 V to 2 V, each byte written with the coil of its scale pulsed:

| Byte | Scale | Samples | What |
| --- | --- | --- | --- |
| `90` | 500 mV | 129 to 226, mean 177 | Bit 4 set: DC |
| `80` | 500 mV | 83 to 180, mean 131 | Bit 4 clear: AC, the signal around the middle |
| `d0`, `c0` | 1 V | 128 to 178, 105 to 155 | The same |
| `f0` | 500 mV, 1 V | 12 to 15 | GND: a flat line, far below the middle |

The level with GND is that of the calibration: `ch1 gnd` of this unit is -116, and 128 less 116 is 12.
So that number is where the ADC reads the grounded stage, measured with both channels on and found the same with one.
**[G]** The stock firmware keeps it to draw the trace of a grounded channel at its position;
the open firmware adds it back for the screen, and the line is at the middle then (seen on the device).

No relay is heard when the coupling changes.
Bit 4 is a level that stays in the register, not a pulse, so what it drives is not a latching relay.
**[G]** A solid-state switch.

**Register 02 [C]** (`0x0801ee6e` to `0x0801efb4`, `0x08019b54`):

| Bit | What |
| --- | --- |
| 0 | Trigger source: 1 for channel 1, 0 for channel 2 |
| 1 | Set when the channel the trigger is on is off, clear otherwise (`0x0801ee98`, from the run function and from channel on/off). No edge triggers while it is set, see "The acquisition in the configuration" |
| 2 | Copy of the trigger item at `0x2000c990+30` (0 or 1). The self-calibration sets it to 1. G: an item of the trigger menu, not identified |
| 3, 4 | Trigger edge: 0 rising, 1 (`08`) falling, 2 (`10`) both. The firmware prints the whole byte as `sweep = %d` when it writes this (`0x0801eeea`), which is not the sweep. Seen on a device: `sweep = 1` with rising, `sweep = 9` with falling, source channel 1 |
| 5 | Set for the time of the min/max measurement of the auto set (`0x0801efb4` around `0x08034984`) |
| 6 | Generator output on (`0x08019b54`) |

Seen on a device, a 2C72, with the open firmware, the test signal of 1 kHz on channel 1 at 1 ms/div, the level in the middle of it:

- `49`, falling, and `51`, both: 25 captures a second as with `41`, and each has an edge of the kind asked for at sample `pre` or one before.
  So bits 3 and 4 are as read from the code.
- Bit 2, `45`, in a normal sweep (register `17` 0): 25 captures a second with the signal, but with the edge anywhere, and the status has bit 0 clear when they are complete;
  25 a second without a signal too, where `41` gives none.
  Each time the bit was cleared the captures stopped, each time it was set they came again.
  So bit 2 makes the FPGA capture without a trigger.
  **[G]** It is the `Force` item of the trigger menu.
  In the simulation it is so too, once the samples before the trigger are taken.
- `50`, the trigger on channel 2 with both channels on and nothing on channel 2, auto sweep:
  captures without an edge, 15 a second, while channel 1 had the test signal.
  So bit 0 does choose the channel.
  A trigger on a signal on channel 2 works too, seen on a 2C72 (2026-12-26).

**Register 03 [C]** (`0x0801ef36`): with `L = level - 128` as a byte, where level is the trigger level in screen units, -100 to 100, negated if the channel is inverted:
the three bytes are `L - 10`, `L`, `L + 10`.
So the level is in ADC counts around 128 and the hysteresis is 10 counts each way.
`0x0801ef70` writes it with other distances (USB, `0x080320d4`).

Seen on a device with the open firmware: the level can be set anywhere, and a signal of 16 counts peak-to-peak, less than the 20 between the two thresholds, triggers now and then at best, with the edge up to 15 samples from `pre`.
The open firmware writes the level in ADC counts, the level on the screen divided by the gain of the calibration, which the stock firmware does not do.

**Registers 06 and 08 [C]** (`0x0800fdaa`): the numbers of samples before and after the trigger, computed from the depth and the horizontal position by `0x0800face`/`0x0800fc3a` (running) or `0x0800f8e2`/`0x0800fa3c` (stopped).
They add up to 3072.
Seen on a device, with the horizontal position `p` as USB has it, 50 to 250 for four divisions left to four right of the centre:
`pre = 1536 + 4 * (p - 150)` at 1 us/div and slower, and at 500 ns/div with one channel;
`pre = 1536 + 2 * (p - 150)` at 200 ns/div with one channel and at 500 ns/div with two, where the samples are fewer than the screen has columns.
Faster time bases were not tried.
The firmware prints both as `pre = %d, bak = %d` whenever it writes them.
What is printed is not always what is written: after the print both are halved if `0x0800eafa` returns 1 and the time base index is below 7 (`0x0800fdee`).
**[C]** Both are the horizontal shift plus or less half of the depth of the table at `0x20001b70`, so they add up to the depth.

Seen on a device, a 2C72, with the open firmware, channel 1 alone at 200 and 250 MS/s, register 0e `15` and `17`, and 768 written to both:
the capture is 3072 samples long as ever, and the edge that triggered is sample 1532 to 1534 of it.
So with the interleaved sampling `pre` and `bak` count pairs of samples, which is why the stock firmware halves them, and **[G]** `0x0800eafa` tells whether one channel is on alone.

Seen on a device, a 2C72, with the open firmware, one channel, `pre` and `bak` 1536 at 100 kS/s and a square wave of 1 kHz:
counted from the start of the capture, which is `pre + bak` samples before the end address of register 03, the first sample at or above the trigger level is sample 1536 or 1535, both within any second.
So the trigger is where `pre` says, to one sample, and which of the two it is changes from capture to capture.
A trace drawn from a fixed sample jumps by one sample for it.

Seen once with the keys, on battery: after channel 2 was turned on to go to X-Y, `pre = 2672, bak = 3472`, 1536 more each than before, then `pre = 3072, bak = 3072`;
they add up to 6144.
With channel 2 turned off again they were 1536 each, and stayed so.
Over USB, with both channels on at 500 ns to 100 us/div, they added up to 3072.
What makes the depth 6144, the X-Y mode or something else, was not found out.
It is a choice of the stock firmware: the FPGA has no mode for it, see "The acquisition in the configuration".

**Registers 0a and 0c [C]** (`0x0800effc`, `0x0800f244`): see calibration.

**Register 0e [C]** (`0x0800ec52`, `0x0800ebb0`, `0x0800fe30`, `0x0800fe52`):

| Bit | What |
| --- | --- |
| 0 | Set when exactly one channel is on and the time base index is below 7 (5 ns to 500 ns): both halves of the AD9288 sample the one channel in turn, twice the rate |
| 1 | Set when the time base index is below 6 (5 ns to 200 ns). It goes nowhere in the FPGA, see "The acquisition in the configuration" |
| 2 | Channel 1 on |
| 3 | Channel 2 on |
| 4 | Set when only channel 1 is on and the sample rate is 200 or 250 MS/s |
| 5 | Set when only channel 2 is on and the sample rate is 200 or 250 MS/s |

Seen on a device, a 2C72, with the open firmware and 1 MHz from the generator:
`15` at 500 ns/div gives 200 MS/s, `17` from 200 ns/div down 250 MS/s, both with channel 1 alone;
`0c` at 500 ns/div gives 100 MS/s and `0e` at 200 ns/div 125 MS/s, both for each of the two channels.
See the sample rate below.
Bits 1, 4 and 5 were not tried one by one.
Channel 2 alone was sampled so since, in the zero calibration.

**Register 0f and `c8 07`, the sample rate [C]** (`0x0800fe80`, `0x0800fd64`, rate computed by `0x0800f61c` and `0x0800f6a8`):

    rate = 500 MS/s / (c8_07 + 1) / (reg_0f + 1), times 2 if register 0e bit 0

`0x0800fe80` writes `c8 07`, waits 50 ms, writes register 0f and then 0e.
The 50 ms is after the change of the clock divider, which is a divider of the PLL ("The clocks of the FPGA"): G, for its output to settle.

| Index | Time/div | `c8 07` | reg 0f | Rate, two channels |
| --- | --- | --- | --- | --- |
| 0 to 5 | 5 ns to 200 ns | 3 | 0 | 125 MS/s |
| 6, 7 | 500 ns, 1 us | 4 | 0 | 100 MS/s |
| 8 | 2 us | 4 | 1 | 50 MS/s |
| 9 | 5 us | 4 | 4 | 20 MS/s |
| 10 | 10 us | 49 | 0 | 10 MS/s |
| 11 | 20 us | 49 | 1 | 5 MS/s |
| 12 | 50 us | 49 | 4 | 2 MS/s |
| 13 to 33 | 100 us to 500 s | 49 | 9, 19, 49, 99, ... 49999999 | 100 samples per division |

Tables in initialised RAM: time per division in ps, 64 bit, at `0x20000118` (34 entries, 5000 to 5e14); `c8 07` at `0x20001c84`; register 0f at `0x20001b74`.
From index 8 on there are 100 samples to a division; the screen shows 25 to a division.

A second pair of tables, `0x20001ca8` and `0x20001bfc`, is used when the mode word at `0x2000ca4c+0` is 2:
`c8 07` stays 4 from index 6 on and register 0f grows instead (9 at 10 us, up to 499999999).
The rates are the same.
**[C]** Mode 2 is X-Y, by the `Mode` item of the Timebase menu (Y-T, Roll, X-Y).

Seen on a device, a 2C72, with the open firmware, channel 1 alone, auto sweep, `pre` and `bak` 1536, register 0e `04`, and the generator as the signal (from 1 us/div up; the rows above that were added later, with register 0e as it has to be there):
the mean distance of the rising edges in a capture, in samples.

| Index | Time/div | `c8 07` | reg 0f | Signal | Distance | So the rate is |
| --- | --- | --- | --- | --- | --- | --- |
| 5 | 200 ns, both channels | 3 | 0 | 1 MHz | 125.0 | 125 MS/s |
| 5 | 200 ns, one channel | 3 | 0 | 1 MHz | 250.0 | 250 MS/s |
| 6 | 500 ns, both channels | 4 | 0 | 1 MHz | 100.0 | 100 MS/s |
| 6 | 500 ns, one channel | 4 | 0 | 1 MHz | 200.0 | 200 MS/s |
| 7 | 1 us | 4 | 0 | 10 MHz | 9.9 to 10.5 | 100 MS/s |
| 9 | 5 us | 4 | 4 | 100 kHz | 200.0 | 20 MS/s |
| 9 | 5 us | 4 | 4 | 10 MHz | 2.0 | 20 MS/s |
| 15 | 500 us | 49 | 49 | 1 kHz | 200.0 | 200 kS/s |
| 16 | 1 ms | 49 | 99 | 1 kHz | 100.0 | 100 kS/s |

So the formula holds for both values of `c8 07` that were tried, and a change of the time base while the scope runs needs no more than `c8 07`, 50 ms, register 0f, register 0e and the start by register 17:
no capture was dropped in some 6000, over every index from 7 to 18.
The indexes not in the table were set too and gave captures, but the signal did not reach the trigger level then, so nothing was measured.

`c8 07` 50 with register 0f 196, 500 MHz / 51 / 197, is what the auto set of the open firmware looks for the levels with.
Seen on a device, a 2C72, 2026-12-17: the test signal at 1 MHz, a flat line at 2 ms/div (50 kS/s), gives its two levels so, as it would if it were folded to 4.7 kHz;
the rate itself was not measured.

The divider leaves samples out; it does not average them.
Seen on a device, a 2C72 with the open firmware, 2026-12-16: a PDM signal, a stream of bits at about 3 MHz between 0 V and 3.3 V, was captured at 1 ms/div (100 kS/s, `c8 07` 49, register 0f 99).
Of the 3072 samples, 3010 were within 0.1 V of the two levels of the stream, 0.8 V and 3.6 V as read, and the rest spread between them (edges).
A mean of 1000 samples of the stream would be nearly always between the two.
So a signal above half the sample rate is folded (aliased) into a capture at a slow time base: there is no filter before the divider.

The edge that triggered is at sample `pre` or one before at 100 kS/s and 200 kS/s;
at 20 MS/s it is at `pre` or up to two before, at 100 MS/s with 10 MHz one or two before.

Captures a second, read whole and started again at once: 17 at 1 ms/div without a trigger and 21 to 25 with one, a capture being 31 ms long there;
90 to 100 from 10 us/div down, with a trigger or without, which is what the reading takes.
But 7 to 10 a second at 1 us to 5 us/div with a signal that only just reached the level, 100 kHz going up to 180 with the level at 180 and the high threshold at 190:
every one of these captures had its edge at the trigger, and the status read `28` between them, state 2 with bit 5, which is what a normal sweep that waits for its trigger reads (below).
So an auto sweep does not always go on without a trigger.
How long it waits goes by the capture before: 0.54 s after one with a trigger, 2048 samples after one without, see "The sweep" in "The acquisition in the configuration".
That is the 18 ms, 20.5 ms by the count, that a capture without a trigger takes longer than one with a trigger at 1 ms/div, and the `28` above, each of those captures coming after one with a trigger.

**Register 17 [C]** (`0x08010320`, `0x08010382`, `0x080103d8`, `0x0801ef8a`): bit 0 is the sweep, 1 for auto and 0 for normal, left as it was for single;
bit 1 is set while the mode word at `0x2000ca4c+0` is 1 (roll).
`0x08010320` writes this register after every change of a setting and at the end of the run function:
the write is what makes the FPGA start a new acquisition, seen on a device (below).

Seen on a device with the open firmware: with 0 written, a normal sweep, no capture comes while the signal does not pass the level, for as long as was waited, ten seconds and more, and the status reads `28` all the time:
state 2 and bit 5.
With the signal there they come as in an auto sweep, 25 a second at 1 ms/div.
A single sweep, which the open firmware does as a normal one that it does not start again, stops with its capture (seen on the device, not in a log).

### Registers read

| Reg | Bytes | Function | Into | What |
| --- | --- | --- | --- | --- |
| `00` | 1 | `0x0801e6a4` | `0x2000ccfb` | Status |
| `01` | 2 | `0x0801e6f4` | `0x2000ccfc..d` | G: address of the trigger ("TriggerAddress" in a debug text). Read in the display and scan paths |
| `03` | 2 | `0x0801e748` | `0x2000ccfe..f` | Write address of the sample memory in pairs of bytes, 0 to 3072: where the capture ends |
| `05` | 8 | `0x0801e796` | `0x2000cbf4` | Version of the FPGA, shown as `FPGA :` in Sys Info and sent over USB (`0x080340d6`). Seen on a device, a 2C72 that shows `FPGA : V07`: `02 00 01 09 13 31 07 00`, so byte 6 is the number shown; what the others are is not known. Byte 7 is not always `00`: `84`, `85` and `0d` were seen while captures were taken |
| `0c` | 4 | `0x0801e93c` | four ints, each byte less 128 | Extremes of the two channels as the FPGA saw them, for the auto set (`0x08034500`, "max1/min1/max2/min2"), in this order |

Status, register 00:

| Bit | What | Mark |
| --- | --- | --- |
| 0 | Triggered: drives the trigger mark on the screen (`0x08006786`) | C |
| 1 | The capture is complete | C |
| 2 to 4 | State of the acquisition, a number. In scan mode nothing is read below 3 and nothing at 5 and above | C that it is so used; what the states are is in "The acquisition in the configuration" |
| 5 | The write address has gone round the ring since the start ("The acquisition in the configuration"). Seen on a device: clear in a roll until it has, set from then on; set, with state 2, while a sweep waits long for its trigger (`28`); and in other states, `2c`, `2d`, `32`, `33`, most with both channels on | G |
| 6 | Read once at start-up, 10 ms after the generator bit of register 02 was written; if 0 the generator is given its defaults. It is the level of the pad `PB9B`, see "The pins of the FPGA" | C |

`0xff` is taken for "no capture" everywhere: that is the FPGA not answering (see [the README of hanteker](https://github.com/anarsoul/hanteker)).

Seen on a device, a 2C72, with a firmware that writes no register at all and leaves PC0 a floating input:
the registers answer, and the status after power-on is `0x13`:
triggered, complete, state 4, bit 6 clear (no generator).
So the FPGA takes a capture by itself when it comes up, the state of a complete capture is 4, not 5 as guessed under "Scan" below, and the registers can be read without PC0 driven high.

Seen on the same device with the open firmware running the scope (channel 1 alone, 1 ms/div, `pre` and `bak` 1536, auto sweep, nothing on the input, PC0 still floating):
a write of `01` to register `17` does start an acquisition, and 17 captures a second came, each read whole and started again with that write alone.
The status between two captures was `08` mostly, `0c` and `28` now and then, and `12` when complete:
states 2, 3 and 4, bit 0 clear in an auto sweep that found no edge, and a bit 5 that is not in the table above.
The samples were 130 to 137 with the offset DAC at 33400.

## The capture

### Memory of the FPGA

6144 bytes (`0x1800`), a ring.
**[C]** With two channels on, the bytes are channel 1 and channel 2 in turn, channel 1 at the even addresses.
With one channel on, every byte is that channel.
The depth is 3072 or 6144 samples, table at `0x20001b70`, index at `0x2000ca4c+12`; with both channels on the index is forced to 0 (`0x0800f518`).
**[C]**

Seen on a device, a 2C72, with the open firmware at 1 ms/div, register 0e `0c`, `pre` and `bak` 1536, the test signal on channel 1 and nothing on channel 2:
the 6144 bytes read from the address `2 * E` on have channel 1 at the even places, 128 to 225, and channel 2 at the odd ones, 129 to 132.
The first sample of channel 1 at or above the trigger level is its sample 1536 in every capture, not 1535 now and then as with one channel.
So `pre` and `bak` count samples of each channel, 22 captures a second came, and none was in another layout after the channel was turned on once.
The status had bit 5 set in many reads, `33` and `2d`, more often than with one channel.
0 V is at 128 with both channels on as well, and a grounded channel 2 reads 14 to 16, near the 128 less 111 of `ch2 gnd`.

Register 03 gives the end, `E`, in pairs: the byte address of the end is `2 * E`.
A value above 3072 is refused by the display path ("bad end address", `0x080106ac`).

### Flow, normal mode (`0x08010638`, called from the main loop)

1. Read the status.
   Bit 1 clear, or `0xff`: nothing yet; only the trigger mark is updated.
2. Read register 03, check 0 to 3072.
   Read register 01.
3. Read the samples with `a4 01` from a start address computed back from `2 * E`, into `0x20002044` (channel 2 `0x1800` after channel 1), through `0x0801e804` and `0x0801cf94`, which also apply the corrections below.
4. Draw.
   In auto and normal sweep, start again: `0x08010320` (register 17).

For USB (`0x0801115e`, read 0x16 of `total` bytes from `position`):

    start = 2 * E - depth * channels / 2 - total / 2 + position
    if start < 0: start += 6144

so the bytes sent are centred on the middle of the record.
The whole memory (`0x08011270`, read 0x17) starts at `2 * E - depth * channels` (again plus 6144 if negative) and is split into the two channels afterwards (`0x08011394`).

### Run and stop (`0x08013210`)

Run (argument 1), in this order: `0x08013ce0`;
state `0x2000cb8c+2 = 1`;
choice of normal, scan or roll by the time base (index 22, 100 ms, and above are the slow modes);
register 02 bit 1;
then all of the settings again: `0x0800ec52` (0e and the two input bytes, with their relay pulses: 200 ms), `0x0800ebb0`, `0x0800fe30`, `0x0800fe52` (0e), `0x0800fdaa` (06, 08), `0x0800effc`, `0x0800f244` (0a, 0c), `0x080103d8` (17), redraws, then `0x08010320` (17), and PE5 high, PE3 low.

Stop (argument 0): copies the settings of the capture held to `0x2000cb8c` (scales at +4 and +5, time base at +6, positions at +8 and +10, horizontal position at +12, depth at +14), and PE5 low, PE3 high.
Nothing is written to the FPGA.

### Scan and roll

The two slow modes, in which samples are shown while the acquisition still runs.
Both read from code, to the end; **[C]** unless marked.
Neither was seen on a device for this.

The state byte `0x2000cb8c+1` chooses the routine the main loop calls (`0x080352d8`): 0 normal (`0x08010638`), 1 scan (`0x080123f4`), 2 roll (`0x08012a90`).
It is set when the scope is started (`0x080132c6`) and when the time base mode is written (`0x080103d8`):

| `Mode` of the Timebase menu, `0x2000ca4c+0` | Time base index | State |
| --- | --- | --- |
| 0, Y-T | below 22, faster than 100 ms/div | 0, normal |
| 0, Y-T | 22 and above, 100 ms/div and slower | 1, scan |
| 1, Roll | 22 and above | 2, roll |
| 1, Roll | below 22 | The mode is put back to Y-T, state 0. |
| 2, X-Y | any | As Y-T by the index. The drawing differs, and the clock dividers come from the second pair of tables, see the sample rate above. |

So scan is not something the user chooses: it is what Y-T becomes when a screen takes 1.2 s or more to fill.
At these time bases there are 100 samples to a division, 1200 to the screen, 4 to a pixel column.

Both routines keep, in `0x2000ca7c`: `+0` the number of bytes of the last read, `+4` samples per column (4.0), `+8` how much they have so far, `+0xa` the first column to draw, `+0xc` the number of columns to draw (-1 for none).

**Roll.**
Register `17` bit 1 is set (`0x080103d8`, `0x08010320`).
With it the FPGA does not wait for a trigger and does not stop: it writes into the ring for as long as it is left to **[G]**.
The processor follows the write address:

1. On a restart (`0x08012a7c` sets a flag: after a run, a change of a setting, a change of mode): read register `03`, the write address in pairs of bytes, `E`.
   Above 3072: give up for this pass.
   Otherwise remember it (`0x2000cc80`), count 0, and print `restart`.
2. On every later pass of the main loop: read register `03` again, `E'`.
   Above 3072: `bad end address`, nothing done.
   The new bytes are `(E' - E) * 2`, plus 6144 if that is negative, from byte address `2 * E`.
   They are read in one transfer (`0x0801e8c8`: `a4 01`, address, the four ignored bytes, the data) and `E'` becomes `E`.
3. `0x0801da98` takes the bytes: with one channel on each is a sample, with two they are channel 1 and channel 2 in turn.
   A sample of an inverted channel becomes 255 less itself.
   Each channel has a buffer of 1200 samples (`0x08010308` gives its address).
   While it is not full the new samples are put behind the ones there;
   once it is, the old ones are moved down by as many as came and the new ones go to the end.
4. The count goes up to 1200 and stays.
   The columns to draw are the count divided by 4, at the right of the screen: the trace grows from the right edge to the left, then scrolls.
5. With coupling GND the mean of the samples is taken as the zero level (`0x0801460c`).
   With 1200 samples there and measurements on, they are computed every tenth pass.

There is no trigger in roll and nothing ever completes: the status register is not read at all.

What reads the samples here has its own answer to the FPGA not answering (see [quirks.md](quirks.md)):
if every byte of a read is `0xff`, the read is dropped and the address put back, so that the same bytes are asked for again;
a second read in a row that is all `0xff` (a third with two channels on) is taken as it is.

**Scan.**
Register `17` bit 1 is clear: the FPGA does an ordinary triggered acquisition, with the pre-trigger and post-trigger counts of registers `06` and `08`.
The processor does not wait for it to be complete but reads behind it.
Each pass (`0x080123f4`):

1. Read the status.
   Bits 2 to 4 are a state number.
   Below 3: nothing to show yet, only the trigger mark is updated from bit 0.
   5 and above: nothing is done.
   **[G]** below 3 the FPGA is filling the pre-trigger part or waiting for the trigger, 3 and 4 are "triggered, taking the rest", 5 is "complete".
2. First pass after a restart (`0x080123b0` sets a flag): read register `01`, the address at which the trigger was, `T`, in pairs of bytes.
   Above 3072: `error TriggerAddress`, nothing done.
   With `h` the horizontal position in samples, `(position - 150) * time per division / 25` in sample periods (`0x0800fcc6`), and `n` the number of channels on:

       start = 2 * T - n * (h + 600), plus 6144 if negative
       have  = n * (h + 600), at most n * 1200

   `start` is the byte at the left edge of the screen: the trigger is in the middle, 600 samples in, moved by the position.
   `have` bytes are there already, taken before the trigger, and are read at once (`0x0801e804`, the read that also applies the corrections).

   If `have` is negative the left edge of the screen is after the trigger and may not have been reached yet.
   Then register `03` is read: if the FPGA has written more than `-have` bytes since the trigger, what is on the screen so far is read;
   if not, nothing is, and the pass is tried again later.
3. Later passes: read register `03`, take one off, `E`.
   The new bytes are `(E - last) * 2`, plus 6144 if negative, starting at `2 * E` less that many.
   They are read and put behind the ones there.
   `E` becomes `last` (`0x2000cc7c`).
4. When there are `n * 1200` bytes: only as many as are missing are read.
   Zero level with coupling GND, measurements.
   Then, by the sweep of the trigger: Single stops the scope (`0x08013210` with 0);
   Auto and Normal start a new acquisition (`0x08010382`, register `17`), and the next pass is a first pass again.

All 300 columns are drawn from the first pass on: the trace grows from the left over what was there.

Stop pressed during a scan does not stop at once: `0x0801328e` sets a flag (`0x2000ccc2`), and the scan goes on until the status says complete, bit 1, or reads `0xff`.
Then the state becomes "stopped", and the firmware prints `cai ji wan cheng, stop` ("acquisition complete").

A read that fails in scan prints `scan data error` and is tried again on the next pass with the same addresses.

**Seen on a device**, a 2C72, with the open firmware at 100 ms/div, 1 kS/s, channel 1 alone, `pre` and `bak` 1536, the generator at 1 Hz on the input, and the status and registers `01` and `03` read four times a second from the start by register `17` to the end:

- The write address, register `03`, is 0 at the start, every time, and goes up by 502 a second: pairs of bytes, two samples each with one channel.
  The bytes before it are the samples just taken.
- The status is `04`, state 1, until the write address is about 768: the samples before the trigger are taken, and no trigger is looked for.
  Then `08`, state 2: waiting for the trigger.
  Then `0d`, state 3 with bit 0, or `0c`, state 3 without, if the auto sweep went on without a trigger: the samples after the trigger are taken.
  Then `13` or `12`: state 4, complete.
  So the states are one less than guessed above, and bit 0 is there from the trigger on, not only at the end.
- Register `01` keeps what it had from the capture before until the trigger, and has the write address of the trigger from then on, in pairs.
  The capture is complete when the write address is that plus 767 or 768: `bak`, in pairs.
  So the capture begins `pre` samples before the address of register `01`, and how much of it is written is known at any time.
  That is how the open firmware does its scan: once the state is 3 it reads the capture four times a second, as much as there is.
- An auto sweep that found no edge went on 268 pairs, 536 samples and 0.53 s, after the state became 2, twice the same.
  With an edge in that time it triggered on it.
  In a normal sweep the trigger came 135 to 482 pairs after state 2, with the edge.
- Once, 25 ms after the start of a normal sweep, the status still read `13` and the addresses were those of the capture before;
  the start that followed was heard.
  The open firmware takes no capture for complete before the time its samples need, and starts again if the status says so 20 ms after a start.
  That came twice more in a run of some 350 captures at 1 ms/div, `12` and `13` 20 ms after a start, and each of the three starts was the one after other registers had been written:
  the whole set-up, the input stage and offset of a new V/div, the trigger.
  The starts after a capture, with nothing written before them, were all heard.
  **[G]** The FPGA does not take a start that comes right after another write, or the write of register `17` is lost then, see [quirks.md](quirks.md).

**`pre` and `bak` other than the halves, seen on the same device** at 200 ms/div, 500 S/s, with the generator at 1 Hz:
with 632 and 2440 written to registers `06` and `08`, and with 332 and 2740, the edge that triggered is at sample 631 and 331 of the 3072, one before `pre`, as it is with 1536;
the captures were complete and the scan showed them from the trigger on.
So the FPGA takes these counts as they are, and the open firmware writes, from 100 ms/div on, only as many samples before the trigger as the screen has left of it, which is the wait before the scan shows anything;
that is 40 to 1532 by where the trigger is.

The trigger was moved right in three steps a second apart, `pre` 732, 832 and 932, each a write of both registers and a start.
Every capture from then on, a dozen of them, had its edge at sample 832 of what was read as the capture, while the scan, which reckons from the address of the trigger, had shown it at 931:
the end came 2240 samples after the trigger, not 2140.
So the third write of register `08` was not heard, see [quirks.md](quirks.md), and no start put it right.
The open firmware now takes the two addresses of a complete capture at these time bases, and if they are not `bak` apart it drops the capture and writes both registers again.

At 200 ms/div, 500 S/s, the auto sweep went on without a trigger in about every second capture of the 1 Hz signal, status `0c`, with the last rising edge some 310 samples, 0.62 s, before the point it took for the trigger.
An edge comes every 505 samples there, so the wait is shorter than that.
The wait after a capture with a trigger is 0.54 s, the 536 samples at 1 kS/s, and after one without it is 2048 samples, 4 s here, in which the edge comes:
so every second one ("The sweep" in "The acquisition in the configuration").
A signal slower than 2 Hz needs the normal sweep to trigger every time.

**The roll, seen on the same device**, with 3 written to register `17` at 1 s/div and at 200 ms/div, and the same reads four times a second:
the write address is 0 at the start and goes up with the sample rate, 50 and 251 pairs a second, for as long as was waited, 45 s, round the ring from 3072 to 0;
the eight bytes before it are the test signal as it is at that time;
register `01` keeps what it had.
The status is `00`, state 0, until the write address has gone round once, and `20` from then on.
**[G]** Bit 5 of the status says that the ring is full, that the write address has gone round since the start.
It fits what was seen in the other modes: `28` in a sweep that waits long for its trigger, and more often with both channels on, which fill the ring in half the samples.

The open firmware does the roll without a buffer of its own: four times a second it reads the last 3072 samples before the write address, as it reads a capture that ended there, and shows the newest 1200 of them, the newest at the right.
How many there are since the start it counts from the write address.
Seen on the device at 500 ms/div and 1 s/div: the trace comes in from the right and moves to the left, stands when the scope is stopped and begins anew at the right when it is run again.
The generator set to 1 Hz, whose word of 17 makes 0.9895 Hz, has its edges 202.1 and 101.0 samples apart there: 1.0105 s, so 200 and 100 S/s are right.

**For a new firmware.**
Both modes need nothing from the FPGA but the registers already listed:
`17` bit 1 for roll, the status bits 2 to 4 and register `01` for scan, register `03` for both, and the sample read at an address.
Two things to keep in mind:

- The ring holds 6144 bytes, and a pass of the main loop must come before the FPGA has gone round it.
  At 100 ms/div that is 6 s with one channel, 3 s with two: no constraint.
  The stock code does not check for it.
- Register `03` is in pairs of bytes.
  With one channel on, a pair is two samples, so new samples come two at a time.

### How the FPGA gets its configuration

It loads itself from its own flash.
**[C]** that the MCU sends no bitstream at start-up: the only transfers on PB4 at start-up are the read of the UFM (below).
The application has no bitstream in it either.

The stock firmware can write the configuration flash of the FPGA from USB, device settings 2, 3 and 4 (`0x08033110` to `0x08033244`):
3 erases (`0e 04 00 00`, then `79` refresh and `46` to the start of the configuration), 4 programs 3 pages of 16 bytes from the command packet with `70 00 00 01`, and with byte 53 of the packet set ends with `5e` (program done), `ce`, `26` (disable) and `79` (refresh).
An open firmware must never answer these by accident.

#### The computer's side: Hantek's updater

From the disassembly of Hantek's PC software (`Hantek2000_Software`, installer of 2021-08-17):
`HT2000Update.exe`, which `Scope.exe` starts, and `dsoUpdateFPGA` in `HTHardDll.dll` (RVA `0x3250`).
Not run against a device.

Where the file comes from **[C]**:

- Online: the updater asks Hantek's update server for the software named `HT2XXXFPGA` and gets back JSON with `Version` and `DownLoadUrl`;
  it downloads that file and saves it next to itself as `<version>.bin`, the version being `atoi` of `Version`.
  The ARM firmware comes the same way (`HT2XXXARM`, `HT2XXXARMAuto`) as a `.dfu` file, written with ST's DFU DLLs.
- Offline: exactly one `*.bin` in the updater's folder, named with its version: at most 5 characters, a number up to 100 (`0x4049d3`).
  The `.dfu` of the ARM is named with ten digits, at least `2018010101` (a date and a number, `0x404817`).

Before writing, it reads the FPGA's version (`dsoGetFPGAVersion`: packet `00 0a 03 01 0c`, 10 bytes, the version is the first byte of the 64-byte answer) and writes only if that is lower than the file's version or the box "Force update FPGA" is ticked (`0x404a23`);
otherwise it says "This device does not require upgrading the FPGA".

`dsoUpdateFPGA(device, size, data)` **[C]**:

- `size` has to have `0x567` in its top 12 bits (`size | 0x56700000`), or nothing is sent; the real size is the low 20 bits.
- Device setting 2, then 3, each a 10-byte packet `00 0a 03 00 0n`; then 3000 ms of waiting for the erase.
- Then the file as it is, 48 bytes a packet: `00 36 03 00 04`, 48 bytes of the file (fewer in the last), byte 53 set to 1 in the last packet only;
  54 bytes are sent.
  The computer does not parse the file: the ARM writes it as 16-byte pages of the configuration flash, in order.

On 2026-12-18 the server gave the FPGA version `0`, so the updater offers it to no device unless forced, and the ARM version `2010010101` with a `.dfu` uploaded on 2021-02-22 whose version string is `2021012901`, older than Hantek's `2021090901` that the docs are written from:
11 KB smaller, at the same `0x08005000`, without the measurement texts (`Vamp=`, `Rise=`, `+Duty=` and the like), the DMM's mA ranges and some debug prints of the later one.
The FPGA file is what a 2C72 that shows `FPGA : V07` has in its configuration flash, page for page (below).

The file (named `20200522114049530.bin`, uploaded 2020-05-22, SHA-256 `a56d280173fa917b8c29221178ebeb658ef292c3594ec973290c1dccf6526539`):

- 42992 bytes = 2687 pages of 16 bytes = 896 packets.
  The 1200HC has 2175 pages of configuration flash and 511 of UFM (FPGA-TN-02155, table 9.1): the file is one page longer than both together.
  What the ARM does with the pages past 2175, all zeros in this file, was not looked at;
  setting 3 erases only the configuration sector (`0e 04`), not the UFM with the calibration.
- It starts with the MachXO2 preamble `ff ff bd b3`, as the fuse data of a MachXO2 JEDEC file does.
  Data ends after page 1862 (offset `0x7460`); the rest is zeros.
- The stock firmware ends the write with `ce`, ISC_PROGRAM_SECURITY (FPGA-TN-02155, table 9.3):
  the configuration flash of a device updated this way cannot be read back, see below.

#### Reading the configuration back

FPGA-TN-02155-5.1 (the MachXO2 Programming and Configuration User Guide, formerly TN1204), table 9.3, for the slave SPI port: opcode, then the operand bytes.
With `ISC_ENABLE_X` and `ISC_ENABLE` the guide says not to send the last operand byte (note 1);
the stock firmware sends all four, `74 08 00 00`, and its UFM read works so (seen on a device).

| Frame | Name | Answer | What it does |
|---|---|---|---|
| `e0 00 00 00` | IDCODE_PUB | 4 bytes | Device ID: which MachXO2 it is |
| `c0 00 00 00` | USERCODE | 4 bytes | 32 bits set by the design, `00000000` if not |
| `19 00 00 00` | UIDCODE_PUB | 8 bytes | TraceID, unique to the chip |
| `3c 00 00 00` | LSC_READ_STATUS | 4 bytes | Status register; bit 11 Read Enable, 0 when the selected memory is read-protected; 8 DONE, 12 Busy, 13 Fail |
| `f0 00 00 00` | LSC_CHECK_BUSY | 1 byte | Bit 7 busy |
| `e7 00 00 00` | LSC_READ_FEATURE | 8 bytes | Feature row |
| `fb 00 00 00` | LSC_READ_FEABITS | 2 bytes | FEABITS |
| `fa 00 00 00` | LSC_READ_OTP | 1 byte | Which memories are one-time programmable |
| `74 08 00 00` | ISC_ENABLE_X | none | Transparent mode, the flash: the FPGA keeps running |
| `46 00 00 00` | LSC_INIT_ADDRESS | none | Page pointer to the start of the configuration flash |
| `73 10 PP PP` | LSC_READ_INCR_NV | 16 bytes a page | Read `PPPP` pages (14 bits); the first page comes twice, so ask for one more than wanted |
| `26 00 00` | ISC_DISABLE | none | Leave transparent mode |

The flow of section 9.3 reads `IDCODE_PUB` before the enable and the status after it; whether the other reads work without the enable, the guide does not say.
Between the opcode of `73` and the end of its first operand byte at least 360 ns (1K devices and smaller) or 240 ns (2K and larger) have to pass, which an SPI clock below about 22 MHz gives by itself.

With CONFIG_SECURE set, by `ce` above or in the design, read-back of the SRAM and the flash is blocked on every configuration port (section 7.3.4);
the security bit goes only with an erase of the flash.

Seen on a 2C72 (2026-12-18), with the reads above:

| Read | Value | |
|---|---|---|
| IDCODE | `012ba043` | LCMXO2-1200HC or 640UHC |
| USERCODE | `00000000` | not set: no version of the design in it |
| TraceID | `004436205310204a` | the user's 8 bits are `00` |
| Status before the enable | `00080109` | transparent mode, target flash, DONE, SDM enable |
| Status after `74 08 00 00` | `00080f09` | the same, and ISC enable, write enable, **read enable** |
| Feature row, FEABITS, OTP | all zero | no OTP, no password |

So on that device the configuration flash is not read-protected: its FPGA was not updated with the stock `ce`, or the bit does not do what the guide says.
The status before the enable already shows transparent mode and the flash as target: left from the UFM read at the start, as it seems.

Its configuration flash, read with `46` and `73` (2175 pages, 34800 bytes, SHA-256 `b830be17a7ac275304778eb71105641fc220b650298e5f288e71732847381f92`), is the first 34800 bytes of Hantek's `20200522114049530.bin`, every page the same;
the rest of that file is zeros.
So the file from the update server is the configuration of that 2C72, `FPGA : V07`, and with the read a copy of it can be taken from any device whose flash is not protected.
Neither is kept in this repository: they are Hantek's.

#### Decoding the configuration

`tools/xo2unpack.py` of [hantek2xx2-gw](https://github.com/anarsoul/hantek2xx2-gw) turns such a copy into the `.config` text of prjtrellis:
the routing, the LUTs, the settings of each tile and the initial contents of the block RAM.
It needs only the database of prjtrellis (prjtrellis-db, the `database/` folder of prjtrellis), which it reads;
the decoder is its own, written from prjtrellis's `Bitstream.cpp` and `BitDatabase.cpp`.
As prjtrellis, it leaves a word out when it has the default of the database, which for the contents of a LUT is all ones:
a LUT printed without `INIT` gives 1 always, and one that gives 0 always is printed as sixteen zeros.

    tools/xo2unpack.py fpga-config.bin --db prjtrellis-db > fpga.config

On the copy of the 2C72 above and on Hantek's file (the same output), 2026-12-18.
The commands of the stream, **[C]** from the file:

| Offset | Command | |
|---|---|---|
| `0x0000` | `ff ff bd b3` | preamble, then `ff ff` |
| `0x0006` | `3b` LSC_RESET_CRC | |
| `0x000a` | `02` LSC_WRITE_COMP_DIC | patterns 7..0 `90 30 03 05 28 50 48 ff` |
| `0x0016` | `46` LSC_INIT_ADDRESS | |
| `0x001a` | `b8 e0 01 4d` LSC_PROG_INCR_CMP | 333 compressed frames of 1080 bits, the LCMXO2-1200; one CRC16 after the last, which matches |
| `0x58c0` | `72 10 54 0a`, 10 more bytes | not in prjtrellis. **[G]** The start values of ten registers of the EFB from `54` on, those of its SPI: `00 80 00 00 ff 00 00 00 00 00`, with `80` in `55` (SPICR1), the SPI on |
| `0x58ce` | `c2` ISC_PROGRAM_USERCODE | `00000000`, CRC matches |
| `0x58d8` | `22` LSC_PROG_CNTRL0 | `c0000000` |
| `0x58e4` | `f6`, `b2` six times | LSC_EBR_ADDRESS and LSC_EBR_WRITE: 1024 words of 9 bits to each of the EBRs 3 to 8 |
| `0x7440` | `22` LSC_PROG_CNTRL0 | `40000000` |
| `0x744c` | `5e` ISC_PROGRAM_DONE | then `ff`, and zeros to the end |

No `ce` (ISC_PROGRAM_SECURITY) is in the stream: the stock firmware sends it after the write.
Of the 42842 bits set in the frames, the database names all but 157.

What the design uses, **[C]** as the database names it; what it is for is **[G]** or not known:

- 981 LUT4 of the 1280, in 160 tiles of logic.
  255 slices are in `CCU2` mode, carry chains of counters and adders; 48 in `DPRAM` and 24 in `RAMW`, distributed RAM: 24 blocks of 16x4.
  Each is written on every clock and read at the address of the same counter, a delay line of 16 clocks for 4 bits; the bytes of the ADC go through such lines.
- All seven EBRs, each as `PDPW8KC` (pseudo dual port, one port writes, the other reads).
  Six are the memory of the capture, 6144 bytes, written at 125 MHz and read at 62.5 MHz:
  for each half of the ADC two EBRs written 4 bits wide and one written 8 bits wide, 3072 bytes.
  The seventh, 18 bits wide with 12 used, is the wave table of the generator, read at 250 MHz.
- The PLL, `EHXPLLJ`, its four outputs (CLKOP, CLKOS, CLKOS2, CLKOS3) on, feedback from its internal divider.
  The raw fields of the dividers are 9 for the feedback and 1, 3, 7 and 1 for the outputs.
  **[G]** Each is the divider less one and the reference is 25 MHz:
  250 MHz (CLKOP), 125 MHz (CLKOS), 62.5 MHz (CLKOS2), 250 MHz (CLKOS3), which fits the `2^32 / 250e6` of the generator's frequency word and the 125 MS/s of each half of the ADC.
  CLKOS clocks the ADC and the capture, CLKOS2 the registers and the SPI, CLKOP the generator and the offset outputs, CLKOS3 the clock pad of the DAC.
- The EFB, the hard block with the SPI slave of the user mode: the design is a Wishbone master to it.
  It polls the status of the SPI (`0x5a`), reads the byte received (`0x5b`) and writes the byte to send (`0x59`).
- 47 pins: 19 inputs LVTTL33, 12 outputs LVTTL33, 10 outputs SSTL25_I, 5 outputs `MIPI`, 1 bidirectional LVTTL33.
  What each one is for is in "The pins of the FPGA" below.
  **[G]** `SSTL25_I` and `MIPI` on outputs in a bank of 3.3 V are two names of the database for one setting that it cannot tell apart, not what the design asked for.
- `SYSCONFIG.SLAVE_SPI_PORT ENABLE` and `SDM_PORT PROGRAMN`: the design keeps the slave SPI port, PB4, in user mode, as "Programming an erased FPGA from the ARM" below supposes.

#### The pins of the FPGA

Read from the configuration of the 2C72 (`FPGA : V07`), 2026-12-23, in two steps.
The program `xo2` of [hantek2xx2-gw](https://github.com/anarsoul/hantek2xx2-gw), built for the computer, does both;
the commands below are run in a checkout of it.
`xo2 trace` follows the routing of the decoded configuration from each pad to the logic behind it:

    cd xo2 && cargo run --release -- trace fpga.config --db prjtrellis-db

`xo2 sim` runs that logic, LUTs, flip-flops, RAM and the SPI of the EFB, writes the registers as the processor does and prints what the pads do, in two seconds:

    cd xo2 && cargo run --release -- sim fpga.config --db prjtrellis-db

It was written in Python first (`tools/xo2trace.py`, `tools/xo2sim.py`, five minutes for the same) and prints what those printed for the configuration of the 2C72, to the letter.

Nothing of this was measured on a board.
What speaks for the model: the simulated FPGA answers register 05 with `02 00 01 09 13 31 07 00` and the status with `13` after power-on, both as seen on a device.

A pin is named as the pad of the die (`PL2C`: left edge, row 2, pad C), which is how the data sheet of the LCMXO2-1200 lists the pins of every package.
In the table, **C** is read from the routing or seen in the simulation; what the pad is wired to on the board is **G** everywhere, from what the register does.

| Pad | Direction | What | Mark |
| --- | --- | --- | --- |
| `PB6C`, `PB20D`, `PB6D` | in, in, out | SCK, MOSI, MISO of the processor's SPI1 (PA5, PA7, PA6): the pins MCLK/CCLK, SI/SISPI and SO/SPISO, which the configuration port and the SPI slave of the EFB share | C, fixed pins of the EFB |
| `PB4C` | in | Chip select of the registers, the processor's PA4: the pin CSSPIN, to the SPI slave of the EFB. High, it also resets the logic that takes a command apart | C |
| `PB20C` | in | Chip select of the configuration port and of the UFM, the processor's PB4: the pin SN | C |
| `PL2C` | in | Reference clock of the PLL | C; G: 25 MHz |
| `PR2A`, `PR2B`, `PR3A`, `PR3B`, `PR4A`, `PR4B`, `PR4C`, `PR4D` | in | Bits 0 to 7 of the half of the AD9288 that is channel 1, the bytes at the even addresses of a capture of both channels | C |
| `PR5A` | out | Clock of that half, 125 MHz. Held while bits 2 (channel 1 on) and 0 (interleaved) of register 0e are both clear | C |
| `PT15B`, `PT15A`, `PT12D`, `PT12C`, `PT12B`, `PT12A`, `PT10B`, `PT10A` | in | Bits 0 to 7 of the half that is channel 2, the bytes at the odd addresses | C |
| `PT9B` | out | Clock of that half, 125 MHz, the inverse of `PR5A`: the two halves sample in turn, which gives the 250 MS/s of one channel on both. Held while bits 3 (channel 2 on) and 0 of register 0e are both clear | C |
| `PL3B` | out | Bit 4 of register 0e, only channel 1 on at 200 or 250 MS/s. G: the switch that puts channel 1 on the half of channel 2 as well | C |
| `PT9A` | out | Bit 5 of register 0e, the same for channel 2 | C |
| `PL4A`, `PL4B`, `PL3D` | out | Input stage of channel 1: select (low for the eight bits), clock and data of a serial frame that carries the byte of register 00, bit 7 first, the data valid at the rising clock. G: a shift register with a latch, as a 74HC595, whose outputs are the relays, the coupling and the bandwidth limit of the register's bits | C |
| `PR5C`, `PR5B`, `PR5D` | out | Input stage of channel 2, register 01. Clock and data are the same signals as those of channel 1 on other pads; only the select differs | C |
| `PL3A` | out | Offset of channel 1, register 0a: a pulse train of 3815 Hz (250 MHz / 65536), low for the value plus one clocks of 250 MHz, high for the rest. G: filtered to the offset voltage | C |
| `PL2D` | out | Offset of channel 2, register 0c, the same | C |
| `PB11C`, `PB11D`, `PB11A`, `PB11B`, `PB15A`, `PB15B`, `PB18A`, `PB18B`, `PB18C`, `PR10D`, `PR10C`, `PR9D` | out | Bits 0 to 11 of the generator's DAC, registered at 250 MHz | C |
| `PR9C` | out | Clock of the DAC, 250 MHz. Held while bit 6 of register 02 (generator output on) is clear | C |
| `PR8C` | out | The top bit of the sample read from the wave table: high during the negative half of the wave. G: a square wave in step with the output, for a comparator or a sync output; what uses it is not known | C |
| `PR8A` | out | Driven low while bit 6 of register 02 is set, not driven otherwise. G: turns the output stage of the generator on | C |
| `PB9B` | both | Driven low as `PR8A`; its level is bit 6 of the status, "the unit has a generator", which the stock firmware reads with the output off. G: pulled up on a board with the generator fitted, and to ground on a 2C | C |

What the simulation shows beyond the pads, all **[C]** in the sense above:

- The frame to the input stages starts 1.6 us after the write of the register and takes eight clocks of 128 ns.
  The eight clock pulses come after the write of any register, with the data of that write, but the select goes low only after a write to register 00 or 01.
  Nothing is sent after a read.
- The DAC gets `(offset + table * amplitude / 32768) / 16` as 12 bits without a sign:
  a ramp of -16384 to 16320 in the table with the amplitude `7fff` and the offset `7fff` gives 1023 to 3038, around 2047.
  So only the top 12 bits of the three count.
  The phase accumulator and the DAC run at 250 MHz, not at 125 MHz with a doubled word.
- The FPGA takes a capture by itself after power-on, as on the device, and with a normal sweep (register 17 `00`) it waits for an edge on the pads of the ADC.
  With both channels on, the byte of the pads `PR2A` to `PR4D` is at the even address.

What prjtrellis and its database do not say, and the two tools had to find:

- A wire that spans tiles (`H02`, `H06`, `V02`, `V06`) and would leave the chip turns back at the edge and goes on under the name of the opposite direction with the same number.
  With that rule every one of the 5393 span wires in use has a driver and a load; without it 522 have no driver and 504 no load.
- An input of a LUT with nothing routed to it reads 0, a clock enable 1.
- The carry of a slice in `CCU2` mode is as in yosys's `CCU2D` for the MachXO2, not as in the ECP5:
  the carry out is the carry in where the LUT4 gives 1, and else the LUT2 of A and B with the contents `~INIT[15:12]`.
  With `INJECT1` `YES` the carry out is 1 where the LUT4 gives 0, and not 0 as in that `CCU2D`.
  **[G]** Hantek's configuration has it in one chain, the comparison of the divider of register 0f with its counter:
  with 0 the divider would do nothing, and on a device it divides.
- The data of the RAM of a tile is on the inputs A to D of the second LUT of slice C, bits 0 to 3 in that order, and the address on those of its first LUT.
- A port of an EBR is on while its three chip selects are as the word `CSDECODE` has them.

What `c8 07` is, is in "The clocks of the FPGA" below, and the trigger, the divider of register 0f and the states of the acquisition are in "The acquisition in the configuration".

#### The clocks of the FPGA

Read from the configuration of the 2C72 (`FPGA : V07`), 2026-12-23, with two more commands of `xo2`, see "The pins of the FPGA".
`xo2 cdc` lists what has a clock (the flip-flops, the RAMs of the tiles, the ports of the block RAMs, the Wishbone port of the EFB), follows each of their inputs back through the logic to the outputs and pads that it is made of, and prints what goes from one clock to another and how it is taken:
in groups, with `--all` signal by signal, with `--about R9C10_Q1` what one flip-flop is made of and what reads it.
It also runs the design as the processor would, a write of each register, a start, a capture and the reads, and notes when each flip-flop changes, which tells the registers apart:

    cd xo2 && cargo run --release -- cdc fpga.config --db prjtrellis-db

`xo2 select` is the experiment with the chip select below.

Nothing of this was measured on a board, and the program knows no delays: it says which signals cross and how they are taken, not whether the timing holds.
**C** here is read from the routing or seen in the simulation.

**Three clocks, all from the PLL, all used on the rising edge.**
**[C]** No clock is made by logic, and nothing is clocked on a falling edge.

| Clock | Rate | On it |
| --- | --- | --- |
| CLKOS | 500 MHz / (`c8 07` + 1), 125 MHz as configured | The capture: 360 flip-flops, 12 RAMs of a tile (the delay lines behind the pads of the ADC), the write ports of the six block RAMs of the capture, and the write port of the wave table |
| CLKOP | 250 MHz | The generator and the offset outputs: 184 flip-flops, 7 RAMs of a tile, the read port of the wave table |
| CLKOS2 | 62.5 MHz | The registers and the SPI: 559 flip-flops, 5 RAMs of a tile, the read ports of the capture, the Wishbone port of the EFB |

CLKOS3 goes to the clock pad of the DAC only.
177 flip-flops have no clock or nothing on their output: the halves of slices that the design does not use.
The four outputs of the PLL have no phase shift (`CLKOS_CPHASE` is the same number as `CLKOS_DIV`, and so for the others):
as configured, every edge of a slower clock is an edge of the faster ones.

**`c8` writes a register of the EFB, and `c8 07` is the divider of CLKOS.**
**[C]** Seen in the simulation: the logic hands the two bytes after `c8` to the Wishbone port of the EFB, the first as the address and the second as the data, 184 ns after the last byte, and only if the chip select is still low then.
`c8 07 04` writes `04` to register `07`, and `c8 71 a5` writes `a5` to register `71`: the address is not checked.
The configuration has `PLL_USE_WB ENABLED`, and the address, the data and the strobe of the PLL's own port are wired to the EFB.
**[G]** By Lattice's map of the EFB its registers `00` to `1f` are those of the PLL, and `07` is the divider of CLKOS less one.
For that speaks: the divider is 3 in the configuration, which is what the stock firmware writes for 125 MS/s, and the rates seen on a device are 500 MHz / (`c8 07` + 1) for each half of the ADC, whose clock pads are CLKOS.
So the 500 MHz of the formula of the sample rate is the oscillator of the PLL, and the 50 ms that the stock firmware waits after `c8 07` are for the PLL.

What follows from it:

- CLKOS is 125 MHz only with `c8 07` 3.
  With 4 it is 100 MHz, with 49 10 MHz, while the other two clocks stay as they are.
  At 100 MHz an edge of CLKOS comes 2 ns before or after an edge of CLKOS2 in every 80 ns.
  **[G]** The timing of the design was checked for the 125 MHz of the configuration, if at all:
  what goes between CLKOS and the other two clocks is best taken as going between clocks that have nothing to do with each other.
- `xo2` divides CLKOS as `c8 07` says, at once and always locked.
  `xo2 sim` stays at 125 MHz: `Sim::spi` raises the chip select 128 ns after the last byte, so a `c8` sent with it writes nothing.
  `xo2 capture` holds it long enough.
- `c8` with another register than `07` writes that register.
  **[G]** `70` to `75` are the EFB's port to the flash, the configuration and the UFM, through which both can be erased: see "Not erasing the FPGA".

**What crosses from one clock to another.**
**[C]** but for what the signals are for, which is **[G]** where it says so.

| From | To | Signals | How they are taken |
| --- | --- | --- | --- |
| CLKOS | CLKOS2 | 62 | Each one through two flip-flops in a row, a synchronizer, bit by bit. G: the status and the two addresses, registers 01 and 03 |
| CLKOS2 | CLKOS | 1 | The start, register 17: through a synchronizer |
| CLKOS2 | CLKOS | 99 | Registers 02, 03, 06, 08, 0e and 0f, a bit of 00 and 01, and two that the run did not move: as levels, straight into the logic of the capture, 38 of them alone on the D of a flip-flop |
| CLKOS2 | CLKOS | 22 | The data (12), the address (9) and the select of the write port of the wave table, see below |
| CLKOS2 | CLKOP | 88 | Registers 0a, 0c, 18, 1c and 1e, as levels. These two clocks are 1 to 4 whatever is written |
| CLKOP | CLKOS | 1 | The carry of the counter of 16 bits of the offset outputs, 3815 Hz, through two flip-flops. G: a measure of time for the capture, as the wait of the auto sweep |
| The pads of the ADC | CLKOS | 16 | Straight to the data inputs of the RAMs of four tiles, the delay lines. The pads have no register of their own |
| `PB4C`, the chip select | CLKOS2 | 1 | Straight to the reset of 35 flip-flops and, through logic, to the clock enable of one more, see below |
| `PB9B` | CLKOS2 | 1 | Alone on the D of a flip-flop: a level that does not change |

What it means, all **[G]**:

- From the capture to the registers the design is careful: nothing goes without a synchronizer.
  But a number goes bit by bit, so one that is read at the moment it changes can be a mix of the old and the new one.
  Registers 01 and 03 change while a roll or a scan runs, a thousand times a second at the most:
  a read of them is wrong one time in a million or less, and what the firmware does with an end address that is out of range covers it.
- A register that the capture reads as a level is seen with some bits old and some new for one clock, when it is written at the wrong moment while an acquisition runs.
  A trigger level, a count of samples or a divider is then wrong for one sample.
  The start is the one thing that could not be repeated, and it has its synchronizer.
- The ADC's bits get to their first RAM through the routing, each with its own delay, and with CLKOS at 125 MHz they have 8 ns less what the ADC needs (up to 6 ns by its data sheet).
  That fits the codes that a half of the ADC leaves out at 125 MS/s and not at 100 MS/s, "7a" in [quirks.md](quirks.md), no more than that.

**The chip select of the registers is not synchronized.**
**[C]** `PB4C`, the processor's PA4, goes to the synchronous reset of 35 flip-flops of CLKOS2, the logic that takes a command apart and talks to the EFB, as it comes from the pad.
PA4 has nothing to do with the clock of the FPGA, so its falling edge comes at any time in the 16 ns of that clock, and each of the 35 decides by itself whether it was before or after the edge of the clock.
`xo2 select` runs a read of the version and a write of register 0e with one of them at a time a clock later than the others, or a clock earlier, for each edge of the chip select:

    cd xo2 && cargo run --release -- select fpga.config --db prjtrellis-db

Two of the 35 matter, `R5C11_Q5` and `R4C11_Q2`, two bits of the state of that logic, each with the acknowledge of the EFB on its D:
when `R5C11_Q5` leaves the reset a clock before `R4C11_Q2`, the read is not answered and the write is not heard, and the transfer after it is as it should be.
The other 33 can be late or early by a clock and nothing is lost, and so can all of them at the rising edge.

**[G]** That is the transfer in two hundred that is not answered or not heard, "1" and "2" in [quirks.md](quirks.md).
What speaks for it:

- A transfer is lost as a whole and the next one is not: the fault is at the falling edge of the chip select and is gone with the next one.
- Reads and writes are lost equally often, one in 208, and a lost write is lost, not late.
- The clock of the SPI, its gaps, the time that PA4 is high before a transfer, the drive of the pins and the length of the transfer make no difference:
  none of them moves the falling edge of PA4 against the clock of the FPGA.
- One in 208 of 16 ns is 77 ps: the edge has to reach one of the two flip-flops that much before the other, or the two have to differ by that much in what they take for a late edge.
  Two flip-flops a tile apart can differ by that.

What it does not show: the experiment makes a flip-flop a whole clock late, which is what a flip-flop does that makes up its mind about an edge too near its clock, but the time between the two was not measured, on a board or from the delays of the chip.
Nothing on the processor's side can prevent it, as the processor does not see the clock of the FPGA.
Sending a write twice and reading again what was not answered, as the open firmware does, is the cure, and it is as good for a long transfer as for a short one:
a transfer is lost at its start.

**The wave table is written on the clock of the capture.**
**[C]** The block RAM of the wave table is read on CLKOP and written on CLKOS, with its data, its address and its select straight from flip-flops of CLKOS2.
The select is a level, high from the `50` to the end of the transfer, and the write enable is not routed, which is on:
on every edge of CLKOS in that time the word at the address is written with the data, whether they have changed or not.
With CLKOS at 10 MHz that is still eight writes for each word that comes at the 18 MHz of the SPI.

**[G]** With CLKOS at 125 MHz every edge of CLKOS2 is one of CLKOS, and the address is taken a whole clock after it has changed.
At any other rate an edge of CLKOS can come while the address goes from one word to the next.
An address that is taken with some bits old and some new is another word, and that word gets the data of this one.
Where it is a later word, it is written again in its turn; where it is an earlier one, it stays wrong until the table is written again.
Two addresses that differ in one bit cannot mix, which is every second step, and of the earlier words a step that changes the two lowest bits can only hit the one before.
So what would be seen is a sample of a wave that is the one of a few places later, now and then after the wave was changed at a time base other than the fastest:
small on a smooth wave, nothing on a square wave.
Not looked for on a device: see [../PLAN.md](../PLAN.md).

What the program does not see: the delays of the routing, so no setup or hold time;
the insides of the EFB, where the clock of the SPI meets the Wishbone clock;
and the PLL, whose outputs it takes as given.

#### The acquisition in the configuration

Read from the configuration of the 2C72 (`FPGA : V07`), 2026-12-24, with `xo2 capture`:
it puts a signal on the pads of the ADC, writes the registers, starts an acquisition and prints the status, registers 01, 03 and 0c, and the samples.

    cd xo2 && cargo run --release -- capture fpga.config --db prjtrellis-db 0e=0c 0f=9 "ch1=16*3000,20..240*2210"

All of it is seen in the simulation, **[C]** in the sense of "The pins of the FPGA", and nothing on a device unless it says so.
What rests on the divider of register 0f rests on the guess about `INJECT1` there.
Checked with `c8 07` 1, 2, 3, 4, 9 and 49: counted in clocks and samples it is all the same.

**The divider, register 0f.**

- It divides by the value plus one and leaves the other samples out.
- It has 28 bits: bits 28 to 31 are not used.
  The largest value of the stock firmware, 499999999 in the table for X-Y, so becomes 231564543, and the rate 2.16 times what was meant.
- It runs freely: a start does not reset it.
- After a write of register 0f it is held in reset, and a sample is taken every clock, until another register is written.
  Registers 02, 0e and 17 were tried and end it; a read, `c8 07` and register 0f again do not.
  Both firmwares write register 0e after it.
- Each of the four bytes counts from when it comes, and the reset comes with the fourth.
  With fewer the counter can be past the new value already, and goes on to 2^28 clocks.

**The states**, bits 2 to 4 of the status:

| State | What | Goes on |
| --- | --- | --- |
| 0 | Roll: writes round the ring | At a start only |
| 1 | Takes the samples before the trigger | With `pre` samples or more |
| 2 | Waits for the trigger | With the trigger, bit 2 of register 02, or the end of the wait of an auto sweep |
| 3 | Takes the samples after it | With `bak` samples or more |
| 4 | Complete | At a start only |

- A start, a write of register 17, begins anew from any state: the write address goes to 0, and register 01 keeps its value until the next trigger.
- Bit 5 of the status is set when the write address has gone round since the start, in every state, also in 4.
- The numbers of registers 06 and 08 have 16 bits, and a change of them counts at once, also in the middle of an acquisition.
  `pre` above 3072 only makes the wait longer; with `bak` above 3072 the samples before the trigger are written over.
  `pre` 0 leaves out state 1, and `bak` 0 is as 1.
- The sample of the edge is the first that `bak` counts.
  Register 03 is the address after the last sample.
- The last sample is written once more a clock later, with what the ADC has then.
  Seen on a 2D42 (2026-12-26), both channels on, 100 MS/s, sines of 10, 20 and 25 MHz:
  the last sample was within 2 counts of where the sine is a clock later, up to 82 counts from where it is at that sample.
  With one channel and no divider this hits the last but one, which is then two samples late.
- The start reaches the capture as a pulse of some 450 ns.
  It is heard at every phase of the clock with `c8 07` up to 49, and was lost 6 times of 60 with 255.

**The trigger** looks at the ADC at every clock, not at the samples that the divider leaves: a pulse of one clock is enough, and may not be in the capture.
It is a comparator with a memory, up or down:

- Down, it goes up when the code is at the high threshold or above, or already at the level or above if it was below the low threshold since it went down.
- Up, it goes down when the code is below the low threshold, or already below the level if it was at the high threshold or above since it went up.

A rising edge is the change to up, a falling one that to down.
220 random signals gave the same edges in the simulation as these two rules, each at the same clock.

- A signal that does not reach the threshold on the one side triggers at the threshold on the other, not at the level.
  **[G]** That is the edge up to 15 samples from `pre` that was seen on a device with a signal of 16 counts.
- With the high threshold at 255 a rising edge triggers at the level only, and so a falling one with the low threshold at 0.
  A signal that does not pass the other threshold then does not trigger.
- The comparator goes on through a start and a write of registers 02 and 03.
  An edge in another state than 2 is not kept.
- With the interleaved sampling it looks at one half of the ADC only, the one that bit 0 of register 02 names, whichever channel is on both.
- Bits 3 and 4 of register 02: neither is rising, bit 3 falling, bit 4 both, and the two together rising.
- With bit 1 of register 02 no edge triggers: a normal sweep waits for ever, an auto sweep ends with its wait.
  Bit 2 still triggers.

**Where the edge is.**
With both channels on it is sample `pre`, counted from 0, or once in as many clocks as the divider has the one before;
without a divider it is always the one before.
With one channel the samples go into the ring in pairs, and it is sample `pre` or the one before, about as often, both as seen on a device.
Registers 01 and 03 tell which: with `bak` even and a divider of 100, the address of register 01 was two samples further from the start of the capture for the one than for the other, right for 38 of 40 places of the edge.
With a small divider it is right less often.
Without a divider the pair at register 01 was taken 4 or 5 clocks after the edge, and 6 in 11 of 295 captures of random signals in the simulation, in every mode.

**Seen on a device**, the same 2C72, 2026-12-24, with the open firmware at 100 ms/div and `tools/check-parts.py`, which finds the bytes of a part again in the complete capture:
with channel 1 alone a complete capture ended `bak` after register 01 in 7 captures of 16 and a pair of bytes less in 9, and with both channels on a pair less in all of 16.
In the simulation, with a divider of 10, it was `bak` less a pair in 19 captures of 24 with both channels and less two in 5, and with one channel `bak` or a pair less;
in a capture without an edge, forced with bit 2 of register 02, one channel gave `bak` only.
While the samples after the trigger are taken, register 03 was never behind 01 in the simulation, with an edge, forced or at the end of the wait:
the firmware takes the difference as what is written since the trigger.
So the open firmware takes a capture at these time bases to end a pair less than `bak` after register 01 (`Fpga::end_from`), the parts and the complete one alike.

**The sweep.**
An auto sweep counts to 2048 from the beginning of state 2 and then goes on without a trigger.
What it counts goes by the capture before:

- After one with a trigger, bit 0 of the status, the periods of 3815 Hz (250 MHz / 65536): 0.54 s at any time base.
  The capture after power-on is one of these.
- After one without, the clocks of the divider: 2048 samples, twice as many with the interleaved sampling.
  That is 20.5 ms at 100 kS/s and 2 s at 1 kS/s.

**Seen on a device**, the same 2C72 with channel 1 alone and a trigger level that the signal does not reach:
one capture of 3072 samples to the next took 5.13 s at 1 kS/s and 10.25 s at 500 S/s, which is 2063 and 2055 samples more than the capture.

Neither a start, a roll, another register nor a signal that passes a threshold without a trigger changes it.
The 3815 Hz were run faster here (`tick=`), not over the whole 0.54 s.
It agrees with what was seen on a device: see registers 0f and 17 above and "Scan and roll".

**Register 0e**, all values of its six bits:

- Bit 0 turns both clocks of the ADC on and writes both halves in pairs, that of channel 2 first, whichever channel is on.
- Bit 1 changes nothing.
- Bits 2 and 3 turn on the clock of the half of channel 1 and 2, and choose what is written: channel 1 and 2 in pairs, or the one that is on.
  With neither it is the half of channel 2, whose clock stands.
- Bits 4 and 5 change their pads, `PL3B` and `PT9A`, and nothing else.
- The ring has 6144 bytes in every mode, and the length of a capture is what registers 06 and 08 say.
  One channel without the interleaved sampling has room for 6144 samples: 3072 and 3072 gave a whole capture.
  Two channels, or the interleaved sampling, have room for 3072 pairs: with 3072 and 3072 nothing from before the trigger is left.

**Register 0c** is the largest and the smallest code of channel 1, then those of channel 2, with or without bit 5 of register 02.

**The clocks of the two halves.**
The registers of their pads give `PR5A` and `PT9B` opposite constants, so one rises with CLKOS and the other half a clock later, and the bytes of both are taken at the same edge of CLKOS.
So one half has half a clock less for its data to be there.
Which one is not known: `tools/xo2unpack.py` prints the clock of these registers as inverted, `INV`, but the database of prjtrellis has the same bit for `CLK`, so that says nothing.
**[G]** At 250 MS/s the even addresses, the half of channel 2, are the worse ones ("7a" in [quirks.md](quirks.md)), so it may be that one:
`PR5A` rises with CLKOS then.

With both channels on, the ADC takes a sample of channel 2 half a period of its clock before the sample of channel 1 with the same number.
So the same signal is half a period later in the samples of channel 2, with Hantek's design and with `gateware/third.v` of hantek2xx2-gw alike.
Seen on a 2C72 (2026-12-26), the test signal of 7.8125 MHz at both channels, the median of 30 captures at each clock of the ADC:

| Clock of the ADC | Half a period | CH2 later, Hantek's design | CH2 later, `third.v` |
| --- | --- | --- | --- |
| 125 MHz | 4.0 ns | 3.9 ns | 4.5 ns |
| 100 MHz | 5.0 ns | 5.9 ns | 5.6 ns |
| 71.4 MHz | 7.0 ns | 8.1 ns | 8.4 ns |
| 38.5 MHz | 13.0 ns | 13.9 ns | 14.2 ns |

The rest, about 1 ns, is not explained.
The firmware takes out the half of a period, by the time base and not by these numbers:
it draws the channel that is not that of the trigger by the times of its own samples, pairs the channels so in X-Y, and tells it in the x origin over SCPI (`Settings::later` in `src/fpga.rs`).

### Not erasing the FPGA

What can go wrong, and what a new firmware does about each:

- **The erase command.**
  On the configuration port `0e` erases, and its second byte says what: `08` the UFM, `04` the configuration, both bits both.
  It is only taken after an enable, `74 08 00 00` (the stock code) or `c6`.
  Reading the UFM needs the enable too, so the port cannot be kept to commands that are harmless by themselves: the code has to be.
  Have one function for the port, which reads the UFM and does nothing else, with its four commands as constants (`74 08 00 00`, `47 00 00 00`, `ca 10 00 31`, `26 00 00`) and no way to pass an opcode in.
  No `0e`, `70`, `c9`, `5e`, `ce`, `79` or `46` anywhere else in the program;
  the feature `fpga-readback` adds reads only, `46` among them, and none of it is in the default build.
  `src/gateware.rs` is the one exception, for the SRAM: see "Loading the SRAM" below.
- **Writing the calibration.**
  The stock firmware erases the whole UFM and writes it again (`0e 08 00 00`, then 48 pages):
  power lost in between loses the factory's part too, which nothing can make again.
  A new firmware keeps what it calibrates in the processor's flash and treats the FPGA's flash as read only.
  Then it needs no erase at all.
- **Reading it every time.**
  Not needed: read the UFM at the first start, keep the 768 bytes in a page of the processor's flash with a checksum, and after that leave PB4 alone unless the copy is bad or the user asks.
- **PB4 low by mistake.**
  The port shares clock and data with the registers.
  With PB4 low, what is meant for the registers is taken as a command for the configuration port.
  A frame for the registers begins with `a8`, `a0`, `a4`, `c8` or `50`, none of them an erase, but do not rely on it:
  set PB4 high as an output before SPI1 is turned on, and never have PA4 and PB4 low together.
  After reset PB4 is the JTAG reset with its pull-up, high, until `AFIO_MAPR` gives it back.
- **The command `c8` on PA4.**
  It writes the byte that follows its register to that register of the EFB, whichever it is (C, seen in the simulation: "The clocks of the FPGA" above).
  **[G]** By Lattice's map the registers `70` to `75` of the EFB are its port to the flash:
  what the configuration port takes on PB4, the erase too, can be sent through them.
  Send `c8` with the register `07` and nothing else, the two bytes as a constant, and have no way to pass a register in.
- **USB.**
  Do not take the stock device settings 2, 3 and 4 over: answer them as unknown commands.
- **Noise and crashes.**
  An erase needs two frames, each with its own chip select, with the right four bytes each.
  A program that runs wild does not send that unless the bytes are in it: one more reason to have no erase in the program at all.

A copy of the configuration would make an erased FPGA repairable.
The MachXO2 can read its configuration flash through the same port, unless that was locked when it was programmed:
done on a 2C72 with the feature `fpga-readback`, see "Reading the configuration back" above.
Writing it back needs the erase of the flash and the program commands, which no firmware here has.

### Loading the SRAM

With the setting `Open gateware` on, the firmware loads the open gateware at start into the SRAM of the FPGA through PB4 and leaves the flash, the UFM and the feature row as they are.
It works on a 2C72, seen on a device on 2026-12-24;
no report was found of anyone else who did it with a MachXO2 over SPI:
what speaks for and against it is under "Loading it over the SPI port" in `gateware/README.md` of [hantek2xx2-gw](https://github.com/anarsoul/hantek2xx2-gw).
The steps are those of figure 9.3 of FPGA-TN-02155-5.1, in `src/gateware.rs`:

| Step | Frame | Goes on if |
| --- | --- | --- |
| Which FPGA | `e0 00 00 00` | `012ba043` |
| Refresh, 10 ms | `79 00 00` | DONE, not busy, no fault |
| Enable, offline, for the SRAM | `c6 00 00 00` | The target is the SRAM, the port is enabled and not transparent, not busy, no fault |
| Erase the SRAM, 1 ms | `0e 01 00 00` | Not DONE, not busy, no fault |
| The whole `.bit` file, one chip select | `7a 00 00 00` | DONE within 100 ms, not busy, no fault |
| The end | `26 00 00`, `ff ff ff ff` | Register 05 begins with `47 57 03 01` within 20 ms, whatever the step before gave |

After a fault `26`, `ff` and `79` have Hantek's design loaded again.
Before all this both input stages are set to DC and GND, `f0`, so that this is what their shift registers hold while the pads of the FPGA float.

Seen on a device, a 2C72, on 2026-12-24:

- `79` alone loads Hantek's design again: status `00080100`, and register 05 as before.
- After `c6` the status is `00080f00`, the SRAM as the target, and after the erase `00080e00`, without DONE.
- **The file has to be sent whole, with the texts before its preamble `ff ff bd b3`.**
  Sent from the preamble on, the status was `00000000` right after it and `06880e00` later, without DONE.
  By table 9.4 that is an execution error (bit 26) with the code 5 in bits 23 to 25, "configuration was aborted by the user".
  Then `26`, `ff` and `79` had Hantek's design running again each time, status `00080100`.
- None of these helped in place of the head, each tried alone: `46 00 00 00` before `7a`, 256 bytes `ff` after the file, a clock of 2.25 MHz in place of 18 MHz, 20 ms without a frame after the file.
- With the head and nothing else the gateware was loaded and ran:
  status `00280f00`, with DONE and the standard preamble (bit 21), and `00280100` after `26` and `ff`.
- Register 05 of the gateware read `47 57 01 00 00 00 f1 00`, as it should.
  A first version of it gave each byte a byte early: "Loading it over the SPI port" in `gateware/README.md` of hantek2xx2-gw.
- The UFM was the same before and after.
- After the power was off and on the scope showed `V07` and measured as before.
- The relay of the input stages was not heard, neither during a load nor while the gateware ran.

**After about one load in a hundred the gateware of the release `v20261226` did not run**, seen on a 2C72 (2026-12-26, `deb8aea` with `fpga-diag` and changes).
The status was that of a good load, `00280f00` and `00280100`, and register 05 read zeros, for as long as 50 ms.
Hantek's design loaded again each time, and the next load was good.
It was 12 loads of some 1070, with the scope running before the load and, less often, stopped by `STOP`.
Why is not proven.
**[G]** That gateware turned its SPI on once, in its first clocks, while its PLL was not locked yet.
The release `v20261227` waits for the PLL and turns the SPI on again if it is off, see "The third design" in `gateware/README.md` of hantek2xx2-gw:
626 loads of it into the same 2C72 (2026-12-27, `f48a971`) were all good at the first try.
Its version came at the third to the fifth read, 1 ms apart.
So the firmware does all the steps again, up to three times in all (`TRIES` in `src/gateware.rs`), when the FPGA took the file and the version does not come within 20 ms.
No other fault is tried again.
Of 381 loads with that all ended with the gateware running, 5 of them at the second try.

The third step is what keeps the erase from the flash: `0e` is not sent unless the status says that the SRAM is meant.

**The gateware is `fpga/third.bit`**, of the release of hantek2xx2-gw in `fpga/third.release`, which has its SHA-256 too.
`build.rs` goes over it, packs it and puts it into the image; the scope itself never downloads anything.
To go over to another release change the file, the tag and the SHA-256 together, after that file was tried on a scope.
With `DIAG:FPGA:LOAD` of the feature `fpga-diag` it is loaded while the scope runs, as all that is told below was.

Two gatewares came before it, for trying the load and a capture, and the firmware has them no more (removed on 2026-12-26):

`fpga/first.bit` was `gateware/first.v` of hantek2xx2-gw at its commit `530a87b`, built by `gateware/test.sh` with the seed 1, SHA-256 `2e65dae5193eaf9c752578e07a2d1f30056b93b91467dfa199407f075b8e5a52`.
Its register 05 read `47 57 01 00 00 00 f1 00`, and pins 2 and 3 of the FPGA have 7629 Hz, where Hantek's design has 3815 Hz.
The scope stood still after it was loaded.

`fpga/second.bit` was `gateware/second.v` at the commit `5126341`, built the same way, SHA-256 `f3ed7263b33d259096ed0f9ee14c5edaa59bb22721d2fb3360a7c0b2e093523b`:
a capture of channel 1 at 125 MS/s with no trigger, the inputs at GND, or at DC and 500 mV/div by bit 2 of its register 16.
Its register 05 reads `47 57 02 01 00 00 f2 00`.
It was loaded into a 2C72 with these steps (2026-12-24), and so was the one before it, of the commit `e83433c`, with the version `02 00` and the inputs at GND only:
the pattern is right, the offset moves the code from 0 to 255, and both edges of the clock of the ADC give right data, see "The second design" in `gateware/README.md` of hantek2xx2-gw.
The UFM was the same afterwards.
Its bitstream has the start values of six blocks of RAM, the commands `f6` (which block) and `b2` (1152 bytes and a checksum), which `src/bitstream.rs` takes only as `ecppack` writes them;
`fpga/third.bit` has seven.

The gateware of `fpga/third.release`, the release `v20261227`, is `gateware/third.v` as at the commit `45247db`, built by `gateware/test.sh` with the seed 94, SHA-256 `ee7a0218c22a2ebb0573e2eebbee258f7bdc51586249a627b869e5b02c409267`.
It is an acquisition and a generator with the registers of Hantek's design, and its register 05 reads `47 57 03 01 00 00 f3 00`.
The release before it, `v20261226`, of the commit `195b21c` with the seed 16, starts without waiting for its PLL and has the same version.
`v20261225`, of the commit `5bd967d`, differs from that one in the drive and the slew rate of the pads of the clocks of the ADC only, and has the same version.
That one was loaded into a 2C72 once (2026-12-25) and into a 2D42 once (2026-12-26), whose generator works with it;
`v20261226` was tried on a 2C72 only, and `v20261227` on a 2C72 and a 2D42, see the end of what was seen below.
The one before it, `47 57 03 00`, of the commit `d0d460c` with the seed 10, had no wave table, and the rest was seen with that one.
**The scope goes on with it**: the firmware sets everything up again and measures as before.
What the firmware does otherwise while its version is read (`Fpga::third` in `src/fpga.rs`):

- The end of a capture comes from register `13`, the address of the sample of the trigger in bytes, which Hantek's design does not have (`Fpga::trigger_address`).
  Hantek's register `01` leaves open whether a capture with one channel has one pair more.
- It writes to register `13` how long an auto sweep waits for its trigger: 1024 samples, some 10 divisions from 10 us/div on, and 105 ms at the least.
  So without a trigger there are at most 9 captures a second.
- The wave table has other words, and is not what Hantek's design has (`awg::code_bytes`):
  bits 15 to 4 are the code of the DAC, `(offset + table * amplitude / 32768) / 16`, which Hantek's design makes itself, and bit 0 is the level of the test signal, high where the wave is above 0.
  The registers `1c` and `1e` do nothing, so the table is written again after each change of the amplitude, the offset or the output.
- The generator and its DAC run at 125 MHz and not at 250 MHz: a sine of 25 MHz has 5 codes a period.
- On a model with a generator the output is turned off for the load.
- With every write of `c8 07` it writes to register `16` which edges of the clocks of the ADC are right at that clock (`gateware::clock_edges`):
  as they are at 125 MHz, both inverted at every slower one.
- The FPGA version in the settings list is `Vf3`.

The zero calibration that was made with Hantek's design is used as it is, and is right within 1.4 counts at the limit of 200 MS/s.
What the calibration finds for each clock is the same with both designs within a count, but for channel 2 at 125 MHz (the limit of 250 MS/s):
there it differs by 0.6 to 2.1 counts.
Run it again after a change of the design if that matters.

Seen on a 2C72 (2026-12-24 and 2026-12-25), the same measurements with Hantek's design and with this one, by `tools/check-third.py`:

- It was loaded twice with the steps above, and the scope went on each time.
- Of 100000 reads of the version and as many starts, each sent once, all were heard, and of 40000 more.
  With Hantek's design 437 reads were not answered and 473 starts were not heard.
- The pattern in place of the ADC was right in 20 captures in each channel mode, up to 250 MS/s.
- 0 V was within 0.04 divisions of where it was with Hantek's design, at every V/div and moved by three divisions either way.
- The relays clicked with the changes of V/div and at no other time.
- The test signal came out, 10 Hz to 1 MHz were measured right on both channels, and both slopes triggered.
- **At 100 MHz, the clock of the ADC at the default limit of the sample rate, codes were wrong with its clocks as they are**:
  spikes on the screen, as `255`, `103` or `111` between codes of 128.
  There were 1647 in 40 captures of channel 1 and 32 in those of channel 2, and with the interleaved sampling the two halves were 6 ns off.
  With both clocks inverted there was none in 256 captures of each channel, at 1 MS/s none in 256 either.
  At 125 MHz there was none in 249 captures with the clocks as they are, and channel 2 had some with its clock inverted.
  So register `16` is written by the clock, and then the spikes were gone from the screen.
- With that the two halves of the ADC are half a period apart within 0.05 to 0.43 ns, by a signal of 1.6 MHz to 5.3 MHz;
  with Hantek's design it is 0.05 to 0.49 ns.
  It changes with the frequency of the signal, up to 0.9 ns at 0.3 MHz: a difference of the halves more than of their clocks.
- The parts of 8 slow captures without a trigger began where the complete ones did, and the roll and the auto set at 50 Hz to 1 MHz worked.
- The zero calibration ran in 70 s without an error.
  0 V was then 0.18 counts off on average over every V/div, both channel modes, 1 ms/div and 200 ns/div, and 1.0 at the most;
  with Hantek's design, calibrated anew after it, it was 0.16 and 0.6.
- The noise in the spectrum was within 2 dB of that with Hantek's design, at 0.1 MS/s to 200 MS/s, the 8.4 MHz of channel 2 too.
  Without a trigger fewer spectra are averaged in the same time, 9 to 11 for 16.
- The test signal at 3.125 kHz and 0.1 MS/s had its harmonics 3 to 11 within 0.1 dB of those of a sampled square wave, on both channels.
  Its frequency was right to 7.8 MHz at 250 MS/s.
- X-Y drew each channel along its own axis.
- An hour of 1450 settings in a random order (200 ns/div to 10 ms/div, every limit of the sample rate, one channel and two, both slopes, the spectrum and X-Y between them), the test signal on channel 2:
  7250 captures with the right frequency and amplitude and no wrong code, and none of 64500 reads and as many starts lost.
- After the power was off and on Hantek's design was back, and the UFM was the same as before.

Seen on the same 2C72 (2026-12-25, `7cc06e6`) with the build that has the wave table, `47 57 03 01`:

- It was loaded once, and the scope went on with it.
  The relays clicked with the changes of V/div and at no other time.
- **The test signal has the duty cycle that is set**: 10 % to 90 % were measured within 0.5 %, as with Hantek's design.
  After each of 150 changes of the duty cycle and the frequency in a random order, 100 Hz to 50 kHz, both were right, the duty cycle within 0.9 %.
- 0 V was within 0.03 divisions of where it was with Hantek's design, at every V/div and moved by three divisions either way.
- The test signal had the same height at every V/div within 0.2 divisions and the same frequency on both channels, both slopes triggered, and the pattern was right in 20 captures in each channel mode.
- No wrong code at any clock of the ADC with the edges of `gateware::clock_edges`, on both channels.
  With the other edges there were 2462 and 1099 at 100 MHz and none at the other clocks, so the rule for the edges holds for this build.
- The halves of the ADC were half a period apart within 0.43 ns with a signal of 1.6 MHz to 7.9 MHz.
  At 125 MHz and channel 1 the same measurement gave -0.30 ns and then -0.05 ns: single captures are up to 0.4 ns apart.
  With slower signals it is up to 0.7 ns at 0.46 MHz and 1.15 ns at 0.57 MHz, on channel 2.
- Of 40000 reads and as many starts none was lost.
  With Hantek's design 26 of 5000 reads were not answered and 42 of 5000 starts not heard.
- After the power was off and on Hantek's design was back, and the UFM was the same as before.

Seen on a 2D42 (2026-12-26, `e1eca90`) with the same build, `47 57 03 01`, by the steps of [generator-test.md](generator-test.md), the output of the generator at CH1 by a cable without 50 Ohm:

- It was loaded once, and the scope went on with it.
- **The generator works**, its DAC with it: the output off, amplitudes of 0.1 to 5 Vpp, offsets of -2 V to 2 V, sines of 10 Hz to 25 MHz, the square wave, the ramp, the trapezoid and the four arbitrary waves are as with Hantek's design.
  A sine of 1 kHz set to 2 Vpp was 2.12 Vpp, and 2.14 Vpp with Hantek's design.
- At 25 MHz the sine was 4 % smaller than with Hantek's design, 2.20 Vpp and 2.29 Vpp, and at 20 MHz 3 % smaller, 2.74 Vpp and 2.83 Vpp.
- No spike at 10, 20 and 25 MHz: in 40 captures of each no sample was more than 7.5 counts from the sine.
  With Hantek's design the last sample of a capture was up to 82 counts off, see "The acquisition in the configuration", and the others were at the most 6.5.
- `tools/check-third.py generator` gave six lines with a `!`, none of them a fault of the gateware: three are that last sample;
  two are the Vpp of a square wave and of `Arb 4`, whose edges have an overshoot of 0.6 V for some 20 ns with both designs, and a capture at 1 kHz has a sample on it or not;
  and one of the 40 changes of the settings, 1 Vpp at 20 kHz with an offset of 0.5 V, was read as 1.16 Vpp, where 1.15 is the limit.
- The amplitude, the offset and the output were changed with the keys, and the scope was used and the generator's screen opened again, with nothing wrong.
- A sine of 5 MHz at CH1, 20 captures at each clock of the ADC, both channels on and CH1 alone: no wrong code with the edges of `gateware::clock_edges`.
  With the other edges codes were wrong at 100 MHz, up to 114 counts, and at no other clock, as on the 2C72.
  CH2 was not tried.
- 0 V was within 0.02 divisions of where it was with Hantek's design, at every V/div and moved by three divisions either way, on both channels.
- The pattern was right in every channel mode, and none of 100000 reads and as many starts was lost.
- After the power was off and on Hantek's design was back, and the UFM was the same as before.

**`47 57 03 02`** is `gateware/third.v` of the branch `oddr` of hantek2xx2-gw, commit `020fe8d`, built with the seed 65, SHA-256 `0c8774efa13fc14a0e2b8bbbc6da6284c6aac7525e590098f8f082f00863a4a3`.
Its clocks of the ADC come out of the registers of their pads, as in Hantek's design, and not through a LUT each, and the rest is as in `47 57 03 01`.
The firmware went on with it too, with the same edges, until 2026-12-26; since then it takes `47 57 03 01` only.

Seen on a 2C72 (2026-12-26, `3d3c146`), with the test signal at CH1 and then at CH2:

- It was loaded once, and the scope went on with it.
  The pattern was right in every channel mode, 0 V was within 0.06 divisions of where it was with Hantek's design, and of 40000 reads and as many starts none was lost.
- **The wrong codes are where they were with the LUTs**: in 60 captures of each channel at each clock there were 3708 on CH1 and 3478 on CH2 at 100 MHz with the clocks as they are, and none with both inverted.
  At 125 MHz, 71.4 MHz and 38.5 MHz there was none with either.
  So the codes do not come the 2 ns earlier that were hoped for.
- **The halves are not nearer to half a period apart.**
  This is how far they are off, in ns, on CH1 and CH2, the mean of 4 medians of 12 captures, with a signal of 1.6 MHz to 5.3 MHz:

| Clock of the ADC | As they are | Both inverted |
| --- | --- | --- |
| 125 MHz | -0.07, 0.00 | +0.65, +0.43 |
| 100 MHz | Wrong codes | +0.56, +0.21 |
| 71.4 MHz | -0.67, -0.67 | +0.25, +0.22 |
| 38.5 MHz | -0.73, -0.65 | +0.25, +0.32 |

- So the edges of `gateware::clock_edges` are the right ones for it too.
  The build that was tried had others, both inverted at 125 MHz and 100 MHz and as they are below, and these numbers were taken with `DIAG:FPGA:TEST`.

Both builds were tried once more with the pads of these clocks as Hantek's design has them, `DRIVE` 24 and `SLEWRATE` `FAST`, where they have 8 and `SLOW` (2026-12-26, `709e7c0`), each loaded once.
With the edges of `gateware::clock_edges` no code was wrong, and the halves were off by this, in ns, on CH1 and CH2:

| Clock of the ADC | `47 57 03 01`, fast pads | `47 57 03 02`, fast pads |
| --- | --- | --- |
| 125 MHz | +0.10, +0.07 | +0.13, 0.00 |
| 100 MHz | +0.41, +0.09 | +0.57, +0.26 |
| 71.4 MHz | +0.14, +0.08 | +0.32, +0.28 |
| 38.5 MHz | +0.09, +0.14 | +0.29, +0.34 |

- With the clocks as they are at 100 MHz codes were still wrong, 3682 and 3796 in 60 captures with the LUTs, 1819 and 2082 with the registers of the pads.
- So neither is better than the build with the slow pads.
  The one with the LUTs and the fast pads was tried further, see below, and is the release `v20261226`.
- After the power was off and on the UFM was the same as before, each time.

Seen on the same 2C72 (2026-12-26, `e11d82f`) with `47 57 03 01` and the fast pads, the file of the release `v20261226`, loaded twice:

- With nothing at the inputs: the pattern was right in every channel mode, and of 40000 reads and as many starts none was lost, where Hantek's design lost 224 and 148.
  The relays clicked with the changes of V/div and at no other time.
- The zero calibration ran in 69 s without an error.
  0 V was then within 0.03 divisions of its place at every V/div, moved by three divisions either way too.
- With the test signal at both channels, `tools/check-third.py signal1 signal2` gave one line with a `!`, a sample that was wrong at 125 MHz on CH1.
  It was looked for again: one in 250 captures with both channels on, 13 counts off, none on CH2, and none at 100 MHz.
  With Hantek's design there was none in 250 captures at 125 MHz, which is too few to say that the designs differ.
- A test signal of 9.615 MHz: no wrong code in 60 captures of each channel at each clock of the ADC, with one channel alone at 200 and 250 MS/s either.
  With the other edges there were over 7000 on each channel at 100 MHz.
- The auto set found 50 Hz, 1 kHz, 20 kHz and 1 MHz, and the roll at 100 ms/div, the spectrum and X-Y, a diagonal, were right on the screen.
- **An hour of 3279 settings in a random order**, 200 ns/div to 10 ms/div, every limit of the sample rate, one channel and two, both slopes, X-Y and the spectrum between them:
  in 13356 captures the trigger and the amplitude were right, and of 131000 reads and as many starts none was lost.
  Ten frequencies were 3 % to 25 % high, all on CH2 at 2 V/div with about 1 MHz.
  It came again in 8 of 120 readings there and in none of 240 at 0.5 and 1 V/div;
  **[G]** the signal is less than a division high, and the measurement counts an edge too many in its noise.
  With Hantek's design it was 1 of 120 and none of 240: it is there too, and too few were taken to say whether it is rarer.
  The check for wrong codes says nothing for the interleaved sampling: it took the 8 to 9 counts between the two halves of the raw samples for them.
- **A fast test signal jumps up and down on the screen, with both designs**, most with AC coupling:
  its high level is a clock of the generator longer in some periods.
  At 9.615 MHz and 0.5 V/div the mean of a capture had one of two values 7.7 counts apart, about as often each;
  with Hantek's design, whose clock is twice as fast, they were 4.1 counts apart, and less than a tenth of the captures differed from the rest.
  At 7.8125 MHz, 16 clocks a period, it stands still with both.
- CH2 is later than CH1 by about half a clock of the ADC, with both designs: see "The clocks of the two halves" above.
  The firmware did not take it out then.
- After the power was off and on Hantek's design was back, and the UFM was the same as before, both times.

Seen on the same 2C72 (2026-12-27, `f48a971` with `fpga-diag`) with the file of the release `v20261227`:

- 626 loads in a row were good at the first try, and the UFM was the same before and after 625 of them.
- The pattern was right in every channel mode, and of 20000 reads and as many starts none was lost.
- With the test signal at CH1 and then at CH2, `tools/check-third.py signal1` and `signal2` gave no line with a `!`:
  no wrong code at any clock of the ADC with the edges that the firmware takes, and with the other edges only at 100 MHz.
- Not done with it: the zero calibration.

Seen on the same 2C72 (2026-12-29, `2831950`) with the file of the release `v20261227`, loaded at start by the setting `Open gateware`:

- **An hour of 3242 settings in a random order**, 200 ns/div to 10 ms/div and now and then 100 ms/div, 0.5 to 2 V/div, every limit of the sample rate, all three slopes, X-Y and the spectrum between them, the test signal of up to 1 MHz at CH1 and CH2 open:
  12968 captures were checked for the frequency, the amplitude, the duty cycle, the place of the trigger, single wrong samples and 0 V on CH2.
  Of some 480000 transfers none was unanswered and none failed, and no capture was dropped.
- In 78 captures the edge was 80 to 250 ns before 0 s, all at 2 V/div, with 750 kHz and more and the slope `Falling` or `Either`:
  in 37 of the 105 such settings, and in none of 196 at 0.5 and 1 V/div.
  **[G]** The trigger comes at the level only if the signal passed the threshold on the other side of it before, 10 counts away, and else at the threshold after the level, as in the simulation.
  10 counts are 0.8 V there, and the test signal is 22 to 23 counts high, so it passes the upper threshold in some periods only;
  the lower one is near its bottom, where the edge is slow.
  The firmware looked for the crossing of the level 16 samples before that at the most, and did not find it.
  Since then it looks 300 ns back (`EDGE_LATE` in `src/fpga.rs`), and takes the difference of the two halves of the ADC out first:
  of 594 captures at 0.5 and 2 V/div and 200 kHz to 1 MHz 108 were off by more than 60 ns before, by 245 ns at the most, and none after, 26 ns at the most.
  Hantek's design is late too (the same scope and day): at 2 V/div, 1 MHz and the slope `Falling` the crossing was 29 to 43 samples before the trigger in 80 captures of 80, 175 ns at the most.
  With the search 300 ns back none of the same 594 captures was off by more than 20 ns with it.
- One capture had a single wrong sample, with both channels on at 200 ns/div and the limit at 250 MS/s.
- 10 starts were written again (`starts unheard` on the console), each in a second in which the time base was 200 or 500 ns/div at some time.
  **[G]** The new capture was complete before the status was read, see `Fpga::start`.

Seen on the same 2C72 and day with `993f8fe`, which looks for the edge 300 ns back, and the same file:

- **Another hour, 3485 settings in another random order** of the same kind, 13940 captures with the same checks.
  Of some 463000 transfers none was unanswered and none failed, and no capture was dropped.
- The edge was at 0 s in every capture, 23 ns off at the most from 200 kHz on.
  404 of the captures were at 2 V/div, with 750 kHz and more and the slope `Falling` or `Either`, where it was off in the hour before.
- Four captures had a single wrong sample, 10 to 14 counts too low, where the signal comes near its high level:
  all on CH1 at 200 ns/div and 1 V/div, with the ADC at 125 MHz, one with CH1 alone and three with both channels on.
  The one of the hour before was at the same settings, with both channels on.
  Four and one are too few to say that it became more frequent; the cause is not known.
- 24 starts were written again, each within a second or so of a time base of 2 us/div or faster.
  That fits the same guess: a capture takes some tens of us there.
- The test signal is lower than set at a few Hz: 1.0 % at 4 Hz, 0.2 % at 7 Hz and 0.03 % at 40 Hz.
  At 7 Hz it was the same at 50 and 100 ms/div, so it is **[G]** the signal and not the time base.

Seen on a 2D42 (2026-12-27, `318ca3e`, reported in pull request 15) with the file of the release `v20261227`, loaded at start by the setting `Open gateware`:

- `tools/check-third.py open` gave no line with a `!`.
- `tools/check-third.py generator` gave six lines with a `!`, none of them a fault of the gateware:
  four are the last sample of a capture with Hantek's design, one is the overshoot in `arbitrary 4`, and one is the sine of 20 MHz, against a run of Hantek's design of the day before.
  All 40 changes of the settings were right.
- Sines set to 2 Vpp, both designs on the same day: at 20 MHz 2.63 Vpp with the gateware and 2.70 Vpp with Hantek's design, at 25 MHz 2.18 Vpp and 2.26 Vpp.
  That is 0.974 and 0.965 of it, where a DAC at 125 MHz in place of 250 MHz gives 0.969 and 0.951.
- Sines of 1 MHz to 25 MHz at CH2, at all four clocks of the ADC: right, at most 1.4 counts RMS from a sine with both channels on, and 3.7 with CH2 alone.
- A sine of 1 MHz at CH1 with both channels on and the ADC at 125 MHz was 1.3 counts RMS from a sine, and 0.8 with Hantek's design.
  At the other clocks both had 0.6.
  Why is not known.

There is no release of `47 57 03 02`.

To compare the two designs, build with the feature `fpga-diag`, leave the setting `Open gateware` at `Off`, do the steps 1 to 4 below, and then, with `tools/check-third.py`:

1. Nothing at the inputs: `tools/check-third.py link open`, with Hantek's design.
2. The output of the test signal at CH1 and then at CH2, probe at 1X: `tools/check-third.py signal1`, and `signal2`.
3. **Take the probes off**, and `tools/check-third.py load`: `LOADED`, and `VERS 475703010000F300`.
4. `tools/check-third.py link pattern open`.
   A relay clicks between 200 mV/div and 500 mV/div, as in the step 1, and never by itself.
5. The test signal again: `tools/check-third.py signal1` and `signal2`.
6. The step 6 below.

It prints a `!` where the two designs differ by more than they should.

For the generator of a 2D42 or 2D72 see [generator-test.md](generator-test.md).

To try it, on a 2C with a copy of its UFM and of its configuration kept:

1. Take the probes off.
   Flash the image of `tools/build-dfu.sh --features fpga-diag`, with F1 held while the scope is turned on.
2. `tools/scpi.py --ufm before.bin`, and compare it with the copy.
3. `tools/scpi.py DIAG:FPGA:REFR 'DIAG:FPGA:LOAD?'`: `REFRESHED`, with a `VERS` that begins with `0200`.
   This tries the port and the way back, and erases nothing.
4. Turn the scope off and on, and see that it measures as before.
5. `tools/scpi.py DIAG:FPGA:LOAD 'DIAG:FPGA:LOAD?'`: `LOADED`, and `VERS 475703010000F300`.
6. Turn the scope off and on: `FPGA` is `V07` in the settings list again.
   `tools/scpi.py --ufm after.bin` has to be the same as before.

If a step fails, keep the line of `DIAG:FPGA:LOAD?` and turn the scope off and on.
If the scope does not start then, the JTAG port is the way in, [jtag.md](jtag.md).

### Programming an erased FPGA from the ARM

Whether the ARM can program the FPGA after its configuration flash was erased, for instance by an update cut short.
Not tried on a device; from FPGA-TN-02155-5.1 and from what the 2C72 gave above.

- The slave SPI port works on an erased device.
  Only JTAG, SSPI and I2C can program a blank or erased MachXO2 (section 5.3), and the SN pin, PB4 here, is a chip select when the feature row is in its HW default mode, and in user mode only if the design enables `SLAVE_SPI_PORT` (sections 5.14.2 and 6.4).
  **[C]** from the guide.
- The feature row of the 2C72 reads all zero (`e7` and `fb` above), as erased flash of the MachXO2 does: the UFM reads so when blank, as `src/ufm.rs` takes it.
  So it is in the HW default mode, in which the SSPI port stays on (table 5.4, "SSPI Port Persistence: Enabled");
  this is why PB4 answers while Hantek's design runs.
  **[G]** that all zero is the erased state of the feature row: the guide does not give its bits.
- An erase cannot turn the port off: an erased feature row is the HW default mode.
  Only writing the feature row (`e4`, `f8`) can, and nothing here sends it, nor does the stock update, whose erase is `0e 04`, the configuration flash only.
- Hantek's DFU bootloader runs on the ARM alone, so a firmware for the ARM can always be written to a device whose FPGA is erased.

Two ways, neither tried:

- Hantek's: their ARM firmware, then their updater with "Force update FPGA" and the file from their server, which is the 2C72's configuration (above).
  The stock firmware reads the UFM at the start and polls busy with no limit ("Reading the UFM" in `docs/calibration.md`):
  what an erased FPGA answers there is not known, and it may hang before its USB is up.
- A firmware of its own, made only for that and never part of this one, with the 34800 bytes in it.
  The sequence of the stock update (above) and table 9.3: `74 08 00 00` (or `c6 00 00`, offline), wait for busy;
  `0e 04 00 00`, wait for busy;
  `46 00 00 00`;
  2175 times `70 00 00 01` and 16 bytes, waiting for busy after each;
  read it back with `73` and compare;
  `5e 00 00 00` (program DONE);
  `79 00 00` (refresh).
  No `ce`, so that the flash can still be read.

Not known: what the PROGRAMN pin of the FPGA is wired to on this board (in the HW default mode it is on, and held low it turns the SSPI port off, section 5.14.1; the FPGA starts, so it is not held low).
The JTAG pins of the FPGA are on the pads P2 of the board, a way that does not need the ARM; not tried yet, see [jtag.md](jtag.md).
The erase is the one step that cannot be undone, and there is no device to spare for trying it.

## Delays

`0x0800c730` waits milliseconds and `0x0800c6fe` microseconds, with SysTick at HCLK/8, 9 MHz:
the reload is the argument times 9000 or times 9 (`0x0800c6e2` sets the factors from the clock).
**[C]** The counter has 24 bits: 1864 ms at most in one call.
Both wait busily.

| Where | ms | What it waits for | Mark |
| --- | --- | --- | --- |
| `0x0801e244`, `0x0801e2a4` | 50 | The relay coil of an input stage is energised (registers 00, 01) | C |
| `0x0801e268`, `0x0801e2c8` | 50 | After the coil bit is cleared again | C. The patch showed 1 and 1 ms to be enough on one device, and that the second wait cannot be 0 |
| `0x0800feac` | 50 | After `c8 07`, the clock divider, before registers 0f and 0e | C, G: clock settling |
| `0x080155f8` | 10 | After the generator bit of register 02, before the status is read (start-up) | C |
| `0x08017aba` | 50 | Self-calibration: after each new value of the offset DAC, before a capture is started | C, G: settling of the offset |
| `0x08017754`, `0x080177c2` | 50 | Self-calibration: after the channels, coupling and time base were changed | C |
| `0x08034a4c` | 40 | Auto set: after scale, position and trigger were set, before the capture is started | C |
| `0x08034a58` | 5 | Auto set: between two polls for the capture | C |
| `0x080344c2`, `0x08034ebc`, `0x08034b1c` | 50 | Auto set: after a change of the settings | C |
| `0x080344d2`, `0x08034ecc` | 30 | Auto set: before each of the four reads of the extremes, register 0c | C |
| `0x08013efc` to `0x08013f44` | 200 | Saving a waveform: up to 11 polls of the status 200 ms apart, and messages shown for 10 times 200 ms | C |
| `0x08015782`, `0x0801579e` | 50 | UFM: after the erase is done, and after the address is set, before pages are written | C |
| `0x0803317a` to `0x08033238` | 50 | Configuration flash of the FPGA from USB: after erase, refresh, address, and after the last refresh | C |

There is no wait after a register write as such, and none around PA4.
Waiting for the MachXO2 is always a loop on its status (`3c`), bit 12, busy, with a `ff` transfer of 8 bytes between two reads.

## The generator

Marks in this section are **C** and **G** without brackets.

All through the FPGA over SPI1, chip select PA4 low for each command (C).
Write = `a8, register, value(s)`.
No MCU DAC, PWM or pin shapes the signal.
The MCU side is: a 512-point table, a 32-bit frequency word, a 16-bit amplitude and a 16-bit offset.

### FPGA registers (C)

| Bytes sent | Meaning | Code | Shadow |
| --- | --- | --- | --- |
| `a8 02 v` | control byte shared with the scope; **bit 6 = generator output on** | `0x0801e2d4`, bit by `0x08019b54` | `0x2000cce1` |
| `a8 17 v` | one byte, called from scope code (`0x0801037c`, `0x080103d2`, `0x080103fa`, `0x0801efae`): not the generator's, listed because it sits next to it | `0x0801e53a` | `0x2000ccf2` |
| `a8 18 b0 b1 b2 b3` | frequency word, low byte first | `0x0801e5c2` | `0x2000ccf3..6` |
| `a8 1c lo hi` | amplitude | `0x0801e624` | `0x2000ccf7..8` |
| `a8 1e lo hi` | offset | `0x0801e664` | `0x2000ccf9..a` |
| `50 00` + 1024 bytes | wave table: 512 samples, 16 bit signed, **high byte first** | `0x0801e56e` | buffer `0x2000b2bc` |
| `a0 00`, one more byte out, one byte in | status; **bit 6 = the unit has a generator**, bit 1 = capture ready | `0x0801e6a4` | `0x2000ccfb` |

### Formulas (C)

- Frequency (`0x08019b7e`, Hz as integer): `word = freq * 42.94967296 / 2.5` = `freq * 2^32 / 250e6`.
  So the phase accumulator is 32 bits at 250 MHz, which is also the clock of the DAC (C from the configuration, see "The pins of the FPGA").
- Amplitude (`0x08019bd4`, volts as float): `code = amp * dds_cali_data / 2.5
  * 32767`, as 16 bits. `dds_cali_data` = `CaliParam + 0xa8`, default 1.0.
- Offset (`0x08019c36`): `code = 32767 + (-1.0) * f(dds_horiz_cali_data, offset) * dds_cali_data / 2.5 * 32767`, where `f` is `0x0801354c` on `CaliParam + 0xac` (default 0) and the offset:
  their sum, see below.
  Full scale of both is 2.5 V.
- `CaliParam + 0xa4` is `dds_cali_flag`; not 1 → defaults (`0x08019b32`).

Seen on a device, a 2C72 (no generator, status bit 6 clear), with the open firmware:
word 17179, amplitude code 13107 (1.0 V), offset code 32767 - 13107 (1.0 V), the square table below and bit 6 of register 02 give a square wave of 1 kHz on the output, which channel 1 at 500 mV/div reads as 129 to 226 with its zero at about 132:
0 V to about 2 V.
So the amplitude is the peak, not peak-to-peak, a positive offset takes the code down from 32767, and the output works without PC0 driven.
With the trigger level at 180 the status has bit 0 set, and 25 captures a second come at 1 ms/div.

Seen on the same device: the frequency word alone sets the frequency, to what the formula says:
100 kHz and 10 MHz were measured with the scope itself, see the sample rate above.
The stock sequence was used for the change, the three registers, the table, then register 02.
The output is 0 V to 2 V at 100 kHz as at 1 kHz.
At 10 MHz the square wave is some 0.45 V peak-to-peak around 1 V, 164 to 187 at 500 mV/div: the output stage does not pass it.
**[G]** Its bandwidth is a few MHz.
At 1 MHz it is still 0 V to 2 V, and its edges are slopes that are seen as such from 500 ns/div down: the square wave looks like a trapezoid there.

### The table (`0x08019ca6`) (C)

512 samples of ±32767, written negated (the output stage inverts), by wave type (`settings + 6`):

| Type | Shape |
| --- | --- |
| 0 square | +32767 while `i <= duty * 512`, else -32767 (`0xffff8001`) |
| 1 ramp | rises over `duty * 512` samples, falls over the rest, linear |
| 2 sine | `sin(i / 512 * 2π) * 32767` |
| 3 trapezoid | rise, high, fall and low parts from three duties |
| 4..7 arbitrary 1..4 | 1024 bytes read from flash, sent as they are |

After any change the table is sent again and the output bit rewritten.
Nothing in this path waits: no delays.

The shapes, from the code of `0x08019ca6`, computed in doubles and cut off to whole numbers.
`n` is a part of the period in samples, the setting times 512 as a float, cut off to 16 bits:

- Square: `i <= duty * 512` is compared as floats, nothing cut off.
- Ramp: with `n` of `settings + 0x18` and `m` of one less that setting, `(i * 2 / (n - 1) - 1) * 32767` while `i < n`, then `(1 - (i - n) * 2 / m) * 32767`.
  So the rise ends at +32767 and the fall begins there again.
- Sine: `sin(i * 1.0 / 512 * 6.2831853) * 32767`.
- Trapezoid: `r`, `h` and `f` of `+0x20`, `+0x24` and `+0x28`;
  the rise as that of the ramp with `r`, +32767 while `i < r + h`, `(1 - (i - r - h) * 2 / (f - 1)) * 32767` while `i < r + h + f`, -32767 after.
  `+0x2c`, the low part, is computed and not used.

With `n` or `f` of 1 the code divides by zero; what comes of it was not looked at.

### What the keys change, and what is written for it (C)

`0x0801b540` is `Up` and `Right`, `0x0801b94c` `Down` and `Left`, by the item that is selected (`0x2000cd18`, 1 to 8):

| Item | Step | Limits | Written |
| --- | --- | --- | --- |
| 1 frequency | 1 below 101 Hz; above it the byte `0x2000203b`, which grows while the key is held, times 1 to 1 kHz, 10 to 100 kHz, 100 to 1 MHz, 10000 above | 1 Hz; 10 MHz square, 1 MHz ramp, 25 MHz sine and arbitrary, 5 MHz trapezoid | `18` |
| 2 amplitude | 0.1 V | 0 V; amplitude and the offset either way of 0 together 2.5 V | `1c` |
| 3 offset | 0.1 V | as the amplitude | `1e` |
| 4 duty of the ramp (`+0x18`), 5 of the square (`+0x1c`) | 0.01 | 0 to 1 | the table, register `02` |
| 6, 7, 8 rise, high, fall of the trapezoid | 0.01, and the low part the other way | the three together 1 | the table, register `02` |

`F1`, the next wave type (`0x0801c0a0` on): the frequency is taken down to the limit of the new type, then `18`, the table and register `02`.

`Run/Stop` (`0x0801c5c0`): output on writes the amplitude, `1c`, then register `02` with bit 6;
output off writes an amplitude of 0, then register `02` without the bit.
PE5 and PE3 follow.

At start (`0x080155ce`) the order is `1c`, `1e`, `18`, the table, register `02`;
when the generator is entered (`0x080367fc`) `1e`, `18`, the table, register `02`.

The offset: `0x0801354c` is the addition of two floats, so the code is `32767 - (offset + dds_horiz_cali_data) * dds_cali_data / 2.5 * 32767`.

The open firmware does the same (`src/awg.rs`, `Fpga::change_generator` in `src/fpga.rs`), with whole numbers: mV, Hz and percent.
Its tables were compared on a computer with the arithmetic above: a sample in a few hundred differs, by one.
It writes an amplitude of 0 whenever the output is off, at start too, and it has one step of the frequency that is chosen and not one that grows.
Seen on a 2D42 (2026-12-18), the output on channel 1: with the output off 0.07 V and 0.08 V peak to peak of noise, also with an offset of 1 V set;
with the output on again the sine came back with that offset, a mean of 1.06 V.

Seen on a device, a 2C72, taken for one with a generator (`SYST:AWG:FORC ON`), its output on channel 1:
the frequency is what is set (500 Hz, 1 kHz, 2999.7 Hz for 3 kHz).
The output is 0 V to 2 V whatever the amplitude and the offset registers hold, 0 in the amplitude too, and it is there with bit 6 of register `02` clear.
It is high where the table, as the firmware has it before it is negated, is above zero:
a square wave with a duty cycle of 70 % and of 10 % is high for 70 % and 10 % of the period, a sine and a ramp for half of it whatever the symmetry, a trapezoid of 10 %, 30 % and 40 % for 54 %;
a duty cycle of 0 % and of 100 % is a flat line.
So the FPGA of a C model puts out the sign of the table and has none of the rest.

### Settings (RAM `0x2000c934`, 0x30 bytes, saved with the settings) (C)

| Offset | Type | What | Default (`0x08019aec`) |
| --- | --- | --- | --- |
| 0 | u16 | output on | 0 |
| 2 | u16 | ? | 1 |
| 4 | u16 | ? | 0 |
| 6 | i16 | wave type 0..7 | 0 |
| 8 | u16 | ? | 7 |
| 0xa | u16 | ? | 0 |
| 0xc | u32 | frequency, Hz | 1000 |
| 0x10 | f32 | amplitude, V | 2.0 |
| 0x14 | f32 | offset, V | 0 |
| 0x18 | f32 | duty (ramp?) | 0.5 |
| 0x1c | f32 | square duty | 0.5 |
| 0x20, 0x24, 0x28, 0x2c | f32 | trapezoid parts | 0.2, 0.4, 0.2, 0.2 |

(These are the 48 bytes behind the USB reply buffer that a bad capture read overwrites, see [the README of hanteker](https://github.com/anarsoul/hanteker).)

### Arbitrary waveforms (C)

Four slots of one flash page: `0x0805a000`, `0x0805a800`, `0x0805b000`, `0x0805b800`, 1024 bytes each, the table as it goes to the FPGA.
Saved by `0x0801c9a4(slot 1..4, length)`, loaded to `0x2000b2bc` by `0x0801c9f4`.
On a 2D42 all four held a wave from the factory: decoded as 512 samples of 16 bits, the high byte first and negated, they are the shapes the stock firmware put out for `Arb1` to `Arb4` (seen on a device).

The stock application `2021090901` has no shapes of its own for them (C, not tried on a device):
`0x0801c9f4` copies the 1024 bytes of a slot to `0x2000b2bc` without a check, its one caller (`0x08019f24`, wave types 4 to 7) sends them to the FPGA, and the four calls of the writer `0x0801c9a4` are all in the handler of the data from USB.
So a blank slot puts out a steady level, 512 samples of `0xffff`, and the shapes were loaded over USB at the factory.

The slots of `2D72_dump.bin`, as samples from -32767 to 32767 at `i` of 512: eight steps up of 64 samples, `-32767 + 9362 * (i / 64)`;
the same with the other sign;
`32767 * exp(-3 * i / 512) * sin(2 * pi * 10 * i / 512 - 45°)`;
eight pulses of 16 samples every 32 from sample 128, at 0.32, 0.60, 0.847, 1, 1, 0.847, 0.60 and 0.32 of the span, the least between them and elsewhere.
The 2D42 of `HISTORY.md` does not hold these tables (seen on a device, from its backup of 2026-12-07):
in each slot its own wave starts 220 to 280 samples in, negated, after a part of another one.
The stock firmware put out these mixed shapes for `Arb1` to `Arb4` (seen on a device, 2026-12-07), and this firmware's built-in shapes differ from them.
The open firmware makes these four by formula, as `Arb 1` to `Arb 4` (`awg::slot_sample`), the third within 1 count of the dump and the others exactly, and does not read the slots:
its image may cover them.
A table saved in a slot of its own (`SOUR:ARB:SAVE`, "This firmware" in [storage.md](storage.md)) takes the place of the shape.

### Has it a generator (`0x0801558c`, result in `0x2000cd13`) (C)

1. Two bytes read at start from MCU flash `0x0805d800` to `0x2000cc86` (`0x0801556c`; written by `0x08015540`, from a USB command at `0x08033b2c`).
   If byte 0 is 1 and byte 1 is 0: **no generator, whatever the hardware**.
2. Otherwise: output off, 10 ms, read the FPGA status; bit 6 set = generator.

Without one the settings are forced to square, 1 kHz, 1.0 V, offset 1.0 (as the code has it), duty 0.5, and a start in generator mode becomes scope mode (`0x080366f8`).
This is the square the C models put out.

Model string (`0x08015aac`): `Hantek` + `2D` or `2C` by that flag + `72`, `42` or `XX` by the two characters after the first `-` of the serial number being `70`, `40` or neither.

No output relay is driven by the MCU: output on/off is the FPGA bit only (C that no GPIO changes; the LED pair PE5/PE3 follows it).

## Variables of the stock firmware named above

| Address | What |
| --- | --- |
| `0x2000c788` | Channel settings, 74 bytes each: +6 on, +12 on (of the capture held), +24 coupling, +42 bandwidth limit, +60 position, +66 scale index |
| `0x2000c990` | Trigger: +0 source, +6 edge (0 rising, 1 falling, 2 both), +12 sweep (0 auto, 1 normal, 2 single), +18 level, +24, +30 |
| `0x2000ca4c` | Time base: +0 mode, +6 index, +12 depth index, +18 horizontal position |
| `0x2000cb8c` | State: +1 normal/scan/roll, +2 running, +4.. settings of the capture held |
| `0x2000ccdf` to `0x2000ccfa` | Last values written to the FPGA registers |
| `0x2000ccfb` to `0x2000ccff` | Status, register 01, register 03 as read |
| `0x20002044` | Samples, channel 2 at +`0x1800` |
| `0x20005044` | Samples for USB |

## Not found, or not looked at

- The display path, `0x08010638` to `0x0801115e`.
- What is wired to each pin of the FPGA on the board: the pins and their signals are known, the parts behind them are guessed.
- The generator beyond its registers: frequency word is `freq * 2^32 / 250e6` (`0x08019b7e`), amplitude `amp * dds_cali_data / 2.5 * 32767` (`0x08019bd4`), offset from `-(offset + dds_horiz_cali_data) * dds_cali_data / 2.5 * 32767` (`0x08019c36`).
