# The multimeter

Marks: **C** certain, read from the code.
**G** guessed from how the code uses it.
Addresses are of the stock application `2021090901`.
Nothing here was tried on a device unless it says so.

The CS7721 is a self-contained meter chip of the FS9721-LP3 kind.
The MCU does not measure anything: it sets the chip's function pins and "presses" its keys through shift registers, switches the input path, and reads the LCD segments the chip sends over its serial output.

## What the datasheets say

The datasheet of the CS7721 (`CS7721 Datasheet - EN.pdf`) is two pages:
4000 counts, three conversions a second, a supply of 2.4 to 3.6 V, a 4 MHz crystal, a buzzer driver of about 2.7 kHz, a serial output.
It has no pins and no protocol.
The CS7721 is said to be pin compatible with the FS9721_LP3 of Fortune Semiconductor, whose datasheet (Rev.
2.1) has both, and what the stock firmware does fits it:

- The function code is the pins MEA4 to MEA1, open for 1: `1010` DC V, `1001` AC V, `1011` DC mV, `1000` A, `1110` mA, `1100` uA, `0111` capacitance, `1101` resistance, diode and continuity, which the SELECT key goes through in this order, `0101` frequency and duty cycle.
  These are bits 4 to 1 of register A below as the stock firmware writes them.
  In the current functions SELECT changes between DC and AC.
- The input path is chosen by jumpers in the circuit of the datasheet (its table 10.1 and diagrams 6 and 7):
  J4 for DC V and AC V, J3 for DC mV, J3 and J5 for resistance, diode, continuity and capacitance, J2 for the currents.
  J3 connects the V/Ohm socket to the node that J2 brings the current signal to, so it has to be open for a current, as it is for DC V.
  Whether register B below drives switches in the place of these jumpers is a guess (G): the board was not traced.
- The keys are SELECT, RANGE (manual range: a press goes a range up, 2 s go back to auto; not for frequency and capacitance), REL, HOLD, Hz/DUTY and RESET, and an input ENTX that turns the serial output on while it is held.
  Of these the stock firmware drives SELECT and one more, bit 7 of register A (G: RESET).
  Bits 0 and 5 of register A may be two more of them (G); they were not tried.
- The frame is the LCD table, as below.
  Byte 14 is a symbol the maker of the meter chooses; it is `8` in every frame seen.
- The chip beeps by itself at a key, and in continuity below 50 ohm.
  It turns itself off after 30 minutes, but not while the serial output is on.
- In AC V the RANGE key is the way to AC mV, which the stock firmware does not have.

## Serial data, CS7721 to MCU (C)

- USART2, RX only, PA3 floating input, 2400 baud 8N1 (`0x0802a498`, baud at `0x0802a4e8`).
  RXNE interrupt, IRQ 38, preempt 1 sub 3.
- ISR `0x0802a2b4`: byte to `0x2000caa4[idx]`, idx at `0x2000cd00`;
  if byte 0 has bit 4 clear the index goes back to 0 (first byte is `0x1X`);
  after 14 bytes `0x2000cd01 = 1` (frame ready).
- Nothing is ever sent to the chip over the UART: USART2 TX is not set up.
- Frame: 14 bytes, high nibble = number of the byte 1..14, low nibble = LCD segments, the FS9721-LP3 layout (C that the decoder matches it):
  - byte 1: bit 3 AC, bit 2 DC, bit 1 AUTO, bit 0 RS232.
  - bytes 2..9: four digits, two bytes each.
    The firmware forms `(first & 7) | (second << 4)` and knows `0xd7`=0 `0x50`=1 `0xb5`=2 `0xf1`=3 `0x72`=4 `0xe3`=5 `0xe7`=6 `0x51`=7 `0xf7`=8 `0xf3`=9 `0x86`=L, 0 = blank (`0x0802815c`).
    Bit 3 of the first byte of a digit is the minus sign (digit 1) or the decimal point before the digit (digits 2..4).
  - byte 10: µ, n, k, diode.
    Byte 11: m, %, M, beep.
    Byte 12: F, Ω, REL, HOLD.
    Byte 13: A, V, Hz, low battery.
    (bits 3..0; C for `[0xc]` bit 3 = A and `[0xa]` bit 3 = m, which the code tests; the rest is the FS9721 layout, G.)
- `0x0802692c` draws the reading segment by segment from these bits (`0x08026548(segment, colour)`), so the screen shows what the chip's own LCD would.
  A frame with an unknown digit pattern prints `someting error!!!` and the mode is applied again (`0x08027106`).
