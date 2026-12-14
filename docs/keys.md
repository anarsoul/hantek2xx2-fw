# Keys

Read from the stock application `2021090901` by disassembly, and by running
it in an emulator with a model of the LCD, the 1 kHz tick and the key
matrix. Nothing here was tried on a device unless it says so.

Marks: **[C]** certain, read from the code or seen in the emulation.
**[G]** guessed. Addresses are of the stock application; those that start
with `0x2000` are its variables.

## The matrix

**[C]** 5 rows by 4 columns, scanned by `0x08037918`. Rows are outputs,
push-pull, idle high, one driven low at a time; columns are inputs with
pull-up (PB5, PB6, PB12, PC6 have mode 8 in the port configuration the
emulation ends with; the bootloader sets them up as `0x48`, input pull-up).
No delay between driving a row and reading the columns.

Code = row * 4 + column + 1. The function returns a code only when exactly
one key is down, otherwise 0: **no two keys at once**.

| | PB6 | PB5 | PC6 | PB12 |
| --- | --- | --- | --- | --- |
| PD13 | 1 F4 | 2 F3 | 3 F2 | 4 F1 |
| PD12 | 5 Menu | 6 AWG | 7 DMM | 8 Scope |
| PC3 | 9 Enter | 10 Up | 11 Left | 12 multi-function |
| PB14 | 13 Auto | 14 Right | 15 Down | 16 Trig |
| PB13 | 17 Run/Stop | 18 Time | 19 Channel | 20 not used |

Seen on a device (2xx2 with a processor of kind 3) with this firmware,
which scans the same way but with open-drain rows and 100 us between
driving a row and reading the columns: each of the 19 keys gives the row
and column of the table, and the names in the table are the ones printed
on the keys, the four arrows, `Enter` and the multi-function key
included. Nothing gave code 20. Several keys held at once are each
reported; whether some combination of three shows a fourth that is not
down was not looked at one by one.

How sure the names were before that:

- **[C]** 4 is F1: the bootloader drives PD13 low and reads PB12
  (`0x08001aa8` in the dump) for its DFU key. 1 to 4 act on the four menu
  cells, 1 on the rightmost.
- **[C]** by what they do in the emulation: 5 opens `Utility`; 6, 7, 8
  switch to the generator, the multimeter, the scope; 13 shows
  `Autosetting...`; 16 opens `Trigger`; 17 toggles run and stop (`STOP` in
  red), holds the multimeter (`Hold`) and switches the generator output; 18
  opens `Timebase`; 19 opens `Channel`, and closes the menu if it is the
  one shown.
- **[C]** 10, 11, 14, 15 are the four arrows, by what they change: in
  `Channel` 10 and 15 move the trace up and down and 14 and 11 make V/div
  coarser and finer; in `Timebase` 10 and 15 make the time base slower and
  faster and 14 and 11 move the horizontal position; in `Trigger` 10 and 14
  raise the level and 11 and 15 lower it. **[G]** which of them is printed
  as up, down, left, right.
- **[C]** 9 and 12 work together, see [menus.md](menus.md). The firmware's own messages call
  12's function "Multifunction key" and say "Pressing Enter to save
  setting". **[G]** that 9 is printed `Enter` and what is printed on 12.
- **[C]** 20 is not handled in any mode. **[G]** there is no key there.

Also seen on that device with this firmware: PC7 is the buzzer, and 40 ms
of 3.03 kHz at half the period on TIM8 channel 2 make the click of a key.
A press of the power key that turns the device off only once the key is
let go leaves it off; standby with the key still down, as the stock
firmware enters it, was seen to work as well, after a hold of 3 s.

## Timing: TIM4, 1 kHz

**[C]** TIM4: prescaler 719, period 99 (`0x0803743e`), interrupt 30 at
`0x0803749e`. Every interrupt:

- counts milliseconds in `0x2000cc4c`; every 1000 sets `0x2000cd09`, the
  one second flag the main loop uses;
