# Architecture

How the code is put together, module by module.
The rules that keep a device from being bricked are in "Things that can brick a device" in [AGENTS.md](AGENTS.md);
what is known of the hardware and of the stock firmware is in [docs/](docs/README.md).
Keep this file in step with the code when a module is added or changes what it does.

## Start-up

- The bootloader jumps to `0x08005000` if the first word looks like a stack pointer, and leaves VTOR at `0x08000000`;
  the `set-vtor` feature of cortex-m-rt puts it right.
  Nothing the bootloader set up (clocks, SysTick, USART1) is relied on.

- `version.rs`, which `build.rs` takes in, makes the version of the firmware of `git describe --tags --always --dirty=+` (`FW_VERSION`, `VERSION` in `src/main.rs`):
  the tag alone on its own commit, else the last tag of a release, the commits since and the commit, the commit alone while there is no tag, a `+` for files that were changed, and the version of `Cargo.toml` without git.
  The console, `*IDN?` and the settings list show it; it has to fit into a `Label`, 20 characters.
  The tag of a pre-release, `vX.Y.Z-rcN`, counts only on its own commit: with the commits since it would be too long.
  `tools/version.sh` gives the CI the same version for the names of its files.

- `src/main.rs` has the list of the modules, and which of them are others on the computer ("The virtual device" below).

- `src/board.rs`, the start on the scope, sets the clocks as the stock firmware does (8 MHz HSE, 72 MHz), turns JTAG off to free PB4, and holds pins by keeping their `Output` alive:
  dropping an embassy `Output` turns the pin back into an input, which for PE1 means power off.

## Console, power and battery

- `src/console.rs`: `print!`/`println!` on USART1 (PA9, 115200), where the stock firmware and the bootloader print too.
  What is printed goes into a buffer of 1 KB that the interrupt of USART1 sends; interrupts are masked only for the copy, since USB cannot wait for a line.
  A full buffer makes the caller wait, so nothing is lost.
  `flush()` sends the rest with interrupts off, and gives up after about 250 ms, so that a USART that does not get ready cannot keep the device on;
  `power::off` and the fault handlers call it.
  A serial adapter on PA9 is the main debugging tool, and what is printed before a program opens the USB port is seen only there.

- `src/power.rs`: the power key, `off()` and the reason of the last reset, printed at start.
  A press turns the device off once the key is let go;
  a hold of 3 s does it at once, from an executor that runs in the interrupt of the unused USART3 and so goes on when the main one hangs.
  Standby needs `DBG_STANDBY` clear, which embassy sets unless `enable_debug_during_sleep` is false, and no interrupt left pending.

- `src/battery.rs`: the battery voltage once a second, ADC1 channel 15 against the internal reference, printed on the console when it changes and sent to the screen again until it takes it, measured by `src/adc.rs`, its own few lines of ADC driver (see `docs/clones.md` for why) with the pin of the charger;
  the first reading after a start is dropped.
  On kind 3 the stock formula is corrected to the voltage of the cells by a line from a multimeter (`battery_mv`, "Charging" in `docs/power.md`), 0.08 V lower while the scope stands still for the multimeter, which `fpga::task` tells it by `set_meter`, and the device turns off below 3.35 V on battery power;
  on the other kinds the reading and the threshold of 3.1 V are those of the stock firmware ("Battery" there).
  The power off comes 3 s after it asked the screen to say so; a screen that has no room for the notice does not hold the power off up.

## USB and the remote control

- `src/usb.rs`: a CDC ACM serial port with embassy-usb, and the pins of the cable, driven much as the stock firmware does:
  the pull-up of D+ (PC15) is off at start, for 200 ms at the least and until `fpga::task` told the serial number and whether there is a generator (`usb::identify`; 5 s at the most, `IDENTITY_TIMEOUT`, so that USB works with an FPGA that hangs), and then on for good, and only then is the USB peripheral let out of reset;
  the manufacturer string of the device descriptor is `hantek2xx2-fw`, by which programs on the host know this firmware, so it stays when the IDs change, the product string is the model, `Hantek 2C72` (`fpga::model`, as in `*IDN?`), and the serial number string that of the scope, none if it has none, so that a host tells two devices apart without opening the port;
  it asks for 100 mA, as the stock application, and says it is self-powered, and `DEVICE_RELEASE` (`bcdDevice`) is raised with every change of a descriptor, since Windows keeps what it learnt of a device by its IDs and that number;
  PC0 goes low once a host gave an address and high again when external power (PC1) is gone, PC2 is low (see "Charging" in `docs/power.md`; what PC0 does is a guess there).

- `src/port.rs`: the serial port without the wire, between `scpi` and the console on one side and the task of `usb.rs` on the other.

  What the host sends goes into the pipe `RECEIVED` for `scpi`, and `reply()` sends what `scpi` answers;
  a reply the host does not take within 2 s is dropped, and every packet the task writes is given up then too (`put`), a block 2 s after the task took it, at once while no host is there.

  When a program opens the port (DTR, `SESSION`) nothing of the one before goes on:
  the pipes are cleared, the packet being written is given up, `port::receive` gives `scpi` the session of the bytes it read, and the replies to a line of another session are dropped (`begin_reply`).
  `scpi` executes no command of a line once the session is another one (`Scpi::line`), releases a key that `SYST:KEY` holds, drops the lines it read with that line, and clears the error queue and the event register before the first line of the new session (`Scpi::begin_session`).
  `reply_block` gives the task a raw pointer: dropped before the task is done, it waits for it (`Taken`), from the main executor only.
  `reply_block()` has the task send many bytes, a capture, from where they are, not through the pipe.

  `console` hands it a copy of every line;
  it is sent while a program has the port open (DTR) and `SYST:LOG ON` was sent, and dropped otherwise, never waited for.
  `external_power()` is where the battery task gets PC1 from.

  The task runs in its own executor in the interrupt of the unused UART4, below the power key and above the main executor;
  `start` gives its spawner, and the key scan runs there too.
  The IDs are a test number of pid.codes, `1209:0001`, to be replaced once pid.codes gives this firmware one of its own;
  the first release does not wait for that.

- `src/usb_driver.rs`: the driver of the USB peripheral for embassy-usb, in place of the one of embassy-stm32, which does not work on a processor of kind 3 (most likely an HK32F103):
  see "Seen on a device" in `docs/clones.md`.
  It sets the status bits of the endpoint registers from what they hold, does a bus reset in the interrupt, and puts endpoint 0 to NAK at every SETUP packet.
  It gives every other endpoint one direction (two directions in one register stopped IN on a device), and sets the data toggle of such an endpoint to DATA0 when it is enabled or its halt is cleared (`data0`).
  It never suspends, and copes with a packet the chip sends by itself.
  It works on a processor from ST too (seen on a device); the data toggle of `data0` was seen on kind 3 only.
  Keep the counters it prints after a bus reset: they are how the next oddity will be found.

