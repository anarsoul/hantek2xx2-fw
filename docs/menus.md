# The main loop, modes and menus of the stock firmware

Read from the stock application `2021090901` by disassembly, and by running it in an emulator with a model of the LCD, the 1 kHz tick and the key matrix.
Nothing here was tried on a device.

Marks: **[C]** certain, read from the code or seen in the emulation.
**[G]** guessed.
Addresses are of the stock application; those that start with `0x2000` are its variables.

## Start

`main` is `0x080364ec`.
Roughly in order **[C]**: vector table to `0x08005000`, power latch, `SysTick` set-up, USART1, LCD init, 100 ms, TIM1 (backlight), SPI and FPGA set-up, key matrix pins, 200 ms;
USB, ADC, TIM4, TIM8;
settings loaded from flash (defaults if there are none: `Recall Default Setup!!!!` on USART1), calibration checks, mode-dependent set-up, backlight to the saved level.
Then the loop at `0x080368bc`.

## State

| Variable | What |
| --- | --- |
| `0x2000cb8c[0]` | **[C]** Mode: 0 scope, 1 multimeter, 2 generator. |
| `0x2000cb8c[1]` | **[C]** Scope sub-mode, 0 to 2, selects the capture routine. |
| `0x2000cb8c[2]` | **[C]** 1 running, 0 stopped. |
| `0x2000ccd0` | **[C]** Menu on the screen, 0 to 13 (see The menu tables). |
| `0x2000ccd1` | **[C]** Menu to go back to. |
| `0x20002031` | **[C]** 1 if the menu is shown, 0 if only the info bar. |
| `0x20001ac8 + 12 * menu + 8` | **[C]** First item of the page shown: 0, 4, 8, ... |
| `0x2000cd12` | Remote control (see [the README of hanteker](https://github.com/anarsoul/hanteker)). |
| `0x2000cd0f` | **[C]** Multimeter: hold. |
| `0x2000cd14`, `0x2000203b` | **[C]** Long press flag and step of the last key. |
| `0x2000ccd3` | **[C]** 1 while the backlight is dimmed. |

## The menu tables

**[C]** The menus are data, in the initial values of RAM, so they can be and are changed at run time.

`0x20001ac8`, 14 entries of 12 bytes: `u32` number of the title string, `u32` pointer to the items, `u8` first item of the page shown, `u8` number of items.

An item is 12 bytes: `u8` type (0 empty cell, 1 button, 3 value), `u8` number of its name string, 2 unused, `u32` pointer to the string numbers of its options or 0, `u8` chosen (drawn blue), `u8` numeric (the value is formatted, not looked up), 2 unused.

Four items make a page.
The fourth of a page is the page key where there is more than one page: `1/2`, `2/2` and so on, and F4 goes to the next page.

Strings: `0x20000640`, 154 entries of 12 bytes, ASCII with a zero.
The same 154 names as glyph numbers of font 4, six `u16` ended by `0xffff`, at `0x20000d78`.
`0x0800d316` draws a cell from the first table for language 0 and from the second for languages 1 and 5, and nothing for any other.

| Menu | Title | Pages (F1, F2, F3, F4) |
| --- | --- | --- |
| 0 | Channel | `Channel` CH1/CH2, `Enable` OFF/ON, `Coupling` AC/DC/GND, `1/2` · `Probe` 1X/10X/100X/1000X, `BWLimit` OFF/ON, `Invert` OFF/ON, `2/2` |
| 1 | Trigger | `Source` CH1/CH2, `Slope` Rising/Falling/Double, `Mode` Auto/Normal/Single, `1/2` · `Force` OFF/ON, empty, empty, `2/2` |
| 2 | Timebase | `Mode` Y-T/Roll/X-Y, `Depth` 3K/6K, `50%` (button), empty |
| 3 | Utility | `Language`, `Sound` OFF/ON, `BKLight` 0 to 10, `1/5` · `BL Time` 30s/60s/90s/120s/Infinite, `Ref`, `Save`, `2/5` · `Cursor`, `Measure`, `Sys Info`, `3/5` · `ShutDown` 5Min/10Min/20Min/30Min/Infinite, `Calibrat`, `Default`, `4/5` · `Boot Logo` OFF/ON, empty, empty, `5/5` |
| 4 | Calibrat | `Start`, `Return`, empty, empty |
| 5 | Cursor | `Enable` OFF/ON, `Type` Volt/Time, `Channel` CH1/CH2, `1/2` · `Cursor 1`, `Cursor 2`, `Increment` (numeric), `2/2` |
| 6 | Ref | `Position` Ref-A/Ref-B, `Enable` OFF/ON, `Source` CH1/CH2, `Save` |
| 7 | Save | `Position` 1 to 6, `Save`, `Recall`, empty |
| 8 | Measure | `Source` CH1/CH2 then 18 measurements OFF/ON, three to a page, `1/6` to `6/6`: Freq, Period, Mean, Max, Min, Peak Peak, Vtop, Vmid, Vbase, Vamp, Rms, Ov Shoot, Pre Shoot, Rise Time, Fall Time, Pos PW, Neg PW, Pos Duty, Neg Duty |
| 9 | (generator, square) | `Type`, `Freq`, `Amp`, `1/2` · `Type`, `Offset`, `Duty`, `2/2` |
| 10 | (generator, ramp, sine, arbitrary) | `Type`, `Freq`, `Amp`, `1/2` · `Type`, `Offset`, empty, `2/2` |
| 11 | (generator, trapezium) | `Type`, `Freq`, `Amp`, `1/3` · `Type`, `Offset`, `RiseDuty`, `2/3` · `Type`, `HighDuty`, `FallDuty`, `3/3` |
| 12 | MultiFun | `Default`, `Custom1`, `Custom2`, `1/2` · `DataSave`, empty, empty, `2/2`; the chosen one is blue |
| 13 | (confirm) | `Sure`, empty, empty, `Cancel` |

`Type` of the generator: Square, Ramp, Sine, Trapezia, Arb1 to Arb4.
Languages in the option list: English, Chinese, English, French, Italian, Korean, Span, Thai; the stored maximum in this dump is 3.

Sub-menus are opened from `Utility` (`0x08020a06` and around): `Ref` 6, `Save` 7, `Cursor` 5, `Measure` 8, `Calibrat` 4.
`Default` and the multi-function key open 13 over a message and **wait in a loop of their own** for F1 or F4 (`0x08035904`, `0x08035a74`, `0x08035be0` and the like):
the main loop, and with it USB, stands still until one is pressed.

The multimeter does not use these tables: its menu is drawn by `0x080255f0` on, cells of 22 high, four pages:
`DC V`, `OHM`, continuity, `1/4` · `DC A`, `DC mA`, `DC mV`, `2/4` · `AC V`, `AC A`, `AC mA`, `3/4` · diode, capacitor, empty, `4/4`.
The chosen function is the blue one.

## Where the values of the items are

**[C]** Settings are groups of three `i16`: value, maximum, minimum.
`0x0800ce88`, `0x0800cfe0` and `0x0800d12c` give the value shown in cell 1, 2 and 3 of the current page.
The blocks:

| Address | Size | What |
| --- | --- | --- |
| `0x2000cb8c` | 16 | Mode, sub-mode, running, and more. |
| `0x2000c6d0` | 184 | Utility: `+0` what the multi-function key does (0 default, 1 Custom1, 2 Custom2, 4 data); then triples: `+2` Sound, `+8` BKLight, `+0xe` Language, `+0x14` ShutDown, `+0x1a` BL Time, `+0x2e` Ref position, ... |
| `0x2000ca4c` | 48 | Time base: `+0` mode, `+6` time/div index, `+0xc` depth, `+0x12` horizontal position. |
| `0x2000c990` | 36 | Trigger: `+0` source, `+6` slope, `+0xc` mode, `+0x12` level. |
| `0x2000c788` | 2 + 2 * 0x4a | `+0` the channel the menu is on; then per channel: `+6` enable, `+0x18` coupling, `+0x1e` probe, `+0x2a` BW limit, `+0x3c` position (maximum 100, minimum -100), `+0x42` V/div index (0 to 9), `+0x48` selected. |
| `0x2000c964` | 44 | Cursors. |
| `0x2000c934` | 48 | Generator: `+0` output, `+6` type, floats from `+0xc`. |

In this dump the cursor block, most of the trigger block and parts of the generator block are `0x82`:
samples, the damage [the README of hanteker](https://github.com/anarsoul/hanteker) describes.
The limits of the trigger level are among them, which is why raising the level in the emulation ran it to nonsense.

## One pass of the loop, and what each key does

Top of the loop, `0x080368bc` **[C]**:

1. Power key flag: save and power off (see [keys.md](keys.md)).
2. Fetch a key (see [keys.md](keys.md)).
3. While remote control is on: queue the key for USB, run a USB command, go to 1.
   Nothing below is reached.
4. Once a second (`0x2000cd09`): count idle seconds (reset by any key, held at 0 while `0x2000cd05`), `0x0801380c` for the backlight timer, `0x08014b34` for the battery and its icon, and the low battery countdown:
   `Power Off After 5s`, a blocking 2 s, and power off at the fifth.
5. `0x08034184`: run a USB command (and drop the key, 2.3).
6. Mode keys: 6, 7, 8.
   Leaving and entering a mode sets up the hardware for it; entering the multimeter the first time has two delays of 300 ms.
   Key 6 on a device without a generator shows `This model has no AWG`.
7. By mode: scope `0x080352d8`(key), multimeter `0x080270d8` (the reading) and `0x08027270`(key), generator `0x0801bc6c`(key).

A key that woke the dimmed backlight is not acted on (`0x2000cd10`, `0x2000cd0e`).

**Scope**, `0x080352d8` **[C]**: first the capture routine for the sub-mode, then `0x0800bb44` (regions), then the trace area, then the key:

| Key | Short press | Held |
| --- | --- | --- |
| F1 to F4 | With a menu shown: the action of that cell (`0x08020cb0`, `0x08020778`, `0x0802012a`, `0x0801ff48`): next option, open a sub-menu, select a numeric item, next page. Without: show the menu. | nothing |
| Menu (5), Trig (16), Time (18), Channel (19) | Show that menu (3, 1, 2, 0). If it is the one shown: hide it. If another is shown: switch to it. | nothing |
| Arrows | Change what the menu on the screen is about (see [keys.md](keys.md)), by one. With menus 3 to 8 hidden they act as in `Channel`. In `Cursor` they move the cursors. | repeat, with a growing step |
| Auto (13) | `0x08034d50`: `Autosetting...` and the search. | nothing |
| Run/Stop (17) | Toggle (`0x080131e6`, `0x08013210`). | nothing |
| Enter (9) | By what is chosen in `MultiFun`: `Custom1` or `Custom2`: ask `Save Current Settings to Custom1`/`2`, F1 saves (`0x08014788`(1 or 2)); `DataSave`: ask `Recall The Data?`, F1 loads the saved waveform and opens `Save`. With `Default` chosen: nothing. | nothing |
| Multi-function (12) | By `0x2000c6d0[0]`: ask `Press F1 to Recall Default`, `Custom1` or `Custom2`; F1 does it (`0x080146a4`, `0x08014868`(1 or 2)) and shows `... Setting Recalled`. | Opens `MultiFun` (`Set custom function keys`). |

After 300 passes without a key the menu is hidden by itself (`0x08036d32` on).

**Multimeter**, `0x08027270` **[C]**: F1 to F3 choose the function of the cell, F4 the next page, the arrows 10, 11, 14, 15 are handled (range, not looked at), 17 toggles `Hold` (in the main loop, `0x08036d86`), any of F1, F2, Left, Right, or F3 ends a hold.

**Generator**, `0x0801bc6c` **[C]**: F1 the next wave type (which changes the menu among 9, 10, 11);
F2 and F3 select the numeric item of the cell (it turns blue);
F4 the next page;
the arrows change the selected value (in the emulation Up and Right both raised the frequency, by 10 Hz at 1 kHz);
Enter (9) is handled;
17 switches the output.

## Languages and messages

**[C]** `0x2000c6d0 + 0xe` is the language.
Every message has three forms: ASCII for 0 (`0x08005914`), and two strings of glyph numbers, 60 bytes each, copied to the stack and drawn with `0x08005c5e`, for 1 and for 5.
Other values draw no text.
**[G]** 1 is Chinese and 5 Korean, by their places in the option list.

ASCII messages, with their addresses: `This model has no AWG` `0x08040088`;
`Power Off After 5s` `0x0804020c`;
`Autosetting...` `0x08040430`;
`Press F1 to Recall Default` `0x0803fd70` (and `Custom1` `0x0803fda8`, `Custom2` `0x0803fde0`);
`Default Setting Recalled` `0x0803fd8c` (`Custom1` `0x0803fdc4`, `Custom2` `0x0803fdfc`);
`Save Current Settings to Custom1` `0x0803f8b8`, `Custom2` `0x0803f8dc`;
`Recall The Data?` `0x080402c0`;
`Set custom function keys` `0x0803fe18`;
`Multifunction key is recall default` `0x0803f828`, `save Custom1` `0x0803f804`, `save Custom2` `0x0803f7e0`, `save data` `0x0803fa20`;
`Pressing Enter to save setting` `0x0803fa00`;
`Calibrating` `0x080405d0`, `Calibration Completed` `0x0803ff80`, `Press any key to exit` `0x0803ff98`;
`No Data` `0x08040828`;
`Saving` `0x08040748`;
`Hold` `0x08040708`;
`ROLL` `0x08040740`.
Sys Info: `Hantek`, `MODEL:`, `SOFT :`, `PCB  :`, `FPGA :` from `0x08040830`.
Measurement labels (`Period=`, `Rise=`, `Vpp=` and so on) from `0x08040758`, with `printf` formats from `0x08040450`.

## Backlight timer, auto power off, saving

- **[C]** `0x0801380c`(idle seconds): `BL Time` index 0 to 3 is 30, 60, 90, 120 s (`u64` table at `0x20000248`), 4 never.
  At the limit: backlight to pulse 30, PE5 and PE3 low, `0x2000ccd3` = 1.
  The next key restores the level and is not acted on.
  The same function, further on, saves and powers off (`0x080138ec`):
  **[G]** when the idle time reaches `ShutDown`, 300, 600, 1200 or 1800 s (there is such a table at `0x20000228`).
- **[C]** Settings are written to flash **only on the way to power off**:
  power key, `ShutDown` timer, and `0x08015c6c` in the battery code (**[G]** battery empty).
  `0x08014788`(slot) writes one block: slot 3 `0x08059000`, the power-on settings; slot 1 `0x08058000` Custom1; slot 2 `0x08058800` Custom2.
  A block starts with a byte 1 (valid), then from offset 4 the blocks listed above one after the other:
  `0x2000cb8c`, `0x2000c6d0`, `0x2000ca4c`, `0x2000c990`, `0x2000c788`, `0x2000c964`, `0x2000c934` (seen at `0x08059000` in the dump).
  `0x08014868`(slot) reads one and returns -1 if it is not valid.
  `0x08014a22` writes `0xea` bytes from `0x2000c4f8` to `0x0805d000` alongside.
  The forced power off after 3 s saves nothing.
- **[C]** Reference waveforms and saved data are in `0x0804e800` on (`0x08014210`).

## Not looked at

- The handlers of the F keys cell by cell, the cursor and measurement display, the `Sys Info` screen (it reads something the emulation does not have and stops at `0x0801fcb2`), the calibration screens, the boot logo.
- What is printed on the keys, beyond what is marked.
- Fonts 4 and 5 were not rendered to see what they hold.