- looks at the power key (see Power key below);
- every 20th interrupt (`0x20002008` counts down from 20): stops the beep if
  it is due, scans the matrix, and puts the code into a ring of three at
  `0x2000cc04`. Only when all three are equal does anything happen, so a
  key has to be seen in three scans, 40 to 60 ms:
  - a code other than 0: `0x2000cd0a` = 1 (a key is down), `0x2000cc92` += 1
    (how long, in scans), `0x2000cd0b` = the code;
  - 0 after a key was down: `0x2000cd0a` = 0, `0x2000cc92` = 0, and the beep
    is started if `Sound` is on (`0x2000cd0c`).

## From the scan to the main loop

**[C]** `0x0801fcf8`, called by the main loop in scope and generator mode:

- key released after less than 20 scans (0.4 s): returns the code once, on
  **release**, with `0x2000cd14` = 0 and the step `0x2000203b` = 1;
- key down for more than 20 scans: returns the code on every pass of the
  main loop while it is held, with `0x2000cd14` = 1 and the step = scans /
  10, at most 200. This is both the **long press** and the **auto-repeat**:
  handlers of the arrows use the step (`0x0801fd7e` adds it, `0x0801feec`
  takes it away, both within the minimum and maximum of the value), handlers
  of the other keys return when `0x2000cd14` is set, and key 12 opens its
  menu instead.

**[C]** `0x080352b0`, used in multimeter mode: short presses only.

**[C]** There is no queue: one pending code in `0x2000cd0b`. In remote
control the codes are appended to the USB reply buffer instead
(`0x08033bd6`: `0x2000c8f4[4 + n]`, n in `0x2000cd2b`).

**[C]** The key lost after a USB command: `0x08034184`, the USB dispatcher,
gets a pointer to the main loop's pending key. Every command sets
`0x2000cd27`. At its end, if a key is pending and `0x2000cd27` is set, it
clears **the key** and the flag (`0x08034242` to `0x08034256`). So the first
key after any USB command is dropped, whichever it is.

## Power key, power latch, power off

- **[C]** PA0 is the power key, input with pull-down, high when pressed
  (`0x0801f654`). PE1 is set high there, first thing in `main`: **[G]** the
  latch that keeps the supply on.
- **[C]** In the TIM4 interrupt: the key has to be seen released for 3 ms
  after power-on before it counts (`0x2000ccad`, `0x2000ccae`,
  `0x2000203a`). Then, held for 100 ms: `0x2000cd0d` = 1; held for 3 s: power
  off directly from the interrupt, nothing saved.
- **[C]** The main loop, on `0x2000cd0d`: saves the settings
  (`0x08014788`(3), `0x08014a22`) and powers off. So a **short press turns
  the device off**, with the settings saved.
- **[C]** Power off, `0x0801f6b6`: 20 ms delay, PWR wake-up pin enabled,
  then the STM32 standby mode. PA0 is the wake-up pin, so the key wakes the
  processor, which starts from reset.
- **[C]** `main` first identifies the processor from its debug ROM table
  (`0x080363b8`, `0x08036414`, result in `0x2000cd15`: 0 for an ST part, 1,
  2, 3 for others), and power off and the battery reading depend on it.
  Not looked at further here.

## Beep

**[C]** TIM8 channel 2 on PC7 (`0x08037356`): prescaler 719, period 32, so
3.03 kHz. `0x08037400` starts it (PWM mode 1, compare 16, half the period),
`0x08037432` forces the output inactive. A beep is started on the
**release** of a key, with `0x2000ccab` = 60, and stopped by the scan that
finds it below 21 after taking 20 off: about 40 to 60 ms.

## Two more pins the UI drives

- **[C]** PE5 and PE3 are always written as a pair. Scope running: PE5
  high, PE3 low; stopped: PE5 low, PE3 high. Generator: output on PE5 high,
  off PE3 high. Multimeter: normal PE5 high, `Hold` PE3 high. Both low while
  the backlight is dimmed. **[G]** the two colours of the light in the
  Run/Stop key.
- **[C]** PC15 follows `0x2000cd05` (`0x08034184`); while `0x2000cd05` is set
  the idle counter is held at 0. **[G]** `0x2000cd05` is "external power or
  USB present", PC15 a charge or USB indicator.
