# The LCD and how the stock firmware draws

Read from the stock application `2021090901` by disassembly, and by running
it in an emulator with a model of the LCD, the 1 kHz tick and the key
matrix. Nothing here was tried on a device unless it says so.

Seen on a device (a 2xx2 with a processor of kind 3) with this firmware,
which does what is written below under Wiring and bus, Controller and
init, and Backlight, with sequence B:

- The panel answers `04` (read display ID) with `85 85 52`, after one
  byte that is the command itself: an **ST7789V**. To `d3` it answers `00
  00 00`, so the stock firmware prints `LCD_ID=0` and takes sequence B.
- The picture comes up, 320 by 240 with nothing cut off or shifted: a
  line of one pixel along each of the four edges is there.
- The coordinates are as under Orientation and coordinates: x = 0 is the
  left and y = 0 the **bottom**, x goes to `2B` and y to `2A`.
- The colours are RGB565 as written, red `0xf800` and blue `0x001f`, with
  MADCTL `0xC0`.
- PA8 is the backlight: 600 of 651 at 110.6 kHz lights it, without
  flicker. PWM mode 1 with an active-high output was used, which gives
  the same level on the pin as the stock firmware's mode 2 with an
  active-low one.
- Filling the screen by writes of the processor, without DMA, works at
  the FSMC timing of the stock firmware.

- The memory of the panel can be read: `2E`, one word that means nothing,
  then for a pixel a word with red in bits 15 to 11 and green in bits 7
  to 2 and a word with blue in bits 15 to 11, each pixel asked for by
  itself. Done with address set-up 15 and data 40 periods of HCLK
  (`BTR1 = 0x1000280f`); the timing of the stock firmware was not tried
  for it. What comes back is what was written, to the bit.
- A redraw of the area of the traces, 320 by 200, composed in RAM in
  strips of 20 columns and written by the processor, takes 18 ms.

Sequence A and a panel that answers `0x9341` were not seen.

Marks: **[C]** certain, read from the code or seen in the emulation.
**[G]** guessed. Addresses are of the stock application; those that start
with `0x2000` are its variables.

## Wiring and bus

- **[C]** 16-bit 8080 bus on FSMC bank 1, NE1. Command register `0x60000000`,
  data register `0x60020000` (address line A16 is the D/C line). Every write
  is a 16-bit write; commands and their parameters use the low byte, a pixel
  is one 16-bit word, RGB565.
- **[C]** Pins, set up at `0x0800c028`: PD0, PD1, PD8, PD9, PD10, PD14, PD15
  and PE7 to PE15 (D0 to D15), PD4 (NOE), PD5 (NWE), PD7 (NE1), PD11 (A16),
  all AF push-pull 50 MHz. PD3 is the LCD reset, a plain output. PA8 is
  configured there as an output first and becomes TIM1_CH1 later, see Backlight.
- **[C]** FSMC, `0x0800c0de`: `BCR1 = 0x1059` (enabled, SRAM, 16 bit, write
  enable), `BTR1 = 0x10000502`: address set-up 2 HCLK, data phase 5 HCLK,
  the same for reads and writes: `BWTR1` is left at `0x0fffffff` and the
  extended mode is off.
- **[C]** PB9 is made an output and set high at the very start of the LCD
  init (`0x0800bfee`, `0x0800c018`), 100 ms before anything else.
  **[G]** LCD power or backlight enable. Nothing else in the UI code clears it.

## Controller and init

`0x0800c44e` is the whole init: PB9 high, 100 ms, DMA2 set-up (`0x0800c150`),
pins, FSMC, reset pulse, read ID, reset pulse again, init sequence, clear to
`0x528a`.

- **[C]** Reset pulse, `0x0800c1c4`: PD3 low, 100 ms, PD3 high, 100 ms.
  Done twice, before and after the ID read.
