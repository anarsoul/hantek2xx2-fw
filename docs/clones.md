# Processors that are not from ST

Not every unit has an STM32F103VET6 from ST.
The stock application looks at the start which make of processor it runs on, tells four kinds apart, and does five things differently by the kind.
All of this is read from the code of the application `2021090901`.
The 2C72 these notes were made with turned out to be of kind 3 itself, see below;
kinds 1 and 2 were not seen on a device, and which chips the kinds are is partly a guess.

## How the stock firmware tells

`0x080363b8`, called from `0x08036414` early in `main`, before the calibration is read.
It reads the identification registers of the CoreSight ROM table, which every Cortex-M3 has at `0xe00ff000` and which name the maker of the chip:

| Address | Register |
| --- | --- |
| `0xe00fffd0` | PIDR4: low four bits, the JEP106 continuation code. |
| `0xe00fffe0` | PIDR0: part number, low byte. |
| `0xe00fffe4` | PIDR1: high four bits, the low four bits of the JEP106 code. |
| `0xe00fffe8` | PIDR2: low three bits, bits 4 to 6 of the JEP106 code; bit 3, "a JEP106 code is used". |

If bit 3 of PIDR2 is set, the function makes a number of the maker's code the way a JTAG IDCODE holds it:

    id = (PIDR4 & 0x0f) << 8 | (PIDR2 & 7) << 5 | PIDR1 >> 3 | 1

If the bit is clear, the function returns 1 if PIDR2 is `0x05`, PIDR1 `0x54` and PIDR0 `0xab`, and 0 otherwise.

The number is printed on the debug port as `j_id = %d`, in decimal, and turned into the kind, one byte at `0x2000cd15`:

| `j_id` | Kind | Maker by the code | Sys Info shows `PCB :` |
| --- | --- | --- | --- |
| `0x41`, 65 | 0 | STMicroelectronics: JEP106 code `0x20`, no continuation. | `1000000001` |
| `0x477`, 1143 | 1 | ARM: code `0x3b`, continuation 4. A chip whose maker left ARM's own code in the table. Several makers of STM32 copies do. | `2000000001` |
| `0x7a3`, 1955 | 2 | GigaDevice: code `0x51`, continuation 7. A GD32F103. | `3000000001` |
| 1 | 3 | No JEP106 code at all, and the three bytes above. Which chip that is was not found. | `4000000001` |
| Anything else | 0 | The byte is never written and stays 0: an unknown chip is treated as one from ST. | `1000000001` |

So the first digit after `PCB :` in the Sys Info screen of the stock firmware tells which kind a unit has, without opening it and without a serial adapter.
That is the thing to ask a user for who reports a problem.

## What the stock firmware does differently

### Kind 1: interrupts off around the flash

- Reading the flash, `0x0801f700`, which is a plain copy of bytes: `cpsid i` before and `cpsie i` after (`0x0801f70a`, `0x0801f730`).
- Writing the flash, `0x0801f736`: `cpsid i` before each page is unlocked and erased (`0x0801f850`), `cpsie i` after its last half-word is programmed (`0x0801f83a`).

On the other kinds interrupts stay on throughout.
Why kind 1 needs it is not in the code.
Guessed: on that chip an interrupt taken while the flash is being erased or programmed, or even read at the wrong moment, crashed or read wrong data, and Hantek masked interrupts until it stopped.

A page write with interrupts off is long: the stock writer waits 1 ms after every half-word, so a full page of 2 KB takes more than a second, see [storage.md](storage.md).
The 1 kHz tick, the key scan, USB and the multimeter's serial data all stand still for that time.

### Kinds 1 and 2: the FSMC clock off before standby

Power off, `0x0801f6b6`, is the standby mode of the processor, see [power.md](power.md).
On kinds 1 and 2 the clock of the FSMC is switched off first (`RCC_AHBENR` bit 8, at `0x0801f6c6`).
The other kinds go to standby with it on.

Why is not in the code.
Guessed: those chips did not enter standby, or drew current in it, or kept the LCD's bus pins driven, with the FSMC running.

### Kind 3: another reference voltage for the battery

The battery voltage is the ratio of two conversions, the battery on channel 15 and the internal reference on channel 17, times what the reference is taken to be (`0x08014b58`):

    kinds 0, 1, 2:  V = adc15 * 12 / 10 / adc17 * 3 / 2
    kind 3:         V = adc15 *  8 / 10 / adc17 * 3 / 2

So the internal reference of kind 3 is taken as 0.8 V where ST's is 1.2 V.
With the wrong one the battery reads half as much again too high, or a third too low, and the device turns itself off for an empty battery or never does.

