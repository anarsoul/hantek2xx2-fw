# The multimeter

Marks: **C** certain, read from the code. **G** guessed from how the code
uses it. Addresses are of the stock application `2021090901`. Nothing here
was tried on a device unless it says so.

The CS7721 is a self-contained meter chip of the FS9721-LP3 kind. The MCU does
not measure anything: it sets the chip's function pins and "presses" its keys
through shift registers, switches the input path, and reads the LCD segments
the chip sends over its serial output.

## Serial data, CS7721 to MCU (C)

- USART2, RX only, PA3 floating input, 2400 baud 8N1 (`0x0802a498`,
  baud at `0x0802a4e8`). RXNE interrupt, IRQ 38, preempt 1 sub 3.
- ISR `0x0802a2b4`: byte to `0x2000caa4[idx]`, idx at `0x2000cd00`; if byte 0
  has bit 4 clear the index goes back to 0 (first byte is `0x1X`); after 14
  bytes `0x2000cd01 = 1` (frame ready).
- Nothing is ever sent to the chip over the UART: USART2 TX is not set up.
- Frame: 14 bytes, high nibble = number of the byte 1..14, low nibble = LCD
  segments, the FS9721-LP3 layout (C that the decoder matches it):
  - byte 1: bit 3 AC, bit 2 DC, bit 1 AUTO, bit 0 RS232.
  - bytes 2..9: four digits, two bytes each. The firmware forms
    `(first & 7) | (second << 4)` and knows `0xd7`=0 `0x50`=1 `0xb5`=2 `0xf1`=3
    `0x72`=4 `0xe3`=5 `0xe7`=6 `0x51`=7 `0xf7`=8 `0xf3`=9 `0x86`=L, 0 = blank
    (`0x0802815c`). Bit 3 of the first byte of a digit is the minus sign
    (digit 1) or the decimal point before the digit (digits 2..4).
  - byte 10: µ, n, k, diode. Byte 11: m, %, M, beep. Byte 12: F, Ω, REL, HOLD.
    Byte 13: A, V, Hz, low battery. (bits 3..0; C for `[0xc]` bit 3 = A and
    `[0xa]` bit 3 = m, which the code tests; the rest is the FS9721 layout, G.)
- `0x0802692c` draws the reading segment by segment from these bits
  (`0x08026548(segment, colour)`), so the screen shows what the chip's own LCD
  would. A frame with an unknown digit pattern prints `someting error!!!` and
  the mode is applied again (`0x08027106`).
- The chip sends about 3 frames a second by itself (datasheet: 3 conversions).
- `0x080270d8`, from the main loop: when a frame is ready and the mode is
  settled (`0x2000cd02 == 1`) it copies/prints the frame and decodes it.

## Current ranges are rescaled by the MCU (C)

When the frame shows unit A (byte 13 bit 3), `0x08027680` turns the digits into
a number and `0x08027a2c(0 = A, 1 = mA)` multiplies it by a factor and writes
new digits back into the frame (from `0x2000cacc`):

- A: `A_Cal_Factor`, `CaliParam + 0xb4` (flag at `+0xb0`), RAM `0x2000c698`.
- mA: `DCMA_Cal_Factor` `CaliParam1 + 4` (flag `+0`), `ACMA_Cal_Factor`
  `CaliParam1 + 0xc` (flag `+8`), RAM `0x2000cb9c`.
- At start (`0x08036626`) a factor whose flag is not 1 or that is outside
  0.8..1.2 becomes 1.0. `0x080137ee` sets the default of the A factor.
- A calibration procedure for it exists (`This is Calibration mode for DC
  A.Please follow`, `0x08026354`). Not read further.

Voltage, resistance, capacitance are the chip's own, uncorrected.

## Mode selection: two 74HC595-like shift registers, bit-banged (C)

Common data and clock, two latches. 8 bits, MSB first; per bit: data, clock
low, 100 µs, clock high, 100 µs; then latch low, 200 µs, high, 200 µs, low.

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

Register B: bits 1..3, bits 4..5 and bits 6..7 are three groups that always
move together: the input path (G: relays or analog switches; the two-step
writes 50..100 ms apart look like latching relays or a make-before-break
order).

Functions and what they write (C). "A4321" is bits 4..1 of register A.

| Function | Code | A4321 | Register B | Delays | After |
| --- | --- | --- | --- | --- | --- |
| DC V | `0x0802a9b4` | 1010 | `&~0x30 \|0x0e \|0xc0`, then `&~0x30 &~0x0e \|0xc0` | 50, 50, 50 ms | |
| AC V | `0x0802aa42` | 1001 | as DC V | 50, 100, 50 ms | |
| DC mV | `0x0802a926` | 1011 | `&~0x30 \|0x0e \|0xc0`, then `\|0x30 \|0x0e &~0xc0` | 50, 100, 50 ms | |
| Ω / continuity / diode | `0x0802a83c(6/7/8)` | 0111, then 1101 | `\|0x30 &~0x0e &~0xc0`, then `\|0x30 \|0x0e &~0xc0` | 300, 100, 50, 50 ms | SELECT: none for 6 (Ω), twice 100 ms apart for 7 (continuity), once for 8 (diode) |
| Capacitance | `0x0802a7a2` | 0111 | as Ω | 100, 100, 100 ms | |
| A | `0x0802a66c(1 = DC, 2 = AC)` | 1000 | untouched | 50 + 700 ms | SELECT if the last frame shows the other of AC/DC |
| mA | `0x0802a70c(3 = DC, 4 = AC)` | 1110 | untouched | 50 + 700 ms | the same |

So V modes end with B bits 4,5 = 0, 1..3 = 0, 6,7 = 1; mV/Ω/cap/diode end
with 4,5 = 1, 1..3 = 1, 6,7 = 0. Each function clears `0x2000cd02` at its
start and sets it at its end, and drops the frame in progress.

The UI's mode index (`0x2000ccba`, dispatcher `0x08027106`): 0 DC V, 1 Ω,
2 continuity, 3 DC A, 4 DC mA, 5 DC mV, 6 AC V, 7 AC A, 8 AC mA, 9 diode,
10 capacitance. USB multimeter settings (`0x0803170c`) are in the order of
`DmmMode` of the library: AC A, DC A, AC mA, DC mA, DC mV, DC V, AC V,
capacitance, resistance, continuity, diode.

There is no range command: the chip autoranges. No range relay is driven
other than by the function.

## Entering the multimeter (C)

`0x08036780`, also `0x08032f84` (USB) and `0x08036c42` (key):
TIM1 channel 3 to 50 % (`0x0802a53c`, CCR3 = 300 of 651), 300 ms, pulse of
A bit 7, 300 ms (50 and 50 ms from USB), then DC V.
`0x0802a590` (CCR3 = 651, output constant) is called once at start.

TIM1_CH3N is PB15: a 110.6 kHz square wave that runs only while the
multimeter is on (C). What it feeds is not in the code (G: a charge pump or
the supply/clock of the multimeter section).

Start-up init `0x0802a530`: pins of the shift registers (`0x0802a3f8`, all
four low), then USART2 (`0x0802a498`).

## Beeper

The MCU's buzzer (TIM8, see [power.md](power.md)) is used for key clicks only: its two functions have one
caller each, in the key scan (C). The continuity tone must be the CS7721's own
buzzer output (G; datasheet: 2.7 kHz driver).