- **[C]** ID, `0x0800bf96`: command `0xD3`, four reads of the data register;
  the third and fourth give the ID. Printed on USART1 as `LCD_ID=%x`.
  `0x9341` selects sequence A (`0x2000cca9` = 0), anything else sequence B
  (`0x2000cca9` = 1). So there are two panels in the field: ILI9341 and one
  that does not answer `0x9341`, **[G]** ST7789V by its commands.
- **[C]** Sequence A, ILI9341 (`0x0800c1f4` on):

      CF 00 81 30        ED 64 03 12 81     E8 85 10 78
      CB 39 2C 00 34 02  F7 20              EA 00 00
      B1 00 1B           B6 0A A2           C0 35
      C1 11              C5 45 45           C7 A2
      F2 00              26 01
      E0 0F 26 24 0B 0E 09 54 A8 46 0C 17 09 0F 07 00
      E1 00 19 1B 04 10 07 2A 47 39 03 06 06 30 38 0F
      36 C8              2A 00 00 01 3F     2B 00 00 00 EF
      3A 55              11   (120 ms)      29

- **[C]** Sequence B, the other panel (`0x0800c376` on):

      D0 A4 81           3A 05              BB 35
      E0 D0 00 02 07 0B 1A 31 54 40 29 12 12 12 17
      E1 D0 00 02 07 05 25 2D 44 45 1C 18 16 1C 1D
      36 C0              2A 00 00 01 3F     2B 00 00 00 EF
      11   (120 ms)      29

  The only delay inside either sequence is 120 ms after sleep out (`0x11`).
- **[C]** Then `0x0800c516` fills the screen with `0x528a`.

## Orientation and coordinates

- **[C]** MADCTL is `0xC0` (B) or `0xC8` (A, the same with BGR): MY and MX
  set, MV clear. The panel is used in its native 240 by 320 scan.
- **[C]** The firmware's x (0 to 319) goes to command `0x2B` (the panel's
  page address), its y (0 to 239) to command `0x2A` (the panel's column
  address). Memory writes therefore advance in y first and in x after a
  column is full: the screen is written **column by column**.
- **[C]** y = 0 is the **bottom** of the picture and x = 0 the left: with the
  frame buffer of the emulation drawn that way all text reads right. The
  menu is at y 0 to 32, the status line at y 225 to 238.
- **[C]** `0x0800c484` set_cursor(x, y): `2B x, 0x13f`, `2A y, 0xef`, `2C`.
  It first waits for the LCD DMA to finish (`0x08005204`).
  `0x0800c4c6` set_window(x0, x1, y0, y1): `2B x0 x1`, `2A y0 y1`, `2C`.
  Does not wait for the DMA.

## Backlight

- **[C]** TIM1 channel 1 on PA8, set up at `0x08037234`: no prescaler,
  period `0x28a` (650): 72 MHz / 651 = 110.6 kHz. PWM mode 2, output
  polarity low, compare value = brightness.
- **[C]** `0x0800c53e`(pulse) sets the compare value. The menu value
  `BKLight` 1 to 10 (0 is in the option list, the minimum stored is 1) gives
  pulse = level * 60, so 60 to 600 of 651. Dimmed after `BL Time`: pulse 30.
- **[C]** The set-up at `0x08037234` also configures TIM1 channel 3N on PB15 (PWM mode 2,
  compare `0x28b`, above the period, so a constant level). **[G]** unused
  or an enable of something; not the backlight.

## DMA

Thunks at `0x08005200`, used by all drawing code:

| Address | What |
| --- | --- |
| `0x08005200` | **[C]** write one word to the LCD data register. |
| `0x08005204` | **[C]** enable DMA2 channel 1 and wait until its count is 0. |
| `0x08005208` | **[C]** blit(buffer, n): DMA2 channel 1, `CCR = 0x5591`: memory to memory, priority high, 16 bit both sides, memory increment, to `0x60020000`. Returns at once. |
| `0x0800520c` | **[C]** fill(ptr, n): the same with `CCR = 0x5511`, no increment: n times the one word at ptr. Waits for the transfer before it first. |
| `0x08005210` | **[C]** wait for DMA1 channel 2. |
| `0x08005214` | **[C]** copy 201 words (`0xc9`) RAM to RAM with DMA1 channel 2 (`CCR = 0x75c1`). |
| `0x08005218` | **[C]** fill 201 words of RAM with one word, DMA1 channel 2 (`CCR = 0x7581`). |

