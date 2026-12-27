# Calibration

Where the device keeps what is its own, how the stock firmware applies it, and what can be made anew if it is lost.

Marks: **[C]** certain, read from the code.
**[G]** guessed from how a value is used.
Addresses are of the stock application `2021090901` unless they start with `0x2000`, which are its variables.
Nothing here was tried on a device unless it says so.

## Where it is

In the UFM of the MachXO2, read at every start (`0x080157e8`, from `0x08036572`) and written by `0x08015690`.
One record of 760 bytes; 768 are read, 48 pages of 16 are written.
**[C]**

| Offset | Size | RAM | What |
| --- | --- | --- | --- |
| 0 | 504 | `0x2000b8e0` | `CaliResult`, what the self-calibration makes |
| 504 | 236 | `0x2000c5e4` | `CaliParam`, what the factory writes |
| 740 | 16 | `0x2000cb9c` | Current ranges of the multimeter |
| 756 | 1 | `0x2000ccdb` | 1 if `CaliParam` was written to the UFM |
| 757 | 1 | `0x2000ccdc` | 1 if `CaliResult` was written to the UFM |
| 758 | 1 | `0x2000ccdd` | 1 if the 16 bytes at 740 were written to the UFM |

`CaliResult`, all little endian (the names are those of the debug texts):

| Offset | Type | Name |
| --- | --- | --- |
| 0 | int32 [2][2][10] | `bias_zero[chn_mode][ch][volt]`: offset DAC value that puts the trace at position 0 |
| 160 | int32 [2][2][10] | `bias_up`: the same for position +100 (4 divisions up) |
| 320 | int32 [2][2][10] | `bias_dn`: the same for position -100 |
| 480 | int32 | Mean ADC value of channel 1, both channels on, coupling GND, position 0 ("ch1 gnd") |
| 484 | int32 | The same for channel 2 |
| 488 | uint8 [2] | Per channel: which half of the interleaved samples gets the correction, 0 or 1 |
| 492 | int32 [2] | Per channel: the correction, in ADC counts |
| 500 | uint8 | 1 once the interleave correction was measured |

`chn_mode` is 0 with one channel on and 1 with both; `ch` 0 or 1; `volt` the scale index 0 (10 mV) to 9 (10 V).

`CaliParam`:

| Offset | Type | Name |
| --- | --- | --- |
| 0 | uint8 | Flag, 1 when the gains were written |
| 4 | float [2][2][10] | `volt_cali_data[chn_mode][ch][volt]`: gain correction |
| 164 | uint8 | `dds_cali_flag` |
| 168 | float | `dds_cali_data`: amplitude factor of the generator |
| 172 | float | `dds_horiz_cali_data`: offset of the generator, volts |
| 176 | uint8 | `dmm_cali_flag` |
| 180 | float | `A_Cal_Factor` |
| 184 | char [52] | `Serial_Number`, text, 0 at the end |

The 16 bytes: `dmm_dcma_cali_flag` (+0), `DCMA_Cal_Factor` float (+4), a flag (+8), `ACMA_Cal_Factor` float (+12).

## The copies in the flash of the MCU

After the UFM is read, each part whose flag is not 1 is read from the MCU's flash instead (`0x08036576` to `0x08036596`): **[C]**

| Part | Page | Read by | Written by |
| --- | --- | --- | --- |
| `CaliResult`, 504 bytes | `0x0806f000` | `0x0801766a` | `0x0801764e`: at the end of the self-calibration and by USB device setting `0x0b` |
| `CaliParam`, 236 bytes | `0x08059800` | `0x08014a60` | not found in this version |
| The 16 bytes | `0x0805c000` | `0x08014ac4` | not found in this version |

So `0x0806f000` is a second copy of `CaliResult` only, used only if the UFM says it has none.
**A backup of the MCU's flash does not hold the gains, the serial number or the factors of the multimeter and the generator of a device that keeps them in the UFM**:
on the 2C72 dumps `0x08059800` and `0x0805c000` are blank.

What the dumps show:

- The five dumps of the one 2C72 have the same `0x0806f000`, and it decodes with the layout above:
  `bias_zero[0][0]` = 33407, 33983, 35711, 38655, 44543, then 33399, 33967, 35135, 38655, 44543 for the scales with the attenuator (the last five as its UFM has them, seen on the device);
  `bias_up - bias_zero` = 512, 1024, 2560, 5184, 10368, in step with the scales 10, 20, 50, 100, 200 mV.
  Tail: gnd -116 and -111, interleave flags 1 and 0, corrections -6 and 6, valid 1.
- The two dumps of the 2D72 (the same device, serial `CN19010072001598-70`) have `0x08059800` filled:
  `volt_cali_data` 1.0537 for the scales 0 to 4 and 1.0869 for 5 to 9 of channel 1 alone, 1.0537 and 1.0801 for channel 2 alone, 1.0713 and 1.1025, 1.0801 and 1.1182 with both on;
  `dds_cali_data` 0.8867, `dds_horiz_cali_data` -0.0172, `A_Cal_Factor` 1.0732.
  So the factory measures one gain for each of the two attenuator settings, per channel and channel mode: 8 numbers.
- Its `0x0806f000` does not fit the layout above: the numbers come in threes (54079, 43775, 33407: up, zero, down).
  It was written by an older firmware with another layout and is not used any more if the UFM has a `CaliResult`.
  **[G]**

The older application in `../Hantek-2D72/27D72_dump.bin` (the same 2D72, the same pages, an application that ends at `0x0803182b`) does not read the calibration from the UFM.
**[C]** It reads `CaliParam` from `0x08059800` at every start (`0x0802e054` calls `0x080131b2`), and writes it there from the handler of the factory's data from USB (`0x0802bf9a` calls `0x08013198`).
Its `0x0806f000` is an array of 500 words, which explains the other layout above.
The application `2021090901` writes the UFM only from its self-calibration (`0x08017c24`) and from the handlers of the data from USB (`0x08033564` and after), never from the MCU's flash.
So nothing moves an older `CaliParam` into the UFM, and the read of `0x08059800` when the UFM's flag is not 1 is what keeps such a device working after an update.
Whether the UFM of this 2D72 has a `CaliParam` is not known.
A device calibrated by the older application may have its gains, factors and serial number only at `0x08059800`.
**[G]**

