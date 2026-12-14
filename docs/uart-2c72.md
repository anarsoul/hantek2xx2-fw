# The debug output of a 2C72

[uart-2c72.log](uart-2c72.log) is what one 2C72 printed on its debug port,
PA9 at 115200 baud, from power-up on, while it was told over USB to change
its settings. The firmware is the application `2021090901` with the patch
of `firmware/`; the unit was powered from USB and had no battery in it.

The file is the output made readable, not the bytes themselves:

- A frame of the multimeter chip, 14 bytes that are no text, is a line
  `[dmm 17 27 ...]`, with `xN` behind it when the same frame came N times
  in a row. See [dmm.md](dmm.md) for what the bytes mean.
- Other bytes that are no text are `\xNN`.
- The serial number of the unit is replaced by `X`, all but its end.
- Lines that begin with `#` were put in: the command of `hanteker_cli`
  sent at that point.

## What is in it

| Lines | What was done | What the firmware printed |
| --- | --- | --- |
| 1, 2 | Power on | The bootloader: `bootloader start` and a line of `+`. The two bytes before it are the line settling |
| 3 to 5 | | `LCD_ID=0`: the LCD does not answer as an ILI9341, see [display.md](display.md). `j_id = 1`: processor of kind 3, see [clones.md](clones.md) |
| 6 to 169 | | The calibration as read from the FPGA: 768 bytes, the 120 offset values, the 40 gains, then the factors of the generator and of the multimeter's current ranges. See [calibration.md](calibration.md) |
| 170 on | | The start of the scope: `sweep`, `pre`/`bak`, the test signal (`freq`, `value`), the battery input, and the multimeter mode the unit was left in, with its frames |
| from `# hanteker_cli device -m scope` | Function scope, 100 ms/div, 500 ns/div, the generator (refused), multimeter | `trigger = 1592` in scan mode; `error data` and `bad end address`, see [quirks.md](quirks.md) |
| after `# hanteker_cli device -m dmm` | Through the GUI: see below | |

What was done through the GUI, in this order, each step 0.7 to 3.5 s
after the one before:

1. Function scope. One channel. For each of 200 ns, 500 ns, 1 us, 2 us,
   5 us, 100 us, 10 ms and 100 ms/div: horizontal position -4, 0 and 4
   divisions. The firmware prints `value = ` 50, 150, 250, the position as
   USB has it, and the `pre` and `bak` it writes to the FPGA.
2. Channel 2 on; 500 ns, 1 us and 100 us/div with the same three
   positions; channel 2 off, 100 us/div, position 0.
3. Trigger level 1 division: nothing printed. Edge falling: `sweep = 9`.
   Sweep normal, then single: nothing printed. Sweep auto and edge rising:
   `sweep = 1`. So what is printed as `sweep` is register 02 of the FPGA,
   with the edge in it, see [fpga.md](fpga.md).
4. Channel 1 to 1 V/div, to DC: nothing printed. Position 2 divisions:
   `usb ch1 Position = 50`.
5. Test signal 2 kHz, 30 %: `freq = 2000`, `value = 34359`; back to 1 kHz,
   50 %: `value = 17179`. The value is `freq * 2^32 / 250e6`, cut off.
6. Auto set: the lines `max1`, `min1`, `max2`, `min2`, what the FPGA
   measured at each step, with nothing connected to the inputs.
7. The scope settings put back as they were.
8. The multimeter modes: DC V, AC V, DC mV, resistance, continuity, diode,
   capacitance, DC A, AC A, DC mA, AC mA, DC V. Each prints its name, some
   in pinyin (`DIAN ZU`, `TONG DUAN`, `ER JI GUAN`, `DIAN RONG`), and the
   function of the firmware that sets it. In the current modes the
   firmware prints every frame byte by byte, the digits it read from it
   and the value before and after the calibration factor: in A, `data =
   0.077000` becomes `0.084595`, times the `A_Cal_Factor` of this unit,
   1.098633. The leads were open: the readings are noise.

`error data` and `bad end address` come up now and then all through the
scope part: a read of the FPGA that was not answered.
