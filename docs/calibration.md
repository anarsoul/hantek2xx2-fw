# Calibration

Where the device keeps what is its own, how the stock firmware applies it,
and what can be made anew if it is lost.

Marks: **[C]** certain, read from the code. **[G]** guessed from how a value
is used. Addresses are of the stock application `2021090901` unless they
start with `0x2000`, which are its variables. Nothing here was tried on a
device unless it says so.

## Where it is

In the UFM of the MachXO2, read at every start (`0x080157e8`, from
`0x08036572`) and written by `0x08015690`. One record of 760 bytes; 768 are
read, 48 pages of 16 are written. **[C]**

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

`chn_mode` is 0 with one channel on and 1 with both; `ch` 0 or 1; `volt` the
scale index 0 (10 mV) to 9 (10 V).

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

The 16 bytes: `dmm_dcma_cali_flag` (+0), `DCMA_Cal_Factor` float (+4), a
flag (+8), `ACMA_Cal_Factor` float (+12).

## The copies in the flash of the MCU

After the UFM is read, each part whose flag is not 1 is read from the MCU's
flash instead (`0x08036576` to `0x08036596`): **[C]**

| Part | Page | Read by | Written by |
| --- | --- | --- | --- |
| `CaliResult`, 504 bytes | `0x0806f000` | `0x0801766a` | `0x0801764e`: at the end of the self-calibration and by USB device setting `0x0b` |
| `CaliParam`, 236 bytes | `0x08059800` | `0x08014a60` | not found in this version |
| The 16 bytes | `0x0805c000` | `0x08014ac4` | not found in this version |

So `0x0806f000` is a second copy of `CaliResult` only, used only if the
UFM says it has none. **A backup of the MCU's flash does not hold the gains,
the serial number or the factors of the multimeter and the generator of a
device that keeps them in the UFM**: on the 2C72 dumps `0x08059800` and
`0x0805c000` are blank.

What the dumps show:

- The five dumps of the one 2C72 have the same `0x0806f000`, and it decodes
  with the layout above: `bias_zero[0][0]` = 33407, 33983, 35711, 38655,
  44543, then 33399, 33967, 35135, 38655, 44543 for the scales with the
  attenuator (the last five as its UFM has them, seen on the device);
  `bias_up - bias_zero` = 512, 1024, 2560, 5184, 10368, in step with the
  scales 10, 20, 50, 100, 200 mV. Tail: gnd -116 and -111, interleave flags
  1 and 0, corrections -6 and 6, valid 1.
- The two dumps of the 2D72 (the same device, serial `CN19010072001598-70`)
  have `0x08059800` filled: `volt_cali_data` 1.0537 for the scales 0 to 4
  and 1.0869 for 5 to 9 of channel 1 alone, 1.0537 and 1.0801 for channel 2
  alone, 1.0713 and 1.1025, 1.0801 and 1.1182 with both on;
  `dds_cali_data` 0.8867, `dds_horiz_cali_data` -0.0172, `A_Cal_Factor`
  1.0732. So the factory measures one gain for each of the two attenuator
  settings, per channel and channel mode: 8 numbers.
- Its `0x0806f000` does not fit the layout above: the numbers come in
  threes (54079, 43775, 33407: up, zero, down). It was written by an older
  firmware with another layout and is not used any more if the UFM has a
  `CaliResult`. **[G]**

## How it is applied

Offset DAC (`0x0800effc` channel 1, `0x0800f244` channel 2). With `p` the
position in screen units, -100 to 100, negated if the channel is inverted
(`0x2000cc88[ch]`), and `m` = channels on less 1:

    p >= 0:  dac = bias_zero[m][ch][v] + p * (bias_up[m][ch][v] - bias_zero[m][ch][v]) / 100
    p <  0:  dac = bias_zero[m][ch][v] + p * (bias_zero[m][ch][v] - bias_dn[m][ch][v]) / 100

written as 16 bits to register 0a or 0c. **[C]** The offset is made by the
FPGA from that number; whether as PWM or as a serial DAC is not visible
from the MCU. A flag, `0x2000ccde`, would map -100..100 straight to
0..65535; nothing sets it.

Samples for USB (`0x0801cb50`), `raw` the byte from the FPGA, `pos` the
position of the channel, `g = volt_cali_data[m][ch][v]`:

    one channel on:   y = (raw - pos - 128) * g + pos + 128
    both channels on: y = (raw - pos - 100) * g + pos + 100

