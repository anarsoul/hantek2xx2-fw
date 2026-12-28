# What is kept in the flash of the processor

Marks: **C** certain, read from the code.
**G** guessed from how the code uses it.
Addresses are of the stock application `2021090901`.
Nothing here was tried on a device unless it says so.

## The writer and reader (C)

`0x0801f736(first, last, length, data, [sp] = show progress)`:
for each page of 2 KB: unlock, clear flags (`0x34`), erase page, then program half-words, **with `delay_ms(1)` after every half-word**:
a full page takes over a second, the 0x1f8 settings record about 0.25 s.
Always whole pages from their start; nothing is merged with what was there.
Interrupts are masked during it on MCU kind 1 only.
`0x0801f700(address, length, destination)` is a byte copy.

## Map (C for addresses and lengths)

| Address | Length | RAM | What | Written by |
| --- | --- | --- | --- | --- |
| `0x0804b000` | 0x50 | `0x2000c6f0` (`settings + 0x20`) | header of the kept capture | `0x080138f8` |
| `0x0804b800` | up to 0x1800 | `0x20005044` | its samples, channel 1 (length at `settings + 0x58`) | the same, second call |
| `0x0804d000` | up to 0x1800 | `0x20006844` | its samples, channel 2 (`settings + 0x5a`) | the same |
| `0x0804e800` | 0x42 | `0x2000c872` | index of the saved waveforms (which slots hold data: `+0x18 + n`) | `0x08013d6e` |
| `0x0804f000` + n × 0x1800, n = 0..5 | two parts, at `+0` and `+0x800` | | the six saved waveforms ("Save"/"Recall"): `0x0804f000`, `0x08050800`, `0x08052000`, `0x08053800`, `0x08055000`, `0x08056800`; inner layout not read | `0x08013e80`..`0x08013eda` |
| `0x08058000` | 0x1f8 | `0x2000bad8` | settings, Custom1 | `0x08014788(1)` |
| `0x08058800` | 0x1f8 | | settings, Custom2 | `0x08014788(2)` |
| `0x08059000` | 0x1f8 | | settings, current | `0x08014788(3)` |
| `0x08059800` | 0xec | `0x2000c5e4` | `CaliParam` fallback (blank here) | not found in MCU-flash writers: read only |
| `0x0805a000`..`0x0805c000` | 4 × 0x400 | `0x2000b2bc` | arbitrary waveforms 1..4 | `0x0801c9a4` |
| `0x0805c000` | 0x10 | `0x2000cb9c` | `CaliParam1` fallback (blank here) | read only |
| `0x0805d000` | 0xea | `0x2000c4f8` | start screen record (`StartDisp`, the boot logo text; byte 1 = valid) | `0x08014a22`, at power off |
| `0x0805d800` | 2 | `0x2000cc86` | generator override, see [fpga.md](fpga.md) | `0x08015540` |
| `0x0806f000` | 0x1f8 | `0x2000b8e0` | `CaliResult`, see [calibration.md](calibration.md) | `0x08017664` |

The twelve calls of the writer: `0x08013918`, `0x08013962` (kept capture);
`0x08013d6e`, `0x08013e80`, `0x08013e98`, `0x08013eb2`, `0x08013eda` (saved waveforms and their index);
`0x0801485e` (settings);
`0x08014a38` (start record);
`0x08015556` (generator override);
`0x08017664` (`CaliResult`);
`0x0801c9e8` (arbitrary waveform).

## The settings record, 0x1f8 bytes (C)

| Offset | Length | From RAM | What |
| --- | --- | --- | --- |
| 0 | 1 | | 1 = valid; anything else → defaults at start |
| 1, 2 | 1, 1 | `0x0800ce24()`, `0x0800ce34()` | two UI state bytes (G: menu ids) |
| 4 | 0x10 | `0x2000cb8c` | mode (byte 0: 0 scope, 1 multimeter, 2 generator), run state (byte 2) |
| 0x14 | 0xb8 | `0x2000c6d0` | system settings: backlight level `+8`, auto power off index `+0x14`, kept-capture header `+0x20`, ... |
| 0xcc | 0x18 | `0x2000ca4c` | (`+6` copied to `0x2000ccd2` at start) |
| 0xe4 | 0x24 | `0x2000c990` | trigger menu |
| 0x108 | 2 × 0x4a | `0x2000c788`, `+0x4a` | the two channels (copied as two overlapping blocks of 0x94) |
| 0x19c | 0x2a | `0x2000c964` | cursors |
| 0x1c8 | 0x30 | `0x2000c934` | generator settings, see [fpga.md](fpga.md) |

