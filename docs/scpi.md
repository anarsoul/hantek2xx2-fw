# Remote control (SCPI)

The scope accepts SCPI commands on its USB serial port (CDC ACM,
`1209:0001`). Current operating systems need no driver: the port appears
as `/dev/ttyACM0` on Linux and as a COM port on Windows. The baud rate
does not matter.

The command names and the reply formats follow
[OpenOSC](https://github.com/bve/OpenOSC/wiki/SCPI-Reference), and so the
Rigol DS1000Z, for the functions that this firmware has. `*IDN?` answers
with this firmware's own name, so a program that checks for OpenOSC may
not recognize the scope.

Seen on a device: `*RST`, `SING`, `*OPC?` and a capture of CH1 read with
`WAV:PRE?` and `WAV:DATA?`, 3072 points of the 1 kHz test signal with its
levels, its period and the trigger at 0 s as they should be. `SYST:KEY`, with and
without a time, and `DISP:DATA?` on a panel that is an ST7789V: two
pictures of a stopped screen were the same, and every pixel had one of
the colours the firmware draws. The rest was not run yet: see
`BACKLOG.md`.

> **The USB port is not isolated from the inputs.** The probe ground is
> connected to the computer's ground through the cable. Do not measure a
> circuit that has another ground potential with the cable connected.

## Syntax

- End every line with LF or CR LF.
- Commands are not case-sensitive and have a short and a long form:
  `TRIG:EDGE:LEV` is `TRIGger:EDGE:LEVel`.
- Put `;` between the commands of one line and write every command in
  full: `CHAN1:DISP ON;CHAN1:COUP DC`. The replies of one line come in one
  line, with `;` between them.
- Add `?` for a query. Most settings can be queried: `TIM:SCAL?`.
- Numbers may have an exponent or a unit: `1e-3`, `1 ms`, `500mV`. The
  units are s, ms, us, ns, ps; V, mV, uV; Hz, kHz, MHz. Without a unit a
  number is in s, V or Hz.
- Replies give numbers in s, V and Hz: `1.0e-03`.
- A line can have 128 characters.

A command that fails puts an error into a queue of 8. A query that fails
answers `NAN`. Read the queue with `SYST:ERR?` until it answers
`0,"No error"`.

| Error | Meaning |
| --- | --- |
| `-101`, `-104`, `-131` | The line or a number could not be read, or the unit is unknown. |
| `-109` | The command needs a value. |
| `-113` | Unknown command, or a command that is only a query, or the reverse. |
| `-114` | There is no channel with that number. |
| `-221` | Not possible with the current settings. |
| `-222` | The value is out of range. |
| `-223` | The line is too long. |
| `-224` | The value is not one of those allowed. |
| `-230` | There is no capture to read. |
| `-340` | The zero calibration failed: an input was not at 0 V. |
| `100` | `AUT` found no signal on a channel that is on. |
| `-350` | The error queue was full; errors were lost. |

The keys of the scope work during remote control. A setting changed with
a key is what a query answers afterwards.

## Common commands

| Command | |
| --- | --- |
| `*IDN?` | `hantek2xx2-fw,2xx2,<serial number>,<version>`. The serial number is `0` if the scope has none. |
| `*RST` | Restore the settings of power-on and run. |
| `*CLS` | Clear the error queue and the event register. |
| `SYST:ERR?` | Read and remove the oldest error: `-222,"Data out of range"`. |
| `*ESR?` | Read and clear the event register: 1 operation complete, 8 device error, 16 execution error, 32 command error. |
| `*STB?` | Read the status byte: 4 if the error queue is not empty, 32 if the event register is not 0. |
| `*OPC?` | Wait for a single sweep to finish, then answer `1`. |
| `*OPC`, `*WAI` | Wait for a single sweep to finish. `*OPC` then sets 1 in the event register. |
| `SYST:LOG ON\|OFF` | Send the debug console output to the port too. It is off after power-on. Its lines are mixed with the replies. |
| `SYST:KEY <key>[,<ms>]` | Press a key of the front panel and release it after the given time, 0 ms to 10000 ms; at once without a time. `SYST:KEY F1,1200` holds `F1` for 1.2 s. An unknown key gives `-224`. |
| `DISP:DATA?` | The screen as a block: `#9`, the number of bytes as 9 digits, a BMP file, LF. |
| `DISP:BRIG <percent>` | Backlight brightness, 10 to 100 in steps of 10. Another value is rounded to the nearest step. |
| `DISP:PERS OFF\|1\|5\|INF` | Persistence: how long the earlier traces of the selected channel stay on the screen, in seconds, or `INF` to keep them until a setting changes. The query answers `OFF`, `1`, `5` or `INF`. Another time gives `-224`. |
| `SYST:BEEP:STAT ON\|OFF` | Turn the key sound on or off. |
| `CAL:ZERO` | Run the zero calibration of the channels that are on. Short their inputs to ground first. It takes about 20 s with both channels on and less with one; the next reply comes when it is finished. An input that is not at 0 V gives `-340`. |
| `CAL:ZERO:CLE` | Discard the corrections of the zero calibration. |
| `SYST:STOR?` | The four flash pages that hold the settings (the first two) and the zero calibration: `blank`, `foreign` (not written by this firmware and left alone), or the page's sequence number and the bytes used, as `3:412`. |
| `SYST:STAC?` | The bytes of the stack that were never used since power-on: what is left of the RAM. |

The zero calibration sets every V/div, with the channel alone and with
both channels on, and corrects the offset so that 0 V is at the channel's
zero mark. It does so for the channels that are on when it is started,
and keeps the corrections of a channel that is off, so one probe is
enough: calibrate one channel, then the other. The relays click while
it runs. The corrections are saved and
are used again after the scope was turned off.

The settings are saved when the scope is turned off with the power key,
and restored when it is turned on. They are not saved when the supply is
removed while the scope is on.

The keys are named as on the front panel: `F1`, `F2`, `F3`, `F4`, `Menu`,
`AWG`, `DMM`, `Scope`, `Enter`, `Up`, `Down`, `Left`, `Right`, `Auto`,
`Trig`, `Run/Stop`, `Time`, `Channel`, and `Multi` for the multi-function
key. The names are not case-sensitive. The reply to a line comes when the
key is released; the scope acts on the key a moment later, so wait about
0.1 s before a query that reads the result. The scope does not beep.

The BMP file of `DISP:DATA?` is 320 by 240 pixels with 16 bits for each
pixel (5 red, 6 green, 5 blue), 153666 bytes. The pixels are read back
from the display, which takes about 1 s. The screen and the keys do not
respond during that time, and the acquisition waits.

`*OPC?`, `*OPC` and `*WAI` do not time out. If no trigger comes, close
the port and open it again, then send `STOP`.

## Acquisition

| Command | |
| --- | --- |
| `RUN`, `STOP` | Start or stop the acquisition, as the `Run/Stop` key does. |
| `AUT` | Find V/div, the vertical position, the time base and the trigger for the signals at the inputs, and run (`AUToscale`, the `Auto` key). It takes up to 4 s, under 2 s with a signal of 1.5 MHz (seen on a device); the next reply comes when it is finished. A channel without a signal keeps its settings. If no channel that is on has a signal, nothing is changed and the error is `100`. |
| `SING` | Set the sweep to single and start. The scope stops after one triggered capture. |
| `TRIG:STAT?` | `STOP`, `WAIT` (running, no capture for a while), `TD` (the last capture was triggered), `AUTO` (the last capture was taken without a trigger) or `RUN` (roll mode). |
| `ACQ:SRAT?` | Sample rate of each channel in Sa/s. |
| `ACQ:MDEP?` | Memory depth: 3072 points for each channel. |
| `ACQ:ROLL ON\|OFF` | Roll mode. Available from 100 ms/div on; `-221` at a faster time base. A faster time base turns it off. |
| `TIM:MODE MAIN\|ROLL\|XY` | Display mode: Y-T, roll mode or X-Y. X-Y shows channel 2 against channel 1 and turns both channels on; turning a channel off goes back to Y-T. `ROLL` as `ACQ:ROLL ON`. |

After `SING` the sweep stays single: `RUN` takes one more capture. Send
`TRIG:SWE AUTO` or `TRIG:SWE NORM` to go back.

## Channels

`<n>` is 1 or 2.

| Command | |
| --- | --- |
| `CHAN<n>:DISP ON\|OFF` | Turn the channel on or off. One channel is always on: turning off the only one gives `-221`. |
| `CHAN<n>:COUP DC\|AC\|GND` | Coupling. |
| `CHAN<n>:PROB <ratio>` | Probe attenuation: 1, 10, 100 or 1000. Another value gives `-224`. All voltages of the channel are multiplied by it: V/div, vertical position, trigger level, measurements and the waveform preamble. |
| `CHAN<n>:SCAL <V/div>` | V/div at the probe tip: 10 mV to 10 V in steps of 1, 2, 5 with a 1X probe, 100 mV to 100 V with a 10X probe. Another value is rounded to the nearest step. |
| `CHAN<n>:OFFS <V>` | Vertical position: the voltage by which 0 V is above the middle of the screen. The range is 4 divisions each way, the step 1/25 of a division. The position is kept in divisions: a new V/div changes the value in V. |

## Time base

| Command | |
| --- | --- |
| `TIM:SCAL <s/div>` | Time base, 5 ns to 500 s in steps of 1, 2, 5. Another value is rounded to the nearest step. |
| `TIM:OFFS <s>` | Time of the middle of the screen, counted from the trigger. A positive value moves the trigger to the left. The range is 9 divisions each way; the step is 1/25 of a division. |

## Trigger

| Command | |
| --- | --- |
| `TRIG:SWE AUTO\|NORM\|SING` | Sweep. |
| `TRIG:EDGE:SOUR CHAN1\|CHAN2` | Trigger channel. A channel that is off gives `-221`. |
| `TRIG:EDGE:SLOP POS\|NEG\|RFAL` | Rising edge, falling edge or both. |
| `TRIG:EDGE:LEV <V>` | Trigger level. The range is 4 divisions each way from the middle of the screen, at the trigger channel's V/div and vertical position; the step 1/25 of a division. |

The level is kept as a position on the screen. It stays there when V/div
changes, so its voltage changes: set V/div first, then the level.

## Waveform data

| Command | |
| --- | --- |
| `WAV:SOUR CHAN1\|CHAN2` | Channel to read. |
| `WAV:MODE RAW`, `WAV:FORM BYTE` | Accepted for compatibility. The data is always the whole capture, one byte for each point. `WAV:MODE NORM` and `MAX` are accepted and mean the same. |
| `WAV:STAR <n>`, `WAV:STOP <n>` | First and last point to read, 1 to 3072. After power-on: all of them. |
| `WAV:PRE?` | Preamble: `<format>,<type>,<points>,<count>,<x increment>,<x origin>,<x reference>,<y increment>,<y origin>,<y reference>`. |
| `WAV:DATA?` | The points as a block: `#9`, the number of bytes as 9 digits, the bytes, LF. |

In the preamble, format is 0 (byte), type is 2 (raw), count is 1. For
point `i`, counted from 0, and its byte `b`:

    time    = <x origin> + i * <x increment>            (s, 0 at the trigger)
    voltage = (b - <y origin> - <y reference>) * <y increment>    (V)

The bytes have the gain correction of the calibration, as the trace on
the screen has. `<y origin>` is the channel's position in
counts above the middle of the screen, which `CHAN<n>:OFFS` sets, and
`<y reference>` is 128, the middle of the screen.

`WAV:PRE?` and `WAV:DATA?` each read the capture that the scope holds at
that moment. Send `STOP` or use `SING` first to get a preamble and data of
the same capture, and to read both channels of one capture. While a slow
acquisition (100 ms/div and slower) still runs, and in roll mode, there
are fewer points than 3072; the preamble tells how many. In roll mode the
time of the newest point is one increment before 0.

`-230` means that there is no capture yet or that the channel was off
when the capture was taken.

## Test signal

| Command | |
| --- | --- |
| `SOUR:FREQ <Hz>` | Frequency of the test signal (square wave, 0 V to 2 V): 1 Hz, 1 kHz, 100 kHz or 1 MHz. Another value gives `-224`. |

## Example

Take one capture of the 1 kHz test signal on CH1 and read it:

    *RST
    CHAN1:SCAL 0.5;TIM:SCAL 1e-3
    TRIG:EDGE:SOUR CHAN1;TRIG:EDGE:LEV 1
    SING
    *OPC?
    WAV:SOUR CHAN1
    WAV:PRE?
    WAV:DATA?
    SYST:ERR?

`tools/scpi.py` (needs pyserial) sends lines from the command line and
saves a capture as CSV:

    tools/scpi.py '*IDN?' 'TIM:SCAL 1e-3' 'TIM:SCAL?'
    tools/scpi.py SING '*OPC?' --csv capture.csv

## Multimeter

The names are those of OpenOSC. The `DMM` and `Scope` keys do what
`SYST:MODE` does, and the screen shows the reading.

| Command | What it does |
| --- | --- |
| `SYST:MODE SCOPe\|DMM` | Selects the oscilloscope or the multimeter. The oscilloscope stops while the multimeter is selected. The USB connection stays open. |
| `SYST:MODE?` | Answers `SCOP` or `DMM`. |
| `CONF:VOLT:DC`, `CONF:VOLT:AC` | Selects DC or AC voltage. |
| `CONF:MVOL:DC` | Selects DC voltage up to 400 mV. |
| `CONF:RES`, `CONF:CONT`, `CONF:DIOD`, `CONF:CAP` | Selects resistance, continuity, the diode test or capacitance. |
| `CONF:CURR:DC`, `CONF:CURR:AC` | Selects DC or AC current at the `A` input. |
| `CONF:MCUR:DC`, `CONF:MCUR:AC` | Selects DC or AC current at the `mA` input. |
| `FUNC?` | Answers the function as in its command: `VOLT:DC`, `MVOL:DC`, `RES`, `CURR:AC`. |
| `MEAS?`, `FETC?` | Answers the last reading in V, A, ohm or F, for example `1.234e+00`. Answers `9.9e+37` if the reading is over the range, which an open input is in resistance, continuity and the diode test. |
| `READ?` | Waits for the next reading, 2 s at the most, and answers it. |
| `SYST:DMM:PACK?` | Answers the last frame of the multimeter chip, 14 bytes as 28 hexadecimal digits. |
| `SYST:DMM:HOLD ON\|OFF` | Holds the reading, or releases it. The `Run/Stop` key does the same. Gives error `-221` in the oscilloscope mode. |
| `SYST:DMM:HOLD?` | Answers `1` while the reading is held, `0` otherwise. |
| `SYST:DMM:REL ON\|OFF` | Takes the present reading as the reference and shows the difference to it, or shows the readings again. Gives error `-230` if there is no reading. |
| `SYST:DMM:REL?` | Answers `1` in the relative mode, `0` otherwise. |
| `SYST:DMM:STAT?` | Answers the minimum and the maximum reading, for example `1.2e-02,3.3e+00`. Gives error `-230` if there was no reading. |
| `SYST:DMM:STAT:RES` | Starts the minimum and the maximum anew. |

A function takes up to 2 s to be set, and the reply to the next query
comes after that. The multimeter chooses the range by itself. A function
that is selected in the oscilloscope mode is set when the multimeter is
selected. `MEAS?`, `READ?` and `SYST:DMM:PACK?` give error `-230` if there
is no reading: in the oscilloscope mode, or before the first one after a
function was selected. `*RST` selects the oscilloscope and DC voltage.
`RUN`, `SING`, `AUT` and `CAL:ZERO` give error `-221` while the multimeter
is selected; the settings of the oscilloscope can be changed and are in
force when it is selected again.

The multimeter chip sends about three readings a second. `MEAS?` and
`READ?` answer the reading as the screen shows it: held, and as the
difference to the reference in the relative mode. A new function ends the
hold and the relative mode and starts the minimum and the maximum anew; so
does a change of the relative mode for the minimum and the maximum. The
mode and the function are saved with the settings.

> **The USB port is not isolated from the multimeter inputs either.** Do
> not measure a circuit that has another ground potential with the cable
> connected.

## Not there yet

`TFORce`, `TRIG:POS`,
`SYST:REM`, measurements, `WAV:POIN`, `AUTO`, `RANGE` and the other
commands of the multimeter, and
everything of the generator. They answer `-113`.

## How it is made

`src/scpi.rs` has the parser and the commands. `src/usb.rs` puts what the
host sends into a pipe and sends what `scpi` replies; the task of `scpi`
runs in the main executor, so a command may wait. A setting goes to
`fpga::task` as a `fpga::Remote` in the queue the keys use, and the reply
is sent after `fpga::task` has written it to the FPGA (`fpga::ANSWER`).
Queries read `fpga::status()`, which the task of the FPGA brings up to
date in every pass. For `WAV:PRE?` and `WAV:DATA?` the task copies one
channel of the capture it holds, with the correction, into
`fpga::WAVEFORM`, from where it is sent while the scope goes on.

`SYST:KEY` puts the key into the queue of the screen, `ui::EVENTS`, as
the key scan does. For `DISP:DATA?` `scpi` sends the header of the file
and `ui`, which alone has the LCD, reads the memory of the panel row by
row (`Lcd::read_row`) and sends the rows.

The form of the preamble and of the block is that of the Rigol DS1000Z,
which OpenOSC names as its model. OpenOSC's documents do not spell it
out for `WAV:PRE?`, so that a program written for OpenOSC reads it right
is a guess.