then, with one channel on and the time base index below 7 (interleaved
sampling), `CaliResult[492 + 4 * ch]` is added to every second sample,
after the gain and the conversion of `y` to a whole number: with the
flag at `488 + ch` 1 to the samples at the even addresses, with 0 to the
ones at the odd addresses, whether the start address is even or odd. The
result is limited to 0..255. The same value is used at every time base
below 7, at 250 MS/s and at 200 MS/s (500 ns/div), though it was measured
at 250 MS/s. **[C]** The display path (`0x0801cf94`) was not read to the
end; it uses the same tables.

Seen on a device with both channels on at 500 mV/div, position 0: 0 V
reads 128, as with one channel. Where the 100 comes from is not known.

Seen on a device (a 2C72) with the open firmware, which sets the offset
DAC by the formula above and applies the gain about 128 + `pos`, with
one channel on and with both: at 500 mV/div, 1 V/div and 2 V/div the
test signal reads 0 V to 2 V, within two counts, at every position
tried from -100 to 100, and the trigger is at its edge. With coupling
GND the samples do not move with the offset DAC: they stay at the level
of `ch1 gnd`, so the open firmware adds the position to them to draw
the line where 0 V is.

Seen on the same device: `bias_zero` does not put 0 V at 128 exactly.
The mean of a capture in counts above 128, DC, position 0, channel 1
with its probe shorted and channel 2 with nothing connected, each alone
and with both on:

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

The open firmware has a zero calibration of its own for it
(`Fpga::calibrate_zero`): with the inputs at 0 V it adds to `bias_zero`,
for each of these 30 settings, what brings the mean to 128, and keeps
that in RAM. The record of the UFM is not written. It does so for the
channels that are on when it is started: one that is off is turned on
for the settings with both, and nothing is found for it. A channel
whose mean is more than 15 counts from 128 at some setting
(`ZERO_FAR`) keeps what it had before at all of them: a signal small
enough at the coarse V/div to pass for 0 V would be taken for the zero
there. It keeps what it had of the two halves of the ADC too, see
below, which are not measured from a zero that was not found. Seen on a 2C72 before that was so, with the test signal through
a 10X probe on channel 1 (0 V to 0.2 V at the input): it failed, and
the low level of the signal was 0.48 division below the zero mark at
200 mV/div afterwards, 0.20 at 500 mV/div and 0.08 at 1 V/div. Seen on
a device with channel 2 on alone: 11 s, channel 2 within 0.1 counts
afterwards and channel 1 as it was, within 0.5.

Seen on that device, with the same on the inputs (both times are of
before the waits and the sample rates below): it takes 18 s, adds
between -155 and +40 to the offset DAC values, and leaves half a count
at the most in its own last capture. Measured again afterwards as for
the table above, the mean is within 0.2 counts of 128 on channel 1 at
every V/div, alone and with both on, and within 0.4 on channel 2, but
for 0.9 at 10 mV/div with both on.

Seen on a device, a 2C72 whose record has the flags 1 and 0 and the
corrections -6 and 6, with the open firmware and channel 1 alone at
50 mV/div, the capture read from an even address: the mean of the
samples at the even addresses less that of the ones at the odd addresses,
in counts, for samples at a level, which the test signal and the three
couplings gave.

| Level | 250 MS/s | 200 MS/s |
| --- | --- | --- |
| 17, GND | 6.7 | 8.8 |
| 88 | 7.6 | 8.5 |
| 134 | 6.8 | 8.2 |
| 171 | 5.9 | 7.5 |
| 217 | 5.1 | 7.7 |

So the -6 belongs to the samples at the even addresses when the flag is
1; the difference is an offset in the main, a little less at the top; the
self-calibration measured it at 250 MS/s (its step 4 is at 200 ns/div);
and at 500 ns/div, 200 MS/s, 2 to 3 counts are left, a pixel of the
stock screen. No teeth are seen on the trace of the open firmware with
the -6 taken off, at either rate. Channel 2 alone works too. Its
difference, seen on the same 2C72 with the open firmware (2026-12-18),
the test signal through a 10X probe at 500 mV/div and 500 ns/div, a
capture read with `WAV:RAW?` and `WAV:DATA?`: the samples at the odd
addresses less those at the even ones, at the low level (128) and the
high one (219), were -8.5 and -7.4 counts at 200 MS/s with the limit
of 250 MS/s, -8.7 and -7.5 with that of 200 MS/s, -7.6 and -6.9 at
142.9 MS/s and -7.9 and -7.3 at 76.9 MS/s; with the corrections of its
zero calibration, -0.6 to +1.5 counts.