- `src/scpi.rs`: the remote control.
  A task in the main executor reads lines from `port::RECEIVED` (`port::receive`), finds the command in the table `COMMANDS` (the capitals of a pattern are the short form, `#` is the number of a channel) and executes it.
  The bytes of the block of `SOUR:ARB:DATA`, which may hold an LF, do not go into the line:
  `Input` takes them out into `arbitrary::Loader`, and the line is executed at the LF after them.
  `Header` finds the header before a block from every byte outside one, also past the 128 bytes of a line that is too long, so that no byte of a block is taken for a command.
  A line with more than one block, or with a block whose length cannot be read (`#0`, a character that is no digit), is not executed.
  A block that no command takes, as its line does not run (its bytes stop for 2 s, another program opens the port, the line is too long, has two blocks or is not UTF-8), has `refuse_table` empty the table and the generator put out the offset.
  `CAL:FACT` takes a block too, of another kind (`Kind`, `Loader`):
  its 252 bytes go to the start of `FIRST`, the memory of `WAV:FRAM?`, which nothing needs between the lines, so that the RAM has no room of its own for them, and `Factory::of` checks them before `storage::save_factory`;
  a block is taken only by the command of its kind, and is left for it by a command of the other kind.

  Numbers are parsed and written as whole numbers of a power of ten, without floats.
  A setting is sent to `fpga::task` as `fpga::Command::Remote`, a value and not a step as the keys send, and the task answers in `fpga::ANSWER` once it is written to the FPGA (`Fpga::apply` writes what differs);
  queries read `fpga::status()`.

  `WAV:PRE?` and `WAV:DATA?` have the task copy one channel of the capture it holds into `fpga::WAVEFORM`.
  `WAV:RAW?` has it copy the bytes as the FPGA gave them, without the corrections.
  `WAV:POIN` and `WAV:ENV?` send fewer points than there are (`Reduction` of `src/reduce.rs`, made in pieces while they are sent);
  `WAV:POIN` is 0 again when a program opens the port (`Scpi::begin_session`), and `WAV:STAR` and `WAV:STOP` are all points, since one that does not know them wants every point.
  `WAV:SNAP` only notes the number of the capture there is and how many points it has (`Scpi::snapped`), and the next query of a capture waits for another, or for more points of that one, as with OpenOSC.
  `TRIG:POS` is `TIM:OFFS` in percent of ten divisions.
  `WAV:FRAM?`, the way a program on the host reads captures as fast as they come, sends all channels of one capture as OpenOSC does:
  it waits for a capture it did not send yet, or for more points of it, by `Status::sequence` and `Status::points`, since the parts of a slow acquisition have one number, for `FRAME_PATIENCE` at the most, and then answers `NAN` without an error (`NOTHING`), as OpenOSC Panel asks;
  it has the task keep it (`fpga::Remote::Lease`, during which no other is read, for `LEASE` at the most), and takes the channels through `fpga::WAVEFORM` one after the other, the first copied into `FIRST` (3 KB) meanwhile (`Scpi::frame`), and sends them from there (`Scpi::send_frame`);
  the lease lasts until the block is sent, since in the remote mode the reads of the next captures would take the processor from the USB.
  If the second channel's `Waveform::sequence` or its `Reduction` is not that of the first, nothing is sent and another capture is waited for, `FRAME_TRIES` times at the most and within the same `FRAME_PATIENCE`, so a block is always of one capture.

  `SYST:REM ON` is the remote mode (`ui::set_remote`): the traces are not drawn, a message says so, and `fpga::task` reads every capture as soon as it is complete in place of one every `SCREEN_PERIOD`, which takes a program from 20 frames a second to 45;
  the key scan drops the keys while a program has the port open (`port::open`, the DTR line), the mode ends when the port is closed or the cable taken out (`port::closed`, when PC1 is low and the frame number of USB stands still for 200 ms: DTR does not go low then, and PC1 is low too with a host that gives no power), and with a key if nobody has it open.
  When it ends the task draws the capture it holds, since none comes while stopped:
  `SYST:REM OFF` has it do so and waits (`fpga::Remote::Redraw`), so that `DISP:DATA?` after it has the new traces, and for the other ends the task sees it by itself.
  `WAV:MEAS?` and `MEAS:ITEM?` measure the points in `fpga::WAVEFORM` with `measure::measure`.
  `WAV:SPEC?` sends the levels of the spectrum that is shown, from `SpectrumAverage`, which the remote mode keeps making without drawing it (`to_spectrum` without `draw`, at most every `SCREEN_PERIOD`).
  The task copies them into `fpga::WAVEFORM` in place of the samples (`fpga::Remote::Spectrum`, `Waveform::spectrum`, `Waveform::spectra`), with the number of the capture that went in last (`SpectrumAverage::sequence`, `Status::spectrum`, for which `WAV:SPEC?` waits after `WAV:SNAP`).
  It is refused if the spectrum is not shown, or if none was made with the settings of now.
  It sends them as OpenOSC does: a line with the bin width, the peak (`fft::peak_of`), volts to a count, the window and the number averaged, then each level as the amplitude in counts in float32, made with whole numbers while it is sent (`fft::amplitude_f32_bits`: the exponent from `log2` of the level, the mantissa between two values of `EXP2`).

  `SOUR:...`, `OUTP` and `SYST:AWG:...` are the generator, `fpga::Remote::Generator`, and without one `SOUR:FREQ` and `SOUR:PULS:DCYC` are the test signal and the rest gives `-241`.
  `SYST:MODE` and `CONF:...` go to `dmm::task` as `dmm::Command`s marked as remote (`dmm::Request`), the only ones it answers in `dmm::ANSWER`, so that one of the keys does not end the wait, and `MEAS?`, `READ?`, `SYST:DMM:PACK?` and `SYST:DMM:READ?`, the reading as the screen has it, read `dmm::status()`;
  `SYST:DMM:RES?` and `SYST:DMM:STAT?` have the fields of OpenOSC and answer without an error when there is no reading, since a program asks for them again and again.

  `SYST:CAP?` tells a program what there is: add to its `DATA` when a kind of data is added, and nothing that OpenOSC means more by than this firmware does;
  the fields after it say what a program would else have to guess from the model, so keep them in step with what can be set.

  `*ESE` is a byte that is only kept, with which zoyi_gui finds its way back to the replies after a timeout.
  `*IDN?` has the model, `2C72`: the letter from the FPGA, the digit from the end of the serial number.
  `*OPC?` ends when the host sends anything (`Scpi::wait`), and answers `0` then; `*OPC` and `*WAI` do not, since they are to hold back what follows.

  `SYST:KEY` sends a key to `ui::EVENTS` as the key scan does, and for `DISP:DATA?` it sends the header of a BMP file and has `ui` read the panel (`Lcd::read_row`, with a slower bus) into a strip of `Scope` that is free then (`Scope::row`) and send the rows.

  Errors go into a queue for `SYST:ERR?`.

## Keys and the screen

- `src/keys.rs`: scans the key matrix every 20 ms, prints every key that goes down or up and sends it to the UI.
  The pins are in `src/matrix.rs`.
  Rows are open drain and every key is tracked by itself, unlike the stock scan, see `docs/keys.md`.
  It runs in the executor of `usb`, above the main one, where the screen and the scope made a scan take so long that short presses were lost.
  In the remote mode (`ui::remote`) it drops the keys that go down while a program has the port open, and with nobody there the first one ends the mode.

- `src/lcd.rs`: the LCD on the FSMC, started as the stock firmware does it and with its coordinates (y from the bottom, pixels column by column), and the backlight on TIM1.
  It clears the screen to black and leaves the backlight off: `ui::run` turns it on when the first screen is drawn.
  It is a `DrawTarget` of embedded-graphics, in that crate's coordinates (y from the top);
  filled rectangles are fast, and so is text with a background, which comes a character at a time and is put into the panel's order first;
  anything else goes pixel by pixel.
  `blit` has DMA2 channel 1 send an area that was composed in RAM, in the panel's order and coordinates from the top, as the stock firmware does ("DMA" in `docs/display.md`), and returns at once;
  everything else that writes to the panel or reads it waits for the DMA first (`Lcd::wait`), and a transfer that does not end makes `blit` go back to writes by the processor.