DMA2 channel 1 is set up once at `0x0800c150` with `0x60020000` as its
peripheral address. The screen clear is two fills of `0x9600` words from
`0x2000cc76`, which holds the colour.

Seen on a device (2C72, processor of kind 3) with the open firmware:
DMA2 channel 1 with `CCR = 0x5591` sends a strip of 4000 pixels to the
panel, and the picture is as with writes of the processor. A redraw of
all 16 strips takes 14.0 ms with two strips, one composed while the
other is sent, against 18 ms without the DMA.

That is the time of the DMA, 0.9 ms for a strip: what is composed
meanwhile must take less, or it adds to it. Seen on a device: the two
lines of the measurements, every character drawn pixel by pixel with
its background into each of the six strips of their box, made a redraw
28.5 ms; with only the characters that are in the strip, and of them
only the strokes, it is 14.5 ms.

## Colours

RGB565. **[C]** `0x528a` grey, the background of bars, menus and messages;
`0x0000` black; `0xffff` white; `0xffe0` yellow, channel 1 and titles;
`0x07e0` green, channel 2 and the `AUTO`/`TRID` state; `0xf81f` magenta,
time base and trigger; `0xf800` red, `STOP`; `0x1b5d` blue, the selected
item of a menu. The 8-bit overlay canvas, see The trace area has a palette of 16-bit
values at `0x20000268`: 0 `0x528a`, 1 `0x7fff`, 2 `0xffe0`, 3 `0x07e0`.

## Primitives

No frame buffer. Bars, menus and messages are drawn straight to the LCD,
pixel by pixel through set_cursor and a data write, and stay until drawn
over. Arguments beyond the fourth are on the stack. All **[C]**.

| Address | Signature | Notes |
| --- | --- | --- |
| `0x0800c516` | clear(colour) | Whole screen, by DMA. |
| `0x08005628` | line(x0, y0, x1, y1, colour) | Bresenham, one set_cursor and one write per pixel. |
| `0x08005d64` | frame(x0, y0, x1, y1, colour) | Four lines. 33 callers. |
| `0x08005ddc` | fill_round(x0, y0, x1, y1, radius, colour) | Filled rectangle with cut corners, drawn as lines. 148 callers; radius 0, 1 or 2. |
| `0x080252b0` | fill_fast(x0, y0, x1, y1, colour) | Rectangle up to 201 high, a column buffer blitted per column. `0x08025284`(colour) clears the screen with two of them. |
| `0x08005eaa` | triangle(x, y, size, ?, colour) | The slanted edge of the menu title tab. |
| `0x08005816` | char_8x11(x, y, fg, bg, ch) | Font 1. Sets a window of 8 by 11 and writes 88 pixels. |
| `0x080058a2` | text_8x11(x, y, fg, bg, str) | 8 px per character, `!` is a space of 4 px. Draws a column of background before the text. |
| `0x08005914` | text_8x11_centred(str, x0, y0, x1, y1, fg, bg, x_offset) | Centred in the rectangle. 85 callers: menus, messages. |
| `0x08005982` | char_prop(x, y, fg, bg, ch) | Font 2, returns the width drawn. |
| `0x08005a22` | text_prop(x, y, fg, bg, str) | Proportional, 1 px between characters. |
| `0x08005a66` | text_prop_centred(str, x0, y0, x1, y1, fg, bg, x_offset) | 25 callers: status line, info bar. |
| `0x08005b2e` | glyph_13(x, y, fg, bg, index) | Font 4, returns the width. |
| `0x08005c16` | glyphs_13(x, y, fg, bg, u16 *indices) | String of glyph numbers, ended by `0xffff`. |
| `0x08005c5e` | glyphs_13_centred(indices, x0, y0, x1, y1, fg, bg, x_offset) | 96 callers: all text of the other languages. |
| `0x0800bc84`, `0x0800bd70`, `0x0800bdf6` | char, text and centred text of font 5 | One caller chain, `0x0800bf2e`. |
| `0x08005ef2` | battery_icon(x, y, kind, ...) | Kind 4: frame, nub and four bars; kind 5 another state. Drawn at 292, 227. |