- The chip sends about 3 frames a second by itself (datasheet: 3 conversions).
- `0x080270d8`, from the main loop: when a frame is ready and the mode is settled (`0x2000cd02 == 1`) it copies/prints the frame and decodes it.

## Current ranges are rescaled by the MCU (C)

When the frame shows unit A (byte 13 bit 3), `0x08027680` turns the digits into a number and `0x08027a2c(0 = A, 1 = mA)` multiplies it by a factor and writes new digits back into the frame (from `0x2000cacc`):

- A: `A_Cal_Factor`, `CaliParam + 0xb4` (flag at `+0xb0`), RAM `0x2000c698`.
- mA: `DCMA_Cal_Factor` `CaliParam1 + 4` (flag `+0`), `ACMA_Cal_Factor` `CaliParam1 + 0xc` (flag `+8`), RAM `0x2000cb9c`.
- At start (`0x08036626`) a factor whose flag is not 1 or that is outside 0.8..1.2 becomes 1.0.
  `0x080137ee` sets the default of the A factor.
- A calibration procedure for it exists (`This is Calibration mode for DC A.Please follow`, `0x08026354`).
  Not read further.

Voltage, resistance, capacitance are the chip's own, uncorrected.

## Mode selection: two 74HC595-like shift registers, bit-banged (C)

Common data and clock, two latches.
8 bits, MSB first; per bit: data, clock low, 100 µs, clock high, 100 µs; then latch low, 200 µs, high, 200 µs, low.

| Pin | Use |
| --- | --- |
| PE0 | serial data |
| PC4 | shift clock |
| PE6 | latch of register A (`0x0802a308`), shadow `0x20002019`, starts `0xff` |
| PB0 | latch of register B (`0x0802a380`), shadow `0x2000201a`, starts `0xff` |

Register A (G for what the outputs go to, C for the bits and timing):

| Bit | Use |
| --- | --- |
| 1..4 | function code to the CS7721 (its rotary switch inputs) |
| 6 | the chip's SELECT key, active low: `0x0802a5e4` = high 50 ms, low 100 ms, high 50 ms |
| 7 | another key or reset, active low: `0x0802a628` = high 50 ms, low 50 ms, high 50 ms; pulsed once each time the multimeter is entered (G: reset, or the key that turns the serial output on) |
| 0, 5 | never changed |

Register B: bits 1..3, bits 4..5 and bits 6..7 are three groups that always move together:
the input path (G: relays or analog switches; the two-step writes 50..100 ms apart look like latching relays or a make-before-break order).

Functions and what they write (C).
"A4321" is bits 4..1 of register A.
The order is: the code, a wait, the first write of register B, a wait, the second, a wait;
for resistance, continuity and diode the second code and a wait after that, then SELECT.
The A and mA functions wait for 750 ms and then look at byte 1 of the last frame for AC or DC.

| Function | Code | A4321 | Register B | Delays | After |
| --- | --- | --- | --- | --- | --- |
| DC V | `0x0802a9b4` | 1010 | `&~0x30 \|0x0e \|0xc0`, then `&~0x30 &~0x0e \|0xc0` | 50, 50, 50 ms | |
| AC V | `0x0802aa42` | 1001 | as DC V | 50, 100, 50 ms | |
| DC mV | `0x0802a926` | 1011 | `&~0x30 \|0x0e \|0xc0`, then `\|0x30 \|0x0e &~0xc0` | 50, 100, 50 ms | |
| Ω / continuity / diode | `0x0802a83c(6/7/8)` | 0111, then 1101 | `\|0x30 &~0x0e &~0xc0`, then `\|0x30 \|0x0e &~0xc0` | 300, 100, 50, 50 ms | SELECT: none for 6 (Ω), twice 100 ms apart for 7 (continuity), once for 8 (diode) |
| Capacitance | `0x0802a7a2` | 0111 | as Ω | 100, 100, 100 ms | |
| A | `0x0802a66c(1 = DC, 2 = AC)` | 1000 | untouched | 50 + 700 ms | SELECT if the last frame shows the other of AC/DC |
| mA | `0x0802a70c(3 = DC, 4 = AC)` | 1110 | untouched | 50 + 700 ms | the same |

So V modes end with B bits 4,5 = 0, 1..3 = 0, 6,7 = 1; mV/Ω/cap/diode end with 4,5 = 1, 1..3 = 1, 6,7 = 0.
Each function clears `0x2000cd02` at its start and sets it at its end, and drops the frame in progress.