Seen on a device of kind 3, powered from USB with no battery fitted:
the firmware printed `BAT_Voltage = 1.374504, ADC_ConvertedValue[0] = 1213, ADC_ConvertedValue[1] = 1059`.
The second number is the internal reference: 1059 of 4096 at a supply of 3.3 V is 0.85 V, so the reference of this chip is indeed near 0.8 V and not 1.2 V.
The first number is the battery input with nothing connected to it, and the voltage made of it means nothing;
the firmware does not compare it with its thresholds while external power is there.

With a battery in, the same unit printed `BAT_Voltage = 4.044192, ADC_ConvertedValue[0] = 3569, ADC_ConvertedValue[1] = 1059`, once a second:
3569 / 1059 * 0.8 * 1.5.
So the formula for kind 3 gives a voltage a lithium cell has.
On a unit of kind 3 compared with a multimeter on battery at 3.56 V, it read about 4 % low:
"Charging" in `power.md` has the points, and the correction this firmware makes of them on kind 3.

### All kinds: the Sys Info screen

`0x08015a6c`, the table above.

### Nothing else

`0x2000cd15` is read in these four functions and nowhere else.
The clock set-up, the flash wait states, USB, SPI, the ADC's sample time, the timers and the FSMC timing are the same for every kind.

## Seen on a device and not in the stock firmware

Kind 3, with this firmware:

- **EOC of the ADC is not cleared by writing 0 to it.**
  With `ADC_SR` written as 0 before each start, every conversion gave the result of the one before: the battery read as the reference and the reverse.
  With `ADC_DR` read before the start instead, and 20 us waited after it, the results are right.
  The stock firmware, ST's library, never writes the flag: it starts, waits for EOC and reads the result.
