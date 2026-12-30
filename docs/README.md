# The Hantek 2xx2 from the inside

What a firmware for the Hantek 2C42, 2C72, 2D42 and 2D72 has to know about the hardware, read out of Hantek's own:
the application `HantekHTX2021090901.dfu` and the flash dump of a 2C72 that runs it.
It is written for an open firmware, in Rust on embassy, that is to replace the stock application and keep the stock bootloader.

How it was found: disassembly, and an emulation of the application from its reset vector that logs every access to a peripheral.
The emulation gives the order and the values of the start-up exactly as the code produces them; what the hardware answers it does not know.
**Nothing in these files was tried on a device unless the text says so.**
Where a file marks statements, C is read from the code and G is guessed from how the code uses a thing.
The names in `code style` that look like C identifiers (`CaliResult`, `volt_cali_data`, `DMM_Mea_DCV`) are Hantek's own, from the debug texts the firmware prints.

| File | What |
| --- | --- |
| This file | The processor, its clock, memory, pins, and the start-up. |
| [bootloader.md](bootloader.md) | The bootloader, what it hands to an application, DFU, the `.dfu` file. |
| [fpga.md](fpga.md) | The link to the FPGA, its registers, the capture, the generator, the delays of that path. |
| [jtag.md](jtag.md) | The JTAG pads of the FPGA, with photos of the board and its parts. |
| [quirks.md](quirks.md) | What goes wrong when capturing, what the patch does about it, what a new firmware should do. |
| [models.md](models.md) | How the four models are told apart. |
| [clones.md](clones.md) | Processors that are not from ST: how they are told apart and what is done differently. |
| [calibration.md](calibration.md) | Where the calibration is, its format, how it is applied, how to rebuild it. |
| [display.md](display.md) | The LCD and how the stock firmware draws. |
| [keys.md](keys.md) | The key matrix, the power key, key codes. |
| [menus.md](menus.md) | The modes and menus of the stock firmware. |
| [dmm.md](dmm.md) | The multimeter chip and its switches. |
| [power.md](power.md) | Power, battery, backlight, buzzer, timers, interrupts, debug output. |
| [storage.md](storage.md) | What the stock firmware and this firmware keep in the flash of the processor. |
| [scpi.md](scpi.md) | The remote control of this firmware: SCPI commands on the USB serial port. |
| [generator-test.md](generator-test.md) | How to try the generator of the open gateware on a 2D42 or 2D72. |

