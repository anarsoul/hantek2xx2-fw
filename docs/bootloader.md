# The bootloader and the DFU file

An open firmware keeps Hantek's bootloader and is written to the device the way Hantek's own updates are.
This is what the bootloader does and what it expects, read from the first 20 KB of the flash dump of a 2C72, and how a `.dfu` file is laid out.
[FLASHING.md](../FLASHING.md) has the steps for a user; `tools/mkdfu.py` packs the file and `flasher/` writes it.
`FIRMWARE.md`, `dfu.py` and `flash.py` below are of the [hanteker](https://github.com/anarsoul/hanteker) repository.

Nothing below was tried beyond what FIRMWARE.md and `flash.py` already do on a device.
Addresses are in the bootloader of the 2C72 dump; the 2D72 dump has another build of it: vectors and addresses differ, and it was not read.

## What the bootloader is

ST's "Device Firmware Upgrade" example for the STM32F10x, built with IAR on the standard peripheral and USB full speed libraries, with a start that Hantek added.
It occupies `0x08000000` to `0x08005000`, of which about 13 KB are code and data (up to `0x0800336d`); the rest is blank.

| Address | What |
| --- | --- |
| `0x08000000` | Vectors. Stack at `0x20000bc0`, reset at `0x08002f64`. |
| `0x080024e0` | `main`. |
| `0x08002660` | Power key set-up: PA0 as input with pull-down. |
| `0x080026c4` | USART1 at 115200 8N1, TX on PA9, RX on PA10. |
| `0x08002868` | PB8, PE5 and PE3 as outputs, all low. |
| `0x080019c4` | The key matrix: rows as outputs, columns as inputs with pull-up; row PD13 low, the other rows high. |
| `0x08001aa8` | Reads PB12: 0 while F1 is held. |
| `0x08002806` | Delay, in units of 10 us (SysTick at 100 kHz). |
| `0x0800269c` | Turns the device off: wake-up pin enabled, 20 ms, standby mode. |

## What it does at power-on

1. Sets the power key input up, USART1, prints `bootloader start` and a line of `+`.
2. Sets PB8, PE5 and PE3 low, then PE5 and PE3 high for 1 s, then low again.
   PE5 and PE3 are swapped by the application on run and stop: most likely the two colours of the LED of the Run/Stop key.
   PB8 stays low for as long as the bootloader runs.
3. Sets the key matrix up and waits 10 ms.
4. Waits until the power key (PA0, high while pressed) is released.
   The application is not started while the key is held.
5. Reads F1: row PD13 low, column PB12.
   See [keys.md](keys.md) for the matrix.
6. F1 not pressed: reads the first word of the application at `0x08005000`.
   If that word masked with `0x2ffe0000` is `0x20000000`, a stack pointer in RAM, it loads it into MSP and calls the address in the second word, `0x08005004`.
   If not, `main` returns and nothing runs.
7. F1 pressed: prints `STM32 will enter dfu mode`, starts USB as a DFU device, prints `STM32 is in DFU mode`, and loops: PE5 and PE3 blink in turn, 1 s each.
   The power key, held for four rounds of that loop, turns the device off.

### What an application finds when it is started

- The processor is in thread mode on the main stack, interrupts not masked.
  The bootloader has no interrupt enabled in the NVIC at that point: USB is only started for DFU.
- `SCB->VTOR` is still `0x08000000`.
  **The application has to set it to `0x08005000` itself** before it enables any interrupt.
  The stock application does that first thing (`0x08018956`).
- The clock is whatever ST's `SystemInit` of the bootloader left: HSE with the PLL, 72 MHz.
  The stock application sets the clocks up again and does not rely on it.
  An application should do the same.
- SysTick is stopped (the delay stops it), with its reload for 10 us and its interrupt enable bit still set.
  Set SysTick up anew before use.
- Clocks of GPIOA to GPIOE, AFIO, USART1 and PWR are on.
  USART1 is enabled at 115200.
  PA0 is an input with pull-down.
  The matrix rows are outputs with PD13 low.
  PB8, PE5 and PE3 are outputs and low.
- PE1 is not set.
  The stock application sets it high first thing; it most likely switches the supply of everything but the processor, see [power.md](power.md).
  The screen stays dark in DFU mode.
- There is no checksum, no signature and no version check.
  Any image with a plausible first word is started.

### What an application has to do for the bootloader

- Be linked for `0x08005000`, with its vector table first.
- Leave `0x08000000` to `0x08005000` alone.
  Nothing in the device protects the bootloader: the flash is not write-protected, and the bootloader itself writes wherever the host tells it to.
- Nothing else.
  The bootloader keeps no state in flash or RAM, and there is no way from the application into DFU mode other than a jump to the bootloader's reset vector with F1 held.
  The key is read before anything else, so a broken application can always be replaced.

If F1 is to stay the only way in, that is enough.
An application that wants to enter DFU mode on a USB command would have to jump to `0x08002f64` after undoing its own set-up, and the bootloader would still ask for F1:
there is no flag it looks at.

## The bootloader as a USB device

`0483:df11`, device version `0x0200`, one configuration with one interface of class `0xfe`, subclass 1, protocol 2, in three alternate settings:

| Alt | Name | Real |
| --- | --- | --- |
| 0 | `@Internal Flash  /0x08000000/06*002Ka,250*002Kg` | Yes. |
| 1 | `@SPI Flash : M25P64/0x00000000/128*64Kg` | No: left over from ST's example. |
| 2 | `@NOR Flash : M29W128F/0x64000000/0256*64Kg` | No. |

The name of alt 0 is the memory layout in DfuSe's notation: 6 pages of 2 KB that are readable (`a`), then 250 pages of 2 KB that are readable, erasable and writable (`g`).
So the bootloader calls only its first 12 KB read-only, though it takes up 20 KB.
Only the host enforces even that.

The DFU functional descriptor: attributes `0x0b` (can download, can upload, will detach, not manifestation tolerant), detach timeout 255 ms, transfer size 1024 bytes, DFU version `0x011a`, which is ST's DfuSe extension:

- Download with block number 0 is a command: `0x21` and four bytes sets the address, `0x41` and four bytes erases the page at that address.
- Download with block number `n` of 2 or more writes to `address + (n - 2) * 1024`.
- Upload with block number `n` of 2 or more reads from there.
- A download of length 0 after a set address leaves DFU mode and starts the application: `dfu-util -s 0x08005000:leave`.

dfu-util 0.11 does all of this with `-s`.
Pages are 2 KB, so a write has to start on a page boundary; `0x08005000` is one.

### The serial number string

The string descriptor of `iSerialNumber` (index 3) is made from the processor's unique ID, not from the serial number of the scope in the UFM:
it has nothing to do with the `CN...-70` printed on the device or given by `*IDN?`.
Read from the bootloader of the 2C72 dump (C).
A device was seen to give 12 hex digits, as below; they were not checked against its unique ID.

It is ST's `Get_SerialNum` of the example, at `0x08001b06`, called first thing by the start of USB (`0x0800100c`) when F1 sends the bootloader into DFU mode:

1. Reads the three words of the unique ID: `UID0` at `0x1ffff7e8`, `UID1` at `0x1ffff7ec`, `UID2` at `0x1ffff7f0`.
2. `s = UID0 + UID2`, modulo 2^32.
3. If `s` is not 0: writes `s` as 8 hex digits, then the top 16 bits of `UID1` as 4 hex digits, into the descriptor in RAM (`0x20000258`, 26 bytes; the digits at `+2` and `+18`).
   `0x08001b64` writes the digits most significant first, in capitals, as UTF-16.
4. If `s` is 0: the descriptor stays as it is, `STM32` and seven NUL characters (its initial value at `0x080032c0`).
   A clone whose unique ID reads as zeros would show that.

For example, a device that gives `4A40A1320037` has `UID0 + UID2 = 0x4a40a132` and `UID1 >> 16 = 0x0037`.
The full ID cannot be got back from the string: the low half of `UID1` is left out, and `UID0` and `UID2` are only known as their sum.
The string is different from one processor to another in practice, not by construction.

### The requests, as the code handles them

Read from the bootloader of the 2C72 dump (C), not tried beyond what dfu-util does.
It is ST's example, `dfu_mal.c` and `usb_prop.c` compiled.
Variables: the state at `0x200007b8`, the block number at `0x200007a0`, the length at `0x200007a4`, the address pointer at `0x20000300`, the buffer of a download at `0x20000308` (1024 bytes, up to the next variable).
The 2D72 has the same code at other addresses (the commands at `0x08001072`, the write at `0x0800114e`, the upload at `0x08001564`).

| Request | Where | What it does |
| --- | --- | --- |
| DNLOAD, length > 0 | `0x08001294`, copy at `0x080016e0` | Taken in state 2 (idle) or 5 (download idle), stalled otherwise. Keeps the block number and the length, copies the data into the buffer, state 3. |
| DNLOAD, length 0 | `0x08001342` | In state 2 or 5: state 6 (manifest sync), manifestation flagged. |
| GETSTATUS | `0x08001784` | In state 3 with a length: state 4 (busy) and the poll timeout of the table at `0x08002f28` (100 ms for an erase and for anything else in `0x08......`); without one: state 5. In state 6: state 7. The reply is made before the work is done. |
| (status stage of GETSTATUS) | `0x0800110a` | In state 4 the work is done here, in the interrupt: block 0 with `0x21` and a length of exactly 5 sets the pointer; `0x41` with a length of exactly 5 sets the pointer to the address and erases the page there; block 2 or more writes the length at `(block - 2) * 1024 + pointer`. There is no mass erase. Then the block number and the length are 0, state 3. In state 7: leaves, see below. |
| UPLOAD | `0x08001564` | Taken in state 2 or 9 (upload idle), stalled otherwise. Block 2 or more: state 9, and the reply is the length asked for, read straight from `(block - 2) * 1024 + pointer` (`MAL_Read` at `0x08001c68` is a bare `bx lr`: the address is the data). Any length, any address. Block 0: the list of commands. Block 1: puts 15 into the state, a bug of the code. |
| ABORT | `0x08001342` | In state 2, 3, 5, 6 or 9: state 2, block number and length 0; the pointer stays. In any other state it is answered and does nothing. |
| CLRSTATUS | `0x08001342` | In state 10 (error): state 2. In any other: state 10 with errUNKNOWN. |

What follows from it:

- **Nothing is checked.**
  `MAL_Erase` (`0x08001c18`) erases the page at any address, `MAL_Write` (`0x08001c26`) programs words at any address, and neither reports a failure:
  the status stays 0.
  A host that does not keep away from `0x08000000..0x08005000` erases the bootloader, and only a read after the write tells that a write failed.
- A write of a length that is not a multiple of 4 is padded with `0xff` to one, in the buffer.
- The pointer is set by an erase too: after one, the blocks of that page can be written as blocks 2 and 3 without a set address, which the flasher does.
  A set address costs a wait of 100 ms like a write.
- The upload has no state of its own beyond 9: a short block does not end it, ABORT does.
- Leaving: after a download of length 0 and a GETSTATUS, the status stage clears the flag and, as the functional descriptor does not say manifestation tolerant (bit 2 of `0x0b`), puts state 8 and calls `0x08001af8`:
  `NVIC_SystemReset` (`0x08001914`).
  The bootloader starts anew, reads F1 and the first word at `0x08005000` as at power-on.

## The .dfu file

ST's DfuSe format, version 1.
All numbers are little endian.

| Part | Size | Fields |
| --- | --- | --- |
| Prefix | 11 | `DfuSe`, version 1, length of the file without the suffix (4 bytes), number of targets (1 byte). |
| Target | 274 | `Target`, alternate setting (1), 1 if named (4), name (255), length of the elements that follow (4), number of elements (4). |
| Element | 8 + data | Address (4), length (4), data. |
| Suffix | 16 | Device version (2), product (2), vendor (2), DFU version `0x011a` (2), `UFD`, suffix length 16 (1), CRC (4). |

The CRC is a CRC-32 (the one of zlib) over everything before it, without the final inversion: `zlib.crc32(data) ^ 0xffffffff`.

Hantek's `HantekHTX2021090901.dfu`:

| Field | Value |
| --- | --- |
| Targets | 1, for alternate setting 0, named `ST...`. The 255 bytes of the name are not zero after the name's end: they are whatever was in the memory of the tool that made the file. |
| Elements | 1: address `0x08005000`, 247542 bytes. |
| Suffix | Vendor `0x0483`, product `0x0000`, device version `0x0000`. |

The product id in the suffix is 0, not `0xdf11`.
ST's DfuSe Demo takes the file as it is.
`flash.py` gives dfu-util the plain image and the address instead of the file, so the ids of the suffix do not come into it.

`dfu.py pack --like` makes a file that DfuSe Demo takes from any image:
it copies the name and the ids from a file of Hantek and computes the three lengths and the CRC.
An open firmware is packed the same way, one element at `0x08005000`.

## What a firmware image may cover

| Address | Who owns it |
| --- | --- |
| `0x08000000` to `0x08005000` | The bootloader. Never in an image. |
| `0x08005000` to `0x0804b000` | The application. The stock one ends at `0x080416f6`. |
| `0x0804b000` to `0x0805e000` | What the stock application saves. An open firmware that is to let the user go back to the stock one leaves these pages as they are, or keeps its own data elsewhere. |
| `0x0806f000` | The stock application's second copy of a part of the calibration. See [calibration.md](calibration.md). |

`flash.py` refuses an image that reaches `0x0804b000`.
The image of this firmware may reach `0x08079000`, over what the stock application saves;
its own data is in the last 28 KB of the flash ("Flash layout" in `AGENTS.md`).
