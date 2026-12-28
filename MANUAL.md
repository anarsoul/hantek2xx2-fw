# User's manual

How to use a Hantek 2C42, 2C72, 2D42 or 2D72 with this firmware.
To install the firmware, see [FLASHING.md](FLASHING.md).
The commands for a computer are in [docs/scpi.md](docs/scpi.md).

The pictures were taken on the virtual device (see [SIMULATOR.md](SIMULATOR.md)), as a 2D72, with the output of the generator connected to CH1.
A scope shows the same screens.

Read the disclaimer in the README first.

Contents:

- [Turning the scope on and off](#turning-the-scope-on-and-off)
- [The front panel](#the-front-panel)
- [The screen](#the-screen)
- [Oscilloscope](#oscilloscope)
- [Spectrum (FFT)](#spectrum-fft)
- [Settings list](#settings-list)
- [Multimeter](#multimeter)
- [Signal generator and test signal](#signal-generator-and-test-signal)
- [Remote control](#remote-control)
- [Messages](#messages)

## Turning the scope on and off

Press the power key to turn the scope on.
It starts with the settings it had when it was turned off.

Press the power key again to turn the scope off.
The scope beeps and saves its settings first.
If the scope does not respond, hold the power key for 3 s: the scope turns off without saving the settings.

The scope turns itself off when the battery is empty: below 3.35 V on the cells, or below 3.1 V by the stock firmware's reading on processors other than kind 3 (see [docs/clones.md](docs/clones.md)).
It shows `The battery is empty. Connect the charger.` first.
It can also turn itself off when no key is pressed for some time: set `Auto power off` in the [settings list](#settings-list).

To enter DFU mode, to write a new firmware, hold `F1` while turning the scope on.
The screen stays dark in DFU mode.

## The front panel

| Key | Function |
| --- | --- |
| `Scope`, `DMM`, `AWG` | Show the oscilloscope, the multimeter or the generator. |
| `Channel` | Select a channel: the arrow keys and `F1` to `F4` then act on it. Press again for the other channel. |
| `Time` | Select the time base: the arrow keys and `F1` to `F4` then act on it. |
| `Trig` | Select the trigger: the arrow keys and `F1` to `F4` then act on it. |
| Multi-function key | Select the cursors and the measurements. Press again for the next set of measurements. |
| `F1` to `F4` | Change the setting shown in the label above the key, at the bottom of the screen. |
| Arrow keys, `Enter` | Change what is selected. Hold an arrow key to repeat it; it goes faster after 2 s. |
| `Run/Stop` | Start or stop the captures. One LED of the key is on while the scope runs, the other while it is stopped. |
| `Auto` | Find V/div, the vertical position, the time base and the trigger level for the signals at the inputs. |
| `Menu` | Open or close the settings list. `Scope`, `DMM` and `AWG` close it too. |

The key beep can be turned off in the settings list.

## The screen

![The oscilloscope](screenshots/manual/scope.png)

The status bar at the top shows, from the left:

- The state of the scope: `Auto` (a capture without a trigger, in the auto sweep), `Trig'd` (a capture with a trigger), `Wait` (no capture yet), `Stop`, `Roll`, `Search` (during `Auto`) or `Cal` (during the zero calibration).
- V/div and the coupling of CH1 (yellow) and of CH2 (blue), or `Off`.
- The time base, in time per division.
- The trigger: the slope (`/` rising, `\` falling, `X` either) and the level, in the color of the trigger channel.
- The battery.
  It is red when the battery is almost empty.

The field that the arrow keys act on has a frame.
The labels at the bottom show what `F1` to `F4` do.
A gray label only shows a value.

The traces are in the middle, on a grid of 12 by 8 divisions.
The marks at the left edge show the 0 V level of each channel, the mark at the top shows the trigger time, and the mark at the right edge shows the trigger level.

## Oscilloscope

Press `Scope` to show the oscilloscope.

### Channels

![The keys of a channel](screenshots/manual/channel.png)

Press `Channel` to select a channel.
Press it again to select the other one.
The selected channel is drawn over the other.

| Key | Function |
| --- | --- |
| `Left`, `Right` | V/div: smaller, larger. 10 mV/div to 10 V/div at the probe tip, times the probe attenuation. |
| `Up`, `Down` | Move the trace up or down. |
| `Enter` | Put the 0 V level in the middle of the screen. |
| `F1` | Coupling: `DC`, `AC` or `GND`. |
| `F2` | Turn the channel on or off. One channel is always on. |
| `F3` | Probe attenuation: `1X`, `10X`, `100X` or `1000X`. Set the same as on the probe. |
| `F4` | Bandwidth limit: `20 MHz` or `Off`. |

### Time base

Press `Time` to select the time base.

| Key | Function |
| --- | --- |
| `Up`, `Down` | Time base: slower, faster. 5 ns/div to 500 s/div. |
| `Left`, `Right` | Move the trigger point left or right on the screen. |
| `Enter` | Put the trigger point in the middle of the screen. |
| `F1` | Mode: `Y-T`, `Roll`, `X-Y` or `FFT`. |
| `F4` | Shows the sample rate. |

The sample rate is up to 200 MS/s with one channel on and 100 MS/s with two.
Below 1 us/div a channel that is on alone is sampled by both halves of the ADC in turn, at twice the rate.
See `Interleaved sampling` and `Max sample rate` in the [settings list](#settings-list).

From 100 ms/div on, the scope draws the trace while it captures it.

Modes:

- `Y-T`: the voltage over time.
- `Roll`: the trace moves from right to left without a trigger, as on a chart recorder.
  It is offered from 100 ms/div on.
- `X-Y`: CH2 (vertical) against CH1 (horizontal).
  Both channels are on.
  To go back to Y-T, press `F1` until it shows `FFT`, then again.
- `FFT`: the spectrum of one channel.
  See [Spectrum (FFT)](#spectrum-fft).

![The X-Y mode, a sine of 1 kHz on CH1 and of 2 kHz on CH2](screenshots/manual/xy.png)

### Trigger

![The keys of the trigger](screenshots/manual/trigger.png)

Press `Trig` to select the trigger.
The scope uses an edge trigger.

| Key | Function |
| --- | --- |
| `Up`, `Down` | Raise or lower the trigger level. |
| `Enter` | Set the trigger level half way between the highest and the lowest voltage of the last capture. |
| `F1` | Trigger source: `CH1` or `CH2`. |
| `F2` | Slope: `Rising`, `Falling` or `Either`. |
| `F3` | Sweep: `Auto`, `Normal` or `Single`. |
| `F4` | `Force`: `On` makes the scope capture without waiting for a trigger. |

Sweeps:

- `Auto`: the scope waits for a trigger, and captures without one when none comes.
- `Normal`: the scope captures only on a trigger.
- `Single`: the scope captures once on a trigger and stops.
  Press `Run/Stop` to wait for the next trigger.

### Auto set

Press `Auto` to set the scope up for the signals at the inputs.
The scope shows `Searching for a signal...` and then sets V/div and the vertical position of each channel that is on, the time base (at least three periods on the screen), and the trigger level.
It also selects the `Auto` sweep, puts the trigger point in the middle of the screen and starts the captures.
A channel without a signal keeps its settings.
If no channel has a signal, the scope shows `No signal was found.` and keeps all its settings.
The keys are locked during the search, except the power key.

### Measurements and cursors

![The cursors](screenshots/manual/cursors.png)

Press the multi-function key to select the cursors and the measurements.
Press it again for the next set of measurements:

| Set | Measurements |
| --- | --- |
| `Vpp, Freq` | Peak-to-peak voltage, frequency |
| `Max, Min` | Maximum, minimum |
| `Mean, Period` | Mean, period |
| `RMS, Duty` | RMS, duty cycle |
| `Rise, Fall` | Rise time and fall time (10–90 %) |
| `Off` | No measurements |

The measurements are of the selected channel and are shown at the bottom left of the grid.
They are the mean of the captures of half a second.
A measurement that cannot be made shows `--`.
The FFT mode has no measurements: use the [cursors in the spectrum](#cursors-in-the-spectrum).

With the multi-function key pressed:

| Key | Function |
| --- | --- |
| `F1` | Cursors: `Off`, `Time`, `Voltage` or `Both`. |
| `F2` | Which cursors the arrow keys move: `Move A`, `Move B` or `Move A+B`. The label shows where the cursor is. |
| `F3` | The channel of the voltage cursors and of the measurements. |
| `F4` | The next set of measurements. |
| `Left`, `Right` | Move the time cursors. |
| `Up`, `Down` | Move the voltage cursors. |
| `Enter` | Put the cursors back, two divisions either side of the middle. |

The box at the top right shows the time between the time cursors (ΔT), its frequency (1/ΔT), and the voltage between the voltage cursors (ΔV).
The X-Y mode has no cursors, and the roll mode no time cursors.

### Persistence

`Persistence` in the settings list keeps the earlier traces of the selected channel on the screen, in a darker color:
for `1 s`, `5 s`, or until a setting changes (`Infinite`).
It has no effect in the modes `Roll`, `X-Y` and `FFT`.

## Spectrum (FFT)

![The spectrum of a square wave of 10 kHz](screenshots/manual/fft.png)

Press `Time`, then `F1` until the label shows `FFT`.
The scope shows the spectrum of the selected channel and turns the other channel off.
The other channel stays off when you leave the FFT mode: turn it on with `Channel` and `F2`.

- The spectrum has 1024 points and starts at 0 Hz.
  The level is in dBV, the RMS of a sine.
- The time base sets the sample rate.
  The screen shows up to half the sample rate (Nyquist frequency).
  The status bar shows the frequency of a division in place of the time base, or `Log` with the logarithmic frequency scale.
- The field of the channel shows the level of the top grid line.
  The field of the other channel shows dB/div.
  The field of the trigger shows the sweep: use `Single` for the spectrum of a burst.
- Hz/div is gray after a change of the time base, until a new spectrum is on the screen.
- When the signal is beyond the range of the ADC, the field of the channel shows `Clipped` in red.
  The spectrum then has harmonics that the signal does not have.
  Press `Channel` and `Right` for a larger V/div.

After `Channel`:

| Key | Function |
| --- | --- |
| `Up`, `Down` | Move the spectrum by a fifth of a division, at least 1 dB. |
| `Enter` | Put the top grid line just above a sine of four divisions at the channel's V/div. |
| `Left`, `Right` | V/div. It does not move the spectrum: it changes the noise floor and the level at which the signal is clipped. |
| `F1` | Coupling. |
| `F2` | The spectrum of the other channel. |
| `F3` | Probe attenuation. |
| `F4` | Scale: 10, 5 or 2 dB/div. |

After `Time`:

| Key | Function |
| --- | --- |
| `F2` | Frequency scale: `Linear` or `Log`. The logarithmic scale goes from the first FFT bin to the Nyquist frequency, 2.7 decades, with the frequency of each decade at the top of the grid. |
| `F3` | Window: `Hann` for general use, `Flat top` for an accurate amplitude of a sine, `Rect` (rectangular) for the narrowest peak. |
| `F4` | Average: `Off`, 4, 16 or 64 spectra, or `Max hold`. |

Averaging makes the noise smoother and shows small signals in it.
The average is of the levels in dB, so the noise floor is about 2.5 dB lower than without averaging; the level of a sine stays the same.
With `Max hold`, each frequency shows the highest level since max hold began: use it for signals that come and go, such as a frequency sweep.
A change of V/div, the time base or another setting that changes the signal starts the average or max hold again.

After `Trig`, the trigger source is the channel of the spectrum.
The label of `F1` shows the trigger level, which `Up` and `Down` change.

### Cursors in the spectrum

![The cursors in the spectrum](screenshots/manual/fft-cursors.png)

Press the multi-function key, then `F1` for frequency cursors (`Time`), level cursors (`Voltage`) or both.
The box at the top right shows the frequency of each frequency cursor and the level of the spectrum there, and the difference between them;
ΔL is the difference between the level cursors.

`F4` moves cursor A to the highest peak.
Press it again for the next lower peak.
After cursor A was moved with the arrow keys, `F4` starts again at the highest peak.

## Settings list

![The settings list](screenshots/manual/settings.png)

Press `Menu` to open the list, and again to close it.
`Scope`, `DMM` and `AWG` close the list too, and show the oscilloscope, the multimeter or the generator.
The list has three pages: `Settings`, `Power`, and `Info` with information about the device.
Press `F1` to show the next page; the label above the key shows which page is on the screen.
On the pages `Settings` and `Power`, `Up` and `Down` select a row, and `Left`, `Right` and `Enter` change it.

The `Settings` page:

| Row | Function |
| --- | --- |
| `Backlight` | Brightness of the screen, 10 % to 100 %. |
| `Persistence` | `Off`, `1 s`, `5 s` or `Infinite`. See [Persistence](#persistence). |
| `Sound` | The key beep, on or off. |
| `Max sample rate` | The highest sample rate of the ADC. See below. |
| `Interleaved sampling` | `Off` samples a channel that is on alone with one half of the ADC only. See below. |
| `Zero calibration` | Measure the 0 V level of the inputs again. See below. |
| `Test signal` | Frequency of the test signal of a 2C42 or 2C72: 1 Hz, 1 kHz, 100 kHz or 1 MHz. A 2D42 or 2D72 shows `AWG`: set the output on the generator screen. |
| `Open gateware` | `On` loads the open gateware into the FPGA each time the scope is turned on. The default is `Off`. See below. |
| `Reset settings` | Restore the default settings of the oscilloscope, the signal generator or the test signal, the cursors, the measurements and the persistence, and set `Open gateware` to `Off`. The backlight, the sound, the zero calibration and the `Power` page stay as they are. Press `Enter` twice to confirm; any other key cancels. |

The `Power` page:

![The Power page](screenshots/manual/settings-power.png)

| Row | Function |
| --- | --- |
| `Backlight timer` | Dim the screen when no key is pressed for `30 s`, `1 min`, `2 min` or `5 min`. The default is `Off`. |
| `Auto power off` | Turn the scope off when it runs on its battery and no key is pressed for `5 min`, `10 min`, `20 min` or `30 min`. The default is `Off`. |

The screen is dimmed on the battery and on USB power.
While it is dimmed, the scope goes on as before.
Press any key to get the brightness back: this first press has no other effect, except for the power key, which turns the scope off.
The screen is not dimmed during the zero calibration and the auto set.

Ten seconds before `Auto power off` turns the scope off, the message `The scope turns off in 10 s. Press any key to keep it on.` comes with a beep.
This key press has no other effect either.
The scope then saves its settings and turns off, as with the power key.
On USB power it stays on; when the cable is disconnected, the time starts again.
Keep `Auto power off` at `Off` when the scope has to run on its battery without you, for example to wait for a single trigger, for a slow capture, or for the output of the signal generator.

![The Info page](screenshots/manual/settings-info.png)

The `Info` page shows the version of the firmware, the kind of processor, the version of the FPGA, the serial number, where the calibration factors come from, the battery voltage (`USB` when the cable is connected, `charging` while it charges), and two lines about the link to the FPGA.

The factory keeps the calibration factors in the flash of the FPGA, the UFM.
Three rows show which of them the scope found:

- `Gain factors`: the gains of the channels, 40 factors, one for each V/div, channel and number of channels on.
- `Generator factors`: the amplitude and offset of the generator.
  A 2C42 or 2C72 has no generator and shows `None`.
- `Multimeter factors`: the A range and the DC and AC mA ranges, 3 factors.

`UFM` means all of them were found, and `None` means none were.
A row such as `UFM, 2 of 3` means that some were missing.
Where a factor is missing, the scope makes no correction with it.
`Not read` means that the scope could not read the UFM.

`Flash` in place of `UFM` means that the factors come from a copy in the flash of the processor.
The scope makes this copy by itself when the factory calibration is not in the UFM but where an older stock firmware kept it.
The command `CAL:FACT` of the remote control also saves one ([docs/scpi.md](docs/scpi.md)).
A copy is used in place of the factors in the UFM.

The two lines about the link to the FPGA:

- `Link errors`: two counts, the reads that failed and the captures that were dropped, in that order.
  Both should stay at 0.
- `Retried reads`: the share of the transfers to the FPGA that it did not answer.
  The scope sends such a transfer again.
  About 0.5 % is normal, and up to 1 % was seen.
  After the first 1000 transfers the row shows `(OK)` up to 2 %, and `(high)` above.

**Max sample rate.**
The ADC, an AD9288, is made in grades of 100, 80 and 40 MS/s for each channel.
The default, `200 MS/s`, is right for the 100 MS/s grade.
`250 MS/s (over spec)` is the rate the stock firmware uses: it is above the rated speed of the ADC, and flat parts of a signal can show spikes of 2 or 3 counts.
For a scope with a slower grade, choose `142.9 MS/s` (80 MS/s grade) or `76.9 MS/s` (40 MS/s grade).
The rate with two channels on is half of this.

**Interleaved sampling.**
The two halves of the ADC differ a little in gain.
In the spectrum this shows as an image of the signal, 36 to 45 dB below it at 200 MS/s, at half the sample rate less the frequency of the signal.
Set `Interleaved sampling` to `Off` to sample at half the rate, without the image.

**Open gateware.**
The gateware is the design that the FPGA runs: it takes the samples and makes the signal of the generator.
With `Off`, the scope uses the gateware from the factory.
With `On`, it loads an open gateware, which is part of this firmware, each time it is turned on.
The gateware from the factory stays in the scope.

The open gateware is experimental: it was tried on one 2C72 and one 2D42 only.

A change takes effect after a restart.
Turn the scope off with the power key, which also saves the setting, and turn it on again.
Until then the row shows `On after restart` or `Off after restart`.
On the `Info` page, `FPGA` shows `Vf3` while the open gateware runs.

If the open gateware cannot be loaded, the scope shows `The open gateware was not loaded. The scope uses the original one.` and uses the one from the factory.
The row then shows `Not loaded`.

**Zero calibration.**
The zero calibration measures, for every V/div, where 0 V is and how far the trace moves with the vertical position.
It also measures how far 0 V moves at the time bases of 5 us/div and faster, where the scope samples with a faster clock.
Run it once after installing this firmware.
Until then the scope uses typical values, measured on another scope: 0 V can be off the channel's zero mark, and the vertical position less accurate.
The scope shows `The scope is not calibrated.` when it is turned on without a zero calibration.
It shows this message also after an update of the firmware whose zero calibration is saved in another form: run the zero calibration again then.

The calibration is of both channels, also of a channel that is off.
Disconnect the probes from both inputs, select `Zero calibration` and press `Enter`.
The settings list closes, and the calibration takes about 70 s.
A bar under the message shows its progress.
The keys are locked during that time, except the power key.
Leave nothing connected to the inputs until the scope shows `The zero calibration is done.` Do not short the probe tip to its ground clip instead:
the loop of the leads picks up noise, most of all when the scope is connected to a computer by USB, and the calibration fails.

![The progress of the zero calibration](screenshots/manual/zero-calibration.png)

If the scope shows `The zero calibration failed.`, an input had noise or a signal, or was not at 0 V.
Disconnect the probes and run it again.
Now and then the zero calibration fails with nothing connected: run it again then.
After a failure both channels keep their zero calibration from before.
The scope saves the zero calibration at once.
The factory calibration is read from the scope and never changed.
Of it the oscilloscope uses the gains only; the generator and the multimeter use their own factors.

**Zero calibration on USB power.**
The 0 V level moves by a few ADC counts when the scope is powered by USB, from a computer or from a charger.
The scope corrects this by itself: it knows which supply the zero calibration ran on, and on the other supply it moves the 0 V level by a typical amount.
One zero calibration, on either supply, is enough.
If the zero calibration is run again on the other supply, it also measures how far 0 V moves on this scope, and the scope then uses that value.
The row `Zero calibration` shows `Done` when a zero calibration is saved, or `Done on USB power` if it ran on USB power, also after the scope is turned on again.
Without a zero calibration it shows `Probes off, Enter`, and after a failure `Failed` until the scope is turned off.
Do not connect or disconnect the USB cable while the zero calibration runs: it then fails and keeps nothing.

## Multimeter

![The multimeter](screenshots/manual/multimeter.png)

Press `DMM` to show the multimeter.
The oscilloscope stops while the multimeter is on.
Press `Scope` or `AWG` to leave it.

The screen shows the function, `AUTO` when the range is chosen automatically, the reading, and the minimum and maximum since they were reset.

| Key | Function |
| --- | --- |
| `F1`, `Up`, `Down` | Choose a function. |
| `F2` | `AC/DC`: switch between AC and DC, for a voltage or a current. |
| `F3` | `Relative`: show the reading less the reading when it was turned on. |
| `F4` | Reset the minimum and the maximum. |
| `Run/Stop` | Hold the reading. The status bar shows `Hold`. |

![Choosing a function](screenshots/manual/meter-functions.png)

To choose a function, press `F1`.
Select it with the arrow keys and press `Enter` or `F1`.
`F4` closes the window without a change.
The window shows which input socket each function uses:

- V/Ohm input: DC V, AC V, DC mV, resistance, continuity, the diode test, capacitance.
- mA input: DC mA, AC mA.
- A input: DC A, AC A.

It takes about a second to change the function.

## Signal generator and test signal

![The generator](screenshots/manual/generator.png)

Press `AWG` to show the generator.
The oscilloscope stops while the generator is on the screen.
Press `Scope` or `DMM` to leave it.
The output stays as it is set when you leave the screen.

On a 2D42 or 2D72:

| Key | Function |
| --- | --- |
| `Up`, `Down` | Select a row. |
| `Left`, `Right` | Change the value of the row. |
| `F1`, `Run/Stop` | Turn the output on or off. The status bar shows `AWG On` or `AWG Off`. |
| `F2` | Waveform: `Square`, `Ramp`, `Sine`, `Trapezoid`, `Arbitrary` or `Arb 1` to `Arb 4`. `Arbitrary` is passed over when no waveform was loaded. |
| `F3` | Frequency step: 1 Hz to 1 MHz, by ten. `Enter` does the same on the row `Frequency`. |

| Row | Values |
| --- | --- |
| `Frequency` | From 1 Hz up to 10 MHz (square), 1 MHz (ramp), 25 MHz (sine, arbitrary) or 5 MHz (trapezoid). |
| `Amplitude` | The peak-to-peak voltage, in steps of 0.2 V, up to 5 V. |
| `Offset` | In steps of 0.1 V. Half the amplitude and the offset together are 2.5 V at most. |
| `Duty cycle` | Square: the part of the period that is high, 0 % to 100 %. |
| `Symmetry` | Ramp: the part of the period that rises; 50 % is a triangle. |
| `Rise`, `High`, `Fall` | Trapezoid: the parts of the period that rise, stay high and fall; 100 % together at most. |

The picture at the top shows one period of the wave as it is set.
It does not show the frequency, the amplitude or the offset.

`Arbitrary` is one period of a waveform that a computer loads with the command `SOUR:ARB:DATA` ([docs/scpi.md](docs/scpi.md)).
The waveform is lost when the scope is turned off; `Square` is selected then.
`Arb 1` to `Arb 4` are four slots for arbitrary waveforms that are kept when the scope is turned off.
A computer saves the loaded waveform in a slot with the command `SOUR:ARB:SAVE`.
A slot without a saved waveform plays its built-in shape, the shapes that the stock firmware had from the factory:
eight steps up, eight steps down, a decaying sine wave of ten periods, and eight pulses.
`SOUR:ARB:CLE` erases a slot and brings its shape back.

A 2C42 or 2C72 has no generator.
Its output has a test signal: a square wave from 0 V to 2 V.
The same screen sets its `Frequency` and `Duty cycle`; the status bar shows `Signal`.
Use the test signal to check a probe and its compensation.

## Remote control

The scope accepts SCPI commands on its USB serial port;
see [docs/scpi.md](docs/scpi.md) for the commands and "Remote control" in the README for `tools/scpi.py`.
While a program uses the remote mode, the screen shows `Remote control is active. The keys are locked.` The power key still works.

While the battery charges, the scope can draw up to 1 A from the USB port, more than many ports give.
Such a port can turn itself off, and the scope disconnects;
a hub without its own power supply, such as a hub in a keyboard, can also disconnect the other devices on it.
Connect the scope to a port at the back of the computer or to a hub with its own power supply.

The USB port is not isolated from the inputs: the probe ground is connected to the computer's ground through the cable.

## Messages

| Message | Meaning |
| --- | --- |
| `Searching for a signal...` | `Auto` is running. The keys are locked until it ends, except the power key. |
| `No signal was found. Check the probe and the input.` | `Auto` found no signal and changed nothing. |
| `The scope is not calibrated. Run Zero calibration in the settings.` | No zero calibration is saved. Disconnect the probes and run `Zero calibration`. |
| `The zero calibration is running. Leave the inputs as they are.` | Wait for it to end, about 70 s. The bar shows the progress. The keys are locked until then, except the power key. |
| `The zero calibration is done.` | The new zero calibration is saved. |
| `The zero calibration failed. Disconnect the probes and run it again.` | An input had noise or a signal, or was not at 0 V, or no capture came. Both channels keep their zero calibration from before. |
| `The open gateware was not loaded. The scope uses the original one.` | The scope could not load the open gateware and runs with the gateware from the factory. Turn the scope off and on to try again, or set `Open gateware` to `Off`. |
| `Turn the device off and on to change the FPGA gateware.` | `Open gateware` was changed. The change takes effect after a restart. |
| `The battery is empty. Connect the charger.` | The scope turns off. |
| `The scope turns off in 10 s. Press any key to keep it on.` | No key was pressed for the time of `Auto power off`. |
| `Remote control is active. The keys are locked.` | A program controls the scope. Close the program, or disconnect the USB cable, to use the keys. |
| `No FPGA` in the status bar | The FPGA did not answer. The scope cannot capture. Turn the scope off and on again. |
| `Clipped` in the status bar | In the spectrum: the signal is beyond the range of the ADC. Choose a larger V/div. |
