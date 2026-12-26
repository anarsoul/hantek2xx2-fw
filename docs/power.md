# Power, timers, interrupts, housekeeping

Marks: **C** certain, read from the code.
**G** guessed from how the code uses it.
Addresses are of the stock application `2021090901`.
Nothing here was tried on a device unless it says so.

## Found on the way

- **Key code 4 is F1** (C): the bootloader drives row PD13 low, the other rows (PD12, PC3, PB14, PB13) high, and reads column PB12 (`0x08001a30`..`0x08001ab4`).
  Row PD13, column PB12 is code 4 of the application's scan.
- **PE5 and PE3 are a two colour status LED**, not supplies (C that they are indicators, G which colour):
  PE5 on and PE3 off when the scope runs (`0x08013454`), the reverse when it is stopped (`0x0801329e`);
  the same pair for generator output on/off (`0x0801c5dc`/`0x0801c604`);
  both off while the backlight is dimmed (`0x08013856`);
  the bootloader blinks them in turn, 1 s each, in DFU mode (`0x08002596`..`0x080025c2`).
  Set = lit.
- **The MCU is never without power; "off" is STM32 STANDBY** (C, see Power below).
- **`0x2000cd15` is the make of the MCU**, from the ROM table, and the firmware behaves differently by it in flash writes, standby and the battery reading.
  [clones.md](clones.md) has all of it.
- **Calibration has copies in MCU flash** (C): after the read of the FPGA's UFM (`0x080157e8`), main loads what the UFM did not give from MCU flash:
  `CaliResult` (0x1f8 bytes, RAM `0x2000b8e0`) from `0x0806f000` if `[0x2000ccdc] != 1` (`0x0801766a`);
  `CaliParam` (0xec bytes, RAM `0x2000c5e4`) from `0x08059800` if `[0x2000ccdb] != 1` (`0x08014a60`);
  `CaliParam1` (0x10 bytes, RAM `0x2000cb9c`) from `0x0805c000` if `[0x2000ccdd] != 1` (`0x08014ac4`).
  In this dump `0x08059800` and `0x0805c000` are blank and `0x0806f000` holds data.
  So the unit data at `0x0806f000` is `CaliResult`.
  [calibration.md](calibration.md) has the layout and the meaning.

## Power (C unless marked)

- PA0 = power key, active high, input with pull-down.
  It is the WKUP pin.
- "Off" is STANDBY: `0x0801f6b6` = (FSMC clock off on MCU kinds 1 and 2), PWR clock on, 20 ms, clear WUF, EWUP on, PDDS + CWUF + SLEEPDEEP, `wfi`.
  The key wakes the MCU, which starts from reset, bootloader first.
- PE1 = output, set first thing in main (`0x0801f654`, after EWUP is cleared).
  The bootloader never sets it and its DFU mode leaves the screen dark, so (G) PE1 switches the supply of everything but the MCU.
  Standby lets it go.
- Key hold: the 1 ms interrupt counts PA0 high; after 3001 ms it calls power off directly from the interrupt (`0x0803755a`).
  A press after a release that lasted 3 samples sets flags for the main loop (`0x2000xxxx` at `0x080374e8`).
- Power off is also called from the HardFault and MemManage handlers (`0x0803e55e`, `0x0803e566`), after low battery (below), by the auto power off, and from the system information screen.
- Before a wanted power off the main loop saves the settings (`0x08014788(3)`) and the `0x0805d000` record (`0x08014a22`).
- Auto power off (`0x080138ca`): setting index at `settings + 0x14`, table at RAM `0x20000228` of 64-bit seconds: 300, 600, 1200, 1800; index 4 = never.
- Backlight dimming (`0x08013830`, time table next to it, 30 s and 60 s entries): backlight to 30, both LEDs off; any key restores.

Seen on a device of kind 3 with this firmware:

- Standby by the sequence above turns the device off with the power key still held, and the key turns it on again.
  After that `PWR_CSR` reads `0x000b` (WUF, SBF and bit 3, which ST does not define) and no reset flag is set in `RCC_CSR`.