- `src/ui/`: the one loop that draws, in `mod.rs`.
  Other tasks send it an `Event` through `EVENTS` and do not touch the LCD.

  It keeps which of the channels, the time base, the trigger or the cursors the arrow and function keys act on (`Focus`; the `Channel` key, again for the other channel, `Time`, `Trig` and the multi-function key choose it), and turns keys into `fpga::Command`s.

  The layout is that of `design/ui.md`, with the colours and places in `theme.rs`:
  the status bar at the top, the area of the traces, y 16 to 216, and the labels of `F1` to `F4` at the bottom (`bars.rs`).
  All small text is drawn by `text.rs`, in rows of 12, each character as wide as the font has it (`draw_small`).
  The font is that of 6 by 12 of embedded-graphics with each character cut to its ink, one bit a pixel (`src/ui/fixed_small_font.rs`, 0.6 KB, made by `tools/mono-font.py ... small` from X11's `6x12.bdf`, which comes with embedded-graphics: the columns without ink on either side left out and one of space after, the digits all as wide, the space 3 pixels).
  With the feature `dejavu` it is DejaVu Sans at 11 pixels (`src/ui/small_font.rs`, 1.9 KB, made by `tools/name-font.py ... small`, which makes a box narrower where one bit a pixel leaves a whole column more without ink than the outline has, as for W, and shares the blank columns as the outline's side bearings are; a pixel of it is 2 bits, how much of it is ink, so that the curves are smooth);
  `mod.rs` chooses the file, and both have the same items.
  `level` reads a pixel of either, by the font's `BITS_PER_PIXEL`, and `shades` gives the 4 colours from the background to that of the text, of which a font of one bit a pixel uses the first and the last (a text drawn as strokes only is given the colour it is drawn over), in a place of a width in pixels, from its left or in its middle, with a background or only the strokes.
  `draw_label_in` takes a place of a width in pixels;
  in a strip only the characters that are in its columns are drawn (`draw_strokes_within`, `text` in `scope.rs`).
  Seen on a device, a redraw of all strips is up to 3 ms faster than with the font of 6 by 12 of embedded-graphics, which is not in the image.
  The places that are as wide as the text in them are counted in pixels with `text_width` and `draw_label_in`:
  the fields of the status bar (`bars::PLACES`, `Bars::fits`, and `Bars::squeezed`, which leaves out spaces, the first first, until the text fits: "500mV GND", "-60dBV DC", "/-600mV"; a level of the spectrum that does not fit even so leaves out the coupling);
  the border between the time base and the trigger, which the spectrum moves for its wider Hz/div (`Bars::spectrum`, `SPECTRUM_PLACES`);
  the state over the fields of the channels on the screens of the multimeter and the generator and without an FPGA (`Bars::wide_state`);
  the boxes of messages, the letters of the cursors (`LETTER_WIDTH`), and the names of the window of the functions, in the middle of their cells;
  the values of the settings list, up to 8 pixels before the right edge (`VALUE_WIDTH`);
  and the box of the readout of the cursors, as wide as its longest line (`Overlay::place`).

  The status bar has what the scope is doing (`Trig'd`, `Auto`, `Wait`, `Roll`, `Stop`, which `fpga::task` sends as `Event::State`), and V/div and coupling of each channel.
  With the spectrum, the field of its channel has the level of the top of the grid in dBV in place of V/div, and `Clipped` in red in its place while the capture on the screen has a byte of 0 or 255 in the spectrum's channel (`spectrum_clipped`, looked at after each `Event::Capture`);
  the field of the channel that is off has dB/div in white.
  The status bar also has the time base (with the spectrum, Hz/div, dim while the spectrum on the screen has the frequencies of another time base), and the slope and the level of the trigger in the colour of its channel.
  With the spectrum, which draws neither, it has the sweep there, and the level is in the label of `F1` after `Trig`, in place of the source, which is the spectrum's channel.
  Last, it has the battery as an icon (`Bars::battery`): an outline with four segments, one more from 3.45, 3.52, 3.61 and 3.82 V on kind 3 (`CORRECTED_STEPS`, a quarter of the time on battery each) and from 3.4, 3.6, 3.75 and 3.9 V on the others (`STOCK_STEPS`, for the stock reading), with 30 mV to go over before a segment is added;
  red on battery power below 3.42 V on kind 3 and 3.3 V on the others, with a yellow plus over it while PB7 says that the battery is charged;
  the voltage is in the settings list;
  the field the arrows act on has an outline.

  A label has the name of what its key changes and under it the value now;
  `function_keys` in `mod.rs` is the one table of labels and commands by focus, and `arrow` that of the arrow keys and `Enter`.
  A field or a label is drawn only when it changed.

  `Menu` opens the settings list (`menu.rs`) where the traces are, and closes it.
  `Scope`, `DMM` and `AWG` close it too: the key of what is on the screen as `Menu` does, that of another when its screen comes (`Event::Meter`, `Event::Generator`).
  It has three pages, which `F1` turns (`Menu::turn`; its label says `Page 1/3` and `Settings`, `Page 2/3` and `Power`, or `Page 3/3` and `Info`), each a table of lines (`PAGES`: headings with a line under them, and rows whose values begin at one column, `VALUE_LEFT`);
  the labels of `F1` to `F4` are drawn from `Menu::cells` while it is open, not by `draw_bars`.
  The first page has the settings: under `Screen and sound` the backlight, the persistence and the sound;
  under `Sampling` the limit of the sample rate (`Max sample rate`: 250 MS/s (over spec), 200 MS/s, 142.9 MS/s or 76.9 MS/s, by the grades of the AD9288; `Left` steps to a lower rate and `Right` to a higher one, `Enter` goes round upwards), `Interleaved sampling` (`Settings::interleave`, on or off with `Left`, `Right` or `Enter`) and the zero calibration, which `Enter` starts;
  under `Other` the test signal, whose frequency the same keys step in the same way, `Open gateware` (on or off with `Left`, `Right` or `Enter`, for the next start: `gateware::set_wanted`), and `Reset settings`, which `Enter` pressed twice does.
  `Up` and `Down` choose a row in the order of the page, round at the ends, and `Left`, `Right` and `Enter` change it.
  `Reset settings` (`fpga::Command::Reset`) sets the scope and the generator as `*RST` does, and with `ui::Event::Reset` the cursors, the set of measurements and the persistence;
  not the backlight and its timer, the auto power off, the sound, the zero calibration nor the multimeter.
  It also turns `Open gateware` off for the next start, which `*RST` does not.
  Any other key between the two presses of `Enter` takes it back.
  The second page, `Power`, has `Backlight timer` (`ui::BACKLIGHT_TIMES`, `DISP:BRIG:TIM`):
  the time without a key after which the loop of `ui::run` dims the screen, kept by `src/ui/idle.rs`, where a new time counts only from the next restart (`Idle::set_limits`).
  While it is dimmed (`ui::resting`) the key scan sends `Event::Wake` in place of a key that goes down, without a beep;
  a key of `SYST:KEY` brings the light back and acts too.
  A held key, the zero calibration and the auto set count as use.
  `Auto power off` (`ui::POWER_OFF_TIMES`, `SYST:POW:TIM`) is the row below, with the same time since the last key, but on the battery only and from when the cable was taken out at the earliest.
  `idle::NOTICE` before its end the light comes back and a message says so, which a key takes away as it ends the dimming;
  at the end `power::request_off` does what the power key does.
  The third page has, under `Device` and `Status`, the firmware version, the processor, the FPGA version and the serial number.
  It has how many of the gains, of the factors of the generator and of the multimeter the UFM has (`Gain factors`, `Generator factors`, `Multimeter factors`: `UFM` or `Flash`, with `, n of m` if some are missing, `None`, or `Not read`, from `calibration::Found` in `ui::Event::Fpga`).
  It has the battery and the counters of the FPGA link: `Link errors`, reads given up and dropped captures, which should stay at 0;
  and `Retried reads`, the share of the transfers without an answer, about one in two hundred ("One transfer in two hundred is not answered" in `docs/quirks.md`), `(OK)` up to 2 % and `(high)` above (`RETRIED_LIMIT`) once there were 1000 (`RETRIED_TRANSFERS`).
  The arrow keys do nothing on that page.
  All pages fit into the area, which a `const` assertion in `menu.rs` checks; what is left under the last row is filled with the background.
  A page is drawn from the top down over the one before (`Menu::fresh`), each pixel once.
  What is on the screen is kept for the rows of one page only (`Menu::shown`, `PAGE_ROWS`), to save RAM.
  When the bar moves, a row is filled only around its name and value, which are drawn whole with their background, so that nothing shows empty for a moment;
  the traces are not drawn while it is open.

  The multi-function key has the keys act on the cursors and the measurements (`Focus::Measure`), and pressed again, or `F4` then, goes through the sets of measurements, none at first (with the spectrum there are none, and `F4` puts cursor A on a peak, see `src/cursors.rs`):
  Vpp and frequency, maximum and minimum, mean and period, RMS and duty cycle, rise and fall time, of the channel the keys act on, from the `Levels` and the `Timing` that `fpga` puts into every `Capture` for each channel (`src/measure.rs`);
  the capture that is on the screen is in `fpga::shown()`, with a number, and `Event::Capture` only tells that there is one, so that an event stays small;
  they are two lines in a box at the bottom left of the grid, drawn into the strips as text (`Strip` is a `DrawTarget` for that).
  They are the means of the captures of half a second (`MEASURE_PERIOD`, `Average` in `mod.rs`), shown twice a second;
  a key or a setting shows the last means anew at once, and a change of the state, as to `Stop`, the means of the captures since.

  A message is one line or two in a box in the middle of the traces, drawn into the strips as the measurements are (`Scope::set_message`; the texts are constants in `mod.rs`):
  while the auto set or the zero calibration runs, for 3 s (`MESSAGE_TIME`) or until a key when one of them is over and has something to tell, and for the 3 s before an empty battery turns the device off.
  For 8 s (`NOTICE_TIME`) at start when no zero calibration is saved (`UNCALIBRATED`) or the open gateware was not loaded (`NOT_LOADED`), and when the list is closed with `Open gateware` changed (`RESTART`).
  Under the settings list it is not seen.
  With the multimeter on the screen the box is drawn over the reading (`Meter::set_message`), so that the empty battery is told there too.

  Under the message of the zero calibration is a bar of its progress (`Scope::set_progress`), in `fpga::ZERO_STEPS` steps, every V/div with each channel alone and with both.
  `Fpga::find_zero` sends `Event::Progress` at the start of each, before its captures, so that the screen is drawn while the offset settles, and does not wait when the queue is full;
  only the strips where the bar grew are drawn.

  While the zero calibration or the auto set runs, `fpga` takes no command, and the keys are locked (`ui::locked`):
  from `Event::State` with `Calibrating` or `Searching`, which also closes the settings list, to `Event::Calibrated` or `Event::AutoSet`, which come after a failure too.
  The loop of `ui` leaves the keys out, those of `SYST:KEY` too, and the key scan does not beep for them.
  The power key does not go through `ui`.
  A key of the scope pressed before the event came is dropped by `fpga` (`Command::scope_key`).

  An arrow key that is held acts again after 0.4 s, then every 120 ms, and every 50 ms after 2 s;
  that is done in the loop of `ui`, not in the key scan, so that `SYST:KEY` with a time does it too.

  The area of the traces has no frame buffer, which would not fit in the RAM:
  `scope.rs` composes it in strips of 16 columns (`strip.rs`, 6400 bytes, in the order of the panel; two of them in a `strip::Pair`, one composed while the DMA sends the other, which gives out only the one the DMA is not reading) with the grid, both traces, the channel the keys act on over the other, and the marks:
  0 V of each channel left of the grid, the trigger level right of it, the trigger in time at its top, the last two not in the roll.
  A strip is sent whole with `Lcd::blit`, so nothing half drawn is seen; only strips in which something changed are drawn, and the other tasks run after each.
  A count of a sample is a pixel, 25 to a division.

  The persistence (`Persistence` in the settings list: off, 1 s, 5 s, infinite; `DISP:PERS`) keeps the points where the traces of the channel the keys act on were, or of the other channel while that one is off, a bit for each.
  They are in `Afterglow` in `scope.rs`, 7500 bytes in a static of its own, so that `Scope::new` is not made on the stack, for one channel only:
  the RAM has no room for two.
  The persistence draws them dimmer under the traces;
  they all go when the time is over, a setting or the channel changes or a new run begins;
  not in the X-Y mode nor in the roll.

  Once a second it prints how many redraws there were and how long one of all 16 strips took.

- `src/cursors.rs`: the cursors without the hardware: which are on (`Mode`: none, those of the time, those of the voltage, both), which of A and B the arrows move (`Moved`), where they are, in pixels of the grid from its middle as the trigger level is, and the time after the trigger and the voltage of a place, both ways, without floats.
  Its tests run on the computer: `rustc --edition 2024 --test src/cursors.rs -o /tmp/cursors && /tmp/cursors`.
  After the multi-function key (`Focus::Measure` in `src/ui/mod.rs`) `F1` goes through the modes, `F2` through A, B and both, `F3` is the channel the keys act on, whose voltages they are, `Left` and `Right` move the cursors of the time and `Up` and `Down` those of the voltage, by a pixel and by five once held for 2 s (`cursor_key`), and `Enter` puts them two divisions either side of the middle;
  these keys send nothing to `fpga::task`, and their labels are from `measure_keys`, not `function_keys`.
  `scope.rs` draws them (`Overlay`: dashed lines with a letter, and a box at the top right of the grid with the time from A to B, its frequency and the voltage, the delta `DELTA`, which the small font has as Δ) and draws only the strips of a cursor of the time that moved;
  one of the voltage is in all of them.
  The loop of `ui` hands `scope` a new `Overlay` whenever it differs from the last.
  Not in the X-Y mode, and in the roll only those of the voltage.
  With the spectrum they are of the frequency (that of the left edge of their column, `fft::Axis`) and of the level (a pixel is a 25th of a division of `Settings::fft_grid`, `cursors::level_cdb`);
  `to_spectrum` puts the level of each column, that of its highest bin in hundredths of a dBV, into the trace of the channel that is off (`Picture::level`, not drawn), and the box has each frequency cursor with the level there (on the column of the peak, the peak between the bins), the differences, and the difference of the level cursors:
  `Markers`, read twice a second, when a cursor moves, when the scope stops and, while it is stopped, of every capture shown.
  The frequencies of the cursors and of the grid are those of the spectrum on the screen (`fpga::spectrum_axis`), not of the settings, which may have another time base while it is stopped.
  `F3` does nothing there, and `F4` puts cursor A on the highest column that is higher than its neighbours, and again on the next lower one (`fft::next_peak`, from the column of bin 1 on, which is the first one on the logarithmic scale) while A is where `F4` put it (`View::peak_cursor`);
  after A was moved otherwise, on the highest again, since a column next to a peak of the noise would count as on it.
  `CURS:...` has Hz and dBV then.
  `ui::cursors()` has them for `storage`, which saves the mode and the places, and for `scpi` (`CURS:...`, `ui::request_cursors`).

- `src/ui/meter.rs`: the screen of the multimeter, where the traces are otherwise, while `dmm::status().on`:
  the `DMM` key enters it and `Scope` leaves it (both only send `dmm::Command::On`; the screen follows `Event::Meter`, so `SYST:MODE` changes it too).
  The reading is four digits of seven segments, drawn from the segment bits of the frame as they are (so leading zeros and `0L` are as on the LCD of a meter), each segment a filled rectangle and only those that changed;
  the unit right of the digits is drawn with `draw_unit` and the function, `REL`, `AUTO` and the extremes with `text_on` of `src/ui/large.rs`, in fields as wide as the cells of the font of 6 by 12 twice its size, `REL` and `AUTO` at their right (`AUTO_FIELD`, `REL_FIELD`).
  The status bar says `DMM` and has no fields of the scope;
  `F1`, `Up` and `Down` open the window in which a function is chosen (`src/ui/functions.rs`, `Chooser`, held by `Meter` and drawn in place of the reading):
  all eleven in rows by the input they are measured at, V/Ohm, mA and A, the arrows move a frame over them, which stops at the edges, `Enter` or `F1` set the one the frame is on, once and only if it is another, since every function that is set switches the input path, and `F4` or `DMM` close it without a change, `Menu` for the settings list;
  the labels of `F1` and `F4` say then what is chosen and what is set (`MeterView::chosen`);
  `F2` changes between DC and AC where there is one, `F3` the relative mode (`REL` left of `AUTO`), `F4` starts the minimum and the maximum anew, which are under the digits, `Run/Stop` holds the reading (`Hold` in the status bar), `Menu` opens the settings list as with the scope.
  A reading that is `processed` is drawn from its number, with the segments of `dmm::SEGMENTS`.
  The keys of the scope do nothing meanwhile: `ui` does not send them, and `fpga::task` drops them while it is suspended, but not the test signal and `Reset settings` of the settings list, and refuses `RUN`, `SING`, `AUT` and `CAL:ZERO` with a conflict.

- `src/ui/generator.rs`: the screen of the generator, where the traces are otherwise, while `fpga::generator().on`:
  the wave type and a picture of one period, drawn from `arbitrary::sample`, and a row for each number of the wave type, with `text_on` of `large.rs`:
  the wave type, the names of the rows and their values.
  `Up` and `Down` choose a row and `Left` and `Right` change it (`act` in `mod.rs`, so a held key repeats), `F1` and `Run/Stop` turn the output on and off, `F2` is the next wave type, `F3`, and `Enter` on the row of the frequency, the step of the frequency.
  The row and the step are kept by `ui` (`generator::View`), not saved.
  On a model without a generator (`View::limited`) it says `Test signal` for the wave type, has the rows of the frequency and the duty cycle, a note that the model has no AWG, and `F3` alone.
  The `AWG` key enters it, `Scope` and `DMM` leave it; `Menu` opens the settings list as with the scope.
- `src/ui/large.rs`: the large text of the multimeter and the generator.
  `text_on` draws the font of 10 by 20 of embedded-graphics with each character cut to its ink, one bit a pixel, each character as wide as the font has it (`src/ui/fixed_large_font.rs`, 1.7 KB, made by `tools/mono-font.py` from X11's `10x20.bdf` as the small font is, the space 5 pixels), its digits all 9 pixels wide so that those of a value stay where they are;
  with the feature `dejavu`, DejaVu Sans at 18 pixels, two bits a pixel in the 4 colours of `text::shades` (`src/ui/name_font.rs`, 4.6 KB, made by `tools/name-font.py`; its license, which goes with it, is `src/ui/name_font-LICENSE.txt`), its digits all 11 pixels wide;
  and `draw_unit` the font of 10 by 20 of embedded-graphics twice its size with its edges smoothed (EPX) in cells of 19 by 38, its 12 characters of units (n µ m k M V A Ω F H z %) copied into `UNIT_GLYPHS`, 480 bytes in place of the font's 2400;
  both send the LCD a character whole (`paint`).

## The FPGA and the scope

- `src/ufm.rs`: `Port`, which owns PB4 and can do one thing with it:
  read the 768 bytes of the UFM, with the frames of the stock read as constants and no way to pass an opcode in.
  Keep it so: no erase, program or refresh opcode in this file, nor anywhere but in `src/gateware.rs`.
  `link::Link` owns it and lends it the SPI when `fpga::task` reads the calibration at start, before the scope is set up, and to `src/gateware.rs` for a load (`Link::gateware`).
  With the feature `fpga-readback`, its module `readback` adds reads, again as constants (`e0`, `c0`, `19`, `e7`, `fb`, `fa`, and `46` with `73` for the configuration flash, 64 pages at a time from page 0 on so that no `b4` sets the address), for SCPI `DIAG:FPGA:ID?` and `DIAG:FPGA:CONF?` through `Remote::ConfigIds` and `Remote::ConfigRead`, which put what was read into `WAVEFORM`;
  `src/sim/link.rs` answers zeros and nothing.
- `src/gateware.rs`: `load` and `refresh`, the frames that load the SRAM of the FPGA, as constants, over a `Port`.
  That is `ufm::Wires` on the scope, PB4 and the SPI, and `src/sim/gateware.rs` on the computer, a model of the port that can do each thing wrong, for the tests.
  `src/sim/fpga.rs` is `gateware/third.v` of hantek2xx2-gw too, once that was loaded.
  It also has the setting `Open gateware` (`wanted`), what it was at this start (`restart_needed`), and whether the gateware runs (`runs`).
  `build.rs` puts `fpga/third.bit` into the image, after `src/bitstream.rs` has gone over it and packed it:
  runs of zeros are counted, 28038 bytes to 20714, and `src/unpack.rs` gives the bytes one by one while they are sent, with no buffer for what came before.
  The frames in the file are compressed already, so LZ with a window of 4 KB would save 560 bytes more.
  At start `fpga::task` reads the calibration and looks for the generator with Hantek's design, then loads the gateware if the setting is on (`Fpga::configure`), and sets everything up in it.
  If the gateware still runs, after a reset of the processor alone, it has the FPGA load Hantek's design first.
  A load that failed ends with Hantek's design, and so does one after which the version of `gateware/third.v` does not answer.
  A gateware that was taken and does not answer is loaded again first, up to three times in all (`TRIES`).
  Its registers are Hantek's, and `Fpga::third` has the few things done that are other in it.
  Its wave table has the codes of the DAC, with the amplitude and the offset in them (`awg::code_bytes`), so `Fpga::change_generator` writes it for these too.
  With the feature `fpga-diag`, `DIAG:FPGA:LOAD` and `DIAG:FPGA:REFR` come as `Remote::Gateware` and do the same while the scope runs, and `gateware::REPORT` has how it went;
  `Remote::GatewareTest` writes register `16`, and `Remote::GatewareLink` counts the reads and starts that are not heard, with either design.

- `src/link.rs`: the wires to the FPGA, SPI1 with the chip select PA4, blocking, and `ufm::Port`.
  One call is one frame.
  `src/leds.rs`: the two LEDs of the `Run/Stop` key.

- `src/calibration.rs`: the record from the UFM, by the layout of `docs/calibration.md`:
  gives the serial number, the gains and the factors of the generator and of the multimeter (`CaliParam`), and how many of those it has (`Calibration::found`, for the page `Info`).
  `fpga::task` keeps it in `fpga::CALIBRATION`, a `OnceLock` set once at start and not set if the UFM could not be read, from which `Fpga::gain` and `Fpga::generator_correction` take the factors, and SCPI `DIAG:UFM?` sends the 768 bytes as they were read (`Calibration::bytes`), in every build and without reading the UFM again.
  Besides the UFM, the copy of `CaliParam` and of the factors of the current ranges in pages of this firmware (`Factory`, 252 bytes, kept by `storage`):
  a part of it that is good (`Factory::of`: flags of 0, 1 or `0xff`, factors within their limits, gains or a serial number) is used in place of that of the UFM (`Calibration::param`, `current_part`), and the page `Info` shows `Flash` for it (`Count::flash`).
  `fpga::keep_calibration` makes `CALIBRATION` of both at start, in a stack frame of its own, and for a device that has no copy and whose UFM has not both parts has `storage::import_factory` make the copy of what an older stock firmware left at `0x08059800` and `0x0805c000` ("The copies in the flash of the MCU" in `docs/calibration.md`).
  `Factory` has the bytes where they are in the flash (`flash::bytes`), not a copy:
  one in `Calibration` would take 256 bytes of RAM for good, a quarter of what the stack has to spare, so a copy saved or erased while the device is on is for the next start, and once a page of the copy is erased no part of it is used until then, whatever is written to its place (`Calibration::retire`, which `storage` calls before the erase).
  `CaliResult`, what the stock self-calibration made, is printed and not used: the zero calibration takes its place.
  Read only.

- `src/fpga.rs`: the registers of the FPGA, over `link::Link`, and the scope on them.

  What can be set is in `Settings`:
  - which channels are on (`F2`), and V/div (`Left` and `Right`), coupling (`F1`), the bandwidth limit of 20 MHz (`F4`, bit 2 of the register of the input stage; `CHAN<n>:BWL`), the attenuation of the probe (`F3`) and vertical position (`Up` and `Down`) of each, for the channel that `Channel` chose.
    The attenuation is 1X, 10X, 100X or 1000X, as in the stock firmware.
    `Input::division_mv` is V/div at the tip, which every voltage shown or sent is made with, and nothing is written to the FPGA for it:
    `Capture::show_as` gives every capture the probes, and the settings of how a spectrum is shown, as they are now and not as they were at its start, also the capture held while stopped.
    `Enter` puts the vertical position back to the middle.
    The offset DAC value is that of the middle plus the span of four divisions times the position, both as the zero calibration found them or nominal (`Fpga::offset`), and the gain correction is about where 0 V is then;
  - the time base, 5 ns/div to 500 s/div (`Up` and `Down` after `Time`);
    from 100 ms/div on, where a capture takes 3 s and more, what there is of it is read and shown four times a second once it was triggered (`Fpga::partial`; the scan of the stock firmware, done from the address of the trigger and the write address, see "Scan and roll" in `docs/fpga.md`);
  - the X-Y mode (`F1` after `Time`, which goes through Y-T, the roll where there is one, X-Y and the spectrum; `Settings::view`, a `View`), which turns both channels on and writes nothing else to the FPGA.
    `to_trace` puts the samples that are on the screen in time, 600 at the most, into the `Picture` as points in place of the columns of the traces, whose memory they share, channel 1 along x.
    Channel 2 is taken at the times of the samples of channel 1, between two of its own: `Settings::half_clocks`.
    `scope.rs` joins them with lines, a count a pixel both ways, in the colour of the channel the keys act on, with 0 V of channel 1 marked at the top and no marks of the trigger;
    turning a channel off ends it;
  - the spectrum (`F1` after `Time` after X-Y, `View::Fft`, `TIM:MODE FFT`) of the one channel that is on:
    it keeps the channel the keys act on (`ui::keys_channel()`), or the other if that one is off, turns the other off, and turning that on again ends it;
    the persistence and the marks of 0 V and the trigger are not drawn.
    `to_spectrum` takes 1024 samples about the trigger with the gain correction, without the limits of the screen, and has `fft::spectrum` work in the 3072 bytes of the samples that the other channel leaves free (`Memory::spectrum_parts` lends them), so that the samples stay as they are and a stopped capture is shown again in Y-T;
    a capture of both channels, held while stopped, has no spectrum.
    It puts the spectrum into the trace of the channel in the `Picture`, as `to_trace` does with the samples:
    the top of the grid at `Settings::fft_reference` in hundredths of a dBV and `Settings::fft_scale` dB/div (10, 5 or 2; `Settings::fft_grid`, `F4` after `Channel`, `DISP:FFT:REF`, `DISP:FFT:SCAL`), and 1, 2 or 5 Hz/div times a power of ten up to half the sample rate (`fft::division_mhz`), a column the line from where the one before ended through the bins in it;
    or on a logarithmic scale (`Settings::log_frequency`, `F2` after `Time`, `DISP:FFT:FREQ`) from bin 1 to bin 512, half the sample rate:
    2^9 in 300 columns, so that column c is bin 2^(3c/100), a shift and a table of 100 (`fft::Axis` has both scales: the place of a column in bins, its frequency, and the column of a frequency).
    The lines of the decades and of 2 to 9 times them are then where those frequencies are, not on the divisions (`fft::LogGrid`, made by `log2` with the marks of `scope.rs`), and `scope.rs` draws them in place of the vertical lines of the divisions, with the frequency of each decade at the top.
    The window is `Settings::fft_window` (`F3` after `Time`, `DISP:FFT:WIND`).
    The average of the spectra is `Settings::fft_average` (`F4` after `Time`, in place of the sample rate, `DISP:FFT:AVER`), or max hold with `fft::MAX_HOLD`:
    `SpectrumAverage`, 2 KB in the memory of the task, has `fft::Average` of the levels and the settings it is of, and starts again when those change, less the view, the position, the trigger, the frequency scale, the top of the grid, dB/div and the probes, and when the scope runs without the spectrum on the screen;
    `to_trace` tells it whether a capture is new and complete (`Shown::New`, added), the one held shown again (`Shown::Again`, the average as it is) or a part of a scan (`Shown::Partial`).
    From 100 ms/div on, the first part of a scan that has the 1024 samples about the trigger is shown and added as the complete capture would be, 512 samples after the trigger and not when the capture is complete;
    the parts before and after it leave the screen as it is, so that it is not blank at the start of each scan, and the complete capture is not added again (`SpectrumAverage::counted`, the acquisition told by `Fpga::began`).
    A part without those samples that is shown again, for another dB/div or frequency scale, gives the spectrum of the acquisition before, which is in the average (`SpectrumAverage::again`).
    With the spectrum `Up` and `Down` after `Channel` move it, by a fifth of a division and by 1 dB at least, and `Enter` puts the top of the grid at the level of a sine of four divisions of the channel in dBV rounded up to 10 dB (`fft::top_dbv`), as `Auto` does too (`Settings::move_spectrum`; `fpga::task` makes `Command::MoveSpectrum` of `Vertical` and `VerticalMiddle` then):
    the position of the channel stays, since its offset would take the signal out of the range of the ADC, and V/div does not move the spectrum.
    `F2` after `Channel` is `Command::FftSource`, which turns the other channel on and the one of the spectrum off, and `F4` dB/div (`function_keys` has another set of labels for `Channel` with the spectrum, without the channel on or off and the bandwidth limit).
    The scale, the window, the averaging, the top of the grid and dB/div are only of how a capture is shown:
    a change of any of them copies them into the capture that is held, which is shown anew, also while stopped.
    The peak, between the bins, goes into `Capture::peak`, and the view of the capture in `fpga::shown()` is `View::Fft` only if its spectrum is on the screen, whatever view it was taken in.
    The console line of once a second has how long the spectrum took, and its FFT;
  - the roll mode (`F1` after `Time`, bit 1 of register `17`, from 100 ms/div on) shows the newest samples at the right four times a second, read from the ring before the write address (`Fpga::rolling`), without a trigger;
  - a capture goes to the screen every 33 ms at the most (`SCREEN_PERIOD`), and one that is complete sooner is not read:
    the acquisition is started anew if another fits in before the screen is due, and the capture waits in the FPGA if not (`skipped` in the line on the console);
    a capture is not taken for complete before the time its samples need, and the start is written again if the status says so 20 ms after it, as is, once, every start that came after other writes, which is not always heard;
    nor is a start with nothing written before it, about once in two hundred, so `Fpga::start` reads the status after the write and writes again while it still says complete (`starts unheard` on the console), without which the capture of before was read and sent once more as a new one;
  - below 1 us/div one channel that is on alone is sampled by both halves of the ADC in turn (register `0e`, and `pre` and `bak` halved);
    the even and the odd samples get a correction each, those of the zero calibration if it measured the channel, and none if not (`Fpga::interleave`);
    below 200 ns/div, where the samples are fewer than the columns of the screen, the trace is the straight lines between them;
  - `Settings::rate_limit` (`RateLimit`: `Max sample rate` in the settings list, `ACQ:SRAT:LIM`, `ACQ:SRAT:MAX`) chooses the clock of the fast time bases, and the columns are made of the samples by their real period.
    `Grade100`, the default since 125 MS/s is beyond the rating of every AD9288, has the time bases below 500 ns/div take the clock of 500 ns/div (`Settings::clock`, the two dividers):
    200 MS/s with one channel and 100 MS/s with two.
    `Grade80`, for an AD9288-80, gives every time base of 1 us/div and faster the clock of 500 MHz / 7: 71.4 MS/s for each half, 142.9 MS/s with one channel.
    `Grade40`, for an AD9288-40, gives every time base of 2 us/div and faster the clock of 500 MHz / 13: 38.5 MS/s for each half, 76.9 MS/s with one channel.
    The limit is there because at 125 MS/s a half of the ADC leaves codes out ("At 125 MS/s a half of the ADC leaves codes out" in `docs/quirks.md`);
  - `Settings::interleave` (`Interleaved sampling` in the settings list, `ACQ:INT`; on unless it is changed) is what `Settings::interleaved` asks besides one channel and a time base below 1 us/div:
    off, the one channel is sampled by one half of the ADC, at the rate of two channels, and its samples get no correction of the halves;
    for a spectrum without the image that the gains of the halves make ("7.
    The interleaved samples do not match" in `docs/quirks.md`).
    The zero calibration starts from `Settings::START`, so it measures the halves with it on;
  - and the trigger, after `Trig`: its channel (`F1`; the other one if that is off), slope (`F2`), sweep (`F3`: auto, normal, single) and level (`Up` and `Down`; `Enter` puts it half way up the signal).

  The level is kept in counts of the screen;
  a new position or V/div of its channel moves it so that it keeps its voltage, as on other scopes, up to four divisions from the middle (`Settings::set_position`, `Settings::set_scale`, which the keys and `CHAN<n>:OFFS` and `CHAN<n>:SCAL` go through), and it is written to the FPGA with the gain correction undone, which the stock firmware does not do.

  `F4` sets bit 2 of register `02`, which makes the FPGA capture without a trigger (seen on a device; a guess that it is the stock `Force`);
  `TFOR` of the remote control sets it for one capture (`Remote::Force`).
  A single sweep is a normal one that the firmware stops after its capture.

  `Left` and `Right` after `Time` move the trigger on the screen, up to nine divisions from the middle, and `Enter` puts it back:
  the screen is a part of the capture, which has the trigger in its middle (`pre` and `bak` stay 1536), so nothing is written to the FPGA and a capture that is held while stopped can be moved too.
  From 100 ms/div on it is otherwise: `pre` is what is left of the trigger on the screen and a little more (`Settings::pre`), so that the wait before the scan shows something is short, `bak` is the rest of the 3072, and a move of the trigger writes both and starts anew;
  a capture whose end is not `bak` after its trigger is dropped and both are written again (`Fpga::wrong_post`), since such a write was seen not to be heard.
  The parts of such a capture and the complete one are taken to end a pair of bytes less than `bak` after the trigger (`Fpga::end_from`), as the FPGA ends some there and some a pair later.

  The generator is not in `Settings` but in `Fpga::generator`, and gets what was saved of it at start.
  On a model without one the output has the test signal, a square wave from 0 V to 2 V, of which only the frequency and the duty cycle are set (`Generator::limit`);
  the settings list steps its frequency through 1 Hz, 1 kHz, 100 kHz and 1 MHz (`Command::TestSignal`), the others than 1 kHz for checking the time bases.

  Once a second it prints the period of the signal in samples and in ns, which with the test signal tells whether the sample rate is right, and with it where the first edge of the capture is and, with the interleaved sampling, how the even and the odd samples differ.

  The zero calibration (`Fpga::calibrate_zero`; `Zero calibration` in the settings list, `CAL:ZERO`) goes through every V/div with each channel alone and with both, whichever are on, with both inputs open, nothing connected to them, and puts the settings back after, and finds what the stock self-calibration found, of which nothing is used (`Fpga::find_offset`):
  the offset DAC value that puts the mean of a capture at the middle, from the nominal one (`OFFSET_MIDDLE`), a span of four divisions at a time while the mean is out of the ADC's range (`ZERO_OUT`), then by the span;
  the span itself, from the means with the trace `SPAN_POSITION` counts above and below the middle;
  then the middle once more.
  Last, the level of the samples with coupling GND (`Fpga::find_gnd`), with both channels on;
  and with each channel alone after its pass alone, since it is higher then (1.5 counts for CH1 on a 2C72) (`Zero::gnd` by channel mode, `Fpga::gnd_level`, which takes the one with both on for a channel not measured alone).
  All of it is in `Fpga::zero` (`storage::Zero`), saved in the flash, and the UFM is not written;
  until it is run the nominal values of `fpga.rs` are used, and the screen says so at start (`Event::Fpga`).
  All or nothing (`Fpga::find_zero` does the steps): any of the following ends the run at once with `Zeroed::Failed` (`CAL:ZERO` error `-340`), and both channels keep all that they had before, nothing saved.
  A capture of a channel with a standard deviation above `ZERO_NOISE` (`Sums::quiet`, 4 counts, which an open input is well within and a probe on it, shorted or with a signal, is not);
  a mean at 10 mV/div that coupling AC moves by more than `ZERO_DC` (`Fpga::voltage`: a voltage at the input, which coupling AC leaves out; the middle is not held against the nominal one);
  a span out of what is saved (`SPAN_FAR`), a shift at a fast clock with no fit (`Fpga::fit_clocks`), a mean left more than `ZERO_LEFT` from the middle, or a level with coupling GND not near `GND_LEVEL`;
  two captures at a fast clock whose means are more than `CLOCK_AGREE` apart (a hum, which looks flat at 200 ns/div);
  halves of the ADC too noisy or further than `INTERLEAVE_FAR`;
  or a capture that did not come.
  It is all or nothing because a signal that is small at the coarse V/div would pass there for 0 V.
  With a channel on alone it also measures, at every V/div, where the two halves of the ADC are with the interleaved sampling at each of the sample rates of `RateLimit` but 250 MS/s:
  what brings the even samples to the middle and what the odd ones, from one capture (`Fpga::measure_interleave`; `CAL:ZERO:INT?`).
  250 MS/s, over every grade of the ADC, whose halves jump from one capture to the next, gets what was found at 200 MS/s (`INTERLEAVE_UNMEASURED`, `INTERLEAVE_LIKE`).
  Their difference is kept by sample rate and their mean by sample rate and V/div (`record::Halves`), since the mean is another at every V/div;
  `Settings::interleaved_rate` tells which rate a capture has, by its clock and not by the limit.
  `CAL:ZERO:OFFS?` and `CAL:ZERO:GND?` tell what was found.
  Of the record of the UFM it uses the gains, by V/div.
  On external power (PC1, `usb::external_power`) the middle is a few offset DAC steps lower than on the battery, the same number at every V/div ("On external power" in `docs/calibration.md`):
  `Zero::power` is the supply that the middles are for, and on the other one `Fpga::power_shift` adds the shift of the channel to them in `bias_at`, `Zero::shift` if it was measured and `POWER_SHIFT` (-23) if not, with the opposite sign on the battery;
  nothing for a record that does not say its supply.
  The task looks at the supply in every pass and writes the offsets again when it changes (`Fpga::external`).
  A run first takes what was found before over to its supply, and after it, if that was found on the other supply, `Fpga::measure_shift` measures the shift of each channel from the differences of the middles, weighted by the inverse square of the span;
  if the supply changed while it ran, it failed.
  `CAL:ZERO:POW?` tells the supplies and the shifts;
  the row `Zero calibration` says after a run `Done`, or `Done on USB power` for external power, or `Failed`, and from the start that of the record that is saved (`Event::Fpga`).
  At the fast clocks of the FPGA, from 5 us/div down (`FAST_CLOCKS`: 125, 100, 71.4 and 38.5 MHz), 0 V is lower than at the 10 MHz where the middle is found, by a number of offset DAC steps and a number of counts ("At the fast clocks" in `docs/calibration.md`):
  at every V/div, after `find_offset`, `Fpga::measure_clocks` takes the means at each of them, at 200 ns/div with each limit and without the interleaved sampling, and after the last V/div `Fpga::fit_clocks` fits the two numbers by channel mode, channel and clock (`record::Shift::fit`, `Zero::clock`).
  `Fpga::bias` adds them to the middle for the clock that is set (`Settings::fast_clock`, `Fpga::clock_shift`), not with the interleaved sampling, whose halves have it in them;
  `set_timebase` writes the offsets again.
  `find_gnd` also measures, with `measure_clocks`, what the samples with coupling GND are higher at each fast clock (`Zero::gnd_clock`) and, with a channel alone, with the interleaved sampling at each rate of the halves (`Zero::gnd_interleave`), which `gnd_level` adds, the latter with the mean of the correction of the halves.
  Nothing of it is used during the run.
  `CAL:ZERO:CLOC?` tells what is added.

  It sets the registers as the stock run does, relay pulses included, puts a capture into the `Picture` (`fpga::picture()`) for the UI every 33 ms at the most (`SCREEN_PERIOD`), both channels, with the gain correction, and starts the next with register `17` alone.
  A capture carries the settings its acquisition was started with.

  The auto set (`Fpga::auto_set`; the `Auto` key, `AUT`) finds V/div and the position of every channel that is on from captures of 61.7 ms at 49.77 kS/s, a rate of which no round frequency is a multiple (`AUTO_LEVELS_CLOCK`), from 10 V/div down until the signal takes six divisions at the most, or three with both channels on, channel 1 above channel 2;
  then the period at time bases from the fastest on, so that a signal faster than the sample rate is not taken for a slow one, and sets the fastest time base that shows three periods, the trigger half way up the signal, auto sweep, and runs.
  A channel without a signal stays as it was, and with no signal at all so does everything.
  The status bar says `Search` meanwhile.
  It does not use register `0c` as the stock firmware does.

  `Run/Stop` stops and starts it, with the two LEDs; a setting changed while stopped is written at the next run.

  Every write is sent twice (`Fpga::write`), since one in 214 is not heard, but for the start, register `17`, which `Fpga::write_start` sends once.
  Every read goes through `Fpga::receive`, which counts answers that are all `0xff`;
  registers are read again, samples that are all `0xff` up to four times, the end address is checked, captures of one channel with zero in every second byte and not in the others are dropped (`docs/quirks.md`);
  zero in every byte is a signal below the ADC's range and is kept.
  With both channels on the whole memory of 6144 bytes is read, channel 1 at the even addresses.
  PB4 is not driven by this module: `link::Link` holds the `ufm::Port` that `board.rs` made, so that the pin stays an output, high.

- `src/timebase.rs`: the 34 time bases of the stock firmware by index: name, the two clock dividers, sample period and rate.
  How many samples there are to a column of the screen is here too, as a fraction.
  Those up to `SLOWEST` can be set so far.

- `src/measure.rs`: what is measured of the samples of a channel, without floats:
  minimum, maximum, mean, RMS, and from the edges through the middle of the signal, with a hysteresis, the period, the duty cycle and the rise and fall times (10 % to 90 % of minimum to maximum).
  `fpga` runs it over every capture as the FPGA gave it, for the screen, and `scpi` over the points it sends.
  Its tests run on the computer: `rustc --edition 2024 --test src/measure.rs -o /tmp/measure && /tmp/measure`.

- `src/fft.rs`: the spectrum of 1024 samples: a real FFT as a complex one of 512 points, radix 2, in place, with a block exponent.
  Its values have 24 bits, 3 bytes each, so that the 3072 bytes the other channel leaves free hold them;
  with 16 the FFT's own rounding was as loud as the noise of the 8-bit ADC.
  Before it the mean is taken off and a window applied (`Window`: rectangular, Hann, or the flat top of MATLAB's `flattopwin` made from the same table of cosines).
  The level of each bin is 20 log10 of the amplitude in counts, in hundredths of a dB, by an integer `log2`, corrected by the sum of the weights so that a sine has the same level with every window.
  Also the scales of the screen in dBV and Hz/div (`Axis`, columns to bins and to frequencies) and the peak from three bins, no more than half a bin from the highest:
  with the Hann window placed by their amplitudes (`2 (c - a) / (a + 2 b + c)`, exact for a sine), with the other windows by a parabola through their levels;
  the level is the top of the parabola, or the parabola at the place if its top is more than half a bin away, and with the flat top that of the highest bin.
  `Average` keeps the mean of the levels of the spectra, the first `n` alike and then each new one with a weight of `1/n`, in `i32` of 1/256 of a hundredth of a dB, so that no step is lost to the rounding;
  or, with `hold`, the highest level of each bin (max hold) in the same values.
  No floats.
  Its tests run on the computer and compare it with a DFT in f64: `rustc --edition 2024 --test src/fft.rs -o /tmp/fft && /tmp/fft`.

- `src/reduce.rs`: fewer points of a capture for `WAV:POIN` and `WAV:ENV?`, by the rules of OpenOSC:
  buckets of the same size, and of each its first sample, its least and greatest, or these and the mean.
  Its tests run on the computer: `rustc --edition 2024 --test src/reduce.rs -o /tmp/reduce && /tmp/reduce`.

## Multimeter and generator

- `src/dmm.rs`: the multimeter, a CS7721 that measures by itself, see `docs/dmm.md`.
  Its pins are in `src/cs7721.rs`: the two shift registers, the serial output, whose interrupt hands the bytes to `dmm::received`, and the wave.

  The task, in the main executor, takes `Command`s: `On` enters the multimeter (stops the scope with `fpga::Command::Suspend`, which has the scope run again when it is left; the wave of TIM1 channel 3N on PB15, set up here with the PAC on the timer `lcd` runs for the backlight; the pulse of bit 7 of register A) and `Function` sets one of the eleven functions:
  `Function::steps` is the writes to the two shift registers (PE0 data, PC4 clock, PE6 and PB0 latches) and the waits of the stock firmware, function by function, and nothing else is written to register B, whose outputs switch the input path and are not known.

  The interrupt of USART2 (PA3, 2400 baud, its own few lines) puts the bytes into frames of 14 by their high nibbles;
  `Reading::parse` makes digits, decimal point, prefix, unit and flags of the segments, without floats.
  A frame that differs from the last is printed as `[dmm ..]`; `status()` has the last frame and reading for `scpi`.
  No frame for 2 s starts the chip anew, three times at the most.

  A current is multiplied by the factor of its range from the calibration (`calibration::current_factors`, in 1/1024, which `fpga::task` hands over with `set_factors`), as the stock firmware does.

  `Hold` keeps what `status()` has (the LEDs of `Run/Stop` are with `fpga::task`: `fpga::Command::Hold`), `Relative` takes the reading that is here off those that come, with the decimal point and prefix of each, and the least, the most and the mean reading are kept (`Statistics`, a sum in whole numbers of the least step of the function);
  all three are the processor's doing, not the chip's keys, and a new function ends them.
  `Status::processed` tells that the reading is another number than the digits of the frame.
  The mode and the function are saved with the settings and set again at start.
  `Status::frames` counts every frame, for `READ?`, and `Status::sequence` only those that became the reading, so it stands during a hold.
  It sends `ui::Event::Meter` when `status()` is another, and `ui` shows it (`src/ui/meter.rs`).

- `src/awg.rs`: the signal generator of the D models without the hardware:
  what can be set (`Generator`: wave type, frequency, amplitude, offset, duty cycle, symmetry, the parts of the trapezoid; mV, Hz and percent, no floats), the limits and the steps of the stock firmware;
  the 512 samples of a period (`Generator::sample`);
  and the values of the three registers, with the factors of the calibration.
  For an arbitrary wave the samples are `table_sample` of the codes of a table of 2 to 1024, each held for 512 / points samples as OpenOSC plays them, and `slot_sample` of the four shapes of `Arb 1` to `Arb 4`, by formula:
  the sine of `SINE` and a decay in fixed point.
  See "The generator" in `docs/fpga.md`.
  Its tests run on the computer: `rustc --edition 2024 --test src/awg.rs -o /tmp/awg && /tmp/awg`.
  `fpga::task` asks the FPGA at start whether there is a generator (bit 6 of the status, as the stock firmware does).
  Without one the output has the test signal: the same `Generator`, kept a square wave of 1 V and 1 V with the output on (`Generator::limit`), of which the frequency and the duty cycle can be set, since that is all the output of such a model follows (seen on a device).
  `Command::TestSignal`, in the settings list, goes through four frequencies of it.
  With one, `Fpga::change_generator` writes what a change makes other, in the order of the stock firmware;
  `fpga::GeneratorSet`, from the keys as `Command::Generator` and from `scpi` as `Remote::Generator`, is what can be asked, and `fpga::generator()` tells what there is, after `ui::Event::Generator`.
  A change of the generator while the scope runs, or a new table of the arbitrary wave that plays, starts a new acquisition (`ask_generator`), as a change of a scope setting does.
  Otherwise the acquisition under way, begun with the old signal, would give the capture that `WAV:SNAP` waits for.
  The screen of the generator (`GeneratorSet::Mode`) has the scope stand still as the multimeter does (`Standby` in `fpga.rs`), with the LEDs of `Run/Stop` for the output;
  the output stays as it is when the scope is on the screen again.
  `SYST:AWG:FORC ON` takes a model without a generator for one with, until it is turned off:
  the way to try the screen and the writes on a C model, whose output is a square wave whatever is set.
- `src/arbitrary.rs`: the tables of the arbitrary waves.
  `Wave::Arbitrary` is the one loaded with `SOUR:ARB:DATA`, in RAM (`TABLE`, 1024 codes, 2 KB) until the device is off;
  `Wave::Stock1` to `Stock4` are the four slots: each plays the table saved in it, in its page of the flash by `storage` (`save`, `erase`; `load` makes it the loaded one; `SOUR:ARB:SAVE`, `CLE`, `LOAD`; `slot_code` reads it for `SOUR:ARB:DATA? <slot>` without loading it, and `shape_code` gives the shape of a slot without a table as 512 codes, each made by `awg::sample_code` as it is sent);
  or else the shape that the slots of the stock firmware held from the factory, made by `awg::slot_sample` ("Arbitrary waveforms" in `docs/fpga.md`);
  they are always there.
  How many codes each slot holds is read once, with the CRC, and kept (`slot_points`); a sample reads its code from the flash.
  A change of a slot changes `revision`, and `GeneratorSet::Table` with the wave of the slot writes it to the FPGA again if it plays.
  `there` says whether one can be put out: `GeneratorSet::Wave` refuses one that is not (`-221`), `F2` passes over it, and a saved `Arbitrary` is a square wave after the device was off.
  `sample` gives the samples of any wave, for `Fpga::write_table` and the picture of the screen, which is drawn again when `revision` changes.
  The table comes in a byte at a time (`Loader`): `scpi::task` reads the definite-length block of `SOUR:ARB:DATA` out of the line (`Input`) into it, and the line, executed when its LF comes, has `GeneratorSet::Table` write it to the FPGA if it is the wave.
  A block that is refused empties the table (`clear`).
  A saved wave that is not there at the start is a square wave at no more than its highest frequency.

## Storage

- `src/storage.rs`: what is kept in the processor's flash, see "This firmware" in `docs/storage.md`:
  the settings, which `power`'s `off_task` (after the power key or `Auto power off`) and the empty battery save before `power::off`, and what the zero calibration found, saved after it and dropped by `CAL:ZERO:CLE`.
  The settings are those of `fpga::Settings`, the backlight, the sound, the set of measurements, the channel the keys act on, the cursors, the persistence, whether the multimeter is on and its function, the limit of the sample rate, the settings of the spectrum, `Open gateware`, the backlight timer, the auto power off, and the generator:
  what it is set to and whether its screen is on.
  What the zero calibration found is the offsets, the level with coupling GND, the corrections of the interleaved samples, the supply it ran on, the shift of the offsets on external power, and the shifts at the fast clocks of the FPGA.
  Each has a pair of pages and is a record with a version, a length and a CRC, added after the last one;
  a page is erased only when the newer one is full, and never the page of the record that is read (`record::place`), and a record that is the same as the last is not written.
  `init` reads both at start, before the tasks, and keeps the settings for `storage::settings()`;
  `storage::zero()` reads the zero calibration from the flash again when `fpga::task` asks for it at start (`Fpga::load_zero`, in a stack frame of its own), so that no copy of it stays in RAM;
  a value that cannot be set is replaced by its default (`Saved::START`).
  A page that is neither blank nor of this firmware is not written, nor is the other page of its pair, unless a save cut short left it so (`Page::Damaged`, `record::pages`: the other page is in use, or only its first word is written);
  such a page is erased when a record goes there.
  It also writes the table of a slot to a page of its own (`save_table`, `clear_table`, in the form of `record::table_words`), erased first and read back.
  It keeps the copy of the calibration of the factory in a pair of pages, as a record (`factory`, `save_factory`, `clear_factory`);
  `import_factory` and `stock_factory` are for what an older stock firmware left, see `src/calibration.rs` above and "This firmware" in `docs/storage.md`.
  The flash itself is in `src/flash.rs`, a few lines of driver that know the last fourteen pages of the flash, two for the copy of the calibration of the factory, one for each of the four slots, four for the settings and four for the zero calibration, of which `storage` uses the first two of each;
  `flash::stock` reads, and only reads, the two places of the stock firmware, and only while `flash::image_end`, from the symbols of the linker, is not past them (`flash::covered`);
  with interrupts off for a word or a page erase, and every word read back.
  `flash::present` reads the size of the flash at `0x1ffff7e0` first: below 512 KB nothing is read or written, and `SYST:STOR?` answers `absent`.
  A new setting goes at the end of `record::Settings` and gets its default in `Saved::START`;
  nothing there is removed, moved or given another meaning, and `SETTINGS_VERSION` stays, so that every build reads the record of every other.

- `src/record.rs`: the form of what `storage` saves, without the flash:
  how the records are in a page (`look`, `words`), and in a pair of pages (`Pair`, which `storage` has for the flash and the tests for RAM);
  `Pair` tells which page is the newer (`order`), the record that counts (`newest`), and where the next one goes and its writing (`place` and `add`);
  the lists of the bytes of the settings and of the zero calibration (`Settings` and `Zero`, by the macro `layout`), with the rules for adding to them;
  what the two halves of the ADC get added (`Halves`), and what the middle gets at a fast clock of the FPGA, with its fit (`Shift`);
  and the page of a table of a slot (`table_words`, `table_points`, `table_code`: the codes packed to 12 bits, with their number and a CRC).
  The record of the zero calibration is of version 4, 253 bytes; one of another version is not read, and the scope is not calibrated then.
  Its tests run on the computer: `rustc --edition 2024 --test src/record.rs -o /tmp/record && /tmp/record`.

## The rest

- `src/buzzer.rs`: `beep()`, 40 ms of 3.03 kHz on TIM8 channel 2 (PC7), unless the setting `Sound` is off.
  The key scan calls it when a key goes down; the stock firmware beeps on release.

- `src/mcu.rs`: tells the four makes of processor apart the way the stock firmware does (`j_id`).
  Clones behave differently in places, see `docs/clones.md`.

- `src/stack.rs`: fills the unused stack with a pattern at start and counts what is left of it, for `SYST:STAC?`: what something new may take of the RAM.

- `src/time.rs`: `now()` and `after()`, embassy's `Instant::now` and `Timer::after` called from one place, not inlined into each caller:
  the read of the time driver is about 100 bytes, and there are about 90 calls.
  The firmware uses these; the drivers of `sim/` use embassy's.

- Timer use is constrained by the board: TIM1 (backlight, multimeter wave), TIM4 and TIM8 (buzzer) are taken, so embassy's time driver is on TIM2.

## The virtual device

Built for the computer (`cargo sim`, an alias in `.cargo/config.toml` for the profile `sim` and the target of the computer) the firmware is a program:
one crate, two targets.
What knows the hardware is in modules of its own, and `src/main.rs` takes the one of the same name in `src/sim/` for each of them, by `target_os`:
`adc`, `buzzer`, `console`, `cs7721`, `flash`, `lcd`, `leds`, `link`, `matrix`, `power`, `stack`, `ufm`, `usb`.
They have the same functions, so there are no traits.
`board.rs` and `usb_driver.rs` are of the scope alone, and the dependencies of each target are in its own section of `Cargo.toml`:
nothing of `src/sim/` or of its crates is in the image of the firmware, and none of the code that can reach PB4, the flash or PE1 is in the program.

- `src/sim/mod.rs`: the options, the signals at the inputs, and the start of the tasks as in `board.rs`.
  All of them are in one executor; on the scope USB, the keys and the power key run above it.
  So a race between these is not seen here, nor a stack that is too small.
- `src/sim/fpga.rs`: the FPGA, below the SPI frames of `src/link.rs`:
  the registers, the status, the start, the sample memory, the trigger, the roll, the two halves of the ADC, the wave table of the generator.
  It has no thread: what happened since is worked out when a frame comes.
  It is our reading of `docs/fpga.md` and `docs/quirks.md`, with the guesses there: that the firmware works with it does not tell that it works with a scope.
  Every frame is heard, unlike on a scope.
  Keep it in step with these documents.
- `src/sim/gateware.rs`: the configuration port that `src/gateware.rs` loads the open gateware through.
- `src/sim/signal.rs`: a signal at an input (`Signal`, as `--ch1` takes it) and the input itself:
  coupling, gain, position, bandwidth, noise, the shift of 0 V on the battery (`ufm::POWER_SHIFT`, the offsets of `ufm` being those on external power), and that at the fast clocks of the FPGA (`ufm::fast_clock`, `ufm::fast_clock_gnd`).
  `pdm.bin` is 0.48 s of a sound as PDM, from the virtual device of rusty6022.
- `src/sim/window.rs`: the window, on eframe with OpenGL, behind the feature `window`, which is on by default:
  the frame buffer of `src/sim/lcd.rs`, the keys (`matrix::set`), the LEDs of `Run/Stop`, the signals at the inputs, and the supply (`USB power`, `usb::set_external_power`).
  It has the main thread and the firmware another one; with `--headless` the firmware has the main one.
  Closing it is a press of the power key, so the settings are saved, and the signals at the inputs.
- `src/sim/usb.rs`: the serial port as TCP, and whether there is external power: at start unless `--battery`, then as the window sets it.
  A connection is a program that has the port open, one at a time.
  The end of the connection does not wait for the input before it, which `scpi` may not take while it waits for a capture;
  what is left of that input is dropped when the next program connects.
  `src/sim/websocket.rs` is the same port for a web page, which cannot open a TCP port:
  a connection that begins with a request of HTTP is a WebSocket, or is refused if the request is another one, so that no web page gets commands in as the body of a `POST`.
  It has no dependencies, and takes only pages of the origins it knows.
- `src/sim/flash.rs`: the fourteen pages, in memory, and in a file if there is one;
  with `--stock-flash` also the `CaliParam` of `ufm::whole` where an older stock firmware kept it, which `ufm::record` then has no flag for.
  A file of the twelve pages of the builds before the copy of the calibration of the factory, or of the eight of the builds before the slots, gets blank pages before them;
  one of the four pages of the builds before that is read as blank, as the scope does not read them either;
  one that cannot be read or has another size is not written to.
  `src/sim/files.rs`: where the files are when the options do not tell (one folder for each model; none with `--headless`, so that a test starts from the defaults), and the one of the signals at the inputs.
  `src/sim/ufm.rs`: a made-up calibration, with factors other than 1 so that one left out is seen, and the offsets of the inputs of a 2C72 (`ufm::offset`, `GND`, `GND_ALONE`, `INTERLEAVE`, and `POWER_SHIFT`, which is not the firmware's default), which `signal.rs` models and its `CaliResult` has:
  the zero calibration has to find them, as on a device.
  `src/sim/cs7721.rs`: a fixed reading for each function of the multimeter.

Tests: `cargo test --target host-tuple` runs those of `src/sim/` and those of the modules without hardware.

The job `programs` of the CI builds it for Linux, Windows and macOS, next to the flasher, and calls it `hantek2xx2-sim` in the artifacts.
It is built there without debug information, and runs its tests and `tools/test-sim.py` on every system.
`tools/test-sim.py` runs each test in a process of its own, with virtual devices started with `--listen 127.0.0.1:0` and `--no-waits` (`fpga::model_wait`):
`calibrate` first, whose flash the others start with, then the others in parallel.
Both builds for macOS come from the one ARM64 runner: the one for Intel is cross-compiled and tested through Rosetta 2, when the runner has it.
`src/sim/macos/Info.plist` is of `Hantek Virtual Scope.app`, which the CI puts together.

## The flasher

`flasher/` is a Cargo workspace of its own, built for the computer (`flasher/.cargo/config.toml` sets `build.target = "host-tuple"` over the `thumbv7m` of the top).
It writes through Hantek's bootloader; see "The bootloader as a USB device" in `docs/bootloader.md`.

- `flasher/dfu`: the library.
  Its `build.rs` takes in the same `version.rs` as the firmware, so `VERSION`, which the title of the window and `--version` show, is that of the firmware of the same commit.
  `layout.rs` reads the layout of the flash from the name of alternate setting 0 and has the limits:
  `Layout::writable` refuses anything below `0x08005000`, whatever the bootloader says.
  `file.rs` reads a `.dfu` file (CRC, IDs, alternate setting 0) or a plain image, and `Image::check` holds the rules of `tools/mkdfu.py` and more:
  everything in `0x08005000..0x08079000`, on page boundaries, no two pieces on one page, a first word the bootloader starts.
  `device.rs` is DfuSe on nusb; `Dfu::erase` and `Dfu::write` are the only places that send an erase or a write, and ask `Layout::writable` first.
  It keeps the bootloader's address pointer, which an erase sets too, and writes the blocks of a page after its erase without a set address (`block_number`; the bootloader's step of 1024 bytes, so another transfer size is refused).
  `lib.rs` has the operations on the trait `Flash`, which the tests implement with a model of the flash: `backup` (two reads, compared);
  `write_image`, `restore` (all but the bootloader) and `erase_settings` (the eight pages of this firmware's settings and zero calibration at `0x0807c000`, after a write when asked for: `--erase-settings`, or the box in the window's question) through `update`, which reads first and writes only the pages that differ, erases a page only if it is not blank, and reads back what it wrote;
  `start_firmware` (leaves DFU mode only if the first word at `0x08005000` is a stack pointer).
  Each read, write and check reports the time it took (`Event::Took`); `Times` adds them up, and both programs print the total after a backup, write or restore.
  Its tests run with `cargo test`.
- `flasher/cli`: `hantek-flash`, the command line.
- `flasher/gui`: `hantek-flash-gui`, the window on eframe and wgpu.
  On Windows it takes the adapter by rank, Direct3D 12 first (`windows_adapter`, as in rusty6022), and a software adapter when wgpu fails.
  The device is looked for once a second in a thread; the work runs in another and tells the window through a channel.
  The question before a write names the device it was asked for and keeps it (`Asking`):
  with that one gone, the write is refused, also when another device is in DFU mode.
  The window is not closed while a write runs.
  `config.rs` keeps whether a backup was saved and whether the user chose to write without one, in a file of its own in the system's folder for settings, saved at each change:
  until a backup is saved, the window shows a reminder, and the question before a write warns and offers `Write without a backup` until that is chosen once.
  `gui/macos/Info.plist` is that of `Hantek Flasher.app`, which CI makes for macOS.
- `tools/flash.sh`, the runner of `cargo run --release`, makes the plain image and runs `hantek-flash flash` from `flasher/`, or the one `HANTEK_FLASH` names.

## The configuration of the FPGA on the computer

The program that follows and runs a decoded configuration of the FPGA, `xo2`, the decoder `tools/xo2unpack.py` and the trial of a gateware of our own are in a repository of their own, [hantek2xx2-gw](https://github.com/anarsoul/hantek2xx2-gw).
They are how "The pins of the FPGA" and "The clocks of the FPGA" in `docs/fpga.md` were found out.
The model of the FPGA of the virtual device is not made of them: `src/sim/fpga.rs` is written by hand from the documents.
