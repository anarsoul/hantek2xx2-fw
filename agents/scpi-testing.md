# Testing the firmware on a device over SCPI

How an agent tries a change on a real scope from the command line, with `tools/scpi.py`.
The commands are in [docs/scpi.md](../docs/scpi.md); the code is `src/scpi.rs`.

## Without a device

The virtual device is this firmware on the computer, with a model of the FPGA.
Try a change there first: the commands, the screen and the keys work as on a scope.

    cargo sim -- --headless --ch1 sine,1000,2 &
    tools/scpi.py -p socket://127.0.0.1:5025 '*IDN?' --screen /tmp/screen.png

Wait for `SCPI on 127.0.0.1:5025` before the first command.
`--help` lists the signals.
The console output is on the standard output.

It tells whether the firmware does what we think the FPGA needs, not whether the FPGA does what we think;
nor anything of the timing, the stack, USB or the drivers of `src/`.
What was tried there only was not run on a device: say so in the commit message and leave it in `UNTESTED.md`.

The rest of this file is about a scope, but all of it that needs no person works with the virtual device, with `-p`.

## What needs a person

Ask the user for these; none can be done from the computer.

- **Flashing.**
  The device enters DFU mode only with `F1` held while it is turned on.
  Ask the user to do that, check with `lsusb` that `0483:df11` is there, then `cargo run --release`.
  Do not flash without the user knowing: they may be in the middle of a measurement.
- **Turning the device on**, and on again after the firmware turned it off (an empty battery: below 3.35 V, or 3.1 V on processors other than kind 3; a panic, a hard fault).
- **The signal.**
  Ask what is connected to CH1 and CH2 (the test signal, something else, nothing) before reading anything into a capture.
  It differs from run to run.
- **How it looks to the eye.**
  `--screen` gives what is in the memory of the panel, not its brightness, its flicker or how fast it is drawn.
  Ask the user to look for those.

## Is the device there

    lsusb | grep 1209:0001          # this firmware, running
    lsusb | grep 0483:df11          # the bootloader, DFU mode
    tools/scpi.py '*IDN?'           # hantek2xx2-fw,2C72,<serial>,<version>

`tools/scpi.py` finds the port by the USB IDs; give `-p /dev/ttyACM1` if there are more.
It needs pyserial.
The version in `*IDN?` is what `git describe` said at the build, with a `+` at the end if files were changed since the commit:
it tells the commit, not one build of changed files from the next.
To know that the new build runs, look at the console output after flashing or try the command that the change added.

## The tool

    tools/scpi.py LINE... [--csv FILE] [--log]

- Every argument is one line.
  Quote them: `'*IDN?'`, `'TIM:SCAL 1e-3'`.
- The reply of a line with `?` in it is printed, one line each.
- Lines and `--csv` are done in the order given.
- At the end it reads the error queue, prints what is in it on stderr and exits with 1 if there was an error.
  So one call is one check: `tools/scpi.py 'CHAN1:SCAL 0.5' 'CHAN1:SCAL?'` prints `5.0e-01` and exits with 0.
- `--csv FILE` saves one capture of all channels that are on, as `time_s,ch1_v[,ch2_v]`; `-` is the standard output.
  The voltages of channel 2 are interpolated at the times of channel 1.
  It reads them with `WAV:SNAP` and `WAV:FRAM?`, so it needs no `STOP` before it:
  while the scope runs it saves a whole capture that is newer than the lines before it, with the settings of those lines.
  At 100 ms/div and slower it waits while the points of that capture come, 6 s at 200 ms/div.
  If no capture or no more points come within the time of `-t`, as in the normal sweep without a trigger, it saves nothing and the exit status is 1;
  send `STOP` first to save the capture that the scope holds.
- `-t SECONDS` is how long a reply is waited for (5).
  Give more for `*OPC?` at slow time bases: a capture at 100 ms/div takes 3 s, at 1 s/div 30 s.

## A known state first

Settings stay as the last test or the keys left them.
Begin with

    tools/scpi.py '*RST' '*CLS'

which gives CH1 alone, DC, 500 mV/div, 1 ms/div, test signal 1 kHz, trigger on CH1 rising at 1 V, auto sweep, running.

## Recipes

Set and read back, for a new setting or a changed one:

    tools/scpi.py 'TIM:SCAL 2e-4' 'TIM:SCAL?' 'ACQ:SRAT?' 'TRIG:STAT?'

