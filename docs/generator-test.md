# Trying the generator of the open gateware on a 2D42 or 2D72

The gateware `third.bit` of the [releases of hantek2xx2-gw](https://github.com/anarsoul/hantek2xx2-gw/releases) takes the place of Hantek's design in the FPGA of the scope, with a signal generator of its own.
It was made on a 2C72, which has no generator.
These steps tell whether its DAC works, on a scope with a generator.
They were done on one 2D42 (2026-12-26, and most of the numbers again on 2026-12-27 with the release `v20261227`), and it does:
"Loading the SRAM" in [fpga.md](fpga.md) has what was seen.
They take about an hour.

## What can go wrong

- The gateware goes into the SRAM of the FPGA, which it loses when the scope is turned off.
  **Turning the scope off and on brings Hantek's design back.**
  Nothing is written to the flash of the FPGA.
- A load erases the SRAM first.
  The command for it differs in one bit from those that erase the flash of the FPGA with the factory calibration, so the firmware has it as a constant and checks what it is for before it sends it.
  The gateware of this firmware, the release `v20261227`, was loaded into one 2C72, over 600 times, and into one 2D42.
  An earlier one, `v20261225`, which differs in its start and in the pads of the clocks of the ADC, was loaded into that 2C72 and one 2D42.
- The build is for the test only.
  Go back to a usual build at the end.
- **Take the probes and the cable off for every load and every start of the scope**, and connect nothing but the generator's output to an input of the scope.

If something is hot, smells, or a relay buzzes or clicks by itself, turn the scope off and stop.

## What you need

- The scope with this firmware, built with the commands for the test: `tools/build-dfu.sh --features fpga-diag`, from the same checkout as the tools below.
  Leave the setting `Open gateware` at `Off`: the test loads the gateware itself.
  How to flash it and how to go back is in [FLASHING.md](../FLASHING.md).
  Keep a full backup of the scope as it says there.
- A BNC cable from the output of the generator to CH1, straight, with no 50 Ohm at its end.
- A computer with Python and pyserial, and the scope on its USB.
- A second scope is welcome, and not needed.

`tools/check-third.py` sets the scope to `*RST`: its settings are lost.
Its results go to `target/check-third`.
Keep what it prints too, with `| tee NAME.txt` after each command.

## Steps

### 1. Before

1. Turn the scope on with nothing connected.
   `tools/scpi.py '*IDN?' 'SYST:AWG:PRES?'` prints a name with `2D42` or `2D72`, and `1`.
2. `tools/scpi.py --ufm before.bin` saves the factory calibration, which only reads.
   **Do not publish this file: your serial number is in it.**

### 2. Hantek's design

1. `tools/check-third.py open`, with nothing connected.
2. Connect the cable from the output to CH1.
   `tools/check-third.py generator`, some minutes.
   A `!` here is worth telling: Hantek's design is what the other one is compared with.
3. Take the cable off.

### 3. The gateware

1. With nothing connected: `tools/check-third.py load`.
   It has to print `LOADED` at the beginning of the line and `VERS 475703010000F300` at its end.
   If it does not, keep the line, turn the scope off and on, and stop here.
2. `tools/check-third.py open pattern link`, some minutes.
   A relay clicks between 200 mV/div and 500 mV/div, as in step 2, and never by itself.
3. Connect the cable again.
   `tools/check-third.py generator`.
   At the end it prints the values of both designs beside each other, with a `!` where they differ by more than they should.

### 4. By eye

Still with the gateware and the cable, on the screen of the generator:

1. A sine of 1 kHz and 2 Vpp: change the amplitude and the offset with the keys.
   The trace follows, and a short jump at each key is as expected: the table is written while it is played.
2. A sine of 1 MHz, 10 MHz and 25 MHz at 2 Vpp, at a time base with a few periods on the screen.
   Look for spikes or steps that come and go.
   At 25 MHz the sine is made of 5 codes a period, so it may look worse than with Hantek's design: a photo of both helps.
3. A square wave of 1 MHz: its edges come at multiples of 8 ns, with Hantek's design at multiples of 4 ns, so they may jitter by that much at a frequency such as 999 kHz.
4. Turn the output off and on.
   Off, the trace is at 0 V.
5. Leave the screen of the generator, use the scope for a few minutes, and come back to it.

### 5. After

1. Take the cable off, and turn the scope off and on.
2. `tools/scpi.py --ufm after.bin`: the file has to be the same as `before.bin`.
3. The settings list shows `V07` or another version of Hantek's as `FPGA`, and not `Vf3`.
4. Put your usual firmware back.

## What the numbers are to be

The two designs are compared with each other, since how much the output stage of your scope is off is not known.
What the settings ask for:

| Line | To be |
| --- | --- |
| `output off` | The mean at 0 V within 0.1 V, and Vpp the noise alone |
| `sine of 1 kHz, 2 Vpp: Vpp` | 2 V within some 5 % |
| `1 Vpp, offset 1 V: mean, V` | 1 V within 0.1 V, and with the right sign |
| `sine of ... kHz: frequency` | Within 3 %, else `!` by itself |
| `sine of ... kHz: Vpp` | The same with both designs. It is made without the calibration of the gain, so it may be some 5 % off 2 V |
| `sine of 25000 kHz: Vpp` | Up to 5 % less than with Hantek's design, as the DAC has half its clock |
| `farthest from it, counts` | About 5 with the gateware. Much more at one frequency and not at another is a DAC that takes its codes at the wrong moment. With Hantek's design it is more from 5 MHz on, up to 74 at 20 MHz on a 2D42, with a `!`: that is the last sample of the capture, which it writes once more a clock later, and not the generator |
| `square` and `arbitrary 4`: `VPP` | The same with both designs, but the edges have an overshoot of some 20 ns, 0.6 V on a 2D42, which a capture at 1 kHz has a sample on or not: a `!` that is gone in another run is that |
| `40 changes of the settings: wrong` | 0 |

What would tell the most:

- **No signal at all**, or the output not off when it should be: the pads that turn the output stage on.
- **The signal upside down**, the offset with the other sign or half the size: the order of the bits.
- **Spikes**: the clock of the DAC against its data, which was right on one 2D42.

## What to send

- What the commands printed, and the files `*.json` of `target/check-third`.
- The model, and what the settings list shows as `FPGA` with Hantek's design.
- Photos of what looks wrong.
- What was done and seen that is not in these steps.

Not `before.bin` nor `after.bin`, and take the serial number out of the line that `*IDN?` gives, which `tools/check-third.py` prints first.
