//! The LCD: 240 by 320, on a 16-bit 8080 bus made by the FSMC. See
//! `docs/display.md`.
//!
//! Set up as the stock firmware does it, and with its coordinates: x is 0
//! to 319 from the left, y is 0 to 239 from the **bottom**, and the panel
//! takes its pixels column by column, upwards.

use core::convert::Infallible;
use core::sync::atomic::{Ordering, compiler_fence};
use embassy_stm32::Peri;

use embassy_stm32::gpio::{AfType, AfioRemap, AnyPin, Flex, Level, Output, OutputType, Speed};
use embassy_stm32::pac;
use embassy_stm32::pac::bdma::regs::{Cr as DmaCr, Ndtr};
use embassy_stm32::pac::fsmc::regs::{Bcr, Btr};
use embassy_stm32::peripherals::{PA8, PB9, PD3, TIM1};
use embassy_stm32::time::Hertz;
use embassy_stm32::timer::low_level::CountingMode;
use embassy_stm32::timer::simple_pwm::{PwmPin, SimplePwm};
use embassy_time::Duration;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

use crate::println;
use crate::time;

pub const WIDTH: u16 = 320;
pub const HEIGHT: u16 = 240;

/// What the screen is cleared to, RGB565: what is behind the traces.
const BLACK: u16 = 0;

/// Bank 1 of the FSMC. A16 is the command or data line, and on a bus of
/// 16 bits it is bit 17 of the address.
const COMMAND: *mut u16 = 0x6000_0000 as *mut u16;
const DATA: *mut u16 = 0x6002_0000 as *mut u16;

/// 72 MHz / 651, the period the stock firmware has on TIM1.
const BACKLIGHT_HZ: u32 = 110_600;
/// What the setting `BKLight` of the stock firmware gives for each of its
/// ten steps, of 651.
pub const BACKLIGHT_STEP: u32 = 60;
/// The brightness when dimmed, as in the stock firmware: half of the
/// lowest one that can be set.
pub const BACKLIGHT_DIMMED: u32 = 30;
const BACKLIGHT_PERIOD: u32 = 651;

/// The set-up of the stock firmware for a panel that answers `0x9341` to
/// command `d3`, an ILI9341. A command, the number of its parameters, the
/// parameters.
const INIT_ILI9341: &[u8] = &[
    0xcf, 3, 0x00, 0x81, 0x30, //
    0xed, 4, 0x64, 0x03, 0x12, 0x81, //
    0xe8, 3, 0x85, 0x10, 0x78, //
    0xcb, 5, 0x39, 0x2c, 0x00, 0x34, 0x02, //
    0xf7, 1, 0x20, //
    0xea, 2, 0x00, 0x00, //
    0xb1, 2, 0x00, 0x1b, //
    0xb6, 2, 0x0a, 0xa2, //
    0xc0, 1, 0x35, //
    0xc1, 1, 0x11, //
    0xc5, 2, 0x45, 0x45, //
    0xc7, 1, 0xa2, //
    0xf2, 1, 0x00, //
    0x26, 1, 0x01, //
    0xe0, 15, 0x0f, 0x26, 0x24, 0x0b, 0x0e, 0x09, 0x54, 0xa8, 0x46, 0x0c, 0x17, 0x09, 0x0f, 0x07,
    0x00, //
    0xe1, 15, 0x00, 0x19, 0x1b, 0x04, 0x10, 0x07, 0x2a, 0x47, 0x39, 0x03, 0x06, 0x06, 0x30, 0x38,
    0x0f, //
    0x36, 1, 0xc8, //
    0x2a, 4, 0x00, 0x00, 0x01, 0x3f, //
    0x2b, 4, 0x00, 0x00, 0x00, 0xef, //
    0x3a, 1, 0x55, //
];

/// The set-up for any other panel, by its commands an ST7789V.
const INIT_OTHER: &[u8] = &[
    0xd0, 2, 0xa4, 0x81, //
    0x3a, 1, 0x05, //
    0xbb, 1, 0x35, //
    0xe0, 14, 0xd0, 0x00, 0x02, 0x07, 0x0b, 0x1a, 0x31, 0x54, 0x40, 0x29, 0x12, 0x12, 0x12, 0x17,
    0xe1, 14, 0xd0, 0x00, 0x02, 0x07, 0x05, 0x25, 0x2d, 0x44, 0x45, 0x1c, 0x18, 0x16, 0x1c, 0x1d,
    0x36, 1, 0xc0, //
    0x2a, 4, 0x00, 0x00, 0x01, 0x3f, //
    0x2b, 4, 0x00, 0x00, 0x00, 0xef, //
];