- With `DBG_STANDBY` set in `DBGMCU_CR` the same sequence restarted the device at once instead.
  The stock firmware never writes that register.
  It was the only thing changed together with masking and clearing every interrupt in the NVIC before `wfi`, so which of the two did it was not told apart.
- The LSI is off at the start of the application, after a wake-up from standby too (`RCC_CSR` reads 0 once the reset flags were cleared), as long as the application does not turn it on. embassy does unless told not to.

Seen on a 2C72 of kind 3 with this firmware, turned off, with a serial adapter whose RX is on PA9 and which is not plugged into a computer:

- PA9 has 3 V with nothing but a voltmeter on it, and about 2 V with the adapter, whose LED glows dimly.
  With the device on the LED is bright.
- So the adapter takes its supply from PA9 through its RX input: from the output of USART1 while the device is on, and from something much weaker in standby.
  **[G]** That is a pull-up, on the board or in the processor, and the output itself is let go in standby as it should be.
  The firmware sets no pull-up on PA9.
  Neither the resistance nor the current was measured.
- Do not leave an adapter without its own supply on PA9: it takes current from the battery, also while the device is off.
  A resistor of 1 kOhm in the wire to RX limits the current while the device is on.

## Pins of this area

| Pin | Dir | Use | |
| --- | --- | --- | --- |
| PA0 | in, pull-down | power key, WKUP | C |
| PE1 | out | supply enable for the rest of the board | G |
| PA8 | AF PP | TIM1_CH1 PWM: backlight | C (level × 60), G that it is the backlight pin |
| PB15 | AF PP | TIM1_CH3N, 110.6 kHz while the multimeter is on | C |
| PC7 | AF PP | TIM8_CH2: buzzer | C |
| PC5 | analog | ADC1 channel 15: battery | C |
| PC1 | in, pull-down | external power (USB) present, high = yes | C read, G meaning |
| PB7 | in, pull-up | charger status, low = charging | G |
| PC0 | out | high with external power and no USB host, low once a host asked for a descriptor; otherwise the `Sound` setting. G: charge current, see Charging | C, G |
| PC2 | out, low | set up with the charger pins, never changed | ? |
| PC15 | out 2 MHz | high while PC1 is high, low otherwise (`0x08034188`, every pass of the USB poll): USB D+ pull-up | G |
| PE5, PE3 | out | status LED pair | see above |
| PB8 | out, low | set up with the LEDs, never changed (bootloader too) | ? |
| PB9 | out, high | set in LCD init (`0x0800c022`) before the reset pulse, never cleared: LCD supply or backlight enable | G |
| PA9, PA10 | AF PP, floating in | USART1 TX, RX: debug, 115200 8N1 | C |
| PA3 | floating in | USART2 RX from the CS7721 | C |
| PE0, PC4, PE6, PB0 | out | shift registers of the multimeter | C |

PC13..PC15 as GPIO: `0x080376dc` turns backup access on, LSE off, tamper pin off (`BKP_CR`, `BKP_CSR` = 0).
That is the only use of BKP; the RTC is not used.
No watchdog: IWDG and WWDG are never touched.

## Battery (C)

- ADC1, PCLK2/8 = 9 MHz, single conversions, 71.5 cycles, internal reference on.
  `0x0801fb86` converts channel 15 then channel 17 (Vrefint); `0x0801fbea` averages 20 of each into `0x2000cc50` and `0x2000cc52`.
- `V = adc15 * 12 / 10 / adc17 * 3 / 2` (`0x08014ba4`), i.e. Vrefint taken as 1.2 V and (G) a divider of 2:3.
  With MCU kind 3 the 12 is 8.
  Without external power 0.103 V is taken off.
  Kept in `0x2000cc54` (float).
- All of this on battery power only: with `0x2000cd05` set (external power) the function (`0x08014b34`) takes the branch of the charging icon at `0x0801549c` and compares nothing.
- Level steps compared against: 4.1, 4.0, 3.85, 3.75, 3.6, 3.5, 3.4, 3.3, 3.25, 3.2, 3.15, 3.1 V (`0x08014c32`..`0x08015400`), with hysteresis on the last value (`0x2000ca90`).
  Which step draws which icon was not read.