## Fonts

All fonts are stored **column by column**, which is the order the LCD is
written in. A set bit is foreground, a clear bit background (opaque text).

| Font | Address | Glyph | Format |
| --- | --- | --- | --- |
| 1, 8 by 11 fixed | `0x0803caa0` | 16 bytes | **[C]** 8 columns of a 16-bit word, bit 10 is the pixel at y, bit 0 at y + 10. Characters `0x22` to `0x7e`; glyph of `c` at `0x0803caa0 + (c - 0x22) * 16`. `0x20` and `0x21` are blank. |
| 2, proportional, 9 high | `0x0803d070` | 16 bytes | **[C]** As font 1 with bit 8 first, 9 rows. Empty columns are skipped, which makes it proportional. From `0x22`. Some codes are symbols: `#` is drawn as `=` and `|` as an arrow (the info bar draws the strings `#` and `T |`). |
| 3, 10 by 10 | `0x0803c334` | 20 bytes | **[C]** 10 columns of 2 bytes, value `(b0 << 2) | (b1 >> 6)`, bit 0 first. From `0x22`. Only drawn into the overlay canvas, see The trace area. |
| 4, 13 by 13 | `0x08037c48` | 26 bytes | **[C]** 13 columns of 2 bytes: bits 3 to 7 of the first, then bits 0 to 7 of the second. Indexed by glyph number, not by character code; trailing empty columns are not drawn. Up to 695 glyphs fit before font 3. **[G]** Chinese and Korean. |
| 5, 17 by 16 | `0x080390e8` | 34 bytes | **[C]** 17 columns of 2 bytes, 8 pixels each. Indexed by character code times 34. **[G]** the large digits of the multimeter. |

## The trace area

`0x0800ad80` (Y-T and roll) and `0x0800b7a8` (X-Y, when `0x2000ca4c[0]` is 2)
draw the trace area on **every** pass of the main loop, running or stopped.

- **[C]** The area is x 10 to 310 (301 columns) and y 22 to 222 (201 rows):
  12 by 8 divisions of 25 pixels. With a menu on the screen only y 47 to
  222 is sent (176 rows), from offset 25 of the column.
- **[C]** Each column is composed in RAM as 201 pixels of 16 bits and sent
  with one set_cursor(x + 10, 22 or 47) and one DMA blit. There are two
  column buffers, one for even and one for odd columns (`0x2000c1d0` and a
  second one, `0x2000bea8`/`0x2000c03c` in the fill), so that the CPU
  composes the next column while the DMA still sends the last one. That,
  and that a column is always sent complete with grid, traces, markers and
  overlay, is what keeps it from flickering. There is no clear of the area.
- **[C]** A column is cleared with the DMA1 fill, gets `0xffff` at both ends
  (the frame) and, last, the overlay canvas where its window covers it.
  **[G]** in between: grid dots, references, the channels, cursors; the
  code is long (`0x0800ae94` to `0x0800b782`) and was not read through.
- **[C]** The overlay canvas is 8 bits per pixel at `0x20008044`, with its
  window in `0x2000cc10` (x0), `0x2000cc14` (x1), `0x2000cc18` (y0),
  `0x2000cc1c` (y1) and a write position in `0x2000cc20`/`0x2000cc24`.
  `0x0800534a` puts one pixel, `0x08005392` a character of font 3,
  `0x08005492` a string. `0x080054b4`(colour, lines) opens a window of x 180
  to 280 and y 148/158/168/178 to 192 for 4/3/2/1 lines: the measurement
  box. `0x080055b0` opens x 105 to 195, y 90 to 120. Pixel values go through
  the palette at `0x20000268`.