The open firmware measures the two halves itself in its zero
calibration (`Fpga::measure_interleave`), with the input at 0 V and the
trace at the middle, at every V/div with the channel alone and at each
of the four sample rates that the limits give, 250, 200, 142.9 and
76.9 MS/s: what brings the samples at the even addresses to the middle,
and what the ones at the odd addresses. It keeps the difference of the
two by sample rate, the mean over the V/div, and the mean of the two by
sample rate and V/div. It adds both, in place of the value of the
record, as whole counts whose difference is the nearest to the one
measured (`Halves::counts` in `src/record.rs`); `CAL:ZERO:INT?` tells
what was measured. Neither half is where the channel is without the
interleaved sampling: with one value added to one half, as the stock
firmware does it, the trace is 3 to 5 counts below 0 V.

Seen on the same device, channel 1, the input at 0 V, why it is by V/div
and by sample rate (`WAV:RAW?`, counts from the middle; the zero
calibrated at 1 ms/div):

| | 250 MS/s | 200 MS/s | 142.9 MS/s | 76.9 MS/s |
| --- | --- | --- | --- | --- |
| Even less odd, all V/div | 6.3 to 6.8 | 8.2 to 8.6 | 7.3 to 7.6 | 7.6 to 7.9 |
| Mean of the two, 500 mV/div | -1.5 | -0.3 | 0.6 | 1.5 |
| Mean of the two, 10 V/div | 2.0 | 2.2 | 2.2 | 2.6 |

The mean stays so for 7 s after the V/div was changed, so it is not the
input that settles. It is the lowest at 10 and 500 mV/div and the
highest at 200 mV/div and 10 V/div. The builds before this measured at
500 mV/div alone, and at 200 MS/s both times once the limit of the
sample rate was on by default: the trace was up to 2.8 counts off 0 V,
and at 250 MS/s the halves 1.2 to 1.7 counts apart.

Measured again with the correction by V/div and by sample rate, channel
1 at 200 and at 500 ns/div, every V/div and every limit of the sample
rate: the mean is within 0.8 counts of 0 V, and the halves are within
0.7 counts of each other, about what whole counts allow. The zero
calibration takes 26 s with one channel on.

The same without the interleaved sampling is not corrected: at 1 us/div,
100 MS/s, the trace is 0.2 to 1.8 counts below 0 V, the most at 10 and
500 mV/div, and 0.9 at the most at 71.4 and 38.5 MS/s. Nor is the
difference by level.

After another V/div the zero calibration waits 0.4 s (`SCALE_SETTLE`):
at 10 and 500 mV/div the input was seen to take 0.35 s to settle.

The trigger level is not corrected: register 03 gets the level as it is.

## The self-calibration (`0x080177fc`)

Started from the Utility menu (`0x08020f58`) and by USB scope setting `0x17`
(`0x080320b4`). **[C]**, all of it:

1. Run if stopped. Remember both scales and the time base. Time base index
   7 (1 us). Trigger item +30 to 1. Normal mode. Show `Calibrating`. Both
   couplings to 1.
2. For `chn_mode` 0 and 1, for `ch` 0 and 1: turn on channel 1 alone
   (`0x080175c4`), channel 2 alone (`0x080175f2`) or both (`0x08017620`).
   For the scale 9 down to 0, if the channel is on, for the targets +100,
   -100 and 0 in this order:
   - Binary search for the offset DAC value between 0 and 65535: write it
     to register 0a or 0c, wait 50 ms, start a capture (`0x08010320`), wait
     for it, take the mean of 1200 samples (`0x0801460c`), and compare it
     with the target. Within 2: done. The same value five times in a row:
     the search starts again with one bound reset.
   - Store the value in `bias_up`, `bias_dn` or `bias_zero`.
   - Key code 3 at any time aborts and restores the settings.
3. Both channels on, coupling GND, positions 0, 50 ms, one capture: the
   means of the two channels go to offsets 480 and 484.
4. For each channel alone, time base index 5 (200 ns, 250 MS/s), position
   0, coupling 0, 50 ms (`0x0801775e`); the V/div is not set, so it is
   the one step 2 left: 10 mV/div, its last scale **[G]**. One
   capture: read 200 samples from address `2 * E - 1000`, which is even
   (`0x0801347c`), and in `0x0801ce30` take the mean of the even and of
   the odd ones, each a whole number (the sum divided by 100 and
   truncated), and from each `(mean - 128) * g` as a whole number. The
   half whose value is the farther from the position gets the
   correction, the other one less it: the odd half with flag 0 if it is
   as far or farther, the even half with flag 1 if not. So the far half
   is brought to the near one, and the near one stays where it is. Then
   the valid byte at 500.