- Empty: below 3.1 V, after the 0.103 V is taken off, `0x080153fa` sets `0x2000cd08` to 1, and to 0 otherwise.
  The main loop calls the check at `0x0803698a`;
  then, with `0x2000cd08` set and `0x2000cd05` clear, it shows `Power Off After 5s` (`0x08006358`) and counts `0x2000cd16` up, and at 5 turns the power off (`0x0801f6b6`).
  The counter is cleared only while `0x2000cd05` is set, not when the voltage comes back over 3.1 V: the 5 need not be in a row.
  It counts passes of the main loop, not seconds; how often a pass comes was not read.
- Charging: see below.

## Charging

**[C]** The firmware does not turn charging on or off and has no part in ending it:
it does not compare the battery voltage with anything while external power is there, and has no timer for it.
**[G]** So a charger chip does it by itself, also while the processor is in standby and all its pins float.
Not tried with the stock firmware: the unit at hand had no battery in it then.

Seen on a device of kind 3 with this firmware, a battery in and on USB:
PC1 high, PB7 low, and the battery at 4.17 V by the formula of kind 3 (`adc = 3680, ref = 1058`), steady over many seconds.
With the cable pulled both pins change within a second, PC1 to low and PB7 to high, and the input falls to `adc = 3590`:
4.07 V by the formula, 3.97 V after the 0.103 V the stock firmware takes off on battery power.
So PC1 is external power, and PB7 follows it as a charging output would.
Seen later on the same device, on USB with the battery at 4.15 V: PB7 high and steady over ten seconds, as at the end of a charge;
that the charge had ended was not checked otherwise.

Seen on a device of kind 3 with this firmware, two 18650 cells in parallel, after three to five hours on battery with the backlight at its brightest, a multimeter on the cells against the reading printed last (which is within 0.02 V of the one at the time):

| `adc` | `ref` | Formula of kind 3 | After 0.103 V off | Multimeter | Formula low by |
|---|---|---|---|---|---|
| 3156 | 1110 | 3.411 V | 3.308 V | 3.56 V | 0.149 V |
| 3151 | 1115 | 3.391 V | 3.288 V | 3.53 V | 0.139 V |
| 3148 | 1134 | 3.331 V | 3.228 V | 3.48 V | 0.149 V |
| 3146 | 1147 | 3.291 V | 3.188 V | 3.44 V | 0.149 V |
| 3146 | 1169 | 3.229 V | 3.126 V | 3.38 V | 0.151 V |

So the formula reads about 0.14..0.15 V (4..4.5 %) low there, and taking 0.103 V off makes it worse, not better.
The points lie within 0.18 V of each other; a point on full cells, below, is neither the same offset nor the same scale.
It did not grow as the supply fell (`ref` from 1110 to 1169).
In the same run, from about 3.55 V by the formula (3.45 V shown) down, `adc` stayed at 3146..3158 while `ref` rose from 1058 to 1169:
the 3.3 V supply falls with the battery there (G: its regulator out of regulation), and the reading falls almost only by `ref`.

The same run from start to end: the device was taken off USB at the end of a charge (`charging = 0`, the cells not measured; the first reading on battery 3.857 V shown, so about 4.1 V by the table above).
The scope captured CH1 with the backlight at its brightest all the time.
4 h 54 min later the device printed `battery empty, power off`, showed the notice on the screen, saved its settings and turned off.
The last reading printed before was 3.106 V shown (`adc = 3143, ref = 1175`), about 3.36 V on the cells.
The scope dropped no capture up to then.
A few minutes after, turned off, a multimeter read 3.38 V on the cells:
with the device on they were only about 0.02 V lower, far from the 0.103 V the stock firmware takes off.

Charged after that from USB, on the same device, with the device on and nothing taken off (external power):

| `adc` | `ref` | Formula of kind 3 | Multimeter | Formula high by |
|---|---|---|---|---|
| 3086 | 1060 | 3.493 V | 3.44 V | 0.053 V |
| 3117 | 1059 | 3.532 V | 3.47 V | 0.062 V |
| 3235 | 1060 | 3.662 V | 3.60 V | 0.062 V |

