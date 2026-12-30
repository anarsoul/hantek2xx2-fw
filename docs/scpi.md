# Remote control (SCPI)

The scope accepts SCPI commands on its USB serial port (CDC ACM, `1209:0001`).
Current operating systems need no driver: the port appears as `/dev/ttyACM0` on Linux and as a COM port on Windows.
The baud rate does not matter.

The USB device descriptor has the model as the product string, `Hantek 2C72`, and the serial number of the scope as the serial number string, both as in `*IDN?`, so a program can tell one scope from another without opening the port.
The manufacturer string is `hantek2xx2-fw`.
Programs recognize this firmware by it: `1209:0001` is a test number that other devices may use too and that will change, and the manufacturer string will stay the same.
A scope without a serial number has no serial number string.
`SYST:AWG:FORC` does not change the model.
The port appears about 2 s after the scope is turned on, when the scope has read both (seen on a device: the host sees the device 0.9 s after the firmware starts, which is 1 s after the power key, and has the port 0.1 s later).
If the FPGA does not answer, the port appears after 5 s more, as `Hantek 2Cx2` without a serial number.

The command names and the reply formats follow [OpenOSC](https://github.com/bve/OpenOSC/wiki/SCPI-Reference), and so the Rigol DS1000Z, for the functions that this firmware has.
`*IDN?` answers with this firmware's own name, so a program that checks for OpenOSC may not recognize the scope.

Seen on a device, a 2C72 with the test signal on CH1 and nothing on CH2:

- Every command of "Common commands" but `CAL:ZERO` and `CAL:ZERO:CLE`, and every command of "Acquisition", "Channels", "Time base", "Trigger", "Waveform data" and "Test signal" but those named below, each value set and read back;
  the errors of the table below but `-101`.
- A capture of the test signal at every time base from 5 ns/div to 50 ms/div: its period was within 0.03 % of what was set, and the trigger at 0 s.
  At 200 ms/div in the normal sweep, with `TIM:OFFS` from nine divisions left to nine right, the edge was at 0 s in every capture after a move;
  at 2 s/div and 5 s/div too (50 S/s and 20 S/s).
  The test signal of 1 Hz has a period of 1.0106 s there and at 200 ms/div, that of 10 Hz 0.1005 s.
- `SYST:KEY Enter` after `Time` puts the trigger back in the middle, and after `Trig` the level half way up the signal:
  0.98 V for the test signal of 0 V to 2 V.
  `TIM:OFFS` while stopped draws the held capture with the trigger mark in its new place.
- `SYST:KEY`, with and without a time, and `DISP:DATA?` on a panel that is an ST7789V.
- "Frames", `SYST:REM`, `TFOR`, `CHAN<n>:BWL`, `SYST:DMM:READ?`, `SYST:DMM:RES?`, `SYST:DMM:STAT?` and "Measurements":
  a frame has the bytes and the preambles that `WAV:DATA?` and `WAV:PRE?` give for the same capture, and the measurements are those of the test signal at 1 kHz to 1 MHz and duty cycles of 25 %, 50 % and 80 %.
- `ACQ:SRAT:LIM` and `WAV:RAW?` with a PDM stream of 4 Mbit/s.
- `ACQ:SRAT?` and `ACQ:SRAT:MAX?` with nine digits: the four limits, the replies of before sent back, and the rates at 100 ns/div, 1 us/div and 500 s/div, all as in `sample_rates` of `tools/test-sim.py`.
- `SYST:REM` with `AUT` and `CAL:ZERO`: `Remote control is active.` is back when their own message is gone.
  `SYST:REM OFF` while stopped draws the capture that was held in the remote mode, in Y-T, in the scan at 100 ms/div, in roll mode and with the spectrum.
- `WAV:SNAP` and `WAV:SPEC?` in the remote mode: after each change of the test signal the spectrum had the new frequency, at 1 ms/div (70 ms to 90 ms a reply) and in the scan at 100 ms/div (1.5 s).
  A change of the test signal from the settings list starts the trace anew in roll mode and a new scan at 100 ms/div.
- `CAL:ZERO` with the test signal on CH1 gives `-340`, and `AUT` with coupling GND gives `100`.
- With the test signal on CH2 and CH1 open: the trigger on CH2 put the edge at 0 s within a few samples, rising and falling, at 1 ms/div, 10 us/div and 500 ns/div, with CH1 on and with CH2 alone;
  both channels in the scan and in roll mode at 100 ms/div;
  300 frames of `WAV:FRAM?` with CH2's signal in them, none repeated.
- `TRIG:POS`, `WAV:POIN` with its three modes, `WAV:ENV?` and `WAV:SNAP` with the test signal, with one channel on and with both:
  the points are those that a computer makes of the whole capture by the rules below. zoyi_gui, with its code for this firmware turned off, reads the scope as one with OpenOSC;
  `PLAN.md` has what it still needs to know.

Seen on a 2D42 with the generator's output on CH1 (2026-12-18), with a host on macOS:

- The device descriptor: `Hantek 2D42`, `hantek2xx2-fw`, the serial number as in `*IDN?`, and USB 2.10 (2.00 since 2026-12-19).
- A program that does not set DTR: the commands and the replies work, and the remote mode is on.
- A second program that opened the port while the first waited for the reply to `*OPC?`: the replies crossed.
  While DTR is set the scope cannot tell that another program opened the port, and the host gives the replies to whichever program reads first.
  Do not share the port.
- `WAV:FRAM?` read without a pause for two hours in the remote mode, CH1 at 10 us/div with a sine of 100 kHz:
  273000 frames, 37.9 a second, all whole, no `NAN`, no error, the number of the capture always going up.
  It went up by 280049: the scope made 38.9 captures a second, a little more than the program read.
  The stack never used stayed the same from start to end.
- The capture held when the remote mode ends while the scope is stopped, with a setting changed in the remote mode (100 us/div to 1 ms/div, the scan from 100 to 200 ms/div, the roll from 200 to 500 ms/div):
  drawn right after `SYST:REM OFF`, and crossing the middle as often as a capture taken while stopped without the remote mode.
  The spectrum, turned on in the remote mode, was drawn too.

For the rest see `HISTORY.md` and `UNTESTED.md`.

> **The USB port is not isolated from the inputs.**
> The probe ground is connected to the computer's ground through the cable.
> Do not measure a circuit that has another ground potential with the cable connected.

## Syntax

- End every line with LF or CR LF.
- Commands are not case-sensitive and have a short and a long form: `TRIG:EDGE:LEV` is `TRIGger:EDGE:LEVel`.
- Put `;` between the commands of one line and write every command in full: `CHAN1:DISP ON;CHAN1:COUP DC`.
  The replies of one line come in one line, with `;` between them.
- Add `?` for a query.
  Most settings can be queried: `TIM:SCAL?`.
- Numbers may have an exponent or a unit: `1e-3`, `1 ms`, `500mV`.
  The units are s, ms, us, ns, ps; V, mV, uV; Hz, kHz, MHz; %; and dBV or dB for the levels of the spectrum.
  Without a unit a number is in s, V, Hz or percent.
  A number that is a count, a ratio or a sample rate takes no unit, and a unit gives `-131`:
  those of `*ESE`, `CHAN<n>:PROB`, `ACQ:SRAT:MAX`, `DISP:BRIG`, `WAV:STAR`, `WAV:STOP`, `WAV:POIN`, `WAV:ENV?`, the time of `SYST:KEY`, the slot of the `SOUR:ARB` commands and the numbers of the `DIAG:FPGA` commands.
- A setting that is `ON|OFF` also takes `1` and `0`, and its query answers `1` or `0`.
- Replies give numbers in s, V, Hz and percent: `1.0e-03`.
  A number has seven significant digits at the most and is rounded to them;
  the sample rates of `ACQ:SRAT?` and `ACQ:SRAT:MAX?` have nine, and `SOUR:FREQ?` answers the whole number of Hz.
- Some commands have a second name: `SYST:ERR:NEXT?` and `SYST:ERR:ALL?` for `SYST:ERR?` (both answer one error);
  `TIM:MAIN:SCAL` and `TIM:MAIN:OFFS` for `TIM:SCAL` and `TIM:OFFS`;
  `SOUR1:FREQ` and `FREQ` for `SOUR:FREQ`;
  `OUTP:STAT` for `OUTP`;
  `SYST:GEN:PRES?` and `SYST:GEN:FORC` for `SYST:AWG:PRES?` and `SYST:AWG:FORC`;
  `SYST:BEEP` for `SYST:BEEP:STAT`;
  `MEASurement:ITEM?` for `MEAS:ITEM?`;
  and `CONF:MVOL` for `CONF:MVOL:DC`.
- A line can have 128 bytes, the CR of CR LF included: 127 characters with CR LF.
  A longer line is not executed and gives `-223`.
  The bytes of a block do not count.
- A line that is not executed (too long, with a byte that is not UTF-8, with more than one block, or with a block of no length) answers `NAN` for each of its queries, in one reply line:
  `*IDN?;*OPC?` gives `NAN;NAN`.
  A query there is a command whose header ends with `?`.
  The same holds for the queries before a block whose bytes stop.
- A definite-length block (`#`, the number of digits of the length, the length in bytes, the bytes) is taken only by `SOUR:ARB:DATA` and `CAL:FACT`;
  its bytes may hold LF.
  An indefinite-length block (`#0`) is not taken, and its line is not executed.

A command that fails puts an error into a queue of 8.
A query that fails answers `NAN`.
Read the queue with `SYST:ERR?` until it answers `0,"No error"`.

| Error | Meaning |
| --- | --- |
| `-101`, `-104`, `-131` | The line or a number could not be read, or the unit is unknown. |
| `-109` | The command needs a value. |
| `-113` | Unknown command, or a command that is only a query, or the reverse. |
| `-114` | There is no channel with that number. |
| `-161` | A block of `SOUR:ARB:DATA` or `CAL:FACT` was cut short or is not of definite length, a block of `CAL:FACT` is not 252 bytes long, or a line has more than one block. |
| `-221` | Not possible with the current settings. |
| `-222` | The value is out of range. |
| `-223` | The line is too long, or a block of `SOUR:ARB:DATA` has the wrong number of bytes. |
| `-224` | The value is not one of those allowed. |
| `-230` | There is no capture to read, no point of it between `WAV:STAR` and `WAV:STOP`, no spectrum, no reading of the multimeter, or no such calibration record. |
| `-240` | With the feature `fpga-diag` only: the gateware was not loaded. |
| `-241` | The model has no signal generator. |
| `-250` | The flash did not take the data of `SOUR:ARB:SAVE`, `SOUR:ARB:CLE`, `CAL:FACT` or `CAL:FACT:CLE`, or the processor reports less than 512 KB of flash. |
| `-340` | The zero calibration failed: an input had noise or a signal, or was not at 0 V. |
| `100` | `AUT` found no signal on a channel that is on. |
| `-350` | The error queue was full; errors were lost. |

Read the replies as they come.
The serial driver of the host keeps what the program has not read yet, as much as it has room for.
If the host takes nothing for 2 s, the scope drops the reply that waits, without an error, and goes on with the next part of the reply or the next line.
A long reply, such as a block or `DISP:DATA?`, then arrives cut short or with a gap.
After such a pause, discard what arrives and find the next reply with `*ESE`, as described in its entry below.
Replies to a program that closed the port are not sent to the next program that opens it.
The commands that such a program left are not executed for the next one either:
when a program opens the port, the scope drops the rest of the line that it is executing, a wait of `*WAI` or `*OPC` included, and the lines that it has not executed yet.
A key that `SYST:KEY` holds is released at once.
The error queue and the event register are cleared, as with `*CLS`.

The keys of the scope work during remote control.
A setting changed with a key is what a query answers afterwards.

## Common commands

| Command | |
| --- | --- |
| `*IDN?` | `hantek2xx2-fw,<model>,<serial number>,<version>`, for example `hantek2xx2-fw,2C72,CN22040012345678-70,v0.1.0-12-g4a513f1`. The version is what `git describe` said at the build: the tag alone if the commit has one, as `v0.1.0`, or `v0.1.0-rc1` for a pre-release, else the last tag of a release, the number of commits since it and the commit, or the commit alone while there is no tag, with a `+` at the end if the files were not as committed. The serial number is `0` if the scope has none. See "The model" below. |
| `SYST:CAP?` | The functions of this firmware in one line, for a program that has to know what it can ask for. See "Capabilities" below. |
| `*RST` | Set the oscilloscope, the cursors and the signal generator to their default settings, select the oscilloscope and DC voltage, and run. `WAV:SOUR` is `CHAN1` again, and `WAV:STAR`, `WAV:STOP` and `WAV:POIN` give the whole capture. The brightness, the backlight timer, the auto power off, the persistence, the key sound, `SYST:LOG`, `SYST:GAT`, `SYST:AWG:FORC` and `*ESE` do not change. The error queue and the event register are not cleared: use `*CLS`. |
| `*CLS` | Clear the error queue and the event register. |
| `SYST:ERR?` | Read and remove the oldest error: `-222,"Data out of range"`. |
| `*ESR?` | Read and clear the event register: 1 operation complete, 8 device error, 16 execution error, 32 command error. |
| `*ESE <value>` | Set the event enable register, 0 to 255. It is 0 after power-on, and `*RST` and `*CLS` do not change it. Another value gives `-222`. This firmware only stores the value: it does not change the answer to `*STB?`. After a timeout, a program can use it to find out which reply belongs to which query: set a new value, then read lines until that value arrives. The query answers the value. |
| `*STB?` | Read the status byte: 4 if the error queue is not empty, 32 if the event register is not 0. |
| `*OPC?` | Wait for a single sweep to finish, then answer `1`. If the program sends anything while the scope waits, the wait ends and the answer is `0`; what was sent is executed after that. |
| `*OPC`, `*WAI` | Wait for a single sweep to finish. `*OPC` then sets 1 in the event register. |
| `SYST:LOG ON\|OFF` | Send the debug console output to the port too. It is off after power-on, and stays on until `SYST:LOG OFF` or until the scope is turned off, also for the next program that opens the port. Its lines are mixed with the replies. The query answers `1` or `0`. |
| `SYST:REM ON\|OFF` | Turn the remote mode on or off. In the remote mode the scope does not draw the traces and shows `Remote control is active.`, so that a program can read captures faster with `WAV:FRAM?`: see "Frames". With `TIM:MODE FFT` the spectrum is still made for `WAV:SPEC?`. The keys of the front panel are locked while a program has the port open, except the power key; `SYST:KEY` works. The remote mode ends with `SYST:REM OFF`, with `*RST`, when the program closes the port, and when the USB cable is disconnected. When it ends, the screen shows the capture that the scope holds, also when the scope is stopped. If no program has the port open, any key ends it, and does nothing else. It is off after power-on. The query answers `1` or `0`. |
| `SYST:KEY <key>[,<ms>]` | Press a key of the front panel and release it after the given time, 0 ms to 10000 ms; at once without a time. `SYST:KEY F1,1200` holds `F1` for 1.2 s. The key is released earlier if another program opens the port. An unknown key gives `-224`. While the zero calibration or the auto set runs, started with a key, the keys do nothing, also those of this command. |
| `DISP:DATA?` | The screen as a block: `#9`, the number of bytes as 9 digits, a BMP file, LF. |
| `DISP:BRIG <percent>` | Backlight brightness, 10 to 100 in steps of 10. Another value from 5 on is rounded to the nearest step; a value below 5 or above 100 gives `-222`. The brightness that is set, also while the screen is dimmed. A new value ends the dimming. |
| `DISP:BRIG:TIM OFF\|30\|60\|120\|300` | Backlight timer (`DISPlay:BRIGhtness:TIMer`): the time in seconds without a key press after which the screen is dimmed, or `OFF`. The time begins anew with this command, with `DISP:BRIG`, with `SYST:POW:TIM`, and with a key, also one of `SYST:KEY`; other commands do not count. Another time gives `-224`. `*RST` does not change it. |
| `DISP:PERS OFF\|1\|5\|INF` | Persistence: how long the earlier traces of the selected channel stay on the screen, in seconds, or `INF` to keep them until a setting changes. If the selected channel is off, the traces of the other channel are kept. The query answers `OFF`, `1`, `5` or `INF`. Another time gives `-224`. |
| `CURS:MODE OFF\|TIME\|VOLT\|BOTH` | Turn the cursors on or off: the two time cursors, the two voltage cursors, or all four. The query answers `OFF`, `TIME`, `VOLT` or `BOTH`. `*RST` turns them off and puts them two divisions either side of the middle of the screen. |
| `CURS:XA <seconds>`, `CURS:XB <seconds>` | Put time cursor A or B at a time after the trigger; a negative time is before the trigger. The cursor goes to the nearest column of the screen, 1/25 of a division. A time that is not on the screen gives `-222`. The query answers the time in seconds. With the spectrum (`TIM:MODE FFT`) they are frequency cursors instead: `<hertz>`, the left edge of the column; units `HZ`, `KHZ`, `MHZ`. While the scope is stopped, the frequencies are those of the spectrum on the screen, also after a change of the time base. |
| `CURS:YA <volts>`, `CURS:YB <volts>` | Put voltage cursor A or B at a voltage of the selected channel, at the tip of the probe. The cursor goes to the nearest row of the screen, 1/25 of a division. A voltage that is not on the screen gives `-222`. The query answers the voltage in volts. With the spectrum they are level cursors instead: `<dBV>`, a row being 1/25 of a division of `DISP:FFT:SCAL`; unit `DBV`. |
| `CURS:XDEL?` | The time from cursor A to cursor B in seconds; with the spectrum, the frequency in hertz. |
| `CURS:YDEL?` | The voltage from cursor A to cursor B in volts; with the spectrum, the level in dB. |
| `CURS:SOUR?` | The channel that the voltage cursors measure: `CHAN1` or `CHAN2`. It is the selected channel, which the `Channel` key and `F3` after the multi-function key change. OpenOSC has no commands for cursors or markers in the spectrum; these follow the cursors of the time and the voltage. |
| `SYST:POW:TIM OFF\|300\|600\|1200\|1800` | Auto power off (`SYSTem:POWer:TIMer`): the time in seconds without a key press after which the scope turns off when it runs on its battery, or `OFF`. On USB power the scope stays on. The time begins anew with this command and with those that `DISP:BRIG:TIM` names. Another time gives `-224`. `*RST` does not change it. |
| `SYST:BEEP:STAT ON\|OFF` | Turn the key sound on or off. The query answers `1` or `0`. |
| `SYST:GAT ON\|OFF` | The setting `Open gateware` (`SYSTem:GATeware`): with `ON` the scope loads the open gateware into the FPGA each time it is turned on. It is `OFF` by default. A change takes effect after the scope is turned off with the power key, which saves it, and on again. `*RST` does not change it. The query answers two numbers: `1` or `0` for the setting, then `1` if the open gateware runs now or `0` if the gateware from the factory does. `1,0` is a change that waits for the restart, or a load that failed. Of this firmware, not of OpenOSC. |
| `CAL:ZERO` | Run the zero calibration of both channels, whichever are on. Disconnect both probes first: nothing may be connected to the inputs. It takes about 70 s; the next reply comes when it is finished. An input that has noise or a signal, or is not at 0 V, gives `-340`, and both channels keep what they had before. It measures the offset of 0 V and the span of the vertical position (`CAL:ZERO:OFFS?`), the level with coupling GND (`CAL:ZERO:GND?`), the two halves of the ADC for the interleaved sampling of a channel that is on alone (`CAL:ZERO:INT?`), and how far 0 V moves at the fast clocks of 5 us/div and faster (`CAL:ZERO:CLOC?`). The 0 V level moves a little on USB power. The result is for the supply that the scope is on now, the battery or USB power. If the last zero calibration was on the other supply, it also measures how far 0 V moves between the two (`CAL:ZERO:POW?`). If the USB cable is connected or disconnected while it runs, nothing is kept and it gives `-340`. |
| `CAL:ZERO:CLE` | Discard what the zero calibration found. Typical values are used until it is run again. |
| `CAL:ZERO:OFFS?` | What the zero calibration found of the offset DAC at the present V/div and channel mode (one channel on, or both): for CH1, then CH2, the value that puts 0 V at the middle of the screen on the supply that the scope is on now (see `CAL:ZERO:POW?`), and what it changes by when the trace goes four divisions up. 4 numbers; `NAN` for a channel that was not measured there, which gets typical values. Of this firmware, not of OpenOSC. |
| `CAL:ZERO:GND?` | Where the samples of CH1 and CH2 are with coupling GND, in ADC counts from the middle, as the zero calibration found it in the present channel mode (one channel on, or both) and at the present time base. With one channel on they can be a count or two higher, and from 5 us/div down a count or two higher again, or about 3 counts with the interleaved sampling. `NAN` for a channel that was not measured. Of this firmware, not of OpenOSC. |
| `CAL:ZERO:POW?` | The supplies of the zero calibration: `<now>,<calibrated>,<CH1>,<CH2>`, for example `EXT,BATT,-21,-25`. `<now>` is the supply that the scope is on: `BATT` (the battery) or `EXT` (USB power, from a computer or a charger). `<calibrated>` is the supply that the last zero calibration ran on: `BATT`, `EXT`, or `NONE` if there is no zero calibration or it was made by an older build. `<CH1>` and `<CH2>` are how far the offset DAC value that puts 0 V at the middle moves on USB power from that on the battery, in steps of the offset DAC, the same at every V/div. They are measured when the zero calibration runs on one supply after it ran on the other. `NAN` is a channel that was not measured: it gets -23. On the supply that the zero calibration ran on, nothing is added. Of this firmware, not of OpenOSC. |
| `CAL:ZERO:CLOC?` | What is added to the offset DAC value of 0 V at the fast clocks of the FPGA, without the interleaved sampling, at the present V/div and channel mode (one channel on, or both), in steps of the offset DAC: for CH1, then CH2, at the clocks of 125 MHz (200 ns/div and faster without a limit of the sample rate), 100 MHz (5 us/div to 500 ns/div, and faster with the limit of 200 MSa/s), 71.4 MHz (1 us/div and faster with the limit of 142.9 MSa/s) and 38.5 MHz (2 us/div and faster with the limit of 76.9 MSa/s). 8 numbers. 0 V is a little lower at these clocks than at the 10 MHz of 10 us/div and slower, where the zero calibration finds it. `NAN` for a channel that was not measured: it gets no correction. Of this firmware, not of OpenOSC. |
| `CAL:ZERO:INT?` | The corrections that the zero calibration measured for the interleaved sampling (below 1 us/div with one channel on), in ADC counts, at the present V/div of each channel: 16 numbers, what is added to the even and to the odd samples of CH1 at 250 MS/s, 200 MS/s, 142.9 MS/s and 76.9 MS/s, then the same of CH2. Those of 250 MS/s are the ones measured at 200 MS/s: at 250 MS/s, over the rated speed of the ADC, the halves are too unsteady to be measured. `NAN` is a channel that was not measured: its samples get no correction. |
| `CAL:FACT <block>` | Save a copy of the factory calibration in the flash of the processor: a block of 252 bytes, `#3252` and the bytes. The first 236 bytes are `CaliParam` (the gains of the channels, the factors of the generator and of the A range, the serial number) and the last 16 are the factors of the mA ranges, as in bytes 504 to 755 of `DIAG:UFM?`; see `docs/calibration.md`. Each of the two parts that is good is used in place of that of the FPGA; fill a part with `0xff` to keep that of the FPGA. A good `CaliParam` takes the place of all of that of the FPGA: if it has a serial number and no gains (`volt_cali_flag` is not 1), no gain of the FPGA is used either. On a scope that has no such part in the FPGA, a part filled with `0xff` is then not there at all, also if the copy that was saved before had it: send both parts, the other one as `CAL:FACT?` gives it, or erase the copy with `CAL:FACT:CLE` to have it made again from what the stock firmware left. Turn the scope off and on afterwards: the copy is used from the next power-on. The FPGA is not written. This is for a scope that has no factory calibration in the FPGA, from a backup of its flash, and for a calibration of your own. `-161` if the block is not 252 bytes, `-222` if neither part is good (a flag that is not 0, 1 or `0xff`, a gain or a factor of the multimeter outside 0.8 to 1.2, a factor of the generator outside 0.5 to 2 or an offset outside 2.5 V), `-250` if the flash did not take it, or if the two pages of the copy hold something that this firmware did not write: send `CAL:FACT:CLE`, which erases them, and send the copy again. `tools/scpi.py --factory-load FILE` sends a copy, a record saved with `--ufm` or a backup of the whole flash. Of this firmware, not of OpenOSC. |
| `CAL:FACT?` | Block of the copy of the factory calibration that is saved, 252 bytes. Error -230 if there is none. `tools/scpi.py --factory FILE` saves it to a file. |
| `CAL:FACT:CLE` | Erase the copy of the factory calibration. Turn the scope off and on afterwards: until then no factory calibration is used, and from the next power-on that of the FPGA is. On a scope that has none in the FPGA, the copy is made again from what an older stock firmware left in the flash, if it is still there (`CAL:FACT:STOC?`). |
| `CAL:FACT:STOC?` | Block of what an older stock firmware left of the factory calibration in the flash of the processor, 252 bytes as they are there, not checked: `CaliParam` from `0x08059800` and the factors of the mA ranges from `0x0805c000`. All `0xff` on a scope that never had them there. At power-on, a scope that has no copy takes the parts that its FPGA does not have from there and saves them as the copy, if they are good. A part that the image of this firmware has grown over is not read and is sent as `0xff`; error -230 if both are. `tools/scpi.py --factory-stock FILE` saves it to a file. |
| `SYST:STOR?` | The four flash pages that hold the settings (the first two, at `0x0807c000`) and the zero calibration (at `0x0807e000`): `blank`, `damaged` (a save was cut short there; the page is erased when the next record goes to it), `foreign` (not written by this firmware; nothing is saved to its pair), or the page's sequence number and the bytes used, as `3:412`. `absent` for each if the processor reports less than 512 KB of flash: then nothing is read or saved. |
| `SYST:STAC?` | The bytes of the stack that were never used since power-on: what is left of the RAM. |
| `DIAG:UFM?` | Block of the calibration record that was read from the FPGA's UFM at power-on, 768 bytes as read; see `docs/calibration.md` for its layout. The UFM is not read again. Error -230 if the record could not be read. The virtual device sends a record that it makes up. `tools/scpi.py --ufm FILE` saves it to a file. Of this firmware, not of OpenOSC. |
| `DIAG:FPGA:ID?` | With the feature `fpga-readback` only. The FPGA's configuration port, each field in hexadecimal as read, high byte first: `ID` IDCODE, `USER` USERCODE, `TRACE` TraceID, `STAT` the status before and `STAT_EN` after the enable, `FEAT` the feature row, `FEABITS`, `OTP`. All zeros on the virtual device. |
| `DIAG:FPGA:CONF? <n>` | With the feature `fpga-readback` only. Block of the configuration flash from page `64 * n`, 1024 bytes (the last, `n` = 33, 1008); `n` from 0 to 33, 2175 pages in all. Error -230 on the virtual device. `tools/fpga-readback.py` reads them all. |
| `DIAG:FPGA:LOAD` | With the feature `fpga-diag` only. Loads the open gateware into the SRAM of the FPGA while the scope runs, whatever `SYST:GAT` is; see "Loading the SRAM" in `docs/fpga.md`. The scope goes on with it, set as it was. Error -240 if the load failed: Hantek's design runs then. On a model with a generator the output is turned off for the load. |
| `DIAG:FPGA:LOAD?` | With the feature `fpga-diag` only. How the last `LOAD` or `REFR` went: `LOADED`, `REFRESHED`, or the step that failed, `FAIL_ID`, `FAIL_REFR`, `FAIL_ENAB`, `FAIL_ERAS`, `FAIL_LOAD` or `FAIL_VERS` (another design answers). Then in hexadecimal `ID` the IDCODE, the status before (`START`) and after each step (`REFR`, `ENAB`, `ERAS`, whether all of the bitstream went out `SENT`, right after it `FIRST` and at most 100 ms later `LOAD`, with the port off `AFTER`), and after the refresh that follows a failure (`REST`), 0 for a step that was not reached, and register 05 before that refresh (`RUNS`) and at the end (`VERS`). Last, in decimal, `WAIT`: how many reads of register 05, 1 ms apart, did not give the version of the gateware before `RUNS` was read, 20 at the most; and `TRY`: how often the gateware was loaded, 3 times at the most, 0 for `REFR`. It is loaded again when the FPGA took it and it does not answer. All the fields but `ID` and `START` are of the last time. Error -230 if there was none. |
| `DIAG:FPGA:TEST <bits>` | With the feature `fpga-diag` only, while `gateware/third.v` runs, else error -221. Changes the register `16` of that design: 1 takes the other edge of the clock of the half of the ADC for channel 1 than the firmware takes at that sample rate, 4 that of the half for channel 2, 2 writes a pattern in place of the ADC, the byte `a ^ a >> 8` at the address `a` of the ring; the sum of them does all of these. It stays until the next write or load. |
| `DIAG:FPGA:LINK? <n>` | With the feature `fpga-diag` only, with Hantek's design too. Reads the version of the FPGA and starts a capture `<n>` times, 1 to 5000, each sent once, and answers six numbers: the reads, those not answered, those with another version, the starts, those not heard, and the captures that did not become complete in 20 ms. The scope has to run, with a capture of 0.1 ms to 1 ms, as at 10 us/div, else error -221. |
| `DIAG:FPGA:REFR` | With the feature `fpga-diag` only. Has the FPGA load the design in its flash again, Hantek's, without an erase. The scope goes on with it, set as it was. |

The zero calibration sets every V/div, with the channel alone and with both channels on, and finds the offset that puts 0 V at the channel's zero mark and the offset that moves the trace by four divisions.
It does so for both channels, whichever are on when it is started, and turns off again a channel that was off.
If an input has noise or a signal, it stops, and both channels keep what they had before.
The relays click while it runs.
What it finds is saved and is used again after the scope was turned off.
The self-calibration of the stock firmware, in the FPGA's user flash, is not used:
after installing this firmware, and after `CAL:ZERO:CLE`, the scope has typical values until `CAL:ZERO` is run.

The settings are saved when the scope is turned off with the power key or turns itself off because the battery is empty, and restored when it is turned on.
A single sweep is saved as a normal one.
They are not saved when the supply is removed while the scope is on.

The keys are named as on the front panel: `F1`, `F2`, `F3`, `F4`, `Menu`, `AWG`, `DMM`, `Scope`, `Enter`, `Up`, `Down`, `Left`, `Right`, `Auto`, `Trig`, `Run/Stop`, `Time`, `Channel`, and `Multi` for the multi-function key.
The names are not case-sensitive.
The reply to a line comes when the key is released; the scope acts on the key a moment later, so wait about 0.1 s before a query that reads the result.
The scope does not beep.

The BMP file of `DISP:DATA?` is 320 by 240 pixels with 16 bits for each pixel (5 red, 6 green, 5 blue), 153666 bytes.
The pixels are read back from the display, which takes about 1 s.
The screen and the keys do not respond during that time, and the acquisition waits.

`*OPC?`, `*OPC` and `*WAI` do not time out.
If no trigger comes, send `STOP` to end `*OPC?`: it answers `0`, and the scope stops.
`*OPC` and `*WAI` hold back the lines that follow them, so a line does not end them: close the port and open it again, then send `STOP`.

The model in `*IDN?` is `2C42`, `2C72`, `2D42` or `2D72`.
The letter is `D` if the scope has a signal generator.
The third character is `4` for 40 MHz and `7` for 70 MHz, taken from the end of the serial number, `-40` or `-70`;
it is `x` if the scope has no serial number or another ending, as in `2Cx2`.

### Capabilities

`SYST:CAP?` answers in every mode with fields `KEY=value`, separated by commas, in one line, which is divided here.
A value that is a list has `;` between its items:

    MODEL=2D72,FW=v0.1.0-12-g4a513f1,CHAN=2,GEN=AWG,
    DATA=WIN;SHOT;MEAS;WAVE;ENV;FRAM;SPEC,
    CODES=25,TIMEBASE=5e-9..500,VDIV=0.01;0.02;0.05;0.1;0.2;0.5;1;2;5;10,
    PROBE=1;10;100;1000,COUP=DC;AC;GND,BWL=20M,SLOPE=POS;NEG;RFAL,
    ROLL=0.1,REM=1,TRIGREC=FIXED,TRIG=FORCE,SCOPE=AUTO;HOFF,
    DMMF=VDC;VAC;RES;CONT;DIOD;CAP;ADC;AAC;MVDC;MADC;MAAC,DMMX=HOLD;REL,MODE=1,GATE=1,
    GENF=SIN:1..2.5e7;SQU:1..1e7;RAMP:1..1e6,DUTY=0..100:1,
    GENLEV=0..5:0.002,GENOFF=-2.5..2.5:0.001

A model without a signal generator ends with `GENF=SQU:1..1e7,DUTY=0..100:1`, the test signal, and has `GEN=PIN`.

| Field | |
| --- | --- |
| `MODEL`, `FW` | The model and the version, as in `*IDN?`. |
| `CHAN` | The number of oscilloscope channels. |
| `GEN` | `AWG` if the scope has a signal generator, and after `SYST:AWG:FORC ON`. `PIN` if it has the test signal only: a square wave of which the frequency and the duty cycle can be set. |
| `DATA` | What the scope sends: `WIN` is `WAV:STAR`, `WAV:STOP`, `WAV:POIN` and `WAV:POIN:MODE` for `WAV:FRAM?`, `SHOT` is `DISP:DATA?`, `MEAS` is `WAV:MEAS?`. `WAVE` is `WAV:FRAM?` with `WAV:POIN` and its three modes, `ENV` is `WAV:ENV?`, `SPEC` is `WAV:SPEC?`. `FRAM` is `WAV:FRAM?` of this firmware. |
| `CODES` | ADC codes in a vertical division. |
| `TIMEBASE` | The fastest and the slowest time base in s/div. The steps between them are 1, 2, 5. |
| `VDIV` | The values of V/div with a 1X probe. |
| `PROBE` | The values of `CHAN<n>:PROB`. |
| `COUP` | The values of `CHAN<n>:COUP`. |
| `BWL` | The bandwidth limit, the value of `CHAN<n>:BWL` besides `OFF`. |
| `SLOPE` | The values of `TRIG:EDGE:SLOP`. |
| `ROLL` | The fastest time base in s/div that has the roll mode. The roll mode is on only after `ACQ:ROLL ON`, and not by itself at a slow time base as in OpenOSC. |
| `REM` | `1`: `SYST:REM` is available and gives more frames a second. |
| `TRIGREC` | `FIXED`: the trigger is not at `TRIG:POS` percent of the capture. See `TRIG:POS`. |
| `TRIG` | `FORCE`: `TFOR` is available. |
| `SCOPE` | `AUTO`: `AUT` and then `*OPC?`. `HOFF`: `TIM:OFFS`. |
| `DMMF` | The functions of the multimeter: DC and AC voltage, resistance, continuity, diode test, capacitance, DC and AC current at the `A` input, DC voltage up to 400 mV, DC and AC current at the `mA` input. |
| `DMMX` | `HOLD` is `SYST:DMM:HOLD`, `REL` is `SYST:DMM:REL`. |
| `MODE` | `1`: the oscilloscope and the multimeter work one at a time. Select one with `SYST:MODE`. |
| `GATE` | `1`: the scope has an open gateware for the FPGA. See `SYST:GAT`. |
| `GENF` | The waveforms of the output that follow OpenOSC Panel's list, each with its lowest and its highest frequency in Hz. The other waveforms of `SOUR:FUNC` are not listed. |
| `DUTY` | The lowest and the highest duty cycle of the square wave and its step, in percent. |
| `GENLEV` | The lowest and the highest value of `SOUR:VOLT` and its step, in V peak-to-peak. Only with a signal generator. |
| `GENOFF` | The lowest and the highest value of `SOUR:VOLT:OFFS` and its step, in V. Only with a signal generator. |

The command, `MODEL`, `FW`, `CHAN`, `GEN` and `DATA` follow OpenOSC, and so do `WAVE`, `ENV`, `MEAS` and `SPEC`.
OpenOSC's values for `GEN` are `DAC` and `SERIAL`; `PIN` is the value that zoyi_gui, a program for OpenOSC, knows for such an output.
`AWG`, `FRAM`, `CODES`, `BWL` and `TRIGREC` are this firmware's own.
The other fields and their words are those of [OpenOSC Panel](https://github.com/Fyfar/openosc-panel/blob/main/COMMANDS.md), as of 2026-12-21:
see "OpenOSC Panel" below.
The fields of the generator follow `SYST:AWG:FORC`.
Ignore the fields and the values that your program does not know: later versions may add some.

## Acquisition

| Command | |
| --- | --- |
| `RUN`, `STOP` | Start or stop the acquisition, as the `Run/Stop` key does. |
| `AUT` | Find V/div, the vertical position, the time base and the trigger for the signals at the inputs, and run (`AUToscale`, the `Auto` key). It takes up to 4 s, under 2 s with a signal of 1.5 MHz (seen on a device); the next reply comes when it is finished. A channel without a signal keeps its settings. If no channel that is on has a signal, nothing is changed and the error is `100`. See "What `AUT` sets" below. |
| `SING` | Set the sweep to single and start. The scope stops after one triggered capture. |
| `TRIG:STAT?` | `STOP`, `WAIT` (running, no capture for the time that one takes and 0.3 s more), `TD` (the last capture was triggered), `AUTO` (the last capture was taken without a trigger) or `RUN` (roll mode). |
| `ACQ:SRAT?` | Sample rate of each channel in Sa/s, with nine significant digits at the most, rounded: `7.14285714e+07` for 500 MHz / 7. A program that reads the reply into a 32-bit float keeps about seven of them. |
| `ACQ:SRAT:LIM ON\|OFF` | Limit the sample rate to 200 MSa/s with one channel on and to 100 MSa/s with two. Without the limit the scope samples at 250 MSa/s and at 125 MSa/s at 200 ns/div and faster, which is above the rated speed of the ADC. The ADC then skips some codes: flat parts of a signal show spikes of 2 or 3 counts. With the limit the time bases from 5 ns/div to 200 ns/div have 20 % fewer samples in a division: a capture still has 3072 points, and they span 25 % more time. The query answers `1` if the sample rate is limited, to 200 MSa/s, 142.9 MSa/s or 76.9 MSa/s (`ACQ:SRAT:MAX`), and `0` if not. The limit is on after `*RST`, and the setting is saved when the device is turned off. `Max sample rate` in the settings list does the same. |
| `ACQ:INT ON\|OFF` | Interleaved sampling (`ACQuire:INTerleave`). With `ON`, below 1 us/div a channel that is on alone is sampled by both halves of the ADC in turn, at twice the rate: 200 MSa/s with the default limit. The gains of the two halves differ by 1 to 8 %, more at higher frequencies, which puts an image of the signal into the spectrum at half the sample rate less the signal's frequency, 36 to 45 dB below it at 200 MSa/s. With `OFF` one half samples the channel, at the rate of two channels on: 100 MSa/s with the default limit, without the image. The query answers `1` or `0`. It is on after `*RST`, and the setting is saved when the device is turned off. `Interleaved sampling` in the settings list does the same. OpenOSC has no such command. |
| `ACQ:SRAT:MAX <Sa/s>` | Set the highest sample rate with one channel on: 250 MSa/s (no limit), 200 MSa/s for an ADC of the 100 MSa/s grade (AD9288-100), 142.9 MSa/s for the 80 MSa/s grade (AD9288-80), or 76.9 MSa/s for the 40 MSa/s grade (AD9288-40). The fastest of these that is not above the value is set, and 76.9 MSa/s for a lower value, without an error: `150e6` sets 142.9 MSa/s, `80e6` sets 76.9 MSa/s. With two channels on each has half of it. The limit of 142.9 MSa/s clocks each half of the ADC at 71.4 MSa/s (500 MHz / 7) at every time base of 1 us/div and faster, and that of 76.9 MSa/s at 38.5 MSa/s (500 MHz / 13) at every time base of 2 us/div and faster, so these have fewer samples in a division; a capture still has 3072 points, over a longer time. Only the time bases below 1 us/div sample a channel that is on alone with both halves of the ADC, at twice the rate. At 1 us/div and slower it has the rate of one half, so the limit of 142.9 MSa/s gives 71.4 MSa/s at 1 us/div, and that of 76.9 MSa/s gives 38.5 MSa/s at 1 us/div and 2 us/div, as `ACQ:SRAT?` answers. The query answers `2.5e+08`, `2.0e+08`, `1.42857143e+08` or `7.6923077e+07`, and its reply sent back sets the same limit. So do `1.428571e+08` and `7.692307e+07`, which the query answered before. A value up to a millionth below a limit sets that limit: `142.857e6` sets 142.9 MSa/s. The default is 200 MSa/s. |
| `ACQ:MDEP?` | Memory depth: 3072 points for each channel. |
| `ACQ:ROLL ON\|OFF` | Roll mode. Available from 100 ms/div on; `-221` at a faster time base. A faster time base turns it off. |
| `TIM:MODE MAIN\|ROLL\|XY\|FFT` | Display mode: Y-T, roll mode, X-Y or the spectrum. X-Y shows channel 2 against channel 1 and turns both channels on; turning a channel off goes back to Y-T. `FFT` shows the spectrum of one channel and turns the other channel off: it keeps the channel that the keys act on, or the other one if that is off. Turning the other channel on goes back to Y-T. `ROLL` as `ACQ:ROLL ON`. The mode is saved when the device is turned off. The waveform data and the measurements are those of the samples in every mode. |
| `DISP:FFT:WIND RECT\|HANN\|FLAT` | The window of the spectrum: rectangular, Hann or flat top. The long forms `RECTANGULAR`, `HANNING` and `FLATTOP` are taken too. The query answers `RECT`, `HANN` or `FLAT`. The setting is saved when the device is turned off. OpenOSC has no command for it; it names its windows `RECT` and `HANN` too. |
| `DISP:FFT:AVER OFF\|4\|16\|64\|MAX` | The number of spectra that are averaged: the mean of the levels in dB of the first ones, then each new one with a weight of 1/4, 1/16 or 1/64. `1` is the same as `OFF`. `MAX` is max hold: the highest level of each bin since it began. The query answers `OFF`, `4`, `16`, `64` or `MAX`. Another number gives `-224`. A change of V/div, the vertical position, the time base, the coupling, the bandwidth limit, the sample rate, the channel or the window starts the average or max hold again, and so does running in another mode (`TIM:MODE`). The setting is saved when the device is turned off. OpenOSC sets its FFT averages, with the same choices, only through its menu (`DISP:CONT FFTAVERAGE`); this command is of this firmware. |
| `DISP:FFT:REF <dBV>` | The level of the top grid line of the spectrum, in dBV at the tip of the probe, from -160 to 120 dBV; unit `DBV`. Another value gives `-222`. The query answers the level in dBV. V/div does not change it. `Up` and `Down` after `Channel` move it with the spectrum on the screen, and `Enter` sets it just above the level of a sine of four divisions. The setting is saved when the device is turned off. OpenOSC has no such command; this one is of this firmware. |
| `DISP:FFT:SCAL 10\|5\|2` | dB/div of the spectrum. Another number gives `-224`. The query answers `10`, `5` or `2`. The setting is saved when the device is turned off. OpenOSC has no such command; this one is of this firmware. |
| `DISP:FFT:FREQ LIN\|LOG` | The frequency scale of the spectrum: linear, from 0 Hz to half the sample rate, or logarithmic, from the first FFT bin (the sample rate / 1024) to half the sample rate. The query answers `LIN` or `LOG`. The setting is saved when the device is turned off. OpenOSC has no such command; this one is of this firmware. |

After `SING` the sweep stays single: `RUN` takes one more capture.
Send `TRIG:SWE AUTO` or `TRIG:SWE NORM` to go back.

With the auto sweep the scope captures without a trigger when none comes.
How long it waits first is decided by the FPGA.
Seen on a device at 1 ms/div: `TRIG:STAT?` answers `WAIT` 0.5 s after the trigger went away and `AUTO` from 1 s on.

What `AUT` sets:

- V/div of each channel with a signal, so that the signal takes six divisions at the most, or three with both channels on.
  With both on, CH1 is in the upper half of the screen and CH2 in the lower.
- The fastest time base that shows three periods of the signal.
- The trigger channel: the one it was on if that has a signal, otherwise CH1, otherwise CH2.
  The level is half way up the signal.
  The sweep is auto.
  The slope stays.
- The trigger is in the middle of the screen, and roll mode ends.
- With the spectrum on the screen, `DISP:FFT:REF` is set for the new V/div.

## Channels

`<n>` is 1 or 2.
`CHAN` without a number and `CHAN0` are CH1, here and in the values of `TRIG:EDGE:SOUR`, `WAV:SOUR` and `MEAS:ITEM?`.
A higher number gives `-114`.

| Command | |
| --- | --- |
| `CHAN<n>:DISP ON\|OFF` | Turn the channel on or off. One channel is always on: turning off the only one gives `-221`. While the trigger channel is off, the scope triggers on the other channel, and `TRIG:EDGE:SOUR?` answers that one. When the channel is turned on again, the trigger goes back to it. |
| `CHAN<n>:COUP DC\|AC\|GND` | Coupling. |
| `CHAN<n>:PROB <ratio>` | Probe attenuation: 1, 10, 100 or 1000. Another value gives `-224`. All voltages of the channel are multiplied by it: V/div, vertical position, trigger level, measurements, the levels of the spectrum and the waveform preamble. A capture that is held while stopped is shown and sent with the new attenuation. |
| `CHAN<n>:SCAL <V/div>` | V/div at the probe tip: 10 mV to 10 V in steps of 1, 2, 5 with a 1X probe, 100 mV to 100 V with a 10X probe. Another value is rounded to the nearest step. A value outside the range sets the smallest or the largest V/div, without an error. Zero or a negative value gives `-222`. |
| `CHAN<n>:BWL 20M\|OFF` | Bandwidth limit of 20 MHz. `ON` is accepted for `20M`. The query answers `20M` or `OFF`. `F4` of the channel does the same. Seen on a device: a signal of 10 MHz is 8 % smaller with the limit. |
| `CHAN<n>:OFFS <V>` | Vertical position: the voltage by which 0 V is above the middle of the screen. The range is 4 divisions each way, the step 1/25 of a division. The position is kept in divisions: a new V/div changes the value in V. With the spectrum on the screen it does not move the spectrum: `DISP:FFT:REF` does. |

## Time base

| Command | |
| --- | --- |
| `TIM:SCAL <s/div>` | Time base, 5 ns to 500 s in steps of 1, 2, 5. Another value is rounded to the nearest step. A value outside the range sets the fastest or the slowest time base, without an error. Zero or a negative value gives `-222`. |
| `TIM:OFFS <s>` | Time of the middle of the screen, counted from the trigger. A positive value moves the trigger to the left. The range is 9 divisions each way; the step is 1/25 of a division. |

`TRIG:POS` sets the same thing in percent, see "Trigger".

## Trigger

| Command | |
| --- | --- |
| `TRIG:SWE AUTO\|NORM\|SING` | Sweep. |
| `TRIG:EDGE:SOUR CHAN1\|CHAN2` | Trigger channel. A channel that is off gives `-221`. |
| `TRIG:EDGE:SLOP POS\|NEG\|RFAL` | Rising edge, falling edge or both. |
| `TFOR` | Take one capture without a trigger (`TFORce`; `TRIG:FORC` is the same). Use it with the normal or the single sweep when no trigger comes. While the scope is stopped it gives `-221`. |
| `TRIG:EDGE:LEV <V>` | Trigger level. The range is 4 divisions each way from the middle of the screen, at the trigger channel's V/div and vertical position; the step 1/25 of a division. The query answers the level in volts, exact to the step: `4.0e-04` for one step at 10 mV/div. |
| `TRIG:POS <percent>` | Position of the trigger on the screen, as in OpenOSC: 0 is five divisions left of the middle of the screen, 50 the middle and 100 five divisions right of it. Another value gives `-222`. The step is 0.4 %, 1/25 of a division. |

`TRIG:POS` and `TIM:OFFS` are two names of one setting:

    <TIM:OFFS> = (0.5 - <TRIG:POS> / 100) * 10 * <TIM:SCAL>

`TIM:OFFS` and the keys move the trigger up to nine divisions from the middle.
`TRIG:POS?` then answers a number below 0 or above 100, down to -40 and up to 140, which OpenOSC does not.

In OpenOSC the trigger is also at `TRIG:POS` percent of the record.
Here it is not: the trigger is in the middle of the capture at every position, and at 100 ms/div and slower the capture begins a little before the left edge of the screen.
Take the time of the first point from the preamble, not from `TRIG:POS`.
`TRIGREC=FIXED` in `SYST:CAP?` says so.

The level keeps its voltage when the trigger channel's vertical position or V/div changes, and its marker moves on the screen.
It stops at 4 divisions from the middle of the screen, and its voltage changes then: read `TRIG:EDGE:LEV?` after such a change.
A new V/div rounds the level to the nearest 1/25 of a division.

## Waveform data

| Command | |
| --- | --- |
| `WAV:SOUR CHAN1\|CHAN2` | Channel to read. |
| `WAV:MODE RAW`, `WAV:FORM BYTE` | Accepted for compatibility. How many points are sent is set with `WAV:STAR`, `WAV:STOP` and `WAV:POIN`. `WAV:MODE NORM` and `MAX` are accepted and mean the same. |
| `WAV:STAR <n>`, `WAV:STOP <n>` | First and last point to read, of the 3072 of a capture. A last point above 3072 is set to 3072, without an error. The first point can be up to 16777216, and one above 3072 is after every capture. Another number gives `-222`. After power-on and `*RST`: all points. If the capture has no point in this range, `WAV:DATA?`, `WAV:RAW?` and `WAV:MEAS?` give `-230`, and `WAV:PRE?` too while `WAV:POIN` is not 0; `WAV:FRAM?` answers `NAN` without an error. |
| `WAV:POIN <n>` | Send at most this many points: 1 to 524288, or 0 for every point. Another number gives `-222`. See "Fewer points" below. |
| `WAV:POIN:MODE STR\|PEAK\|MEAN` | What is sent if `WAV:POIN` is not 0. `STR` is short for `STRide`. Another word gives `-224`. |
| `WAV:PRE?` | Preamble: `<format>,<type>,<points>,<count>,<x increment>,<x origin>,<x reference>,<y increment>,<y origin>,<y reference>`. |
| `WAV:DATA?` | The points as a block: `#9`, the number of bytes as 9 digits, the bytes, LF. |
| `WAV:RAW?` | The points as `WAV:DATA?` gives them, but as the ADC gave them: without the gain correction and without the correction of the interleaved sampling. `WAV:PRE?` does not describe these bytes. `WAV:POIN` has no effect on it. For examining the ADC. |
| `WAV:FRAM?` | All channels that are on, of one capture, as one block. See "Frames" below. |
| `WAV:ENV? [<buckets>]` | The minimum and the maximum of every part of the whole capture, for an overview. See "Fewer points" below. |
| `WAV:SPEC?` | The spectrum that the screen shows (`TIM:MODE FFT`), also in the remote mode, as a block. See "Spectrum" below. |
| `WAV:SEQ?` | The number of the capture that the scope holds. It counts up by 1 with every new capture. The parts of a capture that is still taken have the number of that capture, see "Frames". |
| `WAV:SNAP` | Have the next query use a capture that is newer than this command. `WAV:SNAP` itself does not wait. A later part of a capture that is still taken counts as newer. The next `WAV:PRE?`, `WAV:DATA?`, `WAV:RAW?`, `WAV:FRAM?`, `WAV:ENV?`, `WAV:SPEC?`, `WAV:SEQ?`, `WAV:MEAS?` or `MEAS:ITEM?` waits for that capture as `WAV:FRAM?` does, see "Frames"; `WAV:SPEC?` waits for a spectrum of such a capture. While the scope is stopped there is no wait. These changes start a new capture, so after one of them and `WAV:SNAP` the query gets a capture made with the new setting: a channel's settings, the time base, the sample-rate limit (`ACQ:SRAT:LIM`, `ACQ:SRAT:MAX`), interleaved sampling (`ACQ:INT`), the trigger, the trigger position at 100 ms/div and slower (not in roll mode), roll mode and the signal generator, including a new table loaded with `SOUR:ARB:DATA` while the arbitrary waveform plays. A setting that only changes how the capture is shown, such as the FFT window or the trigger position at time bases faster than 100 ms/div, does not start a new capture, so the capture after `WAV:SNAP` can have begun before the change. |

In the preamble, format is always 0, count is 1, and type is 0 if every point is one byte.
The other types are in "Fewer points".
These types are those of OpenOSC; the Rigol DS1000Z has 2 for what is 0 here.

While `WAV:POIN` is 0, `WAV:PRE?` describes the whole capture, whatever `WAV:STAR` and `WAV:STOP` are:
the first byte of `WAV:DATA?` is point `<WAV:STAR>` - 1 of it.
While `WAV:POIN` is not 0, `WAV:PRE?` describes exactly the points of `WAV:DATA?`.
OpenOSC does the same.
The preambles in `WAV:FRAM?` and `WAV:ENV?` always describe the points that follow them.

For point `i`, counted from 0, and its byte `b`:

    time    = <x origin> + i * <x increment>            (s, 0 at the trigger, see below)
    voltage = (b - <y origin> - <y reference>) * <y increment>    (V)

The bytes have the gain correction of the calibration, as the trace on the screen has.
`<y origin>` is the channel's position in counts above the middle of the screen, which `CHAN<n>:OFFS` sets, and `<y reference>` is 128, the middle of the screen.

`WAV:PRE?` and `WAV:DATA?` each read the capture that the scope holds at that moment.
Send `STOP` or use `SING` first to get a preamble and data of the same capture, and to read both channels of one capture.
While a slow acquisition (100 ms/div and slower) still runs, and in roll mode, there are fewer points than 3072; the preamble tells how many.

A capture that was taken without a trigger has no time of the trigger: in roll mode, and in the auto sweep when no trigger came (`TRIG:STAT?` answers `AUTO`).
The time is then counted from the first point of the capture: `<x origin>` is 0 for the whole capture, and the time of point `WAV:STAR` after the first one for a part of it, 1 ms for `WAV:STAR 101` at 10 us a point.

With both channels on, the ADC takes channel 2 half a period of its clock before channel 1.
The x origin of each channel is the time of its own first point, so the two are not the same:
the channel of the trigger has its trigger at a point, and the other channel is earlier (channel 2) or later (channel 1).
The difference is 4, 5, 7 or 13 ns at the fast time bases, by the sample rate, and 50 ns from 10 us/div to 100 us/div.
Where it is less than a twentieth of the time between two points, from 200 us/div on, and in a capture without a trigger, both have the same x origin.
A program that takes the two channels together, for a difference or for X-Y, has to go by the two x origins and not by the number of the point.
`tools/scpi.py --csv` gives the voltages of the second channel at the times of the first.

At 100 ms/div and slower the scope shows nothing new until the trigger came.
Until then `WAV:PRE?` and `WAV:DATA?` give the capture of before, with its own preamble.
Seen on a device at 200 ms/div with a signal of 1 Hz: the capture of before for 2 s, then 1010, 1516, 2022 and 2528 points, one second apart.

`-230` means that there is no capture yet, that the channel was off when the capture was taken, or that the capture has no point in the range of `WAV:STAR` and `WAV:STOP`.

### Fewer points

`WAV:POIN <n>` divides the points from `WAV:STAR` to `WAV:STOP` into buckets of equal size, the smallest size that gives at most `<n>` buckets.
The last bucket may have fewer points.
`WAV:DATA?` and `WAV:FRAM?` then send for every bucket:

| Mode | Type | Bytes | |
| --- | --- | --- | --- |
| `STR` | 0 | 1 | The first point of the bucket. The default. |
| `PEAK` | 1 | 2 | The minimum and the maximum of the bucket. A narrow pulse is not lost. |
| `MEAN` | 2 | 4 | The minimum, the maximum and the mean. The mean is a signed 16-bit number, low byte first: 256 times the distance from 128, rounded toward zero. |

In the preamble the number of points is the number of buckets and the x increment is the time from one bucket to the next.
The x origin is the time of the first point of the first bucket.
The modes `PEAK` and `MEAN` send pairs and means even if a bucket has one point only.
With `WAV:POIN 0` every point is sent as one byte in every mode.

For example, 1000 points with `WAV:POIN 300` are 250 buckets of 4.

`WAV:ENV?` sends a block as `WAV:FRAM?` does, of type 1, for the whole capture.
`WAV:STAR`, `WAV:STOP` and `WAV:POIN` have no effect on it and do not change.
`<buckets>` is 1 to 524288, at most as many are sent, and 1500 without a number: a capture of 3072 points is 1024 buckets of 3.
Another number gives `-222`.

`WAV:POIN` is 0 and the mode is `STR` after power-on, after `*RST` and whenever a program opens the port.
`WAV:STAR` and `WAV:STOP` are all points again then too.

### Frames

`WAV:FRAM?` is the fast way to read captures while the scope runs:
one query gives all channels of one capture, and every query gives a new capture, or more points of one that is still taken.
The command and the format are those of OpenOSC.

The reply is a block: `#9`, the number of bytes as 9 digits, the bytes, LF.
The bytes are:

    <sequence>,<channels>,<samples>,<interval>,<record> LF
    CHAN<n>,<preamble> LF          one line for each channel that is on
    <points of the first channel><points of the second channel>

`<sequence>` is the number of the capture, as `WAV:SEQ?` gives it.
`<channels>` is 1 or 2.
`<samples>` is the number of points that the capture has so far, whatever `WAV:STAR`, `WAV:STOP` and `WAV:POIN` are.
`<interval>` is the time between two of them in seconds.
`<record>` is the number of points of a complete capture, 3072.
The last three are those of OpenOSC Panel, which sets `WAV:STAR` and `WAV:STOP` by them; OpenOSC sends the first two only.
A program should ignore what follows the fields that it knows.
`<preamble>` has the ten fields of `WAV:PRE?`; its third field is the number of points of that channel.
The points follow without a separator, in the order of the lines, as many bytes for each point as its type says.
`WAV:STAR`, `WAV:STOP` and `WAV:POIN` choose the points, as for `WAV:DATA?`.

    #9000006275
    4711,2,3072,1.0e-05,3072
    CHAN1,0,0,3072,1,1.0e-05,-1.536e-02,0,2.0e-02,0,128
    CHAN2,0,0,3072,1,1.0e-05,-1.536e-02,0,4.0e-02,-25,128
    <3072 bytes of CH1><3072 bytes of CH2>

While the scope runs, the query waits for a capture that it has not sent yet, or for more points of the one it sent.
The wait ends after 0.9 s, so that the reply starts within 1 s of the query; then the reply is `NAN`.
This `NAN` is not an error: `SYST:ERR?` has nothing for it.
Send the query again.
At 50 ms/div, where a capture takes 1.5 s, and in the normal sweep while no trigger comes, some replies are therefore `NAN`.
Other commands are not executed during the wait.

`WAV:ENV?` waits in the same way, and each of the two waits for a capture that neither of them has sent.
Its wait ends 1 s after the time that a capture takes; then the reply is `NAN` and the error is `-230`.
Set the read timeout of the program accordingly.
OpenOSC waits longer, by a quarter of that time and at least 1 s.

While the scope is stopped, and after a single sweep, the reply is the capture that the scope holds, every time.
If it holds none, or none of its points is between `WAV:STAR` and `WAV:STOP`, the reply is `NAN`, without an error.

At 100 ms/div and slower, and in roll mode, the scope reads the part of the capture that exists four times a second.
Each of these parts is a frame with the number of its capture and more points than the part before; the last one has 3072.
A new number is a new capture: discard the parts of the one before.
A part that only has more points after `WAV:STOP` is a frame too: it has the same points as the one before, and `<samples>` tells how far the capture is.
While the capture has no point at `WAV:STAR` yet, the reply is `NAN`.
In roll mode the capture grows until it has 3072 points.
From then on the trace only moves, and each part is a capture with a new number.
The part that fills the capture has a new number too if its first point is no longer the first point of the parts before:
the parts of one number always begin at the same sample.
Seen on a device.

All channels of a frame are of one capture.
The scope reads them all into its memory before it sends the block.
It does not read a new capture while it sends a frame, so the screen is updated less often while a program reads frames; it waits 500 ms at the most.
If a key changes a setting while the channels are read, the scope does not send that capture and waits for the next one, as above.
It tries three captures at the most, within the same 0.9 s.
If none of them could be read whole, the reply is `NAN`.
A block that was sent always has the points of all its channels.

The scope reads a capture for its screen every 33 ms at the most, and drawing the traces takes time too, so a program gets about 20 frames a second of one channel and 17 of both.
Send `SYST:REM ON` for more: the traces are not drawn then, and every capture is read as soon as it is complete.
Seen on a device, 3072 points for each channel:

| | Frames a second | With `SYST:REM ON` |
| --- | --- | --- |
| One channel, 100 us/div and faster | 20 | 45 to 62 |
| One channel, 1 ms/div | 19 | 23 |
| Both channels, 200 ns/div | 17 | 26 |
| Both channels, 10 ms/div | 3 | 3 |

At 1 ms/div a capture takes 31 ms and at 10 ms/div 307 ms, which is what limits the frames there.
The settings, the status bar and `SYST:KEY` work as before, and the keys are locked.
Send `SYST:REM OFF` when the program is done; closing the port ends the remote mode too.

The scope knows that a program has the port open by the DTR line, which most programs and libraries set when they open the port.
With a program that does not set it, the keys are not locked, and the first key ends the remote mode.

### Spectrum

`WAV:SPEC?` sends the spectrum that the screen shows, with its window and with the averaging or max hold, in the format of OpenOSC.
In the remote mode (`SYST:REM ON`) the screen does not draw it, but the spectrum is made as often as the screen would show it:
from a capture at most every 33 ms.
After `WAV:SNAP`, `WAV:SPEC?` waits for a spectrum of a capture that is newer than the `WAV:SNAP`.
A change of the signal generator does not restart the averaging or max hold, so the spectrum still holds some of the old signal.
Turn them off (`DISP:FFT:AVER OFF`) to see only the new signal.
The spectrum takes time of the processor: with it, `WAV:FRAM?` of one channel in the remote mode gives 39 frames a second at 10 us/div, against 50 in Y-T (seen on a 2C72).
The reply is a block: `#9`, the number of bytes as 9 digits, the bytes, LF.
The bytes are a line of text and then 512 numbers:

    <revision>,CHAN<n>,<bins>,<bin width>,<peak>,<volts per count>,<window>,<averaged> LF
    <512 float32 values>

- `<revision>`: 1, the format of this firmware.
- `CHAN<n>`: the channel of the spectrum.
- `<bins>`: 512, the number of values that follow.
- `<bin width>`: the frequency from one bin to the next in Hz, the sample rate / 1024.
  Bin `k` is at `k` times it.
- `<peak>`: the frequency of the highest bin, without bin 0, in Hz, placed between the bins as for `F4` with the cursors; `NAN` if no bin has a level.
- `<volts per count>`: the voltage of one count at the probe tip, V/div / 25.
- `<window>`: `RECT`, `HANN` or `FLAT`, as `DISP:FFT:WIND?` answers.
- `<averaged>`: how many spectra are in the average now, up to the number of `DISP:FFT:AVER`; 1 without averaging; `MAX` for max hold.

The values are float32, little-endian, from bin 0 (0 Hz) up: the amplitude, in counts, of the sine at the frequency of the bin that gives the level of the bin.
This is the peak amplitude and not the RMS.
Multiply by `<volts per count>` for volts, and divide by the square root of 2 for the RMS: 20 log10 of that is the level in dBV that the screen shows.
A bin without a level is 0.
Bin 0 is near 0: the mean of the samples is removed before the FFT.
The values come from the levels the screen draws, which have steps of 0.01 dB.

    #9000002097
    1,CHAN1,512,1.953125e+02,1.0e+03,2.0e-03,HANN,16
    <2048 bytes>

This is the test signal of 1 kHz at 500 us/div and 50 mV/div with a 1X probe: 200 kSa/s, so a bin is 195.3 Hz.
Seen on a device: bin 5 was 60.33 counts, -21.38 dBV, and cursor A on the same column of the screen showed -21.4 dBV.
The reply took 6 ms.

Without the spectrum on the screen the reply is `NAN` and the error is `-221`; before the first spectrum, `NAN` and `-230`.
While the scope is stopped it is the spectrum of the capture that is held.
After a change of a setting that changes the signal, such as the time base or V/div, it is `NAN` and `-230` until the next spectrum, also while stopped, though the screen still shows the one before.

## Measurements

| Command | |
| --- | --- |
| `WAV:MEAS? [SCR\|REC]` | Measure the channel of `WAV:SOUR` in the capture that the scope holds. `SCR`, the default, measures the points from `WAV:STAR` to `WAV:STOP`; `REC` measures all points. Another word gives `-224`. |
| `MEAS:ITEM? <item>[,CHAN<n>]` | One measurement of all points of a channel. Without a channel it is that of `WAV:SOUR`. |

The reply to `WAV:MEAS?` has 17 fields, as in OpenOSC:

    <frequency>,<peak-to-peak>,<RMS>,<period>,<mean>,<minimum>,<maximum>,<AC RMS>,<duty cycle>,
    <rising edges>,NAN,NAN,NAN,NAN,NAN,<clipped>,<frequency source>

    1.0e+03,2.08e+00,1.42496e+00,1.0e-03,9.776e-01,-6.0e-02,2.02e+00,1.03664e+00,5.0e+01,30,NAN,NAN,NAN,NAN,NAN,0,EDGE

Voltages are in V, the frequency in Hz, the period in s and the duty cycle in percent.
A value that cannot be measured is `NAN`: the frequency, the period and the duty cycle need two rising edges in the points.
The fields that are always `NAN` are those of OpenOSC for a reserved value, the frequency counter, the amplitude, the top and the base, which this firmware does not measure.
`<clipped>` is 1 if a point is at the end of the range, so that the signal may be larger than measured: choose a larger V/div.
`<frequency source>` is `EDGE` if there is a frequency and `NONE` if not.

The items of `MEAS:ITEM?` are those of the Rigol DS1000Z:

| Item | |
| --- | --- |
| `VMAX`, `VMIN`, `VPP` | Maximum, minimum and peak-to-peak voltage. |
| `VAVG`, `VRMS` | Mean and RMS voltage of all points. |
| `FREQ`, `PER` | Frequency and period. |
| `RTIM`, `FTIM` | Rise time and fall time, 10 % to 90 %. |
| `PDUT` | Duty cycle in percent: the part of the period in which the signal is above its middle. |

An item that cannot be measured answers `NAN`.
An unknown item gives `-224`.

How the values are measured:

- The edges are counted where the signal crosses the middle between its minimum and its maximum, with a hysteresis of 1/8 of the peak-to-peak voltage.
  The trigger level does not matter.
  A signal of less than 8/25 of a division peak-to-peak has no edges.
- The period is the mean distance of the rising edges.
  The time of an edge is interpolated between two points.
- The rise time is the time from 10 % to 90 % of the way from the minimum to the maximum.
  An overshoot makes it shorter than it is.
  It cannot be shorter than 0.8 of the time between two points: choose a faster time base if the value is near that.
- The RMS is that of all points measured, not of whole periods.

While the scope runs, each query measures the capture of that moment.
Stop the scope first to have several queries measure the same capture.
After `WAV:SNAP` the next query waits for a new capture; those that follow do not.
The multi-function key shows the same measurements on the screen, as the means of half a second.

## Test signal

A model without a signal generator (2C42, 2C72) puts a square wave from 0 V to 2 V out of the generator's socket, for probe compensation.
Its frequency and its duty cycle can be set.
The `AWG` key shows both, and `SYST:MODE GEN` selects that screen.

| Command | |
| --- | --- |
| `SOUR:FREQ <Hz>` | Frequency of the test signal, 1 Hz to 10 MHz in steps of 1 Hz. It is 1 kHz after `*RST`. Above 1 MHz the signal gets smaller. The output has steps of 0.058 Hz, so a low frequency is not exact: 1 Hz is 0.9895 Hz (seen on a device). The query answers the value that was set. |
| `SOUR:PULS:DCYC <percent>` | Duty cycle of the test signal, 0 % to 100 %. It is 50 % after `*RST`. |

The commands of the signal generator that set anything else give `-241`.

## Signal generator

The 2D42 and 2D72 have a signal generator.
The names are those of OpenOSC where it has the command.
The `AWG` key does what `SYST:MODE GEN` does, and the screen shows the settings.
On a model without a generator the screen has the test signal, see above, and says `This model has no AWG.`

| Command | What it does |
| --- | --- |
| `SYST:MODE GENerator` | Selects the signal generator screen. `SYST:MODE AWG` does the same. The oscilloscope stops while it is selected, and `RUN`, `SING`, `AUT` and `CAL:ZERO` give `-221`. The output keeps its state when you select the oscilloscope again, so the oscilloscope can measure the generator's signal. `SYST:MODE?` answers `GEN`. |
| `SOUR:FUNC SQUare\|RAMP\|SINusoid\|TRAPezoid\|ARBitrary\|ARB1\|ARB2\|ARB3\|ARB4` | Selects the waveform. `ARB` is the waveform loaded with `SOUR:ARB:DATA`; `ARB1` to `ARB4` are the four built-in arbitrary waveforms (see "Arbitrary waveforms" in `docs/fpga.md`). `ARB` without a loaded waveform gives `-221`. A frequency above the limit of the new waveform is set to that limit. The query answers `SQU`, `RAMP`, `SIN`, `TRAP`, `ARB` or `ARB1` to `ARB4`. |
| `SOUR:FREQ <Hz>` | Sets the frequency: 1 Hz to 10 MHz for a square wave, 1 MHz for a ramp, 25 MHz for a sine wave and an arbitrary waveform, and 5 MHz for a trapezoid, in steps of 1 Hz. For an arbitrary waveform it is the frequency of the whole table. `kHz` and `MHz` are accepted. The query answers in Hz: `1000`. |
| `SOUR:ARB:DATA <block>` | Loads one period of an arbitrary waveform: a definite-length block (`#` and the number of digits of the length, the length in bytes, the bytes) of 2 to 1024 codes of 16 bits, the low byte first, each from 0 (the lowest voltage, offset minus amplitude) to 4095 (the highest). End the line with LF after the block. The output plays 512 samples a period: each code is held for 512 / points of them, so 512 codes are played as they are and 1024 every other one. The waveform is kept until the next one is loaded or the scope is turned off. `SOUR:ARB:DATA` without a block gives `-104`. A block with an odd length or too few or too many codes gives `-223`, a code above 4095 `-222`, a block that is cut short or not of definite length `-161`; the table is then empty, and with `ARB` selected the output stays at the offset. A line with a block whose length cannot be read (`#0`, or a character that is not a digit) is not executed: no command of that line takes effect. On a model without a signal generator the command gives `-241` and loads nothing. If bytes stop coming for 2 s in a block, the line is dropped with `-161`, and the table is empty too. Put a space between `SOUR:ARB:DATA` and the block: without one, the block is not taken, and its bytes are read as commands. Send one block a line: a line with two is not executed, gives `-161` and leaves the table empty. A line with a block that is not executed for another reason (too long, not UTF-8, or cut off by another program opening the port) leaves the table empty too. If `ARB` is selected, the output changes to the new waveform at once. |
| `SOUR:ARB:DATA? [<1-4>]` | Answers the loaded codes as a block in the same format; `#10` if there is none. With a slot, 1 to 4, it answers the codes saved in that slot instead, and the loaded waveform stays as it is. A slot that plays its built-in shape answers that shape as 512 codes (`#41024` and 1024 bytes), each the code nearest to the sample that the output plays; `SOUR:ARB:CAT?` tells such a slot from one with a saved waveform. A slot other than 1 to 4 gives `-222`, an argument that is not a number `-104`. On a model without a signal generator the query with a slot gives `-241`. The slot is an addition of this firmware: OpenOSC has no slots. |
| `SOUR:ARB:POIN?` | Answers the number of loaded codes; `0` if there is none. |
| `SOUR:ARB:SAVE <1-4>` | Saves the loaded waveform in the flash, in slot 1 to 4: `ARB1` to `ARB4` then plays it in place of its built-in shape, also after the scope was turned off. What the slot held before is replaced. Without a loaded waveform the command gives `-221`; a slot other than 1 to 4 gives `-222`. If that slot plays, the output changes at once. The write holds the remote control for about 0.2 s with 512 codes and 0.35 s with 1024 (seen on a 2D42). |
| `SOUR:ARB:LOAD <1-4>` | Loads the waveform saved in a slot, as if it had been sent with `SOUR:ARB:DATA`: `ARB` plays it and `SOUR:ARB:DATA?` reads it back. A slot without a saved waveform gives `-221`. On a model without a signal generator the command gives `-241`, and so do `SOUR:ARB:SAVE` and `SOUR:ARB:CLE`. |
| `SOUR:ARB:CLE <1-4>` | Erases the waveform saved in a slot: `ARB1` to `ARB4` plays its built-in shape again. |
| `SOUR:ARB:CAT?` | Answers the number of codes saved in each of the four slots, `0` for a slot that plays its built-in shape: `512,0,0,0`. |
| `SOUR:VOLT <V>` | Sets the amplitude as the peak-to-peak voltage, 0 V to 5 V in steps of 2 mV: the signal goes from the offset less half of it to the offset plus half of it. Half the amplitude and the offset together cannot exceed 2.5 V. The query answers in V: `2.0e+00`. The `Amplitude` row of the screen shows the same value. |
| `SOUR:VOLT:OFFS <V>` | Sets the DC offset, -2.5 V to 2.5 V. |
| `SOUR:PULS:DCYC <percent>` | Sets the duty cycle of the square wave, 0 % to 100 %. |
| `SOUR:FUNC:RAMP:SYMM <percent>` | Sets the symmetry of the ramp: the part of the period in which it rises, 0 % to 100 %. 50 % is a triangle. |
| `SOUR:TRAP:RISE <percent>`, `SOUR:TRAP:HIGH <percent>`, `SOUR:TRAP:FALL <percent>` | Set the parts of the period in which the trapezoid rises, stays high and falls. Together they cannot exceed 100 %; the trapezoid is low for the rest. |
| `OUTP ON\|OFF` | Turns the output on or off. The LED of the `Run/Stop` key shows it while the generator screen is selected. |
| `SYST:AWG:PRES?` | Answers `1` if the scope has a signal generator, or is treated as if it had one. |
| `SYST:AWG:FORC ON\|OFF` | Treats the scope as a model with a signal generator, for testing the screen and the commands on a 2C42 or 2C72. The setting is lost at power-off. A model without a generator puts out a square wave from 0 V to 2 V whatever the waveform is: its frequency and duty cycle follow the settings, and the amplitude, the offset and `OUTP OFF` have no effect. `OFF` restores the test signal. |

A value that cannot be set gives `-222`.
The settings of the generator are saved with the others at power-off.
A saved `ARB` becomes `SQU` after the scope is turned on, as its table is lost.
Its frequency is then 10 MHz at most, and the other settings are kept.

The queries answer what the output carries.
Without a generator that is the test signal: `SOUR:FUNC?` answers `SQU`, `SOUR:VOLT?` `2.0e+00`, `OUTP?` `1`.
`SOUR:FUNC SQU` and `OUTP ON` are accepted there.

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

`tools/scpi.py` (needs pyserial) sends lines from the command line and saves a capture as CSV:

    tools/scpi.py '*IDN?' 'TIM:SCAL 1e-3' 'TIM:SCAL?'
    tools/scpi.py SING '*OPC?' --csv capture.csv

The file has all channels that are on, of one capture, also while the scope runs: they are read with `WAV:SNAP` and `WAV:FRAM?`.
The capture is a whole one and newer than the lines before `--csv`, so it has their settings;
at 100 ms/div and slower the program reads the parts of it until it is whole.

It also saves the screen as a PNG file and a copy of the calibration record in the UFM of the FPGA, and sends the factory calibration of a backup of the flash for the scope to keep:

    tools/scpi.py --screen screen.png
    tools/scpi.py --ufm ufm.bin
    tools/scpi.py --factory-load backup.bin

## Multimeter

The names are those of OpenOSC.
The `DMM` and `Scope` keys do what `SYST:MODE` does, and the screen shows the reading.

| Command | What it does |
| --- | --- |
| `SYST:MODE SCOPe\|DMM` | Selects the oscilloscope or the multimeter. The oscilloscope stops while the multimeter is selected. The USB connection stays open. `GENerator` selects the signal generator, see "Signal generator". |
| `SYST:MODE?` | Answers `SCOP`, `DMM` or `GEN`. |
| `CONF:VOLT:DC`, `CONF:VOLT:AC` | Selects DC or AC voltage. |
| `CONF:MVOL:DC` | Selects DC voltage up to 400 mV. |
| `CONF:RES`, `CONF:CONT`, `CONF:DIOD`, `CONF:CAP` | Selects resistance, continuity, the diode test or capacitance. |
| `CONF:CURR:DC`, `CONF:CURR:AC` | Selects DC or AC current at the `A` input. |
| `CONF:MCUR:DC`, `CONF:MCUR:AC` | Selects DC or AC current at the `mA` input. |
| `FUNC?` | Answers the function as in its command: `VOLT:DC`, `MVOL:DC`, `RES`, `CURR:AC`. |
| `MEAS?`, `FETC?` | Answers the last reading in V, A, ohm or F, for example `1.234e+00`. Answers `9.9e+37` if the reading is over the range, which an open input is in resistance, continuity and the diode test. |
| `READ?` | Waits for the next reading, 2 s at the most, and answers it. |
| `SYST:DMM:READ?` | Answers the reading as the screen shows it: `<digits>,<decimals>,<prefix>,<unit>,<flags>`. See below. |
| `SYST:DMM:RES?` | Answers the function, the reading and its status in one line. It also answers if there is no reading. See below. |
| `SYST:DMM:PACK?` | Answers the last frame of the multimeter chip, 14 bytes as 28 hexadecimal digits. |
| `SYST:DMM:HOLD ON\|OFF` | Holds the reading, or releases it. The `Run/Stop` key does the same. Gives error `-221` in the oscilloscope mode. |
| `SYST:DMM:HOLD?` | Answers `1` while the reading is held, `0` otherwise. |
| `SYST:DMM:REL ON\|OFF` | Takes the present reading as the reference and shows the difference to it, or shows the readings again. Gives error `-230` if there is no reading. |
| `SYST:DMM:REL?` | Answers `1` in the relative mode, `0` otherwise. |
| `SYST:DMM:STAT?` | Answers the statistics of the readings: `<count>,<minimum>,<maximum>,<mean>,<quantity>,<sequence>`, for example `12,1.2e-02,3.3e+00,1.504e+00,0,4711`. See below. |
| `SYST:DMM:STAT:RES` | Starts the statistics anew. |

A function takes up to 2 s to be set, and the reply to the next query comes after that.
The multimeter chooses the range by itself.
A function that is selected in the oscilloscope mode is set when the multimeter is selected.
`MEAS?`, `READ?` and `SYST:DMM:PACK?` give error `-230` if there is no reading: in the oscilloscope mode, or before the first one after a function was selected.
`*RST` selects the oscilloscope and DC voltage.
`RUN`, `SING`, `AUT` and `CAL:ZERO` give error `-221` while the multimeter or the signal generator screen is selected;
the settings of the oscilloscope can be changed and are in force when it is selected again.

The multimeter chip sends about three readings a second.
`MEAS?` and `READ?` answer the reading as the screen shows it: held, and as the difference to the reference in the relative mode.
A new function ends the hold and the relative mode and starts the statistics anew.
A change of the relative mode starts the statistics anew too.
The mode and the function are saved with the settings.

`SYST:DMM:READ?` gives what a program needs to show the reading as a meter does, `125.0 mV` and not `1.25e-01`:

    1250,1,-3,V,DC AUTO        125.0 mV, DC, auto range
    -47,2,0,V,DC AUTO HOLD     -0.47 V, held
    OL,1,6,Ohm,AUTO            over the range, in MOhm

- `<digits>` is the number that the four digits show, without the decimal point and with a `-` if the screen shows one, or `OL` if the reading is over the range.
  A reading of zero may have the sign: `-0`.
- `<decimals>` is the number of digits after the decimal point.
- `<prefix>` is the power of ten of the unit's prefix: `-9` for n, `-6` for u, `-3` for m, `0` for none, `3` for k, `6` for M.
- `<unit>` is `V`, `A`, `Ohm`, `F`, `Hz`, `%` or empty.
- `<flags>` are separated by spaces: `DC`, `AC`, `AUTO` (auto range), `HOLD`, `REL` (relative mode), `DIOD`, `CONT` and `BAT` (the supply of the multimeter chip is low).
  The field is empty if none applies.

The value is `<digits>` / 10^`<decimals>` × 10^`<prefix>`, in the unit.
It gives error `-230` if there is no reading, as `MEAS?` does.

`SYST:DMM:RES?` is for a program that reads the multimeter again and again.
The reply has the 11 fields of OpenOSC:

    <function>,<reading>,<status>,NAN,0,<range>,<auto range>,<hold>,<relative>,<sequence>,<time>

    0,1.25e-01,0,NAN,0,0,1,0,0,4711,1570333871      0.125 V DC, auto range
    2,NAN,6,NAN,0,0,1,0,0,4790,1596710425           resistance, over the range
    2,NAN,1,NAN,0,0,-1,0,0,4790,0                   resistance, no reading yet

- `<function>` is 0 `VOLT:DC`, 1 `VOLT:AC`, 2 `RES`, 3 `CONT`, 4 `DIOD`, 5 `CAP`, 6 `CURR:DC`, 7 `CURR:AC`, 8 `MVOL:DC`, 10 `MCUR:DC` or 11 `MCUR:AC`.
- `<reading>` is the number that `MEAS?` answers, in V, A, ohm or F.
  It is `NAN` if `<status>` is not 0.
- `<status>` is 0 if the reading is valid, 1 if there is no reading, 6 if the reading is over the range and 14 if the multimeter chip shows no number.
- The next two fields are the second reading of OpenOSC, which this firmware does not have.
- `<range>` is always 0: the range is not known.
- `<auto range>` is 1 if the multimeter shows `AUTO` and -1 if not.
  The value 0, a range selected by hand, does not occur.
- `<hold>` and `<relative>` are 1 if the mode is on.
- `<sequence>` increases by 1 with every new reading.
  It does not change while the reading is held, so a program that records the readings can skip a reading it already has.
- `<time>` is the time of the reading in us after power-on, or 0 if there is no reading.

In `SYST:DMM:STAT?`, `<count>` is the number of readings since the statistics were started.
Readings over the range are not counted, and neither are readings that arrive while the reading is held.
`<quantity>` is always 0, and `<sequence>` is that of `SYST:DMM:RES?`.
If no reading was counted, the count is 0 and the minimum, the maximum and the mean are `NAN`; this is not an error.

> **The USB port is not isolated from the multimeter inputs either.**
> Do not measure a circuit that has another ground potential with the cable connected.

## Not there yet

`WAV:VIEW?`, the frequency counter (`CHAN<n>:FCNT?`), `AUTO`, `RANGE` and the other commands of the multimeter, and `SOUR:ARB:SRAT` and `SOUR:ARB:SOUR?` of the generator.
They answer `-113`.

## OpenOSC Panel

[OpenOSC Panel](https://fyfar.github.io/openosc-panel/) works with a device that answers as its [COMMANDS.md](https://github.com/Fyfar/openosc-panel/blob/main/COMMANDS.md) says.
This firmware follows that file as of 2026-12-21.
The panel was run with a 2C72.
`WAV:FRAM?` was looked at by itself on a 2C72, the rest of what the file asks for on the virtual device only.
The browser offers the port of this firmware (`1209:0001`) after "Show all serial ports (other firmware)" on the panel's connect card:
it has its own IDs and name, not those of OpenOSC.
These points are its own:

- `SYST:CAP?` has no `HPOS`: `TRIG:POS` is the position of the trigger on the screen here, not in the record.
  Use `TIM:OFFS` (`HOFF`).
- A capture has 1536 points before the trigger, so the trigger is point 1537 with `TIM:OFFS 0`, one point after the place that the file gives.
  At 100 ms/div and slower it has fewer before the trigger.
  Take the place of the trigger from the x origin.
- One channel is always on: `CHAN<n>:DISP OFF` for the last one gives `-221`.
- `WAV:MEAS?` measures the capture that the scope holds when the query comes, which may be the one after the last `WAV:FRAM?`.
- When a program opens the port, `WAV:POIN` is 0, the mode is `STR`, and `WAV:STAR` and `WAV:STOP` are all points.
- `GENF` has no `TRI`: the triangle is `SOUR:FUNC RAMP` with `SOUR:FUNC:RAMP:SYMM 50`.
  `SOUR:FUNC?` also answers `TRAP`, `ARB` and `ARB1` to `ARB4`, which a key can select.
- Without a signal generator `OUTP OFF` gives `-241`: the test signal cannot be turned off.

## Differences from OpenOSC

A program that is written for OpenOSC has to know these, besides the fields of `SYST:CAP?`:

- The replies to the queries of one line come in one line, with `;` between them.
  OpenOSC sends a line for each.
  With one query in a line there is no difference.
- Every command is written in full after a `;`.
  OpenOSC takes a header after a `;` as relative to the one before.
- `WAV:STOP` is 3072 and not the length of the record if it was not set, and a capture that has fewer points ends it earlier.
  A `WAV:STOP` above 3072 is set to 3072.
  OpenOSC gives `-222` for a range that is not in the record.
  At 100 ms/div and slower the parts of a capture begin with few points:
  a program that sets `WAV:STAR` for a whole capture gets `NAN` until there are enough, with `-230` from `WAV:DATA?` and none from `WAV:FRAM?`.
  Set `WAV:STAR 1` there.
- The first line of `WAV:FRAM?` has three fields more than in OpenOSC, see "Frames".
  `WAV:FRAM?` waits 0.9 s at the most for a capture and then answers `NAN` without an error; OpenOSC waits for the time of a capture too.
- The scope does not keep a capture for a program between two queries: a `WAV:DATA?` after a `WAV:PRE?` may be of the next capture.
  Use `WAV:FRAM?`.
- The captures are not aligned: the trigger may be a few points earlier or later from one capture to the next, and the x origin changes with it.
  This is not a change of the time base.
  Draw every capture by its own x origin.
  The firmware does not align them, because every capture would lose points at its ends: with both channels on it fills the memory.
- The two channels of a capture have x origins of their own, see "Waveform data".
- `WAV:SEQ?` does not wait for a capture, except after `WAV:SNAP`.
- `WAV:SPEC?` averages the levels in dB, as the screen does; OpenOSC averages the power.
  The noise floor is about 2.5 dB lower than with OpenOSC; the level of a sine is the same.
  `<averaged>` is `MAX` with max hold, and `<window>` may be `FLAT`, which OpenOSC does not have.
- `SOUR:ARB:DATA` empties the table when a block is refused; OpenOSC keeps the one before.
  The table is played at the frequency of `SOUR:FREQ`, 512 samples a period, not at a sample rate (`SOUR:ARB:SRAT`), and `SOUR:FREQ` works without a table.
- `WAV:SOUR` and `*ESE` keep their values when a program opens the port.
  OpenOSC sets them anew.
  Set them at the start, or send `WAV:STAR 1` and `WAV:STOP 3072`.

## How it is made

`src/scpi.rs` has the parser and the commands.
`src/usb.rs` puts what the host sends into a pipe of `src/port.rs` and sends what `scpi` replies;
the task of `scpi` runs in the main executor, so a command may wait.
A setting goes to `fpga::task` as a `fpga::Remote` in the queue the keys use, and the reply is sent after `fpga::task` has written it to the FPGA (`fpga::ANSWER`).
Queries read `fpga::status()`, which the task of the FPGA brings up to date in every pass.
For `WAV:PRE?` and `WAV:DATA?` the task copies one channel of the capture it holds, with the correction, into `fpga::WAVEFORM`, from where it is sent while the scope goes on.

`WAV:FRAM?` has the task keep the capture it holds (`fpga::Remote::Lease`) and reads all channels before it sends any:
with two, the first is copied into a buffer of its own (`FIRST`), and the last stays in `fpga::WAVEFORM`.
The lease ends by itself after 500 ms;
the frame is sent only if both channels have the same `Waveform::sequence` and the same points, and otherwise the next capture is tried.
`src/reduce.rs` makes the buckets of `WAV:POIN` and `WAV:ENV?` while they are sent, 256 bytes at a time, so these take no RAM for the points either.
`WAV:SPEC?` has the task copy the levels of the spectrum that is shown into `fpga::WAVEFORM` (`fpga::Remote::Spectrum`), and makes each float32 from a level while it is sent, with whole numbers only (`fft::amplitude_f32_bits`).
`WAV:MEAS?` and `MEAS:ITEM?` run `measure::measure` over the points in `fpga::WAVEFORM`, which have the correction;
the screen has the same function measure every capture as the FPGA gave it.

`SYST:KEY` puts the key into the queue of the screen, `ui::EVENTS`, as the key scan does.
For `DISP:DATA?` `scpi` sends the header of the file and `ui`, which alone has the LCD, reads the memory of the panel row by row (`Lcd::read_row`) and sends the rows.

The fields of the preamble and the form of the block are those of the Rigol DS1000Z, which OpenOSC names as its model.
The types, the buckets and what each command answers were read from OpenOSC's source and its `docs/SCPI_DESKTOP.md`, as of 2026-12-15.