One capture, and what is in it.
With the test signal on CH1 the capture tells whether the sample rate and the gain are right: 1 kHz, 0 V to 2 V, an edge at 0 s.

    tools/scpi.py '*RST' SING '*OPC?' --csv /tmp/capture.csv
    python3 - <<'EOF'
    import csv
    rows = [(float(t), float(v)) for t, v in list(csv.reader(open('/tmp/capture.csv')))[1:]]
    volts = [v for _, v in rows]
    middle = (min(volts) + max(volts)) / 2
    rising = [rows[i][0] for i in range(1, len(rows)) if rows[i - 1][1] < middle <= rows[i][1]]
    print('min %.3f V, max %.3f V' % (min(volts), max(volts)))
    print('rising edges at', ['%.6f' % t for t in rising[:5]])
    if len(rising) > 1:
        print('period %.6g s' % ((rising[-1] - rising[0]) / (len(rising) - 1)))
    EOF

Use `SING` and `*OPC?`, or `STOP`, before reading with `WAV:PRE?` and `WAV:DATA?`: while the scope runs, they may be of two captures.

A time base other than 1 ms/div: set the test signal so that a few periods fit, `SOUR:FREQ 1e6` for the fast ones (below 10 us/div), `SOUR:FREQ 1e5` up to 100 us/div, `SOUR:FREQ 1` from 100 ms/div on.

All the time bases or all the V/div in a loop: one call of the tool for each value, and stop at the first that exits with 1 or reads back something else.

Whether it still captures after a change: `TRIG:STAT?` a second later.
`TD` or `AUTO` is a capture that came; `WAIT` is none for a while.

## The screen and the keys

    tools/scpi.py --screen /tmp/screen.png
    tools/scpi.py 'SYST:KEY Trig' 'SYST:KEY Up' --screen /tmp/screen.png
    tools/scpi.py 'SYST:KEY Up,1500'            # held for 1.5 s

`--screen` saves the picture on the screen (`DISP:DATA?`), as a PNG, or as the BMP file the scope sends if the name ends in `.bmp`.
Read the PNG to look at it.
It takes about a second, in which the scope does nothing else.
The tool waits 0.3 s before it asks, so that what the keys before it did is drawn.

`SYST:KEY` presses a key as a finger does, by the name on the front panel (`docs/scpi.md` lists them).
The scope acts on it after the reply: give it 0.1 s before a query.
To check a key, press it and then read the setting back, or look at the screen:

    tools/scpi.py 'SYST:KEY Time' 'SYST:KEY Up'; sleep 0.2; tools/scpi.py 'TIM:SCAL?'

`*RST` does not change what the keys act on: the screen remembers the channel that was chosen last, and `Channel` pressed while a channel is chosen goes to the other one.
Look at the outline in the status bar of a picture, or at `CHAN1:...?` and `CHAN2:...?` after the key, before taking a key for one that acted on CH1.

Do not ask for the screen or a capture while `SYST:LOG ON` is in force: a line of the console gets into the block.
Send `SYST:LOG OFF` first.

## The console

What the firmware prints (`println!`) goes to USART1, which only a serial adapter on PA9 shows, and to the USB port after `SYST:LOG ON`:

    tools/scpi.py --log                        # until Ctrl-C
    timeout 5 tools/scpi.py 'TIM:SCAL 1e-3' --log

The second form is the way to see what a command made the firmware print:
the line `scope: set by remote: ...`, the status line once a second with the counters of the FPGA link (`unanswered`, `failed`, `dropped`), the `written again` and `started again` of the quirks.
`timeout` kills the tool before it turns the log off again, so send `SYST:LOG OFF` afterwards.
Console lines and replies are mixed while it is on: do not parse replies then.

What is printed before the port is open, the start-up among it, is seen on the serial adapter only.
Ask the user for a log if it is needed.
The calibration record is not printed: `tools/scpi.py --ufm FILE` saves it.

## When it does not answer

- No `1209:0001` in `lsusb`: the device is off, in DFU mode, or the firmware did not get as far as USB.
  Ask the user what the screen shows.
- The tool says `no reply`: the firmware hangs in a command, most likely `*OPC?` with no trigger.
  `*OPC?` gives up when the port is opened anew or a line comes, so run `tools/scpi.py STOP` and try again.
- A reply that is `NAN`: the reason is in the error queue, which the tool prints at the end.
- Garbage in the replies: the log is on (`SYST:LOG OFF`), or another program has the port open too (ModemManager, a terminal).
- The power key held for 3 s turns the device off whatever the firmware does; only the user can do that.

## Afterwards

- Say in the commit message what was run on the device and what was only built.
- Take out of `UNTESTED.md` what was seen to work, and write what was seen in `HISTORY.md` and where it belongs in `docs/`, marked "seen on a device".
- A new setting gets a command in `src/scpi.rs` and a line in `docs/scpi.md`, so that the next change to it can be tried this way.