So charging, the formula reads about 0.05..0.06 V high; on battery, at nearly the same voltage, about 0.15 V low.
The last point taken with the cable pulled two minutes later shows both on the same cells:
they fell only to 3.58 V by the multimeter, while the reading fell to 3.442 V by the formula (`adc = 3150, ref = 1098`, 3.339 V shown), 0.138 V low;
with the cable in again `ref` was back at 1059.
The input of the ADC is then not the cells themselves: G, something between them and the divider (protection, a switch, a shunt, wires) drops about 0.1 V either way with the current through it.
One correction for both cannot be right, and taking the 0.103 V off on battery, as the stock firmware does, goes the wrong way for this device.
The charge was slow with the device on: the cells rose by 0.03 V in 55 minutes at about 3.45 V, and by about 0.08 V in 2 h 45 min (source of the USB power not noted).
G: the device takes nearly all the charger gives.
The 4 h 54 min on battery above, if the cells hold 5..7 Ah together (not measured), means about 1..1.4 A drawn on average;
a charger of about 1 A then leaves little for the cells.
Not measured: a USB meter between the charger and the device, with the device on and off, would tell.

At the end of the charge (`charging = 0`, charged with the device off on USB), the multimeter read 4.13 V on the cells, both with the device off and on USB power.
Turned on twice on USB, the device read 4.162 V and 4.160 V by the formula (`adc = 3687, ref = 1063` and `adc = 3689, ref = 1064`), 0.03 V high, and no later reading differed by 20 mV or more.
With the cable pulled the reading fell to 3.996 V by the formula (`adc = 3543, ref = 1064`, 3.892 V shown) and the multimeter read 4.11 V right after:
0.114 V (2.8 %) low.
At 3.56 V the formula read 0.149 V (4.2 %) low: an offset alone would give 0.149 V here, a scale alone about 0.17 V, so the error is neither (G: a drop that depends on the current the device draws, which is not the same at both voltages).

What this firmware makes of it, on kind 3 only (`battery_mv` in `src/battery.rs`), the voltage of the cells taken as:

- on battery, `formula * 0.952 + 0.306 V`: a line through the seven points with the cable pulled above (3.38..4.11 V), within 7 mV of each.
  It holds for the load they were taken at, the backlight at its brightest and the scope capturing; with less current the drop should be less (G).
  Below 3.38 V it is drawn on, not measured.
- on external power, the formula less 0.05 V while charging and less 0.03 V when not.

Seen on the same device with it, at the end of a charge: 4.128 V on USB in the settings list (4.13 V by the multimeter in the morning), and with the cable pulled 4.104 V against 4.10 V by the multimeter.

Later the same day, on battery, the backlight at its brightest, the reading against the multimeter (the reading is printed only when it moved by 20 mV, so it is good to about that):

| Screen | Formula | Reading | Multimeter | Reading off by |
|---|---|---|---|---|
| Spectrum of CH1 | 3.841..3.820 V | 3.962..3.942 V | 3.97 V | about 0.01 V |
| Multimeter, scope stopped | 3.933 V | 4.050 V | 3.97 V | +0.08 V |
| Scope, CH1 | 3.824 V | 3.946 V | 3.95 V | 0.004 V |
| Scope, CH1 | 3.764 V | 3.889 V | 3.89 V | 0.001 V |

The two in the middle were a minute apart: going from the multimeter to the scope, the formula fell by 0.109 V and the cells by 0.02 V.
So the drop between the cells and the divider is nearly all the current of the scope part (G: the FPGA, the ADC and their supplies), and the line is right only with the scope running:
with the multimeter it reads about 0.08 V high.

The same device on the same afternoon, down to the power off, the reading by the line read in the settings list and the multimeter on the cells at the same time, the scope and the multimeter a minute apart:

| Screen | Backlight | Formula | Reading | Multimeter | Reading off by |
|---|---|---|---|---|---|
| Scope, CH1 | brightest | 3.545 V | 3.680 V | 3.69 V | -0.01 V |
| Scope, CH1 | lowest | 3.524 V | 3.660 V (no change printed) | 3.68 V | 0.02 V at most |
| Multimeter | lowest | 3.604 V | 3.737 V | 3.66 V | +0.077 V |
| Scope, CH1 | brightest | 3.426 V | 3.567 V | 3.57 V | -0.003 V |
| Multimeter | brightest | 3.521 V | 3.657 V | 3.58 V | +0.077 V |
| Scope, CH1 | brightest | 3.300 V | 3.447 V | 3.43 V | +0.005 V (G: the cells fell 7 minutes after the reading) |
| Multimeter | brightest | 3.372 V | 3.516 V | 3.44 V | +0.076 V |
| Scope, CH1 | brightest | 3.253 V | 3.402 V | 3.40 V | +0.002 V |
| Multimeter | brightest | 3.346 V | 3.491 V | 3.41 V | +0.081 V |
| Scope, CH1 | brightest | 3.225 V | 3.376 V | 3.36 V | about +0.01 V |
| Multimeter | brightest | 3.303 V | 3.450 V | 3.37 V | +0.080 V |

So the backlight hardly changes the drop (less than the 20 mV a reading has to move to be printed), and with the multimeter on the screen it is 0.08 V less at every voltage, within 4 mV of the six points.
This firmware takes the 0.08 V off with the multimeter on the screen (`METER_LESS_DROP_MV` in `src/battery.rs`).
Not measured: the scope stopped by `Run/Stop`, and the screen of the generator; they are taken as the scope running.
With the multimeter `ref` went back to about 1055 at every voltage, while with the scope it rose from 1061 at 3.68 V to 1168 at 3.38 V:
the 3.3 V supply is out of regulation with the scope's current only (G).
Taking it as 3.3 V at `ref = 1059`, the supply was about 3.17 V at 3.57 V on the cells, 3.06 V at 3.45 V and 2.93 V at the power off;
the backlight was seen to dim at the end.
The offset of CH1 in the captures (75..79) did not move with it.

The end of that discharge, the scope running at the brightest backlight (minutes in the multimeter left out):
3.402 V at 15:04, 3.376 V at 15:17, then 3.355, 3.334 and 3.312 V two minutes apart, and the power off at 15:26 below 3.3 V.
Below about 3.38 V the cells fall fast, so a lower threshold gains little: 3.35 V would have come about 4 minutes before 3.3 V, 3.40 V about 12.
This firmware turns kind 3 off below 3.35 V (`CORRECTED_EMPTY_MV`).
The battery icon was red from 3.42 V, about 29 minutes before the power off at 3.3 V, and lost its last segment at 3.45 V, about 40 minutes before.

The other kinds keep the stock firmware's reading (0.103 V off on battery) and its threshold of 3.1 V: nothing was compared on them.

The discharge above by time, from its log (one reading every 20 mV), with the voltage of the cells by that line; 295 minutes to the power off:

| Time left | Shown then (stock) | Cells, by the line |
|---|---|---|
| 100 % | 3.857 V | 4.08 V |
| 75 % | 3.585 V | 3.82 V |
| 50 % | 3.369 V | 3.61 V |
| 25 % | 3.272 V | 3.52 V |
| 10 % | 3.19 V | 3.44 V |
| 0 % | 3.106 V | 3.36 V |

The steps of the battery icon on kind 3 (`CORRECTED_STEPS` in `src/ui/mod.rs`) are taken from it:
a segment for each quarter of the time, the last one out at 3.45 V, red below 3.42 V.
With the steps the icon had before (3.4, 3.6, 3.75, 3.9 V on the stock reading) it never had four segments on battery, had none from half the time on, and was red with a third of it left.
A device of kind 3 turns off below 3.35 V by the line, about the 3.36 V of the stock threshold; see the end of the discharge above.
The other kinds keep those earlier steps (`STOCK_STEPS`), red below 3.3 V, as their reading is still the stock one:
the steps of kind 3 on it would make the icon red 0.3 V above their power off.

The first reading after each start, a second before the next, was far higher, seen at all 12 starts while charging:
3.717..3.775 V by the formula (`adc` 3284..3335) against 3.468..3.532 V (`adc` 3067..3117) a second later, `ref` the same.
The cells were at 3.44..3.47 V by the multimeter then, so the first reading is not their voltage.
Why was not found out.
This firmware drops the first reading.