The README of the [hanteker](https://github.com/anarsoul/hanteker) repository, where these files were written, has the USB side of the stock firmware and what is known of its misbehaviour;
the USB protocol itself is in `hanteker_lib/src/models/hantek2xx2_codes.rs` there.

## Seen on a device

One 2C72, running the application `2021090901` with the patch of `firmware/`, with a serial adapter on PA9 at 115200 baud and commands sent over USB.
This is what was checked with the stock firmware; it agrees with what was read from the code in every point.
What was seen with this firmware is in the other files and in [HISTORY.md](../HISTORY.md).

- The bootloader prints `bootloader start` and a line of `+`.
- `LCD_ID=0`: this unit's LCD does not answer `0x9341`, so it gets the second of the two set-up sequences, see [display.md](display.md).
- `j_id = 1`: the processor of this unit is of kind 3, not from ST.
  Its internal reference reads as about 0.85 V.
  See [clones.md](clones.md).
- `NumByteToWrite = 768`, then the serial number, with `-70` at its end, and every value of the calibration.
  The 120 offset values printed are the same as those at `0x0806f000` in the flash dump, in the order zero, up, down, as [calibration.md](calibration.md) has it.
  The gains are 8 different numbers, one for each attenuator range, channel and channel mode, 1.031 to 1.087, each a multiple of 1/1024.
  The flags of all three parts are 1: this unit keeps its calibration in the FPGA.
- The generator's flag is 0 and its factors are the defaults; the device answers "no generator" over USB and the library calls it a 2C72.
- In multimeter mode the 14 bytes of each frame of the CS7721 are printed as they come, a few frames a second, with the high nibbles counting 1 to 14 as [dmm.md](dmm.md) says.
  `DMM_Mea_DCV` is printed when the mode is entered.
- At 100 ms/div the firmware prints `trigger = 1592` at the start of each screen: the first pass of the scan mode, see [fpga.md](fpga.md).
- With a falling edge the firmware prints `sweep = 9`, with a rising one `sweep = 1`:
  bits 3 and 4 of register 02 are the edge, and the sweep is bit 0 of register 17.
- `pre` and `bak` follow the horizontal position as [fpga.md](fpga.md) now has it, and the test signal's `value` is `freq * 2^32 / 250e6`.
- In the multimeter's A range the reading is multiplied by `A_Cal_Factor`.
- With a battery in, `BAT_Voltage = 4.04`: the battery formula of kind 3 gives a sensible voltage.
- In roll mode the firmware prints `restart`, in scan mode `trigger =`.
- At power off it prints the two pages of flash it writes, `0x08059000` and `0x0805d000`.
- Within seconds of scope mode the firmware printed `error data` and `bad end address`: the FPGA not answering, see [quirks.md](quirks.md).

The log is [uart-2c72.log](uart-2c72.log), with the serial number masked, and [uart-2c72.md](uart-2c72.md) tells what was done at each point of it.
[uart-2c72-keys.log](uart-2c72-keys.log) is a second one, with keys pressed.

## Read this first

- **The calibration is not in the processor.**
  The serial number, the gains, the offsets and the factors of the multimeter and the generator are in the user flash (UFM) of the FPGA, read over SPI at every start.
  A backup of the processor's flash does not have them, apart from one part that has a copy at `0x0806f000`.
  Read the UFM out and keep it before running anything that could write to it.
  See [calibration.md](calibration.md).
- **The FPGA can be erased from the processor.**
  The same SPI port that reads the UFM erases and programs the configuration of the FPGA.
  The stock firmware does that on three USB commands.
  There is no copy of the FPGA's configuration in the processor.
  Hantek's update server gives one, the same as a 2C72's, and the feature `fpga-readback` reads it out of a device ("Reading the configuration back" in [fpga.md](fpga.md));
  putting it back on an erased FPGA was not tried.
  A new firmware needs to read the UFM on that port, and should have code for nothing that erases or programs.
  This firmware has one exception, the load of the open gateware into the SRAM: "Loading the SRAM" in [fpga.md](fpga.md).
- **Some units have a processor that is not from ST.**
  The stock firmware tells four kinds apart and treats them differently in a few places.
  See [clones.md](clones.md).
- **A serial adapter on the debug pads is the best tool there is.**
  The stock firmware prints what it does at 115200 baud on PA9, calibration values and all.

## The parts

| Part | What | How the processor reaches it |
| --- | --- | --- |
| STM32F103VET6, or a copy | 512 KB flash, 64 KB RAM, 100 pins | |
| Lattice MachXO2-1200HC | Acquisition, trigger, sample memory, offset DACs, generator | SPI1, two chip selects |
| AD9288 | Two 8-bit ADCs. Made for 40, 80 or 100 MS/s each, by the suffix. That of one 2C72 is marked AD9288BSTZ-40, 40 MS/s each ([jtag.md](jtag.md)) | Through the FPGA only |
| 3PD5651E | DAC of the generator, D models | Through the FPGA only |
| CS7721 | Multimeter | Two shift registers out, USART2 in |
| ST7789V, 240 by 320 | LCD | FSMC, 16 bits |

## The clock

An 8 MHz crystal, PLL times 9: SYSCLK and HCLK 72 MHz, PCLK2 72 MHz, PCLK1 36 MHz, USB 48 MHz (PLL divided by 1.5), ADC 9 MHz (PCLK2 divided by 8).
Flash with two wait states and the prefetch buffer.
`RCC_CFGR` ends up as `0x001dc40a`.

JTAG is turned off and SWD kept (`AFIO_MAPR = 0x02000000`), which frees PB4 for the FPGA.

## Memory

### Flash

| Address | What |
| --- | --- |
| `0x08000000` to `0x08005000` | The bootloader. |
| `0x08005000` to `0x080416f6` | The stock application. |
| `0x080416f6` to `0x0804b000` | Blank. The patch of `firmware/` uses `0x08041800` to `0x08042000`. |
| `0x0804b000` to `0x0805e000` | Saved by the stock application: captures, settings, waveforms. See [storage.md](storage.md). |
| `0x0805e000` to `0x0806f000` | Blank, not used by the stock application. |
| `0x0806f000` | A copy of one part of the calibration. |
| `0x0806f800` to `0x08080000` | Blank, not used. |

Pages are 2 KB.
An open firmware that takes more room than the stock one has up to `0x0804b000` before it meets anything, and can go further if going back to the stock firmware with its saved data is not wanted.
This one does: its image may reach `0x08079000`, and it saves its copy of the calibration of the factory, the tables of its four slots of arbitrary waves, its settings and its zero calibration in the last fourteen pages, `0x08079000` to `0x08080000`.
The page at `0x0806f000` is of the device, a copy of `CaliResult`, which the first copy in the UFM makes needless;
going back to the stock firmware with it is by a backup of the whole flash.

### RAM

64 KB at `0x20000000`.
The stock application's use of it is in [the README of hanteker](https://github.com/anarsoul/hanteker); a new firmware owes it nothing.
The sizes that matter:

- One capture is at most 6144 bytes, the sample memory of the FPGA.
- The stock firmware has no frame buffer: 320 by 240 pixels of 16 bits are 153600 bytes, more than twice the RAM.
  See [display.md](display.md).

## Peripherals in use

| Peripheral | Use |
| --- | --- |
| FSMC, bank 1, region 1 | LCD. `BCR1 = 0x1059`: 16 bits, write enabled. `BTR1 = 0x10000502`: address set-up 2, data 5 HCLK periods. Command at `0x60000000`, data at `0x60020000` (A16). |
| DMA2 channel 1 | Memory to the LCD data address: fills of one colour. |
| SPI1 | FPGA. Master, mode 0, 8 bits, MSB first, 18 MHz. |
| USART1 | Debug output, 115200 8N1, transmit only in practice. |
| USART2 | Multimeter, 2400 8N1, receive only. |
| USB | Full speed device, vendor class, two bulk endpoints. |
| ADC1 | Battery (channel 15) against the internal reference (channel 17). |
| TIM1 | 110.6 kHz. Channel 1: backlight PWM. Channel 3N: a square wave for the multimeter section. |
| TIM4 | 1 kHz interrupt: time, keys, power key. |
| TIM8 | 3.03 kHz. Channel 2: buzzer. |
| SysTick | Busy-wait delays, no interrupt. |

Not used: I2C, SPI2, SPI3, CAN, the DAC, the RTC, the watchdogs, TIM2, 3, 5, 6, 7, USART3 to 5, ADC2 and 3, DMA1.

Interrupts enabled by the stock firmware: USB high and low priority, TIM4, USART2.
Details in [power.md](power.md).

## Pins

Every pin the stock application configures.
Those not listed are left as they are after reset, floating inputs.
"C" and "G" as above.

| Pin | Mode | Use | |
| --- | --- | --- | --- |
| PA0 | Input, pull-down | Power key, high while pressed. Also the wake-up pin. | C |
| PA1, PA2 | Input, pull-up | Configured, purpose not found. | |
| PA3 | Input, floating | USART2 RX: data from the CS7721. | C |
| PA4 | Output | Chip select of the FPGA's registers, low active. | C |
| PA5, PA6, PA7 | Alternate | SPI1 SCK, MISO, MOSI. | C |
| PA8 | Alternate | TIM1 channel 1: backlight PWM. | C; seen on a device |
| PA9, PA10 | Alternate, input | USART1 TX, RX. | C |
| PA11, PA12 | | USB D-, D+. | C |
| PA13, PA14 | | SWDIO, SWCLK. | C |
| PB0 | Output | Latch of shift register B of the multimeter. | C |
| PB4 | Output | Chip select of the FPGA's configuration port, low active. | C |
| PB5, PB6, PB12 | Input, pull-up | Key matrix, columns 1, 0 and 3. | C |
| PB7 | Input, pull-up | Charger status, low while charging. | G |
| PB8 | Output, low | Set up with the LEDs, never changed. | |
| PB9 | Output, high | Set before the LCD is reset, never cleared: supply of the LCD or of its backlight. | G |
| PB13, PB14 | Output | Key matrix, rows 4 and 3. | C |
| PB15 | Alternate | TIM1 channel 3N: 110.6 kHz while the multimeter is on, low while it is off. Do not hold it high: see [dmm.md](dmm.md). | C |
| PC0 | Output | High on external power without a USB host, low with a host. G: charge current. See [power.md](power.md). | C, G |
| PC1 | Input, pull-down | External power present. | G |
| PC2 | Output, low | Set up with the charger pins, never changed. | |
| PC3 | Output | Key matrix, row 2. | C |
| PC4 | Output | Shift clock of the multimeter's shift registers. | C |
| PC5 | Analog | Battery voltage, ADC channel 15. | C |
| PC6 | Input, pull-up | Key matrix, column 2. | C |
| PC7 | Alternate | TIM8 channel 2: buzzer. | C |
| PC15 | Output, 2 MHz | Follows PC1: pull-up of USB D+. | G |
| PD0, PD1, PD8, PD9, PD10, PD14, PD15 | Alternate | FSMC D2, D3, D13, D14, D15, D0, D1. | C |
| PD3 | Output | Reset of the LCD, low active. | C |
| PD4, PD5 | Alternate | FSMC NOE, NWE: read and write strobes of the LCD. | C |
| PD7 | Alternate | FSMC NE1: chip select of the LCD. | C |
| PD11 | Alternate | FSMC A16: command or data of the LCD. | C |
| PD12, PD13 | Output | Key matrix, rows 1 and 0. | C |
| PE0 | Output | Serial data of the multimeter's shift registers. | C |
| PE1 | Output, high | Set first thing: keeps the supply of the board on. | G |
| PE3, PE5 | Output | The two LEDs: PE5 on while running, PE3 on while stopped. PE5 is green, PE3 red (seen on a device). | C |
| PE6 | Output | Latch of shift register A of the multimeter. | C |
| PE7 to PE15 | Alternate | FSMC D4 to D12. | C |

## The start-up of the stock application

In the order the code does it, with every wait.
The waits are busy loops on SysTick; the times are what the code asks for.

| Step | Wait after | Why, as far as the code tells |
| --- | --- | --- |
| Clocks, vector table to `0x08005000` | | |
| PA0 as input, PE1 high | | Keeps the device on. |
| Interrupt priority grouping, SysTick, USART1 | | |
| FSMC, DMA2 for the LCD; PB9 high | 100 ms | Supply of the LCD comes up. G |
| LCD reset: PD3 low | 100 ms | Reset pulse. |
| PD3 high | 100 ms | The controller starts. |
| Read the LCD's id (command `d3`), print `LCD_ID` | | |
| LCD reset again, low and high | 100 ms each | |
| LCD set-up, sleep out (`11`) | 120 ms | The ST7789V asks for 120 ms after sleep out. |
| Display on (`29`), clear the screen | 100 ms | |
| TIM1: backlight on, multimeter wave off | | |
| LEDs, SPI1, FPGA pins | | |
| USB interrupts and clock, `called usb_cable_config()` | 200 ms | G: lets the host see the device gone before it comes back. |
| PC15, backup domain off; ADC1 with its calibration; charger pins | | |
| TIM4 and its interrupt; TIM8; key matrix pins | | |
| The make of the processor, `j_id` | | |
| Read the UFM of the FPGA: calibration and serial number | | Polls the FPGA's busy flag, no fixed wait. |
| Copies of the calibration from flash where the UFM has none | | |
| Settings from flash, or defaults | | |
| Scope set-up: the two input stages, twelve writes in all | 50 ms twice per write, 1.2 s in all | Pulses of the relay coils. See [fpga.md](fpga.md). |
| Clock divider of the FPGA | 50 ms | G: the clock settles. |
| Generator: output bit, then the status for "has a generator" | 10 ms | |
| Multimeter pins, USART2, then the mode that was saved | | |

From power-on to a trace that is about 2.2 s of waiting, half of it the relays.
Which of these waits the hardware needs and which are habit is not known, apart from the relay pulses:
those were tried, see [the README of hanteker](https://github.com/anarsoul/hanteker).

Every other delay of the stock firmware is listed where it belongs:
the scope path in [fpga.md](fpga.md), the multimeter in [dmm.md](dmm.md), the flash writes in [storage.md](storage.md), the LCD in [display.md](display.md).

## What is not known about the hardware

- Part of the inside of the FPGA: the trigger, the dividers of the sample rate and the states of the acquisition were read from its configuration and simulated ("The acquisition in the configuration" in [fpga.md](fpga.md)), and only partly checked on a device.
  Its registers are known, not every bit of them, and so are its pins, its clocks and how it makes the offset voltages and drives the generator's DAC:
  "The pins of the FPGA" in [fpga.md](fpga.md), from its configuration and not measured on a board.
- The analog side: which relay and which switch does what, beyond the bits that drive them.
- PA1, PA2, PB8, PC2: configured and never used.
- Whether PE1, PB9, PC0 and PB7 are what the code suggests.
  A look at the board settles each in a minute.

## License

These files are under CC-BY-SA 4.0, see [LICENSE](LICENSE).
