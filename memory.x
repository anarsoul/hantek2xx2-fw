/*
 * Memory layout of the Hantek 2xx2: STM32F103VET6 or a copy of it, 512 KB
 * of flash in pages of 2 KB, 64 KB of RAM. See docs/README.md and
 * docs/bootloader.md.
 *
 *   0x08000000 .. 0x08005000  Hantek's DFU bootloader. Never touched.
 *   0x08005000 .. 0x08079000  The application: this firmware. It covers
 *                             what the stock application saves, which
 *                             is lost when this firmware is flashed.
 *   0x08079000 .. 0x0807a000  The copy of the calibration of the factory
 *                             (src/flash.rs).
 *   0x0807a000 .. 0x0807c000  The tables of the arbitrary waves
 *                             (src/flash.rs).
 *   0x0807c000 .. 0x0807e000  The settings (src/flash.rs).
 *   0x0807e000 .. 0x08080000  The zero calibration (src/flash.rs).
 *
 * The bootloader starts whatever is at 0x08005000 if its first word looks
 * like a stack pointer, and leaves VTOR at 0x08000000: cortex-m-rt puts it
 * right, feature "set-vtor".
 */
MEMORY
{
    FLASH : ORIGIN = 0x08005000, LENGTH = 0x74000
    RAM   : ORIGIN = 0x20000000, LENGTH = 64K
}

/* The check the bootloader makes of the first word of the vector table. */
ASSERT(((ORIGIN(RAM) + LENGTH(RAM)) & 0x2ffe0000) == 0x20000000,
       "the bootloader will not start an image with this initial stack pointer");

/* DFU writes whole pages: the image has to start on a page boundary. */
ASSERT((ORIGIN(FLASH) & 0x7ff) == 0, "FLASH does not start on a 2 KB page");

/* The image must not reach the pages that this firmware saves to. */
ASSERT(ORIGIN(FLASH) + LENGTH(FLASH) <= 0x08079000,
       "FLASH reaches into the pages that this firmware saves to");