/// DMA2 channel 1 sends composed areas to the panel, as in the stock
/// firmware ("DMA" in `docs/display.md`), with its control register but
/// for the enable bit: memory to memory, 16 bits on both sides, the
/// address of the memory counted up and that of the panel not.
const DMA_CHANNEL: usize = 0;
const DMA_CONTROL: u32 = 0x5590;
const DMA_ENABLE: u32 = 0x0001;
/// Reads of its counter before a transfer is given up: tens of ms, and
/// one takes a millisecond.
const DMA_PATIENCE: u32 = 200_000;

const SLEEP_OUT: u8 = 0x11;
const DISPLAY_ON: u8 = 0x29;
const COLUMN_ADDRESS: u8 = 0x2a;
const PAGE_ADDRESS: u8 = 0x2b;
const MEMORY_WRITE: u8 = 0x2c;
const READ_DISPLAY_ID: u8 = 0x04;
const READ_ID4: u8 = 0xd3;
const MEMORY_READ: u8 = 0x2e;

/// The timing of the stock firmware: address set-up 2 and data 5 periods
/// of HCLK, for reads and writes alike.
const TIMING: u32 = 0x1000_0502;
/// For reading the memory of the panel, which an ST7789V gives 355 ns
/// after the read strobe went low at the earliest and wants the strobe
/// high for 90 ns between two: address set-up 15 and data 40 periods.
const TIMING_MEMORY_READ: u32 = 0x1000_280f;

pub struct Pins {
    /// PD14, PD15, PD0, PD1, PE7 to PE15, PD8, PD9, PD10 (D0 to D15), PD4
    /// (NOE), PD5 (NWE), PD7 (NE1), PD11 (A16).
    pub bus: [Peri<'static, AnyPin>; 20],
    pub reset: Peri<'static, PD3>,
    /// High before anything else: guessed to be the supply of the panel.
    pub supply: Peri<'static, PB9>,
    pub backlight: Peri<'static, PA8>,
    pub backlight_timer: Peri<'static, TIM1>,
}

pub struct Lcd {
    _bus: [Flex<'static>; 20],
    reset: Output<'static>,
    _supply: Output<'static>,
    backlight: SimplePwm<'static, TIM1>,
    /// The DMA did not finish a transfer once.
    dma_stuck: bool,
}

fn command(value: u8) {
    // SAFETY: the address of the panel, mapped by `Lcd::new`.
    unsafe { COMMAND.write_volatile(value as u16) }
}

fn data(value: u16) {
    // SAFETY: as above.
    unsafe { DATA.write_volatile(value) }
}

fn read16() -> u16 {
    // SAFETY: as above.
    unsafe { DATA.read_volatile() }
}

fn read() -> u8 {
    read16() as u8
}

impl Lcd {
    /// Starts the panel and clears it to black. The backlight is left off
    /// for `ui::run` to turn on when the first screen is drawn. Takes
    /// about 0.6 s, as it does in the stock firmware.
    pub async fn new(pins: Pins) -> Self {
        let supply = Output::new(pins.supply, Level::High, Speed::Low);
        time::after(Duration::from_millis(100)).await;

        let bus = pins.bus.map(|pin| {
            let mut pin = Flex::new(pin);
            pin.set_as_af_unchecked(AfType::output(OutputType::PushPull, Speed::VeryHigh));
            pin
        });
        pac::RCC.ahbenr().modify(|w| {
            w.set_fsmcen(true);
            w.set_dma2en(true);
        });
        let dma = pac::DMA2.ch(DMA_CHANNEL);
        dma.cr().write_value(DmaCr(DMA_CONTROL));
        dma.par().write_value(DATA as u32);
        // The values of the stock firmware. BTR first: BCR enables the
        // bank. SRAM, 16 bits, writes allowed.
        pac::FSMC.btr(0).write_value(Btr(TIMING));
        pac::FSMC.bcr(0).write_value(Bcr(0x0000_1059));

        let mut lcd = Self {
            _bus: bus,
            reset: Output::new(pins.reset, Level::High, Speed::Low),
            _supply: supply,
            backlight: SimplePwm::new(
                pins.backlight_timer,
                // PA8 is where TIM1 has channel 1 without a remap.
                Some(PwmPin::<_, _, AfioRemap<0>>::new(
                    pins.backlight,
                    OutputType::PushPull,
                )),
                None,
                None,
                None,
                Hertz(BACKLIGHT_HZ),
                CountingMode::EdgeAlignedUp,
            ),
            dma_stuck: false,
        };

        lcd.reset_pulse().await;

        // The stock firmware asks `d3` and takes the third and fourth
        // byte. `04` is asked as well, for the log: an ST7789V does not
        // answer `d3`.
        command(READ_ID4);
        let id4 = [read(), read(), read(), read()];
        let id = (id4[2] as u16) << 8 | id4[3] as u16;
        command(READ_DISPLAY_ID);
        let id1 = [read(), read(), read(), read()];
        println!("LCD_ID = {:#06x} (d3: {:02x?}, 04: {:02x?})", id, id4, id1);

        lcd.reset_pulse().await;

        let mut init = if id == 0x9341 {
            INIT_ILI9341
        } else {
            INIT_OTHER
        };
        while let [cmd, n, rest @ ..] = init {
            let (parameters, rest) = rest.split_at(*n as usize);
            command(*cmd);
            for &p in parameters {
                data(p as u16);
            }
            init = rest;
        }
        command(SLEEP_OUT);
        time::after(Duration::from_millis(120)).await;
        command(DISPLAY_ON);

        lcd.fill(0, 0, WIDTH - 1, HEIGHT - 1, BLACK);
        lcd
    }