This firmware does what the stock one does, once.
At start, if the UFM has no `CaliParam` by its flag, or no factors of the current ranges, and no copy was made yet, it reads the part from `0x08059800` or from `0x0805c000`.
It checks the part and saves it in pages of its own, at `0x08079000` ("This firmware" in [storage.md](storage.md)).
A part of that copy that is good is used in place of that of the UFM, so that a copy sent with `CAL:FACT` can also hold a calibration that the user made.
The two places are in the area of the image, which ends before them as long as it is shorter than 338 KB:
a build that has grown over one of them does not read it.
On such a device a backup of the MCU's flash made before this firmware was written is then their only other copy, and `CAL:FACT` takes them from it.
Not tried on a device: none that has the calibration there was at hand.

### What `bias_up` and `bias_dn` are worth

The open firmware does not use them, and they are not worth using.
Of the `0x0806f000` of that 2C72 (`2C72_backup.bin`), by scale from 10 mV/div to 10 V/div, channel 1:

| Channels on | Difference | Values |
| --- | --- | --- |
| one | `bias_up - bias_zero` | 512, 1024, 2560, 5184, 10368, 520, 1040, 2080, 5184, 10368 |
| one | `bias_zero - bias_dn` | 512, 1024, 2560, 5120, 10304, 516, 1024, 2048, 5152, 10272 |
| both | `bias_up - bias_zero` | 527, 1059, 2560, 5184, 10432, 528, 1056, 2080, 5184, 10496 |
| both | `bias_zero - bias_dn` | 512, 1020, 2688, 5184, 10368, 512, 1024, 2064, 5184, 10240 |

- The numbers are as coarse as the search that found them.
  The binary search of the self-calibration (see below) ends when the mean is within 2 counts of the target, so most values end in `0x7f`, `0xbf` or `0xff` (36 of the 40 `bias_zero` end in `0xf`), each end of a span is known to 2 counts of 100, and the span to 2 to 4 %.
- The differences between the rows are that, not the hardware: 2560 and 2688 at 50 mV/div (5 %), 10240 to 10496 at 200 mV/div and 10 V/div.
- The span of the zero calibration of the open firmware is finer:
  a straight line through means, known to a tenth of a count, 60 counts above and below the middle.
  Seen on that device, it leaves the trace within 1.3 counts of 0 V at 4 divisions up and down, where the spans of `bias_up` would leave 2 to 4 (see "How it is applied").
- Up and down do differ a little: over the 40 settings `bias_up - bias_zero` is 1.2 % more than `bias_zero - bias_dn`, more at 30 of them and less at 3.
  That fits what was seen on the device, the trace 0.1 to 1.3 counts below the straight line at 4 divisions up.
  The two halves of the stock firmware could hold that, but the 2 counts its search allows are more than the difference.
  **[G]**
- They would only serve a device whose zero calibration was not run, in place of `OFFSET_SPAN`, which is of this one 2C72.
  With 3 to 5 % of scatter in them that is no gain, and on the 2D72 the copy in the flash has another layout.

If the count at 4 divisions up is ever wanted, measure a third point there in the zero calibration; do not read it from the record.

## How it is applied

Offset DAC (`0x0800effc` channel 1, `0x0800f244` channel 2).
With `p` the position in screen units, -100 to 100, negated if the channel is inverted (`0x2000cc88[ch]`), and `m` = channels on less 1:

    p >= 0:  dac = bias_zero[m][ch][v] + p * (bias_up[m][ch][v] - bias_zero[m][ch][v]) / 100
    p <  0:  dac = bias_zero[m][ch][v] + p * (bias_zero[m][ch][v] - bias_dn[m][ch][v]) / 100

written as 16 bits to register 0a or 0c.
**[C]** The offset is made by the FPGA from that number; as a pulse train of 3815 Hz ("The pins of the FPGA" in [fpga.md](fpga.md)).
A flag, `0x2000ccde`, would map -100..100 straight to 0..65535; nothing sets it.

Samples for USB (`0x0801cb50`), `raw` the byte from the FPGA, `pos` the position of the channel, `g = volt_cali_data[m][ch][v]`:

    one channel on:   y = (raw - pos - 128) * g + pos + 128
    both channels on: y = (raw - pos - 100) * g + pos + 100

then, with one channel on and the time base index below 7 (interleaved sampling), `CaliResult[492 + 4 * ch]` is added to every second sample, after the gain and the conversion of `y` to a whole number:
with the flag at `488 + ch` 1 to the samples at the even addresses, with 0 to the ones at the odd addresses, whether the start address is even or odd.
The result is limited to 0..255.
The same value is used at every time base below 7, at 250 MS/s and at 200 MS/s (500 ns/div), though it was measured at 250 MS/s.
**[C]** The display path (`0x0801cf94`) was not read to the end; it uses the same tables.

Seen on a device with both channels on at 500 mV/div, position 0: 0 V reads 128, as with one channel.
Where the 100 comes from is not known.

Seen on a device (a 2C72) with the open firmware, which sets the offset DAC by the formula above and applies the gain about 128 + `pos`, with one channel on and with both:
at 500 mV/div, 1 V/div and 2 V/div the test signal reads 0 V to 2 V, within two counts, at every position tried from -100 to 100, and the trigger is at its edge.
With coupling GND the samples do not move with the offset DAC:
they stay at the level of `ch1 gnd`, so the open firmware adds the position to them to draw the line where 0 V is.

Seen on the same device: `bias_zero` does not put 0 V at 128 exactly.
The mean of a capture in counts above 128, DC, position 0, channel 1 with its probe shorted and channel 2 with nothing connected, each alone and with both on:

| V/div | CH1 alone | CH1, both | CH2 alone | CH2, both |
| --- | --- | --- | --- | --- |
| 10 mV | +4.2 | +2.6 | +5.4 | +4.7 |
| 20 mV | +2.9 | +0.9 | +1.5 | +0.6 |
| 50 mV | +0.9 | +4.2 | -1.1 | -1.8 |
| 100 mV | +1.0 | +2.1 | +1.0 | +0.5 |
| 200 mV | +1.0 | +1.5 | +1.5 | +0.2 |
| 500 mV | +2.9 | +2.6 | +2.3 | +2.6 |
| 1 V | +1.3 | +1.2 | +1.4 | +0.6 |
| 2 V | +1.1 | +2.1 | 0.0 | +0.3 |
| 5 V | +1.0 | +2.1 | +1.0 | +0.7 |
| 10 V | +1.0 | +0.9 | +0.9 | +0.2 |

