/*
 * Memory layout of the Hantek 2xx2: STM32F103VET6 or a copy of it, 512 KB
 * of flash in pages of 2 KB, 64 KB of RAM. See docs/README.md and
 * docs/bootloader.md.
 *
 *   0x08000000 .. 0x08005000  Hantek's DFU bootloader. Never touched.
 *   0x08005000 .. 0x0804b000  The application: this firmware.
 *   0x0804b000 .. 0x0805e000  What the stock application saves (captures,
 *                             settings, waveforms). Left alone, so that
 *                             going back to the stock firmware works.
 *   0x0805e000 .. 0x0806f000  Blank, not used by the stock application.
 *   0x0806f000 .. 0x0806f800  The stock copy of a part of the calibration
 *                             (CaliResult). Leave alone in any case.
 *   0x0806f800 .. 0x08080000  Blank, not used.
 *
 * The bootloader starts whatever is at 0x08005000 if its first word looks
 * like a stack pointer, and leaves VTOR at 0x08000000: cortex-m-rt puts it
 * right, feature "set-vtor".
 */
MEMORY
{
    FLASH : ORIGIN = 0x08005000, LENGTH = 0x46000
    RAM   : ORIGIN = 0x20000000, LENGTH = 64K
}

/* The check the bootloader makes of the first word of the vector table. */
ASSERT(((ORIGIN(RAM) + LENGTH(RAM)) & 0x2ffe0000) == 0x20000000,
       "the bootloader will not start an image with this initial stack pointer");

/* DFU writes whole pages: the image has to start on a page boundary. */
ASSERT((ORIGIN(FLASH) & 0x7ff) == 0, "FLASH does not start on a 2 KB page");

/* The image must not reach what the stock application saves. */
ASSERT(ORIGIN(FLASH) + LENGTH(FLASH) <= 0x0804b000,
       "FLASH reaches into the saved data of the stock application");