In the dump the generator part at `0x080591c8` is filled with `0x82`:
the samples of the bad capture read that [the README of hanteker](https://github.com/anarsoul/hanteker) tells of.

Serial number: in `CaliParam + 0xb8` (RAM `0x2000c69c`), from the UFM, or from `0x08059800`.
Language: within the system settings block; offset not read.

## This firmware

Seen on a device (2C72, processor of kind 3), at `0x0805e000`, as far as the first page of each pair:
the settings set over SCPI were the same after the power key turned the device off and on, and a record of 30 bytes was added each time (`SYST:STOR?`: 34, 64, 94 bytes used);
the zero was within half a count after off and on with a zero calibration saved, 1 to 4 counts off after `CAL:ZERO:CLE`.
The change of the settings to the second page was seen too: with 2020 bytes of the first page used, the next record of 58 bytes went to the second one, which was blank (`SYST:STOR?`: `0:2020,1:62`), and was the one read at the next start.
So was that of the zero calibration: with 1962 bytes of the first page used, a record of 198 bytes went to the second one (`0:1962,1:202`), and was the one read at the next start.
The erase of a page, when the other one was full, was seen with the zero calibration on a 2D42 (2026-12-20), see [HISTORY.md](../HISTORY.md).
It was not seen with the settings.

The open firmware does not use any of the above but the two parts of the calibration of the factory (below), and its image may cover all of it up to `0x08079000`.
It keeps its own in the last fourteen pages of the flash (`src/storage.rs`, `src/flash.rs`):
two for its copy of the calibration of the factory, `0x08079000` to `0x0807a000`;
one for each of the four slots of the arbitrary waves, `0x0807a000` to `0x0807c000`;
four for the settings, `0x0807c000` to `0x0807e000`, and four for what its zero calibration found, `0x0807e000` to `0x08080000`, of which it uses the first two of each;
the other two are kept for later.
Before it reads or writes these pages, it checks that the size of the flash at `0x1ffff7e0` is 512 KB or more;
what the copies of other makers answer there is not known ([clones.md](clones.md)).
The builds before 2026-12-19 kept the same records at `0x0805e000` to `0x08060000`, which are not read any more:
the settings start from the defaults and the zero calibration is run again.
Seen on a device: after the build of the new layout was written, the zero calibration and the settings were saved at the new place and read again after a restart.

The copy of the calibration of the factory (2026-12-19) is a record as those of the settings, in a pair of pages of its own, of 252 bytes:
`CaliParam`, 236 bytes, and the factors of the current ranges, 16 bytes, as the stock firmware has them at `0x08059800` and `0x0805c000` ("The copies in the flash of the MCU" in [calibration.md](calibration.md)).
It is there for two things: a device calibrated by an older stock firmware, which has them only in those two places and not in the UFM, and a calibration that the user makes.
How it comes to be:

- At start, if no copy is saved and the UFM has not both parts by its flags, the parts that it has not are read from the two places of the stock firmware (`storage::import_factory`, `flash::stock`).
  What is read is saved as the copy if it is good (`Factory::of` in `src/calibration.rs`):
  each flag 0, 1 or `0xff` (as erased, which is 0), the factors of a flag of 1 within their limits, all 40 gains at once, and gains or a serial number there.
  A blank page is not, nor is a part of a program.
  A part that the UFM has is `0xff` in the copy.
  Nothing is read there once a copy is saved.
- The places are read only while the image of this firmware ends before them:
  `flash::covered` compares the end of the image, from the symbols of the linker, with `0x08059800` and with `0x0805c000`.
  A build that has grown past one of them reads nothing there, since what is there is a part of itself;
  `tools/size.sh` prints what is left before them, and a warning for the run in CI when nothing is.
  A smaller image flashed after a larger one finds what the larger one left there, which the check of the bytes refuses.
- `CAL:FACT` saves the 252 bytes that it is sent, checked the same way;
  `CAL:FACT?` sends the copy, `CAL:FACT:CLE` erases both pages, and `CAL:FACT:STOC?` sends what is at the two places of the stock firmware.

A part of the copy that is good is used in place of that of the UFM (`Calibration::param`, `Calibration::current_part`).
The copy is not kept in RAM: `Calibration` has the place of the record in the flash (`flash::bytes`) and reads the factors there.
A copy in RAM would take 256 bytes for good, a quarter of what the stack has to spare over the deepest use seen (`least` in `tools/size.sh`), for bytes that are in the flash in any case.
The price is that a copy saved or erased while the device is on is for the next start:
a new record is not looked at until then, and after `CAL:FACT:CLE`, or after so many saves that a page of the copy is erased for a later one (eight or more), what is read at the place of the record in use is blank, or a later copy that was written there.
`storage` therefore tells `Calibration` before it erases a page of the copy (`Calibration::retire`), and no part of the copy is used from then until the next start.
Seen on the computer only, with the tests of `src/calibration.rs` and with the virtual device (`--stock-flash`): see `UNTESTED.md`.

If the two pages of the copy held something that this firmware did not write, nothing would be saved to them (`foreign`, as for the settings):
no copy would be made at start, and `CAL:FACT` would answer `-250`.
`CAL:FACT:CLE` erases them whatever they hold.
No dump at hand has anything there: `0x08079000` to `0x0807a000` is blank in all six of the whole flash, of the 2C72 and of the 2D72, also the one with the older application, so the stock firmware is not known to write there.

The page of a slot holds one table, written whole after an erase by `SOUR:ARB:SAVE`, and is erased by `SOUR:ARB:CLE` (`record::table_words`), in words, low byte first:
`0x5441`;
the number of codes, 2 to 1024;
the codes of 12 bits packed, two in three bytes (the first code in the low 12 bits of the three bytes, the second in the high 12), filled up to a word with 0;
and the CRC-16 of all the words before it, as that of a record below.
A page without the signature, with another number of codes or with a wrong CRC holds no table: the slot plays its shape.
A table of 1024 codes takes 1542 bytes of the 2048.
Seen on the computer only, with the tests of `src/record.rs` and with the virtual device.

The records described below, and what was seen on a device above, are those of the builds before the move; the pages are other, the records are the same.

A page in use begins with the word `0x4853` and a word that counts the pages of its pair as they are taken into use; the one with the higher count is the newer.
Records follow, each of whole words, low byte first:

| Word | |
| --- | --- |
| 0 | `0xa5` in the high byte, the version of the contents in the low one. |
| 1 | Length of the contents in bytes, 256 at the most (96 in the builds before `src/record.rs`). |
| 2... | The contents, filled up to a word with 0. |
| last | CRC-16 (CCITT, `0x1021`, start `0xffff`) of all words before it, each low byte first. |

The last record with a good CRC of the newer page counts, or that of the older page if the newer has none.
A record is added after the last one, and not at all if it would be the same;
when the page is full, a page is erased and taken into use with a count one higher:
the other one, or the newer page itself if it has no good record and the older one has.
So the page that holds the record that counts is never erased, and a save cut short twice in a row, by the power or by the flash, leaves it (`record::place`).
A page in which something follows the records that is not blank, as a write cut short leaves it, is taken for full.
Seen on the computer only, with the tests of `src/record.rs`.

A page that is not blank and does not begin with `0x4853` was not written by this firmware, and nothing is saved to its pair, with two exceptions, which a save cut short leaves (`record::pages`):
the other page of the pair is in use, because a page is only erased, or gets its signature at the change of page, when the other one is;
or the first word alone is written, as when the first save to a pair is cut short while the signature is written.
Such a page is damaged: it holds no record, and is erased when a record goes there; a blank page is taken before it.
`SYST:STOR?` shows it as `damaged`.
Seen on the computer only, with the tests of `src/record.rs` and with the virtual device.

The settings are one list of fields, which is only ever added to at its end (`Settings` in `src/record.rs`, with the rules), and the version stays 8.
A build reads the fields it knows: those that a shorter record of an older build does not have get their defaults, what a longer one of a newer build has after them is ignored, and a value that cannot be set is replaced by the default of that setting alone.
A record that begins with what would be written is left as the last one, so that going to an older build and back loses nothing if no setting was changed.
Seen on a device: the record that the build before wrote, of the same 51 bytes, was read with every setting as it was.
Shorter and longer records were seen on the computer only, with the tests of `src/record.rs`.

Builds before that had versions 1 to 8 and read their own only.
The settings, version 3, 26 bytes: for each channel on, coupling (0 DC, 1 AC, 2 GND), V/div (0 to 9), position and probe (0 to 3);
then the time base, the test signal, the mode (0 Y-T, 1 roll, 2 X-Y, and 3 the spectrum in later builds);
the trigger's channel, slope (0 rising, 1 falling, 2 either), sweep (0 auto, 1 normal; single is saved as normal), level, and the trigger's position on the screen (two bytes);
the backlight (1 to 10), sound, the set of measurements, the channel the keys act on, the persistence (0 off, 1 for 1 s, 2 for 5 s, 3 infinite);
whether the multimeter is on and its function (0 to 10: DC V, AC V, DC mV, resistance, continuity, diode, capacitance, DC A, AC A, DC mA, AC mA).
Version 1 was without the persistence and version 2 without the multimeter; a record of them is not read.
Version 7 has one byte more after the function of the multimeter:
the limit of the sample rate (`Settings::rate_limit`), 0 for none, 1 for 200 MS/s, 2 for 142.9 MS/s, 3 for 76.9 MS/s.
Builds before the grades read 2 and 3 as a byte that cannot be set and take the default, 200 MS/s.
Version 8 has seven bytes more after that, for the cursors, and is 51 bytes long with those of the generator after them.
The seven bytes are which cursors are on (0 none, 1 time, 2 voltage, 3 both), the columns of time cursors A and B from the middle of the grid (two bytes each) and the counts of voltage cursors A and B above it (one byte each).
Since then ten bytes were added at the end, 61 in all: the frequency scale of the spectrum (0 linear, 1 logarithmic), its window (0 rectangular, 1 Hann, 2 flat top), how many spectra are averaged (1, 4, 16, 64, or 0 for max hold), and the interleaved sampling (0 off, 1 on);
the reference level of the spectrum (two bytes, in hundredths of a dBV), its dB/div, whether the open gateware is loaded at start (0 no, 1 yes), the backlight timer (which of `ui::BACKLIGHT_TIMES`, 0 off), and the auto power off (which of `ui::POWER_OFF_TIMES`, 0 off).
The order of all of them is that of `record::Settings`.

The zero calibration, version 4, 253 bytes (`Zero` in `src/record.rs`, with the same rules as the settings), by channel mode (alone, both), channel and V/div where it says so:
40 values of 16 bits, the offset DAC value that puts 0 V at the middle, 0 if not measured;
40 signed bytes, what that value changes by for four divisions, as a part of the nominal value of `fpga.rs` (`OFFSET_SPAN`):
the nominal times (256 + the byte) / 256, -128 if not measured;
four signed bytes, by channel mode and channel, the level of the samples with coupling GND in counts from the middle, -128 if not measured (see "The level with coupling GND by channel mode" in `calibration.md`);
and, by channel and sample rate (200, 142.9 and 76.9 MS/s; 250 MS/s is not measured and gets those of 200 MS/s, `record::SAVED_RATES`), 12 bytes for the interleaved sampling:
what is added to the odd samples less what is added to the even ones, 16 bits, `0x8000` if not measured, and the mean of the two for each V/div, a signed byte each, in tenths of a count.
Then a byte, the supply that the values of the middle are for: 0 the battery, 1 external power, `0xff` not known;
two signed bytes, by channel, what the middle changes by on external power from that on the battery, in offset DAC steps, -128 if not measured (see "On external power" in `calibration.md`);
by channel mode, channel and fast clock of the FPGA (125, 100, 71.4 and 38.5 MHz), two signed bytes:
what is added at that clock to the offset DAC value of the middle, in offset DAC steps, -128 if not measured, and in tenths of a count, which are steps by the span of the V/div;
and by channel mode, channel and fast clock a signed byte, what the samples with coupling GND are higher there than at 10 MHz, in tenths of a count, -128 if not measured;
and by channel and sample rate of the halves that are saved, a signed byte:
what the samples with coupling GND of the channel alone are higher with the interleaved sampling, as the FPGA gives them, than without it at the same clock, in tenths of a count, -128 if not measured (see "At the fast clocks" in `calibration.md`).
The longest record that every build reads is 256 bytes (`record::LONGEST`).

Version 3 (218 to 255 bytes, 2026-12-18) held the same but the last field, with the level with coupling GND with a channel alone after the shift of external power, and the interleaved sampling at 250 MS/s too.
It is not read: the scope has nominal values until its zero calibration is run again.

Versions 1 (80 bytes) and 2 (192 bytes) of the builds before held what was added to the offset DAC values of the stock self-calibration (`CaliResult` in the UFM), which this firmware does not use any more:
a record of them is not read, and the scope has nominal values until its zero calibration is run again.
The builds before version 3 do not read the versions after theirs, and use the stock self-calibration without corrections;
those of version 3 do not read version 4 and use nominal values.