What the firmware does with the four pins (set up at `0x0801f8a8`):

- PC1, input: external power is there.
  Read every pass (`0x0801f95c`) into `0x2000cd05`.
- PB7, input with pull-up: low while charging.
  Only for the battery icon: `0x0801f97a`, called from the drawing of the icon (`0x08014b36`), counts its changes while there is external power, and when it changes more than 8 times sets `0x20002039` to 2, which draws another icon.
  G: the status output of a charger without a battery toggles, so this is "no battery".
- PC2, output: low from the start, never changed.
  Do the same.
- PC0, output, `0x0801f934`, state kept in `0x2000cd07`.
  `0x0801fa7e`, once a pass of the main loop:
  - The USB code sets `0x2000cd06` when a host asks for a descriptor (`0x0803b7d8`).
    While it is set, PC0 is low.
  - With external power and that flag clear, PC0 is high.
  - Once external power is gone, the flag is cleared and PC0 is high.
    So PC0 is high on a charger that is no host, and low on a computer, from its first question until the cable is pulled.
    G: it chooses the charge current, the higher one where no host limits it to 500 mA.
    The same pin is also written with the `Sound` setting, `0x2000cd0c`, at start (`0x0801471a`, `0x0801499c`) and when the setting is changed (`0x0802099e`):
    on battery it stays as that left it.
    What `Sound` has to do with it is not known; the buzzer is on PC7.

For a new firmware: PC2 low, PC0 low from the moment a USB host enumerates the device and high on external power without one.
Nothing else is needed for the battery to charge, if the guesses above hold.

## Measuring the battery of another device

The corrections of "Charging" above are from one device of kind 3.
A device with another processor ([clones.md](clones.md)) keeps the reading of the stock firmware, and nothing says that it is right there:
the reference is another one (1.2 V in place of 0.8 V), and the drop between the cells and the divider need not be the same.
This is how to take the numbers that the code needs for such a device.
One discharge and one charge, about a day with the device at hand.

What the code needs, for each kind of processor:

| Number | Where it goes | Kind 3 has |
|---|---|---|
| The line from the formula to the cells, on battery with the scope running | `battery_mv` in `src/battery.rs` | `formula * 0.952 + 0.306 V` |
| How much higher the formula reads with the multimeter on the screen | `METER_LESS_DROP_MV` | 0.08 V |
| How much higher than the cells the formula reads on external power, charging and charged | `battery_mv` | 0.05 V, 0.03 V |
| The voltage of the cells where the device is to turn off | `empty_mv` | 3.35 V |
| The voltage of the cells at each quarter of the time, and 20 and 30 minutes before the end | `battery_steps` in `src/ui/mod.rs` | 3.82, 3.61, 3.52, 3.45 V, red below 3.42 V |
| Whether the first reading after a start is wrong | `first` in `battery::task` | 0.25 V high, dropped |

### What it takes

- The device open, and a multimeter on the terminals of the cells, with wires that stay there while the device is used.
  A multimeter that shows 1 mV at 4 V is best; with 10 mV the line is good to that.
  Mind the wires: the cells give many amperes into a short.
- The kind of processor: the row `Processor` of the settings list.
  Note the model, and how many cells there are and of what make.
- The reading of the firmware.
  Either of:
  - The row `Battery` of the settings list.
    It shows the voltage after the correction, so on the kinds other than 3 the formula is the value shown plus 0.103 V on battery, and the value shown with `USB` behind it.
    On kind 3 it is `(shown - 0.306 V) / 0.952` on battery with the scope, 0.08 V more than that with the multimeter on the screen, and the value shown plus 0.05 V or 0.03 V on USB.
  - A serial adapter on PA9 (115200 baud, 3.3 V), which is better:
    the line `battery = ... mV, formula = ... mV, adc = ..., ref = ..., external = ..., charging = ..., meter = ...` has the formula as it is and the two values of the ADC, and a terminal program that puts the time before each line makes the log of the discharge by itself.
    `SYST:LOG ON` gives the same lines over USB, but only for the part on external power, and a computer may charge the cells with less current than a charger (PC0, G, in "Charging").