The open firmware has a zero calibration of its own (`Fpga::calibrate_zero`), which takes the place of all of `CaliResult`:
since 2026-12-18 it does not use that part of the record.
With the inputs at 0 V, for each of these 30 settings, it finds the offset DAC value that brings the mean to 128, starting from what it found before, or without that from the nominal values of `fpga.rs` (those of channel 1 alone of the 2C72 above, `OFFSET_MIDDLE`) and moving four divisions at a time while the mean is out of the ADC's range;
then the span, from the means with the trace 60 counts above and below the middle (`SPAN_POSITION`), a straight line through both, in place of `bias_up` and `bias_dn`;
then the middle once more with that span.
Last, with both channels on at 10 mV/div and coupling GND, the level of the samples, in place of `ch1 gnd` and `ch2 gnd`, and the same with each channel on alone, after the V/div of that channel alone (see "The level with coupling GND by channel mode" below).
It keeps what it found in the flash of the MCU (`src/storage.rs`); the record of the UFM is not written.
Of the record it uses `CaliParam` (the gains, the factors of the generator and the multimeter, and the serial number) and the factors of the current ranges, but nothing of `CaliResult`.
Until it is run the nominal values are used.

It calibrates both channels, whichever are on when it is started (until 2026-12-18 it did only those that were on, and turned one that was off on for the settings with both, without finding anything for it: that saved 25 s, but left the other channel's record as it was).
It is made with the inputs open, nothing connected to them (since 2026-12-18; before, shorted inputs were allowed, see "Noise of the leads" below), and it is all or nothing.
A channel that fails a check ends the run, and both channels keep all that they had before.
A channel fails when its samples at some setting have a standard deviation of more than 4 counts (`ZERO_NOISE`);
when its mean at 10 mV/div with coupling AC is more than 5 counts, 2 mV, from that with coupling DC (`ZERO_DC`, `Fpga::voltage`);
when its span is more than half again or less than half of the nominal one;
when its shift at a fast clock is out of what is saved;
or when its mean is still 2 counts from 128 after the last capture.
It is all or nothing because a signal small enough at the coarse V/div to pass for 0 V would be taken for the zero there.
Coupling AC leaves a voltage at the input out, and an input with nothing connected is at 0 V with both, so the two means tell a voltage there on any device.
Seen on a 2C72 on USB power (2026-12-19, over SCPI, 1 ms/div, two captures each):
with nothing connected the means with coupling AC are 0.1 to 0.3 counts below those with coupling DC, CH1 and CH2, each alone and both on.
Until 2026-12-19 a middle more than a division from the nominal one was refused instead (`ZERO_FAR`):
that is 128 offset DAC steps at 10 mV/div, and how far the middles of other devices are from those of this 2C72 is not known, nor is there anything else to hold them against without `CaliResult`.
On the 2C72 above the middles of both channels and both channel modes are within 7 counts of the nominal ones, and the spans within 6 % of them.
On the virtual device, which has the offsets of that 2C72, it finds the middles within 8 of the values there and the spans within 0.2 %.

Seen on the 2C72 above (2026-12-18, `c55e5aa`), each channel calibrated alone with its probe shorted, the other channel off:
the start message was there before the first run, and both runs passed.
The middles it found differ from `bias_zero` by what the table above has, the other way:
in counts at the span found, CH1 alone -3.5, -2.4, 0.0, -0.9, -0.9, -1.8, -0.8, -0.9, -0.8, -0.9 from 10 mV/div to 10 V/div, CH1 with both on -2.0, -0.5, -4.2, -1.8, -1.4, -2.0, -1.2, -2.4, -1.7, -1.3;
CH2 alone -4.9 at 10 mV/div, +1.1 at 50 mV/div, -1.8 at 500 mV/div, 0.0 at 2 V/div and -0.7 at 10 V/div.
The spans are 1 to 2 % below those of `bias_up` with one channel on (508 for 512 at 10 mV/div, 10206 for 10368 at 200 mV/div, 2039 for 2080 at 2 V/div), and 2 to 4 % below with both (510 for 527 at 10 mV/div).
The GND levels are -116 and -113, for -116 and -111 there.
Then the mean of CH1, its probe shorted, at positions -4, -2.4, 0, 2.4 and 4 divisions, at 10 mV, 50 mV, 200 mV, 500 mV, 2 V and 10 V/div, alone and with both on:
within 1.3 counts of 0 V at all of them, within 0.4 below 4 divisions up.
At 4 divisions up the trace is 0.1 to 1.3 counts below 0 V, the most with both on:
the offset DAC moves the trace a little less there than the straight line through -60 and +60 says.
With both on at 2 V/div and 10 V/div it is 0.3 to 0.6 counts below 0 V at every position.
With the spans of `bias_up` it would be 2 to 4 counts off at 4 divisions.
The line with coupling GND, the time a run takes and a run refused with a signal at the input were seen since, see [HISTORY.md](../HISTORY.md).

The paragraphs below are of the builds before, which added to `bias_zero` what brought the mean to 128, by the span of `CaliResult`, and refused a mean more than 15 counts from 128.

Seen on a 2C72 before that was so, with the test signal through a 10X probe on channel 1 (0 V to 0.2 V at the input):
it failed, and the low level of the signal was 0.48 division below the zero mark at 200 mV/div afterwards, 0.20 at 500 mV/div and 0.08 at 1 V/div.
Seen on a device with channel 2 on alone: 11 s, channel 2 within 0.1 counts afterwards and channel 1 as it was, within 0.5.

Seen on that device, with the same on the inputs (both times are of before the waits and the sample rates below):
it takes 18 s, adds between -155 and +40 to the offset DAC values, and leaves half a count at the most in its own last capture.
Measured again afterwards as for the table above, the mean is within 0.2 counts of 128 on channel 1 at every V/div, alone and with both on, and within 0.4 on channel 2, but for 0.9 at 10 mV/div with both on.

Seen on a device, a 2C72 whose record has the flags 1 and 0 and the corrections -6 and 6, with the open firmware and channel 1 alone at 50 mV/div, the capture read from an even address:
the mean of the samples at the even addresses less that of the ones at the odd addresses, in counts, for samples at a level, which the test signal and the three couplings gave.

| Level | 250 MS/s | 200 MS/s |
| --- | --- | --- |
| 17, GND | 6.7 | 8.8 |
| 88 | 7.6 | 8.5 |
| 134 | 6.8 | 8.2 |
| 171 | 5.9 | 7.5 |
| 217 | 5.1 | 7.7 |

So the -6 belongs to the samples at the even addresses when the flag is 1;
the difference is an offset in the main, a little less at the top;
the self-calibration measured it at 250 MS/s (its step 4 is at 200 ns/div);
and at 500 ns/div, 200 MS/s, 2 to 3 counts are left, a pixel of the stock screen.
No teeth are seen on the trace of the open firmware with the -6 taken off, at either rate.
Channel 2 alone works too.
Its difference, seen on the same 2C72 with the open firmware (2026-12-18), the test signal through a 10X probe at 500 mV/div and 500 ns/div, a capture read with `WAV:RAW?` and `WAV:DATA?`:
the samples at the odd addresses less those at the even ones, at the low level (128) and the high one (219), were -8.5 and -7.4 counts at 200 MS/s with the limit of 250 MS/s, -8.7 and -7.5 with that of 200 MS/s, -7.6 and -6.9 at 142.9 MS/s and -7.9 and -7.3 at 76.9 MS/s;
with the corrections of its zero calibration, -0.6 to +1.5 counts.

The open firmware measures the two halves itself in its zero calibration (`Fpga::measure_interleave`), with the input at 0 V and the trace at the middle, at every V/div with the channel alone and at three of the four sample rates that the limits give, 200, 142.9 and 76.9 MS/s:
what brings the samples at the even addresses to the middle, and what the ones at the odd addresses.
It keeps the difference of the two by sample rate, the mean over the V/div, and the mean of the two by sample rate and V/div.
It adds both, in place of the value of the record, which it does not use, as whole counts whose difference is the nearest to the one measured (`Halves::counts` in `src/record.rs`);
`CAL:ZERO:INT?` tells what was measured.
Neither half is where the channel is without the interleaved sampling:
with one value added to one half, as the stock firmware does it, the trace is 3 to 5 counts below 0 V.

At 250 MS/s, over every grade of the ADC, the halves are not measured: 250 MS/s gets what was found at 200 MS/s (`INTERLEAVE_UNMEASURED`, `INTERLEAVE_LIKE`).
Seen on a 2C72 (2026-12-18), input shorted at the BNC: at 250 MS/s the mean of the even half jumps from one capture to the next, by 2.2 counts at 500 mV/div and 2.7 at 10 mV/div in 15 captures, and its codes with it (126 to 130 in one capture, with few of 128, 130 to 132 in another);
at the other rates the means stay within 0.7 counts.
In one run, with clip leads, the difference of the halves was 6.0 to 7.9 counts by V/div at 250 MS/s and 7.8 to 8.3 at 200 MS/s, and the mean of the two at 250 MS/s 0.15 to 1.0 counts above that at 200 MS/s.
With the values of 200 MS/s, after a run with the BNC shorted, the trace at 250 MS/s was 0.5 to 1.9 counts below 0 V in five captures, and the even samples 1.3 to 2.0 counts below the odd ones, at 10 and at 500 mV/div;
at the three rates that are measured, within 0.75 counts of 0 V, and the halves within 0.7 counts of each other.
On a 2D42 (2026-12-20), inputs open, at 10 mV/div, 12 captures each:
at 250 MS/s the odd samples less the even ones were -2.61 counts for CH1 and -1.82 for CH2, against -4.99 and -5.14 at 200 MS/s;
they did not jump as on the 2C72, standard deviation 0.24 and 0.28 counts, against 0.05 to 0.18 at the other rates.
So the values of 200 MS/s put the halves 1.7 and 3.1 counts apart the other way at 250 MS/s on this device.

It takes one capture at each sample rate and V/div.
A half whose samples have a standard deviation of more than `ZERO_NOISE` ends the run, as any failure does.
With the interleaved sampling the standard deviation is always that of each half:
the 7 to 9 counts between the halves alone make 4 of all the samples, which failed every run on a 2C72 with the inputs open at coupling GND (2026-12-18).
Until 2026-12-18 it took two, and a half whose means in them were more than 2 counts apart (`INTERLEAVE_AGREE`), as a hum makes them, which looks flat at 200 ns/div, was not measured:
the channel kept what it had of the halves before and the rest of what the run found, with `CAL:ZERO` error `101`.
Since then the check is in `Fpga::measure_clocks`, which takes two captures at 200 ns/div at every fast clock and V/div just before:
a channel whose means in them are more than 2 counts apart (`CLOCK_AGREE`) ends the run.
On the virtual device a hum of 50 Hz, 4 mV peak to peak, passes `ZERO_NOISE` at 10 mV/div, and without that check spoils the shifts at the fast clocks.

Noise of the leads, seen on a 2C72 (2026-12-18) and reported on a 2D42 (issue 9).
With the inputs shorted by a clip lead on the BNC, at 10 mV/div and in raw counts, the captures spanned 56 to 71 counts at 1 ms/div and 64 to 86 at 200 ns/div with the interleaved sampling, standard deviation 6 and 8;
with the leads lifted off the desk 39 to 45 and 50 to 68, standard deviation 3.4 and 5 to 7.
The bandwidth limit roughly halves it.
Up to then a capture of more than 40 counts from the lowest sample to the highest was refused, at both steps, and both devices failed:
the 2C72 at the zero, the 2D42, quieter at 1 ms/div, at the halves.
The noise itself averages out: the mean of a capture was the same within 0.6 counts in three captures.
But the leads also pick up something near half the sample rate, which moves one half against the other:
at 10 mV/div their difference was 8.9, 8.5, 6.6 and 10.5 counts at the four rates with the leads on the desk, 7.7, 8.6, 6.1 and 10.7 with them in the air, and 6.6, 8.3, 7.1 and 7.7 with the BNC shorted.
With the bandwidth limit on it was 5.8, 9.2, 7.2 and 8.2 with the leads on the desk, and the same as without it with the BNC shorted (6.8, 8.5, 7.2, 7.6).
The difference that is kept is the mean over the ten V/div, at most of which the pickup is too small to count.

With the standard deviation in place of the span, the same 2C72, CH1 alone with the clip lead held off the desk, passed:
the halves were 6.7, 8.0, 7.0 and 8.1 counts apart at the four rates, and the mean at 200 ns/div, 10 mV/div with the interleaved sampling within 0.5 counts of 0 V at each rate.
With the BNC shorted, it ended with `101` at 500 mV/div, 250 MS/s:
the means of the even half in the two captures were 1.9 counts apart, the jumps described above.
Without the measurement at 250 MS/s it passed with the BNC shorted: the halves 8.1, 7.2 and 7.5 counts apart at 200, 142.9 and 76.9 MS/s.
With nothing connected to the input, on USB, the same: standard deviation 0.5 counts at 1 ms/div, the middles of the BNC shorted, and the halves 8.1, 7.3 and 7.5 counts apart.

On the 2D42 of issue 9 (reported, 2026-12-18) the noise came from the computer at the other end of the USB cable, through the loop of the shorted clip leads:
bursts of a ring at about 29 MHz, 0.3 to 0.5 us long, two 2 us apart every 10 us, which reach both ends of the ADC's range at 10 mV/div.
Powered by its battery or by a phone charger the scope had none; from a laptop, also one on its own battery, always.
The standard deviation was 16 to 19 counts at 1 ms/div and 16 to 23 at 200 ns/div, and at 200 ns/div, where a capture holds a part of a burst, the mean was up to 2.5 counts off that with nothing connected.
Such an input is refused, rightly.
With nothing connected the inputs had 1 to 5 mV peak to peak at every rate, and the whole run passed on USB.
Seen on it again (2026-12-20, `c8c6c2e`) with the inputs open on the USB of a laptop:
the run passed, the halves 4.4, 3.2 and 3.2 counts apart for CH1 and 4.9, 3.3 and 3.3 for CH2 at 200, 142.9 and 76.9 MS/s;
a probe on CH1 shorted with its clip caught the bursts, 77 mV peak to peak at 10 mV/div, and the run failed by `ZERO_NOISE`.

Until 2026-12-18 `ZERO_NOISE` was 16 counts, for shorted clip leads, and a run that failed by it ended with `Zeroed::Noisy`, `CAL:ZERO` error `102`.
Since then the inputs are left open, whose standard deviation is 0.5 counts on the 2C72 and about 2 on the 2D42 of issue 9 from its 1 to 5 mV peak to peak;
a higher one is a probe on the input, noise or a signal, and fails as any other input that is not at 0 V does, `-340`.
Every message of a failure tells to disconnect the probes.

Seen on the same device, channel 1, the input at 0 V, why it is by V/div and by sample rate (`WAV:RAW?`, counts from the middle; the zero calibrated at 1 ms/div):

| | 250 MS/s | 200 MS/s | 142.9 MS/s | 76.9 MS/s |
| --- | --- | --- | --- | --- |
| Even less odd, all V/div | 6.3 to 6.8 | 8.2 to 8.6 | 7.3 to 7.6 | 7.6 to 7.9 |
| Mean of the two, 500 mV/div | -1.5 | -0.3 | 0.6 | 1.5 |
| Mean of the two, 10 V/div | 2.0 | 2.2 | 2.2 | 2.6 |

The mean stays so for 7 s after the V/div was changed, so it is not the input that settles.
It is the lowest at 10 and 500 mV/div and the highest at 200 mV/div and 10 V/div.
The builds before this measured at 500 mV/div alone, and at 200 MS/s both times once the limit of the sample rate was on by default:
the trace was up to 2.8 counts off 0 V, and at 250 MS/s the halves 1.2 to 1.7 counts apart.

Measured again with the correction by V/div and by sample rate, channel 1 at 200 and at 500 ns/div, every V/div and every limit of the sample rate:
the mean is within 0.8 counts of 0 V, and the halves are within 0.7 counts of each other, about what whole counts allow.
The zero calibration took 26 s with one channel on then; it does both channels since, in about 70 s.

Without the interleaved sampling the trace was below 0 V at 1 us/div, 100 MS/s, 0.2 to 1.8 counts, the most at 10 and 500 mV/div, and 0.9 at the most at 71.4 and 38.5 MS/s:
the clock of the FPGA moves 0 V, which the corrections of the halves have in them.
Corrected since, see "At the fast clocks" below.
The difference by level is not corrected.

After another V/div the zero calibration waits 0.4 s (`SCALE_SETTLE`): at 10 and 500 mV/div the input was seen to take 0.35 s to settle.

The trigger level is corrected for the gain and the zero of the channel (`Fpga::trigger_level`), but not for the difference between the two halves of the ADC.

## On external power

0 V moves when the scope is powered by USB, from a computer or from a charger.
Reported on the 2D42 of issue 9 (2026-12-18): a zero calibration made on the battery is off on USB by 0.1 to 4.8 counts, the most at 10 mV/div and 500 mV/div, on both channels, and one made on USB is within 0.2 counts there.
Seen on a 2C72 (2026-12-18), channel 1 at 10 mV/div with the BNC shorted and DC coupling, the zero calibrated on USB, a full battery that was not charging:
the mean is -1 mV on the battery and 0 mV on USB.
So it is not the charge current, nor the heat of the charge.

- With a USB cable without its 5 V line, the computer's ground and the data lines connected, the trace does not move:
  it is not the ground of the computer, nor a current through the ground of the cable.
- From a phone charger it moves as from a computer.
- It moves at once when the cable is put in, and back at once when it is pulled out: not a drift.
- With coupling GND it does not move.

The zero calibration was run with both channels on, first on the battery and then on USB, on that 2C72 (2026-12-18).
What it found of the middle (`CAL:ZERO:OFFS?`), on USB less on the battery, in offset DAC steps and in counts (CH2 had a 10X probe, so above 1 V/div it was not read):

| V/div | CH1 alone | CH1, both on | CH2 alone | CH2, both on |
| --- | --- | --- | --- | --- |
| 10 mV | -23 (-4.5) | -23 (-4.5) | -22 (-4.3) | -23 (-4.5) |
| 20 mV | -23 (-2.3) | -27 (-2.7) | -26 (-2.6) | -27 (-2.7) |
| 50 mV | -25 (-1.0) | -25 (-1.0) | -30 (-1.2) | -30 (-1.2) |
| 100 mV | -35 (-0.7) | -35 (-0.7) | -45 (-0.9) | -50 (-1.0) |
| 200 mV | 0 (0.0) | 0 (0.0) | -81 (-0.8) | -91 (-0.9) |
| 500 mV | -21 (-4.1) | -23 (-4.5) | -24 (-4.7) | -24 (-4.7) |
| 1 V | -24 (-2.4) | -26 (-2.6) | -27 (-2.7) | -27 (-2.7) |
| 2 V | -22 (-1.1) | -22 (-1.1) | | |
| 5 V | -20 (-0.4) | -40 (-0.8) | | |
| 10 V | 0 (0.0) | -50 (-0.5) | | |

The spans were the same, and the level with coupling GND 1 count higher on both channels, which is the rounding of the whole counts it is kept in:
with coupling GND the trace does not move when the cable is put in or pulled out (seen on the 2C72).
Where a division is few offset DAC steps (10 mV, 20 mV, 500 mV, 1 V/div) the shift is -21 to -27 steps;
where it is many, the middle is found to about half a count, 25 to 50 steps, and the shift is lost in that.
So the shift is the same number of offset DAC steps at every V/div and in both channel modes, and not the same voltage at the input.
G: it is in the offset DAC or where its output is added, which coupling GND leaves out (the offset does not move the samples there, see `Fpga::correction`), and not at the input.
The 4.8 counts at 10 mV/div of the 2D42 are about 25 steps.

What the firmware does with it (`Fpga::power_shift`): the record of the zero calibration says which supply it was made on (`record::Zero`'s `power`), and on the other supply the middle of each channel gets a shift, the same at every V/div:
-23 steps on USB (`POWER_SHIFT`), or +23 on the battery, until the zero calibration was run on both.
Run on the other supply, it takes what was found before over to its supply with the shift, and finds everything anew.
Then it measures the shift of each channel from the differences of the middle, weighted by the inverse square of the span, so that 10 mV/div and 500 mV/div count the most (`Fpga::measure_shift`).
The supply is PC1 (`usb::external_power`); the task writes the offsets again when it changes.
A record of an older build does not say its supply and gets no shift.

Seen on the same 2C72 with it (2026-12-18), both channels on, nothing connected to the inputs, 10 mV/div.
The zero calibration run on USB (`Done: CH1, CH2, USB`, `CAL:ZERO:POW?` `EXT,EXT,NAN,NAN`): -0.2 and +0.1 counts on USB.
The cable pulled: the offsets went from those found to 23 steps more (`scope: external power false, offsets 33420 33380`), and the console's whole-count means (`scope: status`) stayed 127 to 128 on both channels, where without the shift they would move by about 4.5 counts.
Then run on the battery (`Done: CH1, CH2`): it measured -23 and -24 steps for CH1 and CH2.
The cable put in (`EXT,BATT,-23,-24`): the offsets went back to 33397 and 33356, those found on USB less the shift, and the means were -0.1 and -0.2 counts at 10 mV/div, 0.0 and -0.4 counts at 500 mV/div.
The default of -23 is within a step of what was measured, 0.2 counts at 10 mV/div: one zero calibration on either supply is enough on this device.

### The level with coupling GND by channel mode

Seen on the 2C72 (2026-12-18), nothing at the inputs, on USB, the zero calibrated on the battery, which measured the level with coupling GND with both channels on only (-117 and -114):
with CH1 alone the trace with coupling GND was 1.9 to 2.0 counts above that with DC and AC coupling (0.0 to 0.4) at every V/div, and with both on 0.4 counts for CH1 and 0.8 for CH2.
So with a channel alone the samples are higher than with both:
about 1.5 counts for CH1 (-115.1 for -116.6) and 0.4 for CH2 (-112.8 for -113.2), which the stock self-calibration does not measure either (it has `ch1 gnd` and `ch2 gnd` with both on only).
The zero calibration measures the level in both channel modes since then (`gnd` of `record::Zero`, by channel mode), and `Fpga::gnd_level` takes the one of the channel mode that is set, or the one with both on if the channel was not measured alone.
The level is kept and applied in whole counts (`Correction::shift`), so the trace with coupling GND is within half a count of 0 V, and what the input moves meanwhile.

Seen with it on the same 2C72 (2026-12-18), the zero calibrated on USB with both channels on (`CAL:ZERO:GND?` -116,-113 with both, -115,-113 alone), nothing at the inputs, at every V/div:
with coupling GND -0.3 counts for CH1 and -0.1 to -0.4 for CH2 with both on, -0.1 for CH1 alone and +0.1 to +0.2 for CH2 alone;
with DC and AC coupling -0.5 to +0.4 counts.

## At the fast clocks

0 V moves with the clock of the FPGA (`c8 07`, see "Register 0f and `c8 07`, the sample rate" in `fpga.md`), not with the sample rate.
The zero calibration finds the middle at 1 ms/div, where the clock is 10 MHz, as at every time base from 10 us/div on.
From 5 us/div down the clock is 100 MHz, 125 MHz below 500 ns/div without a limit of the sample rate, and 71.4 or 38.5 MHz where a limit slows it down (`Settings::clock`).
Seen on a 2C72 (2026-12-18), nothing connected to the inputs, the interleaved sampling off, on USB:
the mean at a fast clock less that at 10 us/div, in counts, at 10 mV/div;
at 500 mV/div it is within 0.4 counts of these:

| Clock | Time bases | CH1, both on | CH2, both on | CH1 alone |
| --- | --- | --- | --- | --- |
| 125 MHz | 200 ns/div and below, no limit | -3.6 | -4.3 | -1.2 |
| 100 MHz | 5 us/div to 500 ns/div | -3.0 | -2.2 | -1.3 |
| 71.4 MHz | 1 us/div and below, limit 142.9 MS/s | -1.5 | -2.1 | -1.0 |
| 38.5 MHz | 2 us/div and below, limit 76.9 MS/s | -0.4 | -0.6 | -0.4 |

At 5 us/div (20 MS/s), 2 us/div (50 MS/s) and 1 us/div (100 MS/s) it is the same: all have the clock of 100 MHz.
It is there 0.15 s after the time base was changed and stays: not a drift.
By V/div, CH1 with both on at 100 MHz, in counts:

| | 10 mV | 20 mV | 50 mV | 100 mV | 200 mV | 500 mV | 1 V | 2 V | 5 V | 10 V |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| CH1, both on | -3.1 | -1.9 | -1.2 | -1.3 | -1.3 | -3.1 | -2.4 | -1.6 | -1.3 | -1.1 |
| CH2, both on | -2.3 | -0.7 | -0.2 | -0.2 | -0.1 | -2.5 | -0.9 | -0.5 | -0.2 | -0.1 |
| CH1 alone | -1.5 | -0.6 | -0.6 | -0.6 | -0.5 | -1.1 | -0.8 | -0.6 | -0.4 | -0.5 |

Neither a voltage at the input nor a number of offset DAC steps, as on external power:
least squares of the two together, a number of steps and a number of counts at every V/div, leave 0.34 counts at the most.
CH1 with both on: -10.5 steps and -1.1 counts; CH2: -12.4 steps and +0.1 counts; CH1 alone: -4.4 steps and -0.4 counts.
G: a part in the offset DAC or where its output is added, and a part in the ADC.

On the battery (the same 2C72, the zero calibrated on USB), the same within 0.4 counts with both channels on;
with CH1 alone at 100 MHz 0.5 to 0.9 counts more (-1.8, -0.8 and -1.9 counts at 10 mV, 200 mV and 500 mV/div, against -1.3, -0.3 and -1.0 on USB, each the mean of four switches between 10 and 5 us/div within 0.1 counts).

With coupling GND, which leaves the offset DAC out, the samples move the other way:
at 10 mV/div with both channels on, +0.8 counts for CH1 and +1.8 for CH2 at 100 MHz, and +0.4 for CH1 alone.
After the level at 10 MHz, the zero calibration measures what they are higher at each fast clock, two captures each, with the same `Fpga::measure_clocks`, in both channel modes (`Fpga::find_gnd`, `gnd_clock` of `record::Zero`, in tenths of a count).
`Fpga::gnd_level` adds it to the level at a fast clock without the interleaved sampling, and rounds the sum to the whole count that `Correction::shift` takes.

With the interleaved sampling the level is another again.
Seen on the 2C72 (2026-12-18), CH1 alone, coupling GND, 10 mV/div, the samples as the FPGA gives them (`WAV:RAW?`), counts from the middle:

| Sample rate | Even | Odd | Mean | Without it, same clock |
| --- | --- | --- | --- | --- |
| 250 MS/s | -106.7 | -113.2 | -110.0 | -112.9 |
| 200 MS/s | -107.0 | -116.0 | -111.5 | -115.0 |
| 142.9 MS/s | -108.0 | -116.2 | -112.1 | -115.2 |
| 76.9 MS/s | -108.0 | -116.5 | -112.2 | -115.3 |

The halves are 9 counts apart, as at the middle (8.6), so their correction takes the teeth away;
but their mean is 3 to 3.5 counts above the level without the interleaved sampling, where with the input at the middle it is the same within 0.2 counts.
Until then the trace with coupling GND was 3.5 counts above 0 V at 200 MS/s and 5 at 250 MS/s.
After the level of a channel alone, the zero calibration measures the mean of its samples with the interleaved sampling at the three rates of the halves, as the FPGA gives them (`measure_clocks` with `interleave`).
It keeps what that mean is above the level without the interleaved sampling at the same clock (`gnd_interleave` of `record::Zero`).
`Fpga::gnd_level` adds it to the level at that clock (`gnd_clock`), and the mean of the correction of the halves at the V/div that is set, which the samples get too.
250 MS/s, not measured, gets the level at its clock, 125 MHz, and what 200 MS/s is above its own:
with the values of the table, -112.9 + 3.5 = -109.4 for -110.0, where the value of 200 MS/s would be 1.5 counts off.

What the firmware does with it (`Fpga::measure_clocks`, `Fpga::fit_clocks`):
at every V/div and in every channel mode, after the middle and the span are found, the zero calibration takes two captures at each fast clock, at 200 ns/div with each limit of `RateLimit::ALL` and the interleaved sampling off, and keeps their mean.
After the last V/div it fits by least squares, for each channel and clock, the number of offset DAC steps and the number of tenths of a count that bring the means to the middle (`record::Shift::fit`), and saves the two as signed bytes (`clock` of `record::Zero`):
a value by V/div would not fit into a record (`record::LONGEST`).
It measures 50 ms after the clock is set (`CLOCK_SETTLE`).
After the calibration, the trace at 10 mV/div stays steadily, in four repeats each, 1.2 to 1.5 counts low at 125 MHz for CH2, and up to +1.4 at 38.5 MHz and +1.1 at 71.4 MHz for CH1 alone (seen on the 2C72 on USB, 2026-12-18).
Waiting 150 ms instead, in case 0 V was still settling from the clock measured before, made these at most 0.4 counts smaller, within what 0 V wanders over minutes, for 11 s more of calibration;
the cause is not known.
A capture without the interleaved sampling at a fast clock gets the steps plus the tenths of a count in the steps of its V/div added to the offset DAC value of the middle (`Fpga::clock_shift`, `Fpga::bias`);
the time base writes the offsets again.
With the interleaved sampling nothing is added: the corrections of the halves are measured at these clocks and have the shift in them.
A clock whose captures are noisy or differ, or that has no fit, ends the run, and both channels keep all that they had.
It is the same on both supplies: the zero calibration measures it on the one it runs on.
It made the zero calibration of the builds of 2026-12-18, which did only the channels that were on, longer by about 0.6 s for each V/div and channel mode:
on the 2C72 it took 41 s with one channel on, 28 s before, and 63 s with both;
with the level with coupling GND at the fast clocks and with the interleaved sampling (record version 4), 42 s and 67 s.
`CAL:ZERO:CLOC?` tells what is added at the present V/div.

Seen on the same 2C72 with it (2026-12-18), on the battery, nothing connected to the inputs, after a zero calibration with both channels on:
at 10 mV/div with both channels on, `CAL:ZERO:CLOC?` gave 19, 15, 9 and 5 steps for CH1 at 125, 100, 71.4 and 38.5 MHz, and 23, 13, 13 and 6 for CH2.
The mean at every time base from 5 us/div to 200 ns/div with each limit of the sample rate, at 10 mV, 200 mV and 500 mV/div, with both channels on and with each alone, the interleaved sampling on:
within 0.5 counts of 0 V at 100 and 71.4 MHz but for CH1 at 500 mV/div with both on (-0.9), where 10 us/div was -0.2 to -0.3;
+0.5 to +1.0 counts at 38.5 MHz, 10 and 500 mV/div, both on and CH2 alone, and +0.3 a few minutes later;
at 125 MHz CH1 within 0.2 counts, CH2 1.0 to 1.5 counts below at every V/div, steadily, from 0.15 s after the switch on.
Before, -3 counts at 10 mV/div.
The level at a fast clock wanders by about half a count over minutes; at 125 MHz each half of the ADC is above its rating.
A calibration of CH1 alone after it found its shifts within a step of the first, and kept those of CH2.

On USB power, the same 2C72 (2026-12-18): with the calibration made on the battery, 0 V at the fast clocks was within -0.4 to +1.05 counts, a channel alone 0.5 to 1 count high at 10 mV/div.
A zero calibration on USB, both channels on, found 0 to 4 steps less than on the battery (10 mV/div, both on: CH1 16, 13, 7, 3; CH2 22, 11, 12, 5; alone CH1 7, 8, 6, 0, CH2 16, 10, 9, 3) and the shift of USB power -24 and -26.
After it, within -0.7 to +0.6 counts at 100, 71.4 and 38.5 MHz, but one point of CH1 alone (+1.0 at 1 us/div, 10 mV/div), and CH2 again 1.4 to 1.5 counts below at 125 MHz, in both channel modes:
that one is steady on both supplies and after both runs, so what the calibration measures there is not what a running capture has.
Not known why.

## The self-calibration (`0x080177fc`)

Started from the Utility menu (`0x08020f58`) and by USB scope setting `0x17` (`0x080320b4`).
**[C]**, all of it:

1. Run if stopped.
   Remember both scales and the time base.
   Time base index 7 (1 us).
   Trigger item +30 to 1.
   Normal mode.
   Show `Calibrating`.
   Both couplings to 1.
2. For `chn_mode` 0 and 1, for `ch` 0 and 1: turn on channel 1 alone (`0x080175c4`), channel 2 alone (`0x080175f2`) or both (`0x08017620`).
   For the scale 9 down to 0, if the channel is on, for the targets +100, -100 and 0 in this order:
   - Binary search for the offset DAC value between 0 and 65535: write it to register 0a or 0c, wait 50 ms, start a capture (`0x08010320`), wait for it, take the mean of 1200 samples (`0x0801460c`), and compare it with the target.
     Within 2: done.
     The same value five times in a row: the search starts again with one bound reset.
   - Store the value in `bias_up`, `bias_dn` or `bias_zero`.
   - Key code 3 at any time aborts and restores the settings.
3. Both channels on, coupling GND, positions 0, 50 ms, one capture: the means of the two channels go to offsets 480 and 484.
4. For each channel alone, time base index 5 (200 ns, 250 MS/s), position 0, coupling 0, 50 ms (`0x0801775e`);
   the V/div is not set, so it is the one step 2 left: 10 mV/div, its last scale **[G]**.
   One capture: read 200 samples from address `2 * E - 1000`, which is even (`0x0801347c`), and in `0x0801ce30` take the mean of the even and of the odd ones, each a whole number (the sum divided by 100 and truncated), and from each `(mean - 128) * g` as a whole number.
   The half whose value is the farther from the position gets the correction, the other one less it:
   the odd half with flag 0 if it is as far or farther, the even half with flag 1 if not.
   So the far half is brought to the near one, and the near one stays where it is.
   Then the valid byte at 500.
5. Write `CaliResult` to the UFM (`0x08015690` with 0) and to `0x0806f000`.
6. `Calibration Completed`, `Press any key to exit`, unless started from USB.
   Restore scales and time base.

Writing the UFM (`0x08015690`): read the whole record and replace the part.
Then `74 08 00 00` (enable), poll busy, `0e 08 00 00` (erase UFM), poll busy, 50 ms;
enable again, `47` (address to UFM), 50 ms;
48 times `c9 00 00 01` plus 16 bytes with a poll of busy after each;
`26 00 00` (disable), 8 times `ff`.

### Reading the UFM (`0x080157e8`)

Every frame has PB4 low from its first byte to its last (`0x08018072` writes `BRR`, `0x0801806c` `BSRR`, both with bit 4 of port B).
**[C]**, all of it:

1. `74 08 00 00` (`0x0801eb6c`): enable, transparent, so the FPGA goes on working.
2. Status (`0x0801ea06`): `3c 00 00 00`, then four bytes read with `00` sent, the first the highest.
   While bit 12, busy, is set: a frame of 8 times `ff` (`0x0801ed74`), the text `MachXO2->BUSY`, and the status again.
   No limit.
3. `47 00 00 00` (`0x0801eaaa`): address to the start of the UFM.
4. One frame (`0x0801ec5c`): `ca 10 00 31`, read 49 pages;
   16 bytes read and dropped, the dummy page;
   then 768 bytes read, `00` sent for each, of which the first 760 are kept.
5. `26 00 00` (`0x0801e9dc`): disable.
   Then 8 times `ff`.

`src/ufm.rs` does the same, with a limit of 100 status reads 1 ms apart, and keeps all 768 bytes.

This firmware reads them once, at start-up, and keeps them in RAM (`fpga::CALIBRATION`).
They are printed on the console then, and the query `DIAG:UFM?` sends them as they were read, without reading the UFM again:
`tools/scpi.py --ufm ufm.bin` saves them to a file.
The virtual device answers with the record it makes up (`src/sim/ufm.rs`).

Seen on a device, a 2C72, with `src/ufm.rs`: three starts gave the same 768 bytes, the status was not busy, and the record decodes with the layout above:

- The three flags at 756 to 758 are 1.
  Bytes 760 to 767 are `9c c6 00 20` twice, an address in RAM: what was behind the record on the stack of the firmware that wrote it.
- `CaliResult` is the same as the copy at `0x0806f000` in the dumps of this unit, as far as that was decoded above: `bias_zero[0][0]`, the tail.
- `volt_cali_data`, which no dump of the MCU's flash of this unit has:
  1.0361 for the scales 0 to 4 and 1.0566 for 5 to 9 of channel 1 alone, 1.0313 and 1.0566 for channel 2 alone, 1.0625 and 1.0771, 1.0625 and 1.0869 with both on.
  Eight numbers again, as on the 2D72.
- `dds_cali_flag` 0, with 1.0 and 0.0 as the factors: the C models have no generator to calibrate.
  `A_Cal_Factor` 1.0986, which is the factor seen in [uart-2c72.md](uart-2c72.md).
  `DCMA_Cal_Factor` and `ACMA_Cal_Factor` 1.0, the flag between them `ff`.
- Bytes that are padding of the structures are `ff` in places (`01 ff ff ff` for a flag), and the serial number is followed by zeros and then `ff`.

The calibration uses no signal: it moves the trace with the offset DAC and looks at the ADC.
The inputs are to be left open or shorted (open in this firmware's zero calibration): a signal on them would spoil the means.
**[G]** from what it measures; the menu text that tells the user was not looked for.

## What can be rebuilt

- `CaliResult`, all of it, by running the self-calibration.
  An open firmware needs the same three numbers per scale, channel and channel mode, and can find them the same way.
  This one finds its own with its zero calibration, and uses none of `CaliResult`.
- `volt_cali_data`: not rebuilt by the device.
  The stock firmware takes it from USB, device setting `0x06`, and saves it (`0x08033564`).
  It is 8 different numbers on the device seen, about 1.05 to 1.12, and can be measured again with a known DC voltage on each channel in each attenuator range, one and two channels on.
  With 1.0 the amplitudes are 5 to 12 % off.
- Generator factors: device setting `0x07`.
  Multimeter: `0x08` (`A_Cal_Factor`), `0x0e` (`DCMA_Cal_Factor`), `0x0f` (`ACMA_Cal_Factor`).
  Each needs a reference to measure against.
- Serial number: device setting `0x09`.
  It is printed on the device, and its end, `-70` or `-40`, is what the firmware makes the model from.
- Device setting `0x0b` writes `CaliResult` values from USB and saves them to `0x0806f000` only.

Before any write to the UFM, or any firmware that might do one, the 768 bytes of the UFM should be read out and kept: nothing else has them.
