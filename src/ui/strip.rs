//! A strip of the screen that is composed in RAM and sent to the panel
//! whole, so that nothing half drawn is ever seen. See "Rendering" in
//! `design/ui.md`.
//!
//! The screen has no frame buffer: 64 KB of RAM do not hold one. A strip
//! is 16 columns of the area of the traces, 6400 bytes.

use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;

use super::theme::{AREA_HEIGHT, AREA_TOP};
use crate::lcd::{self, Lcd};

/// For text, which embedded-graphics draws: pixel by pixel, those that
/// are in the strip.
impl OriginDimensions for Strip {
    fn size(&self) -> Size {
        Size::new(u32::from(lcd::WIDTH), u32::from(lcd::HEIGHT))
    }
}

impl DrawTarget for Strip {
    type Color = Rgb565;
    type Error = core::convert::Infallible;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        for Pixel(point, colour) in pixels {
            self.pixel(point.x, point.y, colour);
        }
        Ok(())
    }
}

/// Columns of a strip.
pub const WIDTH: i32 = 16;
/// Strips of the screen.
pub const COUNT: i32 = lcd::WIDTH as i32 / WIDTH;

const HEIGHT: usize = AREA_HEIGHT as usize;

/// The pixels are kept in the order the panel takes them: column by
/// column from the left, each from the bottom upwards. What is drawn is
/// given in the coordinates of the screen; what is not in the strip is
/// left out.
pub struct Strip {
    /// The first column, on the screen.
    x: i32,
    pixels: [u16; WIDTH as usize * HEIGHT],
}

impl Strip {
    pub const fn new() -> Self {
        Self {
            x: 0,
            pixels: [0; WIDTH as usize * HEIGHT],
        }
    }

    /// The first `N` pixels as memory for something else than a strip.
    /// For one that the DMA is not sending; `start` begins it anew
    /// before it is drawn.
    fn scratch<const N: usize>(&mut self) -> &mut [u16; N] {
        const { assert!(N <= WIDTH as usize * HEIGHT) };
        // Does not fail: the size is checked above.
        self.pixels.first_chunk_mut::<N>().unwrap()
    }

    /// Begins the strip whose first column is `x`, all of one colour.
    pub fn start(&mut self, x: i32, colour: Rgb565) {
        self.x = x;
        self.pixels.fill(colour.into_storage());
    }

    /// The columns of the screen that are in the strip.
    pub fn columns(&self) -> core::ops::Range<i32> {
        self.x..self.x + WIDTH
    }

    pub fn pixel(&mut self, x: i32, y: i32, colour: Rgb565) {
        self.line(x, y, y + 1, colour);
    }

    /// The rows `top` to `bottom`, without `bottom`, of column `x`.
    pub fn line(&mut self, x: i32, top: i32, bottom: i32, colour: Rgb565) {
        let column = x - self.x;
        let (top, bottom) = (
            (top - AREA_TOP).max(0),
            (bottom - AREA_TOP).min(AREA_HEIGHT),
        );
        if !(0..WIDTH).contains(&column) || top >= bottom {
            return;
        }
        let first = column as usize * HEIGHT;
        self.pixels[first + HEIGHT - bottom as usize..first + HEIGHT - top as usize]
            .fill(colour.into_storage());
    }

    /// The pixels of column `x` that have their bit set in `rows`: bit 0
    /// of the first byte is the top row of the area.
    pub fn dots(&mut self, x: i32, rows: &[u8; HEIGHT / 8], colour: Rgb565) {
        let column = x - self.x;
        if !(0..WIDTH).contains(&column) {
            return;
        }
        // The bottom row is the first pixel of a column.
        let last = column as usize * HEIGHT + HEIGHT - 1;
        for (n, &byte) in rows.iter().enumerate() {
            let mut bits = byte;
            while bits != 0 {
                let row = n * 8 + bits.trailing_zeros() as usize;
                self.pixels[last - row] = colour.into_storage();
                bits &= bits - 1;
            }
        }
    }

    /// Whether any of the columns `left` to `right`, without `right`,
    /// is in the strip.
    pub fn has(&self, left: i32, right: i32) -> bool {
        left < self.x + WIDTH && right > self.x
    }

    /// Has the DMA send the strip, which goes on after this returns:
    /// the strip is to be left alone until another one was sent. Only
    /// through `Pair`, which keeps to that.
    fn send(&self, lcd: &mut Lcd) {
        lcd.blit(
            self.x as u16,
            AREA_TOP as u16,
            WIDTH as u16,
            AREA_HEIGHT as u16,
            &self.pixels,
        );
    }
}

/// Two strips: one is composed while the DMA sends the other. The one
/// that was sent last is not given out until the other was sent, which
/// waits for the DMA (`Lcd::blit`): what the DMA reads is not changed
/// under it.
pub struct Pair {
    strips: [Strip; 2],
    /// The one that was sent last, which the DMA may still be at.
    sent: usize,
}

impl Pair {
    pub const fn new() -> Self {
        Self {
            strips: [Strip::new(), Strip::new()],
            sent: 1,
        }
    }

    /// Begins the strip whose first column is `x`, all of one colour, in
    /// the one that was not sent last. `send` sends it.
    pub fn start(&mut self, x: i32, colour: Rgb565) -> &mut Strip {
        let strip = &mut self.strips[1 - self.sent];
        strip.start(x, colour);
        strip
    }

    /// Has the DMA send the strip that `start` gave out, and gives out
    /// the other one from then on.
    pub fn send(&mut self, lcd: &mut Lcd) {
        self.sent = 1 - self.sent;
        self.strips[self.sent].send(lcd);
    }

    /// The first `N` pixels of the strip that was not sent last, as
    /// memory for something else: nothing needs it between two redraws.
    pub fn scratch<const N: usize>(&mut self) -> &mut [u16; N] {
        self.strips[1 - self.sent].scratch()
    }
}