- Both show a reading only when it moved by 20 mV from the one shown before, or when the cable or the charger changed.
  So a reading is good to 20 mV, and exact at the moment it changes: read the multimeter when a new line is printed or the row changes, not some time after.
  Going to another screen and waiting for the next change does the same.

### The measurements

Write down for every point: the time, the screen (scope or multimeter), the backlight, the reading (with `adc` and `ref` if there is a serial adapter), `USB` and `charging` as shown, and the multimeter on the cells.

1. **Charged, on external power.**
   Charge the device turned off until the charge ends.
   Measure the cells.
   Turn the device on, on USB, and take a point: the row has to say `USB` without `charging`.
   With a serial adapter, compare the first line printed after the start with the next ones;
   the firmware drops the first reading, so it is seen only if `first` in `battery::task` is taken out for the try.
2. **The discharge.**
   Set the backlight to 100 %, have the scope capture CH1, and pull the cable.
   Note the time.
   Take a point right away, and then one every 0.1 V of the cells or every half an hour, whichever comes first, and every 0.02 V of the cells from 3.5 V down, where they fall fast.
   Seven points or more between full and empty, all with the scope running.
3. **The multimeter, at the same points.**
   After a point with the scope, go to the multimeter screen, wait for the reading to change (it rises; a minute is enough), take a point, and go back to the scope.
   Do it at five or six of the points, spread over the discharge.
4. **Not measured on any device yet,** and worth a point each at one or two voltages:
   the scope stopped by `Run/Stop`, the generator screen with the output on (2D42, 2D72), and the backlight at 10 %.
   The backlight changed nothing that could be seen on kind 3.
5. **The end.**
   Leave the device running until it turns itself off, and note the time of it and the last readings before it.
   On the kinds other than 3 that is below 3.1 V of the stock reading, the threshold of the stock firmware.
   On the way there, note where the cells start to fall fast, where `ref` starts to rise (the 3.3 V supply falls with the battery: about 3.55 V by the formula on kind 3), where the backlight dims, and whether the traces or the offset of a channel change.
   If the screen or the scope goes wrong before the device turns off, turn it off there and note the voltage: the threshold has to be above it.
   Measure the cells a few minutes after, with the device off.
6. **The charge.**
   Connect a charger with the device on, and take three points or more while the row says `USB charging`, between empty and full.
   At one of them pull the cable, take a point on battery two minutes later, and connect it again: that is both corrections on the same cells.
   Charging with the device on is slow (0.08 V in 2 h 45 min on kind 3); turning it off between the points is fine.

Do not leave the cells empty afterwards: charge them.

### What to make of them

- **The line.**
  A straight line, by least squares, through the points on battery with the scope running: the formula against the multimeter.
  It should be within 10 mV of each point.
  The stock reading is the line `formula - 0.103 V`: if that is within 0.02 V of the multimeter at every point, the kind can keep it.
  An offset alone or a scale alone did not fit kind 3.
- **The multimeter screen.**
  The difference of the formula between each pair of points with the scope and with the multimeter, less what the cells moved between them.
  If it is the same at every voltage, it is one number, as on kind 3.
- **External power.**
  The formula less the multimeter, for the points while charging and for the one at the end of the charge.
- **The power off.**
  By the voltage of the cells, through the line: a few minutes before the cells fall away or the device goes wrong, as the 3.35 V of kind 3 are.
  A lower threshold gains minutes only.
- **The icon.**
  From the log of the discharge, the voltage of the cells at 75 %, 50 % and 25 % of the time to the power off for the upper three segments, the voltage 30 minutes before the end for the last one, and 20 minutes before the end for the red icon.

Then the kind gets its own arm in `battery_mv` and `empty_mv` and its own steps in `battery_steps`, and the tables go into "Charging" above with the kind, the model and the cells named, as the ones of kind 3 are.
`MANUAL.md` names the voltage of the power off, and `UNTESTED.md` lists what was not seen of the battery: change both with it.
Two devices of one kind that give different lines would mean that the kind of processor is not what decides it (G: the board or the cells);
say so there if it turns up.