    async fn reset_pulse(&mut self) {
        self.reset.set_low();
        time::after(Duration::from_millis(100)).await;
        self.reset.set_high();
        time::after(Duration::from_millis(100)).await;
    }

    /// The brightness, 0 to 651. The stock firmware uses 60 to 600, and
    /// 30 when dimmed.
    pub fn set_backlight(&mut self, level: u32) {
        let mut channel = self.backlight.ch1();
        channel.set_duty_cycle_fraction(level.min(BACKLIGHT_PERIOD), BACKLIGHT_PERIOD);
        channel.enable();
    }

    /// Writes an area that was composed elsewhere. `top` is from the top
    /// of the screen; `pixels` are in the order of the panel: column by
    /// column from the left, each from the bottom upwards. Nothing is
    /// drawn if the area is not wholly on the screen, or the pixels are
    /// not as many as it has, or more than the DMA counts.
    ///
    /// The DMA sends them, and goes on after this has returned: the
    /// pixels are to be left as they are until something else was drawn,
    /// which waits for it. A wrong picture is all that comes of it if
    /// they are not, since the DMA only reads the memory: that is why
    /// this is not `unsafe`. `ui::strip::Pair`, the one caller, keeps to
    /// it by its type.
    pub fn blit(&mut self, x: u16, top: u16, width: u16, height: u16, pixels: &[u16]) {
        if width == 0
            || height == 0
            || x + width > WIDTH
            || top + height > HEIGHT
            || pixels.len() != width as usize * height as usize
            || pixels.len() > 0xffff
        {
            return;
        }
        self.set_window(x, HEIGHT - top - height, x + width - 1, HEIGHT - 1 - top);
        if self.dma_stuck {
            for &pixel in pixels {
                data(pixel);
            }
            return;
        }
        let dma = pac::DMA2.ch(DMA_CHANNEL);
        dma.mar().write_value(pixels.as_ptr() as u32);
        dma.ndtr().write_value(Ndtr(pixels.len() as u32));
        // The compiler may move plain writes, as those of the pixels, past
        // a volatile one: here they have to be in the memory before the
        // DMA reads it.
        compiler_fence(Ordering::SeqCst);
        dma.cr().write_value(DmaCr(DMA_CONTROL | DMA_ENABLE));
    }

    /// Reads a row of the screen, `y` from the top, out of the memory of
    /// the panel: for a picture of the screen. Slow: every pixel is asked
    /// for by itself, with a slower bus.
    ///
    /// A pixel comes as two words after one that means nothing: red in
    /// bits 15 to 11 and green in bits 7 to 2 of the first, blue in bits
    /// 15 to 11 of the second. That is how the panel gives its 18 bits on
    /// a bus of 16, whatever the format of the writes.
    pub fn read_row(&mut self, y: u16, pixels: &mut [u16]) {
        if y >= HEIGHT {
            return;
        }
        // Before the timing changes under it.
        self.wait();
        pac::FSMC.btr(0).write_value(Btr(TIMING_MEMORY_READ));
        for (x, pixel) in (0..WIDTH).zip(pixels.iter_mut()) {
            self.set_window(x, HEIGHT - 1 - y, x, HEIGHT - 1 - y);
            command(MEMORY_READ);
            let _ = read16();
            let (first, second) = (read16(), read16());
            *pixel = first & 0xf800 | (first & 0x00fc) << 3 | second >> 11;
        }
        pac::FSMC.btr(0).write_value(Btr(TIMING));
    }