- **[C]** Around the area, drawn only when their flag is set: `0x0800762c`
  the channel zero markers left of it, `0x08007b50` the trigger level marker
  right of it, `0x080071a6` the bar with the position in the memory at the
  top (x 85 to 195, read off the screenshot). They too are column buffers blitted.

## Regions and their flags

`0x0800bb44` runs once per pass and redraws what is flagged. All **[C]**.

| Flag | Setter | Redraws |
| --- | --- | --- |
| `0x20002032` | `0x0800ce4c` | Layout: the menu, or the info bar when no menu is shown, and both channel boxes. |
| `0x20002033` to `0x20002036` | `0x0800d282`(f1, f2, f3, f4) | The four cells of the menu, by `0x0800e784` → `0x0800d316`. |
| `0x20002029`, `0x2000202a` | `0x08006882`, `0x0800688a` | Channel 1 and channel 2 boxes (`0x080068b8`, `0x08006a72`). |
| `0x2000202b` | `0x08006892` | Time base box (`0x08006c40`). |
| `0x2000202c` | `0x080068a0` | Horizontal position box (`0x08006d2c`). |
| `0x2000202d` | `0x080068a8` | (with `0x2000202c`, after a menu closes) |
| `0x2000202e` | | `0x08006f50`. |
| `0x2000202f` | `0x080075f8` | Zero markers (`0x0800762c`). |
| `0x20002030` | `0x08007b1a` | Trigger marker (`0x08007b50`). |
| `0x20002023` to `0x20002027` | `0x0800642c` ... `0x08006444` | Parts of the status line (`0x0800644c`): trigger source, slope, level. |
| `0x2000cccb`, `0x20002028` | | The state word, redrawn when the state changes (`0x08006796`). |

`0x0800bbfe` sets all of them: a full redraw after `0x08025284` cleared the
screen (`0x0803639c`, used when coming back to the scope).

## Layout of the scope screen

Coordinates as the firmware has them, y from the bottom. All **[C]**, from
the arguments of the drawing calls in the emulation.

- Status line, y 225 to 238: state word (`AUTO`, `WAIT`, `STOP`, `TRID`,
  `RUN`, 8 bytes each at `0x20000310`) in the box 20, 225 to 70, 236, green
  on black, red for `STOP`; memory bar at x 85 to 195; trigger box 200, 225
  to 290, 237 with the slope icon, the source in a filled box 220, 226 to
  230, 236, the level 240 to 270 and its unit 270 to 290; battery at 292,
  227 to 310, 236.
- Trace area: 10, 22 to 310, 222.
- Info bar without a menu, y 0 to 21: boxes of 70 by 15 at x 2 (CH1), 82
  (CH2), 162 (`T` and the horizontal position), 242 (`Time`), each black
  with a 2 pixel corner, text in font 2.
- With a menu: the same boxes without the position box, narrower, at y 35
  to 46: x 2, 76 and 150; the title of the menu on a tab at the right, 254,
  32 to 319, 46, yellow on black, with the triangle at x 240.
- Menu, y 0 to 32: four cells at x 0 to 78, 80 to 158, 160 to 238 and 240
  to 319, grey with a 2 pixel corner. A cell with a value has its name in
  the upper half (y 18 to 32, white on grey) and the value in a white box
  x + 2 to x + 76, y 0 to 16, black on white. A cell that is only a button
  has its name in the middle. The cell that is being adjusted or is chosen
  is blue (`0x1b5d`) with white text.
- Messages: frame 29, 62 to 291, 87 (some 29, 64 to 291, 85), grey inside,
  white text of font 1 in the middle. `Autosetting...` is a smaller one.