## Timers (C)

| Timer | Set up at | Period | Use |
| --- | --- | --- | --- |
| SysTick | `0x0800c6d8` | HCLK/8 = 9 MHz, no interrupt | `delay_ms` (load `n * 9000`, at most 1864 ms a call) and `delay_us` (`n * 9`), both busy-wait on COUNTFLAG |
| TIM1 | `0x08037234` | PSC 0, ARR 650: 110.6 kHz | CH1 (PA8) PWM2, CCR1 = level × 60 (`0x0800c53e`; 600 at start, 30 dimmed). CH3N (PB15) PWM2, CCR3 651 = off, 300 = on |
| TIM4 | `0x0803743e` | PSC 719, ARR 99: 1 kHz, update interrupt | the tick, see below |
| TIM8 | `0x08037356` | PSC 719, ARR 32: 3.03 kHz | CH2 (PC7) buzzer: PWM1 with CCR2 = 16 is on (`0x08037400`), forced inactive is off (`0x08037432`) |

TIM2, 3, 5, 6, 7 are named only in `TIM_DeInit`'s table.
No DAC, I2C, CAN, SPI2/3.

TIM4 interrupt `0x0803749e`, every 1 ms:
- counts ms at `[0x08037624]`; every 1000 sets a once-a-second flag;
- the power key, see Power above;
- every 20 ms: stops the click (the counter at `[0x08037648]` is set to 60 by a click and loses 20 a scan: about 40 ms of tone), scans the keys (`0x08037918`), keeps three scans;
  three equal scans make the key.
  On release it clicks if the sound is on; while held it counts the hold.

## Interrupts (C)

Priority grouping `0x500`: 2 bits preempt, 2 bits sub.
Enabled:

| IRQ | Handler | Preempt/sub | What |
| --- | --- | --- | --- |
| 19 USB_HP | `0x0803e57a` → `0x0803dbf8` | 2/0 | ST library `CTR_HP` |
| 20 USB_LP | `0x0803e582` → `0x0803e4d8` | 2/1 | USB |
| 30 TIM4 | `0x0803749e` | 1/1 | tick, keys, power key |
| 38 USART2 | `0x0802a2b4` | 1/3 | multimeter byte |

SysTick handler is an empty `bx lr`.
HardFault and MemManage power the device off.
SDIO (`0x0803e58a`) and DMA2_4_5 (`0x0803e592`) have handlers left over from ST's SD example; they are never enabled.
All others are the default loop.

## Start-up order (main `0x080364ec`) and its delays (C)

The vector table to `0x08005000` → PA0/PE1 → priority grouping → SysTick → USART1 → LCD init (PB9 high, 100 ms; reset PD3 low 100 ms, high 100 ms, twice, the first to read the ID; 120 ms after sleep-out) → 100 ms → TIM1 → CCR3 off → LEDs → SPI1/FPGA pins → USB interrupts, clock → 200 ms.
Then PC15/BKP → ADC → charger pins → TIM4 → TIM8 → charger pins again → key pins → MCU kind → `0x0805d000` record → calibration from the UFM, fallbacks from flash → snapshot.
Then settings (`0x08014868(3)`; invalid → `Recall Default Setup`) → factors checked → generator presence → LED "running" → shift registers and USART2 → mode by `0x2000cb8c` (0 scope, 1 multimeter, 2 generator).

## USART1 debug output

115200 8N1 on PA9, always on, blocking (`0x0802a268` waits for TC).
The firmware prints a great deal: every calibration value at start, the function names of the multimeter (`DMM_Mea_DCV`...), `freq = %d`, `amp_value = %d`, `offset = %f`;
`******BAT_Voltage = %f,ADC_ConvertedValue[0] = %d...` once a battery check;
`start = %x,end = %x, page_num = %d` on each flash write;
`FLASHStatus`, `MachXO2->BUSY`, `bad end address`, `restart`, `Recall Default Setup`, `Power Off After 5s`, `j_id`, `LCD_ID`.
All of them with addresses: they are easy to list with `strings`.
A serial adapter on the debug pads shows what the stock firmware does while it runs, which is the cheapest way to check anything written here on a device.