5. Write `CaliResult` to the UFM (`0x08015690` with 0) and to
   `0x0806f000`.
6. `Calibration Completed`, `Press any key to exit`, unless started from
   USB. Restore scales and time base.

Writing the UFM (`0x08015690`): read the whole record, replace the part,
then `74 08 00 00` (enable), poll busy, `0e 08 00 00` (erase UFM), poll
busy, 50 ms, enable again, `47` (address to UFM), 50 ms, 48 times
`c9 00 00 01` plus 16 bytes with a poll of busy after each, `26 00 00`
(disable), 8 times `ff`.

### Reading the UFM (`0x080157e8`)

Every frame has PB4 low from its first byte to its last (`0x08018072`
writes `BRR`, `0x0801806c` `BSRR`, both with bit 4 of port B). **[C]**,
all of it:

1. `74 08 00 00` (`0x0801eb6c`): enable, transparent, so the FPGA goes on
   working.
2. Status (`0x0801ea06`): `3c 00 00 00`, then four bytes read with `00`
   sent, the first the highest. While bit 12, busy, is set: a frame of 8
   times `ff` (`0x0801ed74`), the text `MachXO2->BUSY`, and the status
   again. No limit.
3. `47 00 00 00` (`0x0801eaaa`): address to the start of the UFM.
4. One frame (`0x0801ec5c`): `ca 10 00 31`, read 49 pages; 16 bytes read
   and dropped, the dummy page; then 768 bytes read, `00` sent for each,
   of which the first 760 are kept.
5. `26 00 00` (`0x0801e9dc`): disable. Then 8 times `ff`.

`src/ufm.rs` does the same, with a limit of 100 status reads 1 ms apart,
and keeps all 768 bytes.

Seen on a device, a 2C72, with `src/ufm.rs`: three starts gave the same
768 bytes, the status was not busy, and the record decodes with the
layout above:

- The three flags at 756 to 758 are 1. Bytes 760 to 767 are `9c c6 00 20`
  twice, an address in RAM: what was behind the record on the stack of
  the firmware that wrote it.
- `CaliResult` is the same as the copy at `0x0806f000` in the dumps of
  this unit, as far as that was decoded above: `bias_zero[0][0]`, the tail.
- `volt_cali_data`, which no dump of the MCU's flash of this unit has:
  1.0361 for the scales 0 to 4 and 1.0566 for 5 to 9 of channel 1 alone,
  1.0313 and 1.0566 for channel 2 alone, 1.0625 and 1.0771, 1.0625 and
  1.0869 with both on. Eight numbers again, as on the 2D72.
- `dds_cali_flag` 0, with 1.0 and 0.0 as the factors: the C models have
  no generator to calibrate. `A_Cal_Factor` 1.0986, which is the factor
  seen in [uart-2c72.md](uart-2c72.md). `DCMA_Cal_Factor` and
  `ACMA_Cal_Factor` 1.0, the flag between them `ff`.
- Bytes that are padding of the structures are `ff` in places
  (`01 ff ff ff` for a flag), and the serial number is followed by zeros
  and then `ff`.

The calibration uses no signal: it moves the trace with the offset DAC and
looks at the ADC. The inputs are to be left open or shorted: a signal on
them would spoil the means. **[G]** from what it measures; the menu text
that tells the user was not looked for.

## What can be rebuilt

- `CaliResult`, all of it, by running the self-calibration. An open
  firmware needs the same three numbers per scale, channel and channel
  mode, and can find them the same way.
- `volt_cali_data`: not rebuilt by the device. The stock firmware takes it
  from USB, device setting `0x06`, and saves it (`0x08033564`). It is 8
  different numbers on the device seen, about 1.05 to 1.12, and can be
  measured again with a known DC voltage on each channel in each attenuator
  range, one and two channels on. With 1.0 the amplitudes are 5 to 12 % off.
- Generator factors: device setting `0x07`. Multimeter: `0x08`
  (`A_Cal_Factor`), `0x0e` (`DCMA_Cal_Factor`), `0x0f` (`ACMA_Cal_Factor`).
  Each needs a reference to measure against.
- Serial number: device setting `0x09`. It is printed on the device, and
  its end, `-70` or `-40`, is what the firmware makes the model from.
- Device setting `0x0b` writes `CaliResult` values from USB and saves them
  to `0x0806f000` only.

Before any write to the UFM, or any firmware that might do one, the 768
bytes of the UFM should be read out and kept: nothing else has them.