- embassy's driver of the ADC (embassy-stm32 0.6.0) gave about one reading in ten with some conversions of the two channels exchanged.
  Likely why, not confirmed on a device: its `read` writes `ADC_CR2` before every conversion with the same values as the time before.
  On the ADC of the STM32F1 a write that sets ADON again and changes no other bit of the register starts a conversion.
  The reference manual says that no conversion is started if another bit changes in the same write;
  [a post on ST's forum](https://community.st.com/t5/stm32-mcus-products/stm32f103-adc-accidental-trigger-if-cr2-value-does-not-change/td-p/811102) describes the same with DMA.
  That conversion is of the channel before, and when it ends at the wrong moment its result is taken for the one asked for.
  If so, it is a fault of the driver on a processor from ST as well and nothing of this kind; that was not tried.
- `PWR_CSR` has bit 3 set after a wake-up from standby, a bit ST does not define.
  See [power.md](power.md).
- **Which chip.**
  Of the copies compared at [blaatschaap.be](https://www.blaatschaap.be/?p=166) only the HK32F103 of Hangshun has no JEP106 code in its ROM table, so kind 3 is most likely an HK32F103VET6.
  Not checked against the marking of the chip.
- **USB does not work with embassy's driver** (embassy-stm32 0.6.0), which counts on what ST's part does by itself.
  `src/usb_driver.rs` is used instead; with it the unit enumerates and the serial port works on a Linux host with xHCI and on one with EHCI (a Pinebook).
  The same driver works on a processor from ST too (seen on a device; no reply was lost after `CLEAR_FEATURE(ENDPOINT_HALT)` there, but the toggle bits were not read).
  What was seen on kind 3, with the registers of the peripheral traced in the interrupt:
  - With embassy's driver the interrupt came without end with `RESET` set in `ISTR`, the bus idle (`FNR` `9800`), and nothing else ran, not even the task that should have dealt with the reset.
    With the peripheral suspended (`FSUSP`, `LP_MODE`) or not.
    Why was not found;
    the driver here does its part of a reset in the interrupt, clears all of `ISTR` before the interrupts are let in, as ST's library does, and masks the reset interrupt for 2 ms after each.
  - The endpoint registers hold what they held before when the interrupt of a bus reset comes.
    Whether the hardware clears them later, as ST's does at once, is not known: the driver makes them zero itself.
  - At the first interrupt after the peripheral is let out of its forced reset, a write to `EP0R` did not take: it read `0000` after.
    One tick of 30 us later the same write did.
  - After the SETUP packet of a request without a data stage (`SET_ADDRESS`), a packet went from endpoint 0 to the host within 60 us, before the driver had put one there and with `STAT_TX` reading NAK at the start and at the end of the interrupt of the SETUP packet.
    The driver's own packet was then never fetched, the address never set, and the host gave up.
    Hangshun's application note 19, ["HK32F103xC/D/E USB enumeration analysis"](https://mcu.eetrend.com/content/2022/100561458.html), has what seems to be the same thing:
    the chip sets `STAT_TX` to VALID by itself on a SETUP packet after the address was set.
    The driver sets the length of that packet to zero at every SETUP packet and takes a packet it did not send for the status stage.
    Requests with data to the host were not affected.
  - When the host asks for the packet of the status stage later than that, the packet of the driver is the one that is fetched, and with the direction from the host at STALL meanwhile the host got a STALL:
    seen in an event trace of Windows 11 with an xHCI of AMD, which asks at the next frame, 0.3 to 0.5 ms after the SETUP packet, for `SET_CONFIGURATION`, three times of three, on a scope of kind 3 of somebody else (2026-12-28).
    With the direction from the host at NAK, as the library of ST in the stock firmware leaves it, the request passed.
    That the chip answers with a STALL for both directions of endpoint 0 when one of them is at STALL is a guess: its registers were not read there.
  - embassy's driver reads a SETUP packet again and again, without waiting, when its length is not 8; seen as a hang of everything below the task of USB.
    Not a matter of the chip.
  - With the bulk IN and OUT endpoints of the serial port in one endpoint register (endpoint 2 both ways), the IN direction stopped for good after the host wrote 420 bytes while the device answered:
    every IN transaction from then on ended with a transaction error (`-71` in usbmon on an xHCI host, 752 in a row), while `EP2R` read `2032`, a packet of 47 bytes VALID towards the host, and its buffer descriptor was right.
    Only a bus reset (the cable pulled out and in) ended it.
    Seen three times out of three within two minutes of a test that does this.
    With IN on endpoint 3 and OUT on endpoint 2 the same test ran 15 minutes, 200 sessions, with no error.
    Whether the chip or the driver's writes to the shared register are to blame was not found; the driver gives every endpoint but 0 one direction since.
    The stock firmware never had both in one register: its configuration descriptor (C, at `0x0803fb52` in the 2C72 dump) has bulk IN on `0x81` and bulk OUT on `0x02`.
    ST's virtual COM port example keeps them apart too.
    Neither ST nor Hangshun was found to say anything of it.
  - The data toggle bits `DTOG_RX` and `DTOG_TX` toggle when 1 is written to them and stay when 0 is, as on ST's part, in both states of the endpoint:
    `data0` in the driver set them back to DATA0 at every `CLEAR_FEATURE(ENDPOINT_HALT)` of a 2C72 (2026-12-18), with `EP2R` going from `7002` to `3002` (OUT, VALID) and from `5002` to `1002` (OUT, STALL), and `EP3R` from `0063` to `0023` (IN, NAK) and from `0053` to `0013` (IN, STALL);
    a bit at 0 stayed 0.
    With the request sent as a plain control transfer from a Linux host with xHCI (kernel 7.3), no packet after it was lost in 16 tries, 7 of them with the toggle at DATA1 before.
    With `libusb_clear_halt` on the same host packets were lost while the device was at DATA0, in no order that the toggle of the host before the request explains:
    the host's doing, not looked into further.
- The stock firmware never suspends the USB peripheral: its interrupt handler (`0x0803e4d8`) knows `CTR` and `RESET` only, and clears `RESET` by writing `0000fbff` to `ISTR`.

## The bootloader

Was not read for this.
It is ST's example with a start by Hantek, and the 2D72 dump holds another build of it than the 2C72 dump.
Whether a unit with another kind of processor has yet another build is not known.
A new application does not depend on it beyond what [bootloader.md](bootloader.md) says.

## For a new firmware

Do the same test first thing, print the result on the debug port, and keep the kind where everything can see it.
Then, for what the stock firmware treats differently:

- **Flash**: write with interrupts masked on kind 1.
  Simpler, and safe on all kinds: mask them for every write, but write in pieces, a few half-words at a time, so that nothing stands still for a second.
  The stock wait of 1 ms after each half-word has no reason in ST's parts, whose flash controller reports when it is done;
  whether a copy needs some wait is not known, so keep a wait that can be set until a unit of each kind was tried.
- **Standby**: switch the FSMC clock off before standby on every kind.
  Nothing is lost by it: the processor starts from reset when it wakes.
- **Battery**: the reference voltage by the kind, 0.8 V for kind 3.
- **Sys Info**: show the kind, so that reports can be told apart.

What the stock firmware does not treat differently may still differ, and embassy's drivers are written for ST's parts.
Known from the makers' own papers and from other projects, not from this firmware and not tried here:

- The flash of a GD32F103 with more than 256 KB reads without wait states but erases and programs more slowly than ST's, and its upper half has other timing than the lower.
  Code that waits for the busy flag is not affected; code with fixed timeouts taken from ST's datasheet may give up too early.
- A GD32 starts its crystal and locks its PLL more slowly.
  A clock set-up with a short timeout may fail on it.
- The identification of the device, `DBGMCU_IDCODE` and the flash size at `0x1ffff7e0`, cannot be relied on to say what the chip is.
  The ROM table test above is what the stock firmware trusts.
- USB, the ADC's sample-and-hold and the speed of GPIO differ in details that mostly show as timing.
  Anything that works on an ST part by a small margin is suspect on a copy.

Until a unit of each kind was tried: say in the documentation for users that the firmware was run on an ST part and on kind 3 only, and have the firmware say which kind it found.