The UI's mode index (`0x2000ccba`, dispatcher `0x08027106`): 0 DC V, 1 Ω, 2 continuity, 3 DC A, 4 DC mA, 5 DC mV, 6 AC V, 7 AC A, 8 AC mA, 9 diode, 10 capacitance.
USB multimeter settings (`0x0803170c`) are in the order of `DmmMode` of the library:
AC A, DC A, AC mA, DC mA, DC mV, DC V, AC V, capacitance, resistance, continuity, diode.

There is no range command: the chip autoranges.
No range relay is driven other than by the function.

## Entering the multimeter (C)

`0x08036780`, also `0x08032f84` (USB) and `0x08036c42` (key): TIM1 channel 3 to 50 % (`0x0802a53c`, CCR3 = 300 of 651), 300 ms, pulse of A bit 7, 300 ms (50 and 50 ms from USB), then DC V (`0x0802a9b4`), then the function of the UI.
All of this only while the flag `0x2000cd11` is 0.
It is set to 1 at the end, and nothing was found that clears it, so DC V is set once after power-on, on the first entry.
Until then neither register is written: at start only their pins are set low.
On a later entry, and from one function to another, A and mA keep the input path of the function before.
`0x0802a590` (CCR3 = 651, output constant) is called once at start.

TIM1_CH3N is PB15: a 110.6 kHz square wave that runs only while the multimeter is on (C).
What it feeds is not in the code (G: the switch of the transformer of the isolated supply of the multimeter, the dark block beside `COMM_GND` and the relay `RL7` on the board).
While the wave is off the pin is low (C): PWM mode 2 with a compare value above the period keeps OC3REF low, and with CC3E = 0, CC3NE = 1 and CC3NP = 0 the output CH3N is OC3REF, not its inverse.
With the wave on, the pin is high for 351 of 651 counts.
**Do not hold PB15 high**: if it drives that switch, a direct current flows through the winding.
This firmware did so until 2026-12-29, in PWM mode 1, and that block became hot within seconds; with the pin low it stays cold (seen on a device).

Start-up init `0x0802a530`: pins of the shift registers (`0x0802a3f8`, all four low), then USART2 (`0x0802a498`).

## Beeper

The MCU's buzzer (TIM8, see [power.md](power.md)) is used for key clicks only: its two functions have one caller each, in the key scan (C).
The continuity tone must be the CS7721's own buzzer output (G; datasheet: 2.7 kHz driver).

## This firmware

`src/dmm.rs` does the above: the same writes in the same order with the same waits, the pulse of bit 7 and the wave on PB15 when the multimeter is entered.
Other than the stock firmware it

- sets DC V before A and mA on every entry, not on the first one only, and not before the other functions, which set the input path themselves;
- takes a byte into a frame only if its high nibble is the number it has there;
- waits for a frame that came after a current function was set before it decides on SELECT;
- starts the chip anew, pulse and function, when no frame came for 2 s, three times at the most;
- holds PB15 low while the multimeter is off (PWM mode 2 and a compare value of the whole period, as in the stock firmware).

The scope is stopped while the multimeter is on.
The frames are printed on the console as `[dmm ..]` with what they show.

A reading with the unit A is multiplied by the factor of its range, as above:
`A_Cal_Factor` without a prefix, `DCMA_Cal_Factor` or `ACMA_Cal_Factor` with `m`, each 1 if its flag is not 1 or it is not within 0.8 to 1.2.
The hold, the relative mode and the minimum and maximum are done by the processor;
the HOLD and REL keys of the chip are not used, and whether they are connected is not known.

Seen on a device (a 2C72, processor of kind 3), with nothing at the inputs:
frames come at once after the multimeter is entered, and every one of the eleven functions comes up with its unit and its flags, as the frames of the stock firmware in [uart-2c72.log](uart-2c72.log) have them:
`0.000 V DC AUTO`, `V AC AUTO`, `mV DC` without `AUTO`, `OL Ohm AUTO`, `OL Ohm` with the continuity flag, `OL V` with the diode flag, `0.000 nF AUTO`, `A` and `mA` as DC, and as AC after the one press of SELECT.
No byte was out of step.
The scope ran again after the multimeter was left.
With the screen (`src/ui/meter.rs`) and the keys a voltage, a resistance, continuity, a capacitance and the drop of a p-n junction in the diode test were measured and found right;
the values were not written down.
A current of 0.25 mA at the `mA` input was read right (2026-12-24, a 2C72), with the input path of DC V and with that of resistance, see "The input path of DC V" in [HISTORY.md](../HISTORY.md).
Not seen yet: a current at the `A` input or an AC current, whether the pulse of bit 7 is needed.