    /// Waits until the DMA has sent what `blit` gave it, and turns it
    /// off. Everything that writes to the panel begins with this, by
    /// way of `set_window`: a write in between would get into the area
    /// that is being sent. A millisecond at the most.
    ///
    /// A DMA that does not come to an end, which was not seen, is not
    /// waited for longer than `DMA_PATIENCE` and not used again: the
    /// processor writes the pixels itself from then on.
    fn wait(&mut self) {
        let dma = pac::DMA2.ch(DMA_CHANNEL);
        if dma.cr().read().0 & DMA_ENABLE != 0 {
            let mut left = DMA_PATIENCE;
            while dma.ndtr().read().0 & 0xffff != 0 && left != 0 {
                left -= 1;
            }
            dma.cr().write_value(DmaCr(DMA_CONTROL));
            // And the pixels that are composed next only now.
            compiler_fence(Ordering::SeqCst);
            if left == 0 {
                self.dma_stuck = true;
                println!("LCD: the DMA did not finish, not used any more");
            }
        }
    }

    /// Makes what is written next fill x0 to x1 and y0 to y1, both ends
    /// included, column by column from the left, each from y0 upwards.
    fn set_window(&mut self, x0: u16, y0: u16, x1: u16, y1: u16) {
        self.wait();
        command(PAGE_ADDRESS);
        for v in [x0 >> 8, x0 & 0xff, x1 >> 8, x1 & 0xff] {
            data(v);
        }
        command(COLUMN_ADDRESS);
        for v in [y0 >> 8, y0 & 0xff, y1 >> 8, y1 & 0xff] {
            data(v);
        }
        command(MEMORY_WRITE);
    }

    /// Fills x0 to x1 and y0 to y1, both ends included. Nothing is drawn
    /// if any of it is off the screen.
    fn fill(&mut self, x0: u16, y0: u16, x1: u16, y1: u16, colour: u16) {
        if x0 > x1 || y0 > y1 || x1 >= WIDTH || y1 >= HEIGHT {
            return;
        }
        self.set_window(x0, y0, x1, y1);
        let pixels = (x1 - x0 + 1) as u32 * (y1 - y0 + 1) as u32;
        for _ in 0..pixels {
            data(colour);
        }
    }
}

/// The most pixels of an area that is drawn in one window: more than a
/// character of the largest font used.
const AREA_PIXELS: usize = 256;

/// For embedded-graphics, whose coordinates are the usual ones: (0, 0) is
/// the top left and y goes down. Filled rectangles are fast, and so are
/// areas of up to `AREA_PIXELS` pixels that are wholly on the screen,
/// which is how text with a background comes, a character at a time: the
/// panel takes its pixels column by column and embedded-graphics hands
/// them out row by row, so they are put in order first. Everything else
/// goes pixel by pixel with a window of its own for each, a dozen bus
/// writes a pixel.
impl OriginDimensions for Lcd {
    fn size(&self) -> Size {
        Size::new(WIDTH as u32, HEIGHT as u32)
    }
}

impl DrawTarget for Lcd {
    type Color = Rgb565;
    type Error = Infallible;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        for Pixel(point, colour) in pixels {
            if (0..WIDTH as i32).contains(&point.x) && (0..HEIGHT as i32).contains(&point.y) {
                let (x, y) = (point.x as u16, HEIGHT - 1 - point.y as u16);
                self.set_window(x, y, x, y);
                data(colour.into_storage());
            }
        }
        Ok(())
    }

    fn fill_contiguous<I>(&mut self, area: &Rectangle, colours: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Self::Color>,
    {
        let (width, height) = (area.size.width as usize, area.size.height as usize);
        let bottom_right = area.bottom_right();
        let Some(bottom_right) = bottom_right.filter(|_| {
            width * height <= AREA_PIXELS && area.intersection(&self.bounding_box()) == *area
        }) else {
            return self.draw_iter(
                area.points()
                    .zip(colours)
                    .map(|(point, colour)| Pixel(point, colour)),
            );
        };
        let mut pixels = [0u16; AREA_PIXELS];
        for (pixel, colour) in pixels[..width * height].iter_mut().zip(colours) {
            *pixel = colour.into_storage();
        }
        self.set_window(
            area.top_left.x as u16,
            HEIGHT - 1 - bottom_right.y as u16,
            bottom_right.x as u16,
            HEIGHT - 1 - area.top_left.y as u16,
        );
        // Column by column, each from the bottom.
        for column in 0..width {
            for row in (0..height).rev() {
                data(pixels[row * width + column]);
            }
        }
        Ok(())
    }

    fn fill_solid(&mut self, area: &Rectangle, colour: Self::Color) -> Result<(), Self::Error> {
        let area = area.intersection(&self.bounding_box());
        if let Some(bottom_right) = area.bottom_right() {
            self.fill(
                area.top_left.x as u16,
                HEIGHT - 1 - bottom_right.y as u16,
                bottom_right.x as u16,
                HEIGHT - 1 - area.top_left.y as u16,
                colour.into_storage(),
            );
        }
        Ok(())
    }
}
