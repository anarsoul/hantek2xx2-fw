//! The LCD of the virtual device: a frame buffer, which the window shows.

use std::convert::Infallible;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;

pub const WIDTH: u16 = 320;
pub const HEIGHT: u16 = 240;
pub const BACKLIGHT_STEP: u32 = 60;
/// What the scope starts with, and its most by the settings.
const BACKLIGHT_FULL: u32 = 600;
/// The background of the stock firmware, RGB565.
const GREY: u16 = 0x528a;

pub const PIXELS: usize = WIDTH as usize * HEIGHT as usize;

/// Row by row from the top, RGB565.
static FRAME: Mutex<[u16; PIXELS]> = Mutex::new([0; PIXELS]);
static BACKLIGHT: AtomicU32 = AtomicU32::new(0);

/// What is on the screen, and the brightness of the backlight, 0 to 1.
#[cfg_attr(not(feature = "window"), expect(dead_code))]
pub fn frame() -> ([u16; PIXELS], f32) {
    let backlight = BACKLIGHT.load(Ordering::Relaxed) as f32 / BACKLIGHT_FULL as f32;
    (*FRAME.lock().unwrap(), backlight.min(1.0))
}

pub struct Lcd;

impl Lcd {
    pub fn new() -> Self {
        FRAME.lock().unwrap().fill(GREY);
        let mut lcd = Self;
        lcd.set_backlight(BACKLIGHT_FULL);
        lcd
    }

    pub fn set_backlight(&mut self, level: u32) {
        BACKLIGHT.store(level, Ordering::Relaxed);
    }

    /// As on the scope: `top` from the top, the pixels column by column
    /// from the left, each from the bottom upwards.
    pub fn blit(&mut self, x: u16, top: u16, width: u16, height: u16, pixels: &[u16]) {
        if width == 0
            || height == 0
            || x + width > WIDTH
            || top + height > HEIGHT
            || pixels.len() != usize::from(width) * usize::from(height)
        {
            return;
        }
        let mut frame = FRAME.lock().unwrap();
        for (column, pixels) in pixels.chunks(usize::from(height)).enumerate() {
            for (row, &pixel) in pixels.iter().rev().enumerate() {
                let y = usize::from(top) + row;
                frame[y * usize::from(WIDTH) + usize::from(x) + column] = pixel;
            }
        }
    }

    pub fn read_row(&mut self, y: u16, pixels: &mut [u16]) {
        if y >= HEIGHT {
            return;
        }
        let start = usize::from(y) * usize::from(WIDTH);
        let frame = FRAME.lock().unwrap();
        for (pixel, &shown) in pixels.iter_mut().zip(&frame[start..][..usize::from(WIDTH)]) {
            *pixel = shown;
        }
    }
}

impl OriginDimensions for Lcd {
    fn size(&self) -> Size {
        Size::new(WIDTH.into(), HEIGHT.into())
    }
}

impl DrawTarget for Lcd {
    type Color = Rgb565;
    type Error = Infallible;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        let mut frame = FRAME.lock().unwrap();
        for Pixel(point, colour) in pixels {
            if (0..i32::from(WIDTH)).contains(&point.x) && (0..i32::from(HEIGHT)).contains(&point.y)
            {
                frame[point.y as usize * usize::from(WIDTH) + point.x as usize] =
                    colour.into_storage();
            }
        }
        Ok(())
    }
}
