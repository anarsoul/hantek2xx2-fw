# What goes wrong between the processor and the FPGA

The things about capturing that are not what one would expect, with what is known of each, what the patch of `firmware/` does about it, and what a new firmware should do.
The first part is about the FPGA and concerns any firmware.
The second is about mistakes of the stock application: a new firmware does not inherit them, but a host program that talks to both has to know them.

Unlike most of these files, **much of this was seen on a device**:
a 2C72, with the stock and the patched application, a square wave on channel 1, over thousands of captures.
Where a line is only read from code or only a guess, it says so.
[the README of hanteker](https://github.com/anarsoul/hanteker) has the measurements.

The registers and transfers named here are in [fpga.md](fpga.md).

## The FPGA

### 1. One transfer in two hundred is not answered

Asked for anything over SPI, the FPGA now and then takes no notice.
Every byte read is `0xff`.
Seen on the device:

- It is so for every kind of read: a register (`a0`), one byte or two, and the samples (`a4 01`), a thousand bytes or six thousand.
- About once in two hundred transfers.
- No waiting before or after the chip select goes low changes it, up to 1 ms of it.
- Asked again, the FPGA answers.
  The same samples can be read as often as wanted and come out the same.

Seen with the open firmware too, on a 2C72, reading only the status register ten times a second and writing nothing:
6 transfers of 607 not answered, 3 of 434 in another run.
So it is not something the stock application does, and not a matter of how busy the FPGA is with writes.

Nothing that was tried on the processor's side changes it.
Seen with the open firmware on a 2C72, frames of `WAV:FRAM?` with one channel on, for each row 4000 at 5 ns/div, 4000 at 2 us/div and 2000 at 1 ms/div:

| What was other | Reads not answered | Starts not heard, of 10000 |
| --- | --- | --- |
| Nothing: 18 MHz, no gaps, pins at 50 MHz | 306 of 58360 | 54 |
| 1 us with PA4 high before the start | 263 of 58306 | 43 |
| 5 us | 286 of 58333 | 47 |
| 20 us | 283 of 58324 | 41 |
| SPI at 9 MHz | 278 of 58309 | 43 |
| SPI at 4.5 MHz | 252 of 58304 | 58 |
| 5 us between the command bytes and the data | 277 of 58314 | 43 |
| PA4, PA5 and PA7 with the drive of 10 MHz | 276 of 58323 | 47 |
| The same, 2 MHz | 302 of 58338 | 49 |
| Nothing, once more at the end | 287 of 58342 | 55 |

The rows differ by no more than chance.
All together it is 2810 of 583253 reads and 480 of 100000 starts, which is one in 208 for both.
No read was given up after its retries, and no frame was the one before.
A slower clock only costs time: with one channel 64 frames a second at 2 us/div are 58 at 9 MHz and 50 at 4.5 MHz.
So the clock stays at 18 MHz without gaps, and the retries stay.

Not tried: another SPI mode, and a logic analyser on the four wires.
**[G]** That the clock, its edges and the length of the transfer do not matter speaks for the FPGA missing the chip select, or being busy with something of its own for a moment, and not for bits read wrong.

**[G]** Read from the configuration of the FPGA since (2026-12-23, "The clocks of the FPGA" in [fpga.md](fpga.md)):
the chip select goes to the reset of 35 flip-flops without a synchronizer, and PA4 has nothing to do with their clock.
In a simulation of that configuration, a falling edge of the chip select that one of two of these flip-flops takes a clock after the other gives a read that is not answered and a write that is not heard, and the next transfer is as it should be.
One in 208 is then 77 ps of the 16 ns of that clock.
Nothing the processor does can move its edge against a clock that it does not see, which is what the table above found.

What comes of an unanswered read depends on which one it is:

| Read | What the stock firmware makes of `0xff` | Seen as |
| --- | --- | --- |
| Status, register `00` | "No capture yet": it tests `0xff` for that. | Nothing; the next poll answers. |
| End address, register `03` | The screen code checks 0 to 3072, prints `bad end address` and draws nothing. The USB code does not check and reads from where `0xffff` leads. | Over USB: a capture of something old, the same picture each time, one in two hundred. |
| Samples | Taken as they are. | A capture that is all 255, one in two hundred. |

The stock code that reads samples for the screen (`0x0801cf94`) looks for this itself:
on a read in which every byte is `0xff` it prints `error data` on the debug port.
What it then does with the read was not followed.
So do roll and scan, see [fpga.md](fpga.md).
Only the code for USB took what came.
On the device, with the scope on its screen at 500 ns/div, `error data` came twice in four seconds and `bad end address` once in three.

**The patch**: reads the status and, if there is a capture, the end address up to three times until it is in range;
if it never is, starts the scope again and reports no capture.
Reads samples again if they are flat (one value all over, or the same two in turn with both channels on):
the same again is a flat line, a difference means the read that was not flat is the true one, and two flat reads that differ are settled by a third.
With that, 8000 captures in a row were all good.

**A new firmware** should wrap every read:

- A register read that is all `0xff` is read again, a few times.
  For the status `0xff` cannot be told from a status that really is `0xff`, but no such status was seen, and the stock firmware relies on that too.
- The end address is checked against 0 to 3072 and read again if outside.
- Samples: `0xff` all over is suspect and read again.
  A capture that is really a flat line at the top reads the same twice, at the cost of one more read.
  The check has to be on the raw bytes, before any correction is applied.
- Count the retries and make the count visible.
  The patch does, with device read `0x52`; it is how one sees whether a change made things better.

### 2. A write may not be heard either

One write in 214 is not heard, as one read in 208 is not answered (the table in 1).
Writes (`a8`) go the same way as reads, and the FPGA has no register to read a written value back from, so a write that was not heard is not noticed.
**Sent twice, one after the other, none was lost.**

Seen with the open firmware on a 2C72, a build for this test alone:
a register is written in turn with two values that a capture tells apart, and a capture is looked at after each write, up to four times over 60 ms before the write counts as lost.
"With omissions" has every hundredth write left out on purpose, all 360 of which were found, and the others written once.

| Register | Values | With omissions, lost | Once, lost | Twice, lost | Twice, 100 us between, lost |
| --- | --- | --- | --- | --- | --- |
| `0a`, offset of channel 1 | a division down and up | 22 of 4950 | 96 of 20000 | 0 of 20000 | 0 of 20000 |
| `02`, trigger | rising, falling | 29 of 4950 | 90 of 20000 | 0 of 20000 | 0 of 20000 |
| `06`, `pre` | 1536, 512 | 36 of 4950 | 80 of 20000 | 0 of 20000 | 0 of 20000 |
| `08`, `bak` | 1536, 512 | 31 of 4950 | 86 of 20000 | 0 of 20000 | 0 of 20000 |
| `0f`, divider | 50 MS/s, 20 MS/s | 19 of 4950 | 93 of 20000 | 0 of 20000 | 0 of 20000 |
| `0e`, mode | one channel, both | 25 of 4950 | 90 of 20000 | 0 of 20000 | 0 of 20000 |
| `18`, frequency of the generator | 100 kHz, 250 kHz | 25 of 4950 | 96 of 20000 | 0 of 20000 | 0 of 20000 |
| `c8`, clock divider | 4, 49 | 0 of 990 | 13 of 2000 | 0 of 2000 | 0 of 2000 |

Together 831 of 177640 writes that were sent once were lost, and 0 of 284000 sent twice.
Were the two of a pair lost independently of each other, some six of those would have been.
**[G]** So whatever makes the FPGA miss a transfer does not last until the next one, which begins within microseconds.
A lost write never took effect later either: it is lost, not late.

Seen with the open firmware on a 2D42 (2026-12-18), a build for this test alone on `76d651c`, the generator's output on channel 1, and on channel 2 for `01`:
each change looked at in a capture after `WAV:SNAP`, up to four times, before it counts as lost.
"With omissions" has every hundredth write left out on purpose, as many as in brackets, and the others written once.
For the input stage the write with the bit of the relay coil is the one tested; the write after it, without the bit, is sent as often as the other.

| Register | Values | With omissions, lost | Once, lost | Twice, lost |
| --- | --- | --- | --- | --- |
| `1c`, amplitude of the generator | 0.5 V, 1 V of a sine | 10 of 1000 (10) | 6 of 2000 | 0 of 2000 |
| `1e`, offset of the generator | 0 V, 0.5 V | 11 of 1000 (10) | 5 of 2000 | 0 of 2000 |
| The table of the generator (`SOUR:ARB:DATA`) | one and two periods of a sine | 12 of 1000 (10) | 6 of 2000 | 0 of 2000 |
| `00`, input stage of channel 1 | 200 mV/div, 500 mV/div | 13 of 999 (9) | 3 of 1999 | 0 of 1999 |
| `01`, input stage of channel 2 | 200 mV/div, 500 mV/div | 10 of 999 (9) | 4 of 1999 | 0 of 1999 |

Together 32 of 14948 writes that were sent once were lost, one in 470, and 0 of 9998 sent twice; none was late.
A lost write of the input stage left the relay as it was: the 1 Vpp of the generator read 5.1 V, clipped, or 0.03 V.

So the open firmware sends every write twice (`Fpga::write`), but for register `17`, which starts an acquisition each time and has its own check, below.
Seen with it on the same 2C72, over the remote control: 3000 times another frequency of the test signal and another offset, every second time with another time base, and 1500 times another trigger level, register `03`, each looked at in a capture or the state of the trigger;
none was lost.
Some forty would have been, were each sent once.

Two things seen on the device with the stock application would be explained by lost writes:

- **Captures that count up**: every sample one more than the one before, through all values and round again.
  They came for a while, one in three hundred, and then not at all for thousands of captures.
- **Captures with the samples in every second byte**, 0 between them: one in a hundred or two, of a single channel.
  It is so in the memory of the FPGA: read again, it is the same.
  That is what a capture looks like when the FPGA takes both channels in turn while one is off, which is what register `0e` chooses.
  The stock firmware writes `0e` anew at every restart.

- **Seen with the open firmware, on a 2C72: a start that is not heard.**
  Register `17` written right after a capture was read, with no other write before it, left the status at "complete" and the memory as it was.
  This happened about once in two hundred starts, at every time base that was tried, 5 ns/div to 1 ms/div.
  The capture was then read once more and taken for a new one: 16 of 4000 frames of `WAV:FRAM?` were, byte for byte, the frame before.
  A start that was heard takes the "complete" bit away before the status can be read, also at 5 ns/div, where a capture takes 12 us.
  So the firmware reads the status after every start and writes the start again if the bit is still there (`Fpga::start`, counted as `starts unheard` on the console):
  0 of 4000 frames were the one before with that, and 0 of 100000 in the runs of the table in 1.
  A gap after the read of the capture, 1 us to 20 us, makes no difference, so it is not that the FPGA needs time after it.

That the first two come from writes that were not heard is a guess.
For the second it is a good one: the write of register `0e` is lost as often as the others, see the table.

**A new firmware** should in any case:

- Check each capture of a single channel for zeros in every second byte and drop it.
  `hanteker_gui` does that today, for both firmwares.
  Not when every byte is zero: that is a signal below the ADC's range.
  Seen with the open firmware, on a 2C72, with -1.24 V at CH1 and 0 V at the bottom of the screen:
  some captures are all zero, which a check of either half alone took for the fault, so that a single sweep did not end, 4 times in 30.
  Dropped only when the other half is not zero, 20 single sweeps of 20 ended, each with a capture that was all zero.
- Send every write twice, right after each other.
  The writes are idempotent, except register `17`, which starts an acquisition: send that once and read the status to see whether it was heard.
  The input stages can be sent twice too: the same value again leaves the coil of the relay as it is.
  Heard on the device: one click for a new V/div, 2 s apart for twelve of them, and the mean of the signal was right after each.

### 3. A restart needs the relays pulsed

After a capture is read, the stock firmware starts the scope again with the function its Run key uses.
That function writes the control bytes of both input stages anew, each with its relay coil bit set, 50 ms, then without, 50 ms:
200 ms for the two channels, and the reason the stock device gives four or five captures a second at best.

Seen on the device, with the patch changing that timing:

- The pulse cannot be left out.
  Without it the relay clicks and the channel is as if AC coupled: a square wave ends up around the zero line within three restarts.
- While the scope runs on its own, capture after capture on its screen, there is no restart, no pulse, and the coupling stays as it is.
- 1 ms of pulse and 1 ms of waiting do, at 46 captures a second.
  5 and 5 ms were used for the measurements.
  A pulse with no waiting after it does not do: wrong levels, wrong amplitude, hardly a capture.
- A channel that is off does not need the pulse.

Why reading a capture makes the pulse necessary was not found.
No other write of the restart goes to those registers.
What the timings would be on another unit, at other scales than 50 mV, or with relays that have aged, is not known either.

**The patch**: gives the pulse with a timing set over USB (device read `0x51`), for the restart only, and leaves out a channel that is off if asked to.
A control byte that changes is still written the stock way.

**A new firmware** has the chance to find out what the stock restart does that upsets the input stage, by leaving the writes of the restart out one at a time, and then perhaps needs no pulse at all.
Until that is known: keep the pulse at every restart, with times that can be set, and do not restart more than a capture needs.
A firmware that streams captures without restarting, as the stock screen does, avoids the matter.

### 4. Reading a capture starts the scope again

In the stock firmware, and so in the protocol as hosts know it:
after the last packet of a capture went out over USB the scope is started, in trigger mode Single too.
This is the stock code's doing, not the FPGA's (read from code).
A new firmware is free to do otherwise, but then `hanteker_lib` sees another device than it expects.

### 5. A capture does not say which channels it is of

The sample memory holds bytes.
With both channels on they alternate, channel 1 at even addresses; with one channel on every byte is that channel.
Nothing in the memory or in the registers read back says which it was when the capture was taken.

- After a channel is turned on or off, some of the next captures are still in the old layout (seen on the device, over USB).
- While the scope is stopped, turning a channel on or off only takes effect with the next run; the settings read back over USB are those of the capture held.

**A new firmware** knows what it wrote to register `0e` before it started each acquisition, and should keep that with the capture instead of looking at the current settings when the samples are read.
It can then send the layout along with the samples, which the stock protocol cannot.

### 6. A capture comes whole or not at all

There is nothing to read while the acquisition runs, in the normal mode: the status says "complete" or not.
The time is the pre-trigger and post-trigger samples at the sample rate, 3072 sample periods with the stock settings, which is seconds to minutes at the slow time bases, plus the restart.
The stock firmware switches to its scan and roll modes from 100 ms/div on, where it reads the write address while the acquisition runs and shows the samples as they come.
[fpga.md](fpga.md) has both.

### 7. The interleaved samples do not match

Below 1 us/div with one channel on, the two halves of the AD9288 sample the one channel in turn, and they differ by a few counts.
The stock firmware measures the difference in its self-calibration and adds it to every second sample.
Without it the trace has a sawtooth of that size on it.
See [calibration.md](calibration.md).

The gains of the two halves differ too, and nothing corrects that.
Seen on a device, a 2C72 with the open firmware, 2026-12-16: the test signal at 7.3 MHz through a 10X probe, at 200 ns/div, one channel, a capture from `WAV:DATA` (with the offsets of the zero calibration applied), the amplitude at 7.3 MHz of the even samples over that of the odd ones:

| Sample rate | V/div at the tip | Even over odd | Image at Fs/2 - f |
| --- | --- | --- | --- |
| 200 MS/s | 500 mV | 0.980 | -39.9 dBc |
| 200 MS/s | 1 V | 1.003 | -53.9 dBc |
| 250 MS/s (no limit) | 500 mV | 0.942 to 0.945 | -30.4 to -30.9 dBc |

The image is what a difference of gain makes, (1 - g) / (1 + g) of the signal: 0.942 gives -30.5 dBc.
It is not on the trace to the eye, but it is in a spectrum, as a mirror of the signal about a quarter of the sample rate of the pair.
The offsets of the halves differed by 8 mV, about a fifth of a count at that V/div.

Measured again on the same device, 2026-12-16, with channel 1 alone and the test signal through a 10X probe at 500 mV/div (`WAV:RAW?`), of three captures.
The table has the amplitude of each half from a fit of a sine at the signal's frequency to its samples (the even over the odd), and the image at Fs/2 - f in a DFT with the Hann window:

| Frequency | Even over odd, 200 MS/s | Image, 200 MS/s | Even over odd, 250 MS/s | Image, 250 MS/s |
| --- | --- | --- | --- | --- |
| A square wave, its two levels | 0.9865 | | 0.9863 | |
| 0.5 MHz | 0.988 | | 0.987 | |
| 1 MHz | 0.988 | -44.8 dBc | 0.986 | -43.0 dBc |
| 2 MHz | 0.989 | | 0.987 | |
| 3.3 MHz | 0.989 | -45.4 dBc | 1.000 | -47.1 dBc |
| 5.1 MHz | 0.982 | | 0.959 | |
| 7.3 MHz | 0.967 | -36.0 dBc | 0.917 | -27.1 dBc |

The phases of the two halves were within 0.004 rad of each other at 200 MS/s and 0.012 rad at 250 MS/s: what is between them is a gain, not a time.
The gain has a part that is the same at every frequency, about 1.3 %, and one that grows with the frequency, the more at 250 MS/s, where each half is clocked beyond its rating ("7a" below).
A test signal above 7.3 MHz was too small to measure.
The value at 3.3 MHz and 250 MS/s is the odd one out; the harmonics of the square wave folded near it are a guess.

With the odd samples multiplied by 0.9865, the gain of the square wave, the image went down to -57.5 dBc at 1 MHz and -54.2 dBc at 3.3 MHz at 200 MS/s, and to -59.7 dBc at 1 MHz at 250 MS/s;
but only to -40.9 dBc at 7.3 MHz, where 0.965 gave -53.4 dBc, and it went up to -41.8 dBc at 3.3 MHz and 250 MS/s.
A correction of the gain by one number for each sample rate helps below a few MHz only.
Nor is the difference of the halves a straight line of the level:
with the trace moved by the position over the ADC's range, the even less the odd was 8.9 counts at code 56 and 7.2 at code 244, the steps between them a quarter to a half of a count off a line.

The open firmware corrects the offsets of the halves and not the gain.
`Interleaved sampling` in the settings list (`ACQ:INT OFF`) samples a channel that is on alone with one half, at half the rate, without the image.

### 7a. At 125 MS/s a half of the ADC leaves codes out

Seen on a device, a 2C72, with the open firmware and `WAV:RAW?`, a square wave on channel 1 whose flat parts were moved over the codes `68` to `8f` and `ab` to `d1` with the offset, a count at a time:
for every level, told by the samples of the other half next to it, which codes a half gives.

| Rate | Each half at | Codes that are rare between two frequent ones | Samples two or more codes from the most frequent |
| --- | --- | --- | --- |
| 100 MS/s, 1 us/div, one channel | 100 MS/s | none | 1.0 % |
| 200 MS/s, 500 ns/div, one channel | 100 MS/s | none | 2.7 % and 1.2 % |
| 125 MS/s, 200 ns/div, two channels | 125 MS/s | `6d` `6e` `ad` | 3.3 % |
| 250 MS/s, 200 ns/div, one channel, even addresses | 125 MS/s | `77` `86` `8c` `b7` `c6` `cc` | 12.9 % |
| 250 MS/s, the same, odd addresses | 125 MS/s | `6d` `6e` `86` `ad` `ae` `c6` | 7.7 % |

So from 200 ns/div down, where each half of the AD9288 is clocked at 125 MS/s, some codes nearly never come, the same ones 64 codes apart, and a level next to one of them reads two or three codes off now and then:
a flat part of a signal that is there has spikes of that size, on the samples of one half.
Not the screen (the same with `SYST:REM ON`) and not the bandwidth limit.
The stock firmware uses the same rates, so it has them too.
Not seen at 100 MS/s for each half.

125 MS/s is beyond what any AD9288 is made for.
Read from the data sheet of Analog Devices (Rev.
C, page 3): the maximum conversion rate of a half is 100 MS/s for the AD9288BST-100, 80 MS/s for the -80 and 40 MS/s for the -40, and no missing codes are guaranteed for all three.
The encode pulse has to be 4.3 ns high and 4.3 ns low at the least for the -100, 5.0 ns for the -80 and 8.0 ns for the -40;
a half of a period at 125 MS/s is 4 ns.
So 200 MS/s with one channel is within the rating of a -100 only.
The ADC of one 2C72 is marked AD9288BSTZ-40 ([jtag.md](jtag.md)):
on that device 200 MS/s and 142.9 MS/s are above the rating too, and only the limit of 76.9 MS/s is within it.
**[G]** That the rate is the cause: the FPGA latching the outputs too late, which come up to 6 ns after the clock by the same table, is not ruled out for Hantek's design.
It is not likely: a gateware of our own that took channel 1 at 125 MS/s at either of two moments 4 ns apart had no wrong bits at both, and left out the same codes at both, `86` among them (seen on a 2C72, 2026-12-24, "The second design" in `gateware/README.md` of hantek2xx2-gw).

The open firmware keeps each half at 100 MS/s unless told otherwise (`Max sample rate` in the settings list, `ACQ:SRAT:LIM`, `ACQ:SRAT:MAX`).
For the -80 it has a limit of 142.9 MS/s: each half at 500 MHz / 7, 71.4 MS/s, the fastest at or below 80 MS/s (`c8 07` 6, register `0f` 0), for every time base of 1 us/div and faster.
Seen on a 2C72 with the test signal at 1 MHz on CH1, from 5 ns/div to 5 us/div with one channel and with two:
`ACQ:SRAT?` says 142.9 MS/s (one channel, below 1 us/div) and 71.4 MS/s (two channels, and one at 1 us/div), and the frequency measured from the captures is 1 MHz within 0.02 % at all of them, so `c8 07` 6 is taken.
The same run had all four limits give the rates they should, and 1 MHz within 0.02 % with each.
For the -40 it has one more limit, 76.9 MS/s: each half at 500 MHz / 13, 38.5 MS/s, the fastest at or below 40 MS/s that whole dividers of 500 MHz give (`c8 07` 12, register `0f` 0).
Every time base whose clock is faster, 2 us/div and below, gets that clock then.
Seen on a 2D42 with a sine of 1 MHz from its generator on CH1, at every time base from 5 ns/div to 10 us/div with one channel and with two:
`ACQ:SRAT?` says 76.9 MS/s (one channel, below 1 us/div), 38.5 MS/s (two channels, and one from 1 us/div to 2 us/div), and 20 MS/s and 10 MS/s at 5 us/div and 10 us/div as without the limit.
The frequency measured from the captures is 1000.0 kHz within 0.3 kHz at all of them, so `c8 07` 12 is taken and the period is right.
The keys of the settings list step through the limits as meant.
That 2D42 has single samples 3 counts above a flat level, about one in a thousand, at 5 MS/s as at every rate and with the stock firmware too:
the limit does not take them away (4.3 in a thousand at 38.5 MS/s, 2.5 at 100 MS/s, on one level at 1 us/div).
Which grade of the AD9288 it has was not read from the part.
With the limit of 200 MS/s the time bases below 500 ns/div get the clock divider and the mode register of 500 ns/div, and the screen is made of the samples by their period of 5 ns.
Seen on the same device at 200 ns/div with it: no code is rare, a level reads its code and the one or two next to it;
the shortest period of the signal is 495 ns as it is with 250 MS/s (496 ns), and the edge that triggered is 5 ns to 10 ns after the trigger (4 ns to 8 ns without).
With both channels on it is 100 MS/s for each: no code of channel 1 is rare, 1.0 % of its samples are two or more codes from the most frequent against 3.3 % at 125 MS/s, and the shortest period of the signal is 490 ns to 500 ns.

The zero calibration with the limit on, seen on the same device with channel 1 at 0 V:
it measures the two halves at 250 MS/s and at 200 MS/s as without it (-2.7 and 4.1, -3.8 and 4.2 for the even and the odd samples) and leaves the limit on.
Since then it measures at 200, 142.9 and 76.9 MS/s, and 250 MS/s gets the values of 200 MS/s.
Afterwards, at 50 mV/div, 500 mV/div and 2 V/div: with the limit the even samples less the odd ones are 0.1 to 0.3 counts at 50 ns/div, 200 ns/div and 500 ns/div, the same at all three, and -0.2 to -0.4 at 200 ns/div without it;
the mean is within 1.9 counts of 0 V with it and without.

## The stock application over USB

Read from its code, and each seen on the device.
None of this is the FPGA's fault; a new firmware just must not copy it.

### 8. A capture is handed out one packet per request

Scope read `0x16` sends 64 bytes and waits to be asked again.
Each asking waits for the main loop to come round, which also draws the screen: 6000 bytes took 4.2 s with the screen on.
The patch sends the whole capture for one request, 35 ms.

### 9. A capture read that is left in the middle corrupts the settings

The stock firmware keeps a position in the capture and does not check a request against it.
A request for fewer bytes than the position, or for none, makes its count of bytes left negative, and up to 192 bytes of samples are copied to a reply buffer of 64.
Behind that buffer are the settings of the generator, the cursors and the trigger, value and limits of each menu item, and the firmware saves them to flash.
The trigger and cursor menus then go wrong until `Recall Default`.
It happened to the device the patch was made on.
The patch puts the position back to the start for such a request.

### 10. More than 6144 bytes can be asked for

The buffer holds 6144.
The stock code fetches as many bytes as are asked for and writes behind it.
Not kept from the stock code by the patch.

### 11. The read of the whole memory does not arrive

Scope read `0x17` puts up to 192 packets into the endpoint one after the other without waiting for any to be taken.
The host gets whatever was there when it asked.
The patch waits for each packet and ends with an empty one.

### 12. A key is lost after each question

The device never tells by itself what was changed with its keys, so a host has to ask, and the stock firmware ignores the first key pressed after each question.
Seen on the device, and the cause is in the code: the function that runs USB commands, `0x08034184`, is handed the key the main loop has pending.
Every command sets a flag, `0x2000cd27`, and at its end the function clears the pending key and the flag if the flag is set (`0x08034242`).
So the first key after any command is dropped, whichever key it is.
See [keys.md](keys.md).

## For a new firmware, in short

1. Every SPI read of the FPGA goes through one function that knows what a plausible answer is, and asks again.
2. The settings a capture was taken with are kept with the capture.
3. Captures are checked before they are shown or sent: end address in range, not all `0xff` unless read four times (with two, one capture of 4000 was all `0xff`), not zero in every second byte.
4. The restart, with its relay pulses, is one function with its times as parameters, so that it can be tried.
5. Counters for all of the above, readable from outside.
