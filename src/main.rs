//! Open firmware for the Hantek 2C42, 2C72, 2D42 and 2D72.
//!
//! Started by Hantek's bootloader at `0x08005000`, see `memory.x` and
//! `docs/bootloader.md`. What is known of the hardware is in `docs/`.

#![no_std]
#![no_main]

mod adc;
mod awg;
mod battery;
mod buzzer;
mod calibration;
mod console;
mod cs7721;
mod cursors;
mod dmm;
mod fft;
mod flash;
mod fpga;
mod keys;
mod lcd;
mod leds;
mod link;
mod matrix;
mod mcu;
mod measure;
mod port;
mod power;
mod print;
mod record;
mod reduce;
mod scpi;
mod stack;
mod storage;
mod timebase;
mod ufm;
mod ui;
mod usb;
mod usb_driver;

use embassy_executor::Spawner;
use embassy_stm32::Config;
use embassy_stm32::gpio::{Level, Output, Speed, SwjCfg};
use embassy_stm32::rcc::{
    ADCPrescaler, AHBPrescaler, APBPrescaler, Hse, HseMode, LsConfig, Pll, PllMul, PllPreDiv,
    PllSource, Sysclk,
};
use embassy_stm32::time::Hertz;

/// The version of the firmware, from `git describe`: see `build.rs`.
pub const VERSION: &str = env!("FW_VERSION");

/// The clocks of the stock firmware, see "The clock" in `docs/README.md`:
/// an 8 MHz crystal, PLL times 9, SYSCLK, HCLK and PCLK2 72 MHz, PCLK1
/// 36 MHz, the ADC 9 MHz.
fn config() -> Config {
    let mut config = Config::default();
    config.rcc.hse = Some(Hse {
        freq: Hertz::mhz(8),
        mode: HseMode::Oscillator,
    });
    config.rcc.pll = Some(Pll {
        src: PllSource::HSE,
        prediv: PllPreDiv::DIV1,
        mul: PllMul::MUL9,
    });
    config.rcc.sys = Sysclk::PLL1_P;
    config.rcc.ahb_pre = AHBPrescaler::DIV1;
    config.rcc.apb1_pre = APBPrescaler::DIV2;
    config.rcc.apb2_pre = APBPrescaler::DIV1;
    config.rcc.adc_pre = ADCPrescaler::DIV8;
    // Neither the RTC nor the watchdog is used, so embassy is not to turn
    // the LSI on, as it would.
    config.rcc.ls = LsConfig::off();
    // JTAG off, SWD kept: frees PB4 for the FPGA.
    config.swj = SwjCfg::SwdOnly;
    // Leaves DBG_STANDBY clear, as the stock firmware does. With it set
    // standby is not the real thing: the core keeps its supply, and the
    // device restarted where it should have turned off.
    config.enable_debug_during_sleep = false;
    config
}

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    stack::paint();
    let p = embassy_stm32::init(config());

    // Keeps the supply of the board on. Dropping an `Output` turns the pin
    // back into an input, so every pin here is held until `main` ends,
    // which it does not.
    let _supply = Output::new(p.PE1, Level::High, Speed::Low);

    // Chip select of the FPGA's configuration port, low active, which can
    // erase the FPGA for good: see "Read this first" in `docs/README.md`.
    // Set high here, before anything else, and given to `ufm::Port`,
    // which can only read the calibration with it. The other chip
    // select, PA4, is set high too until `link::Link` takes both,
    // further down.
    let fpga_config = ufm::Port::new(Output::new(p.PB4, Level::High, Speed::VeryHigh));
    let fpga_cs = Output::new(p.PA4, Level::High, Speed::VeryHigh);

    console::init(p.USART1, p.PA9);
    println!();
    println!("hantek2xx2-fw {}", VERSION);

    let mcu = mcu::detect();
    println!("j_id = {}: {:?}", mcu.j_id, mcu.kind);
    power::print_reset_cause();

    storage::init();
    if let Some(saved) = storage::settings() {
        buzzer::set_sound(saved.sound);
    }

    power::start(spawner, p.PA0);
    spawner.spawn(
        battery::task(
            adc::Pins {
                adc: p.ADC1,
                battery: p.PC5,
                charging: p.PB7,
            },
            mcu.kind,
        )
        .unwrap(),
    );
    let above = usb::start(usb::Pins {
        usb: p.USB,
        dp: p.PA12,
        dm: p.PA11,
        pull_up: p.PC15,
        external: p.PC1,
        charge: p.PC0,
        charge_low: p.PC2,
    });
    spawner.spawn(buzzer::task(p.TIM8, p.PC7).unwrap());
    spawner.spawn(scpi::task().unwrap());
    // Above the main executor, so that the screen and the scope do not
    // hold a scan up.
    above.spawn(
        keys::task(matrix::Pins {
            rows: [
                p.PD13.into(),
                p.PD12.into(),
                p.PC3.into(),
                p.PB14.into(),
                p.PB13.into(),
            ],
            columns: [p.PB6.into(), p.PB5.into(), p.PC6.into(), p.PB12.into()],
        })
        .unwrap(),
    );

    let lcd = lcd::Lcd::new(lcd::Pins {
        bus: [
            p.PD14.into(),
            p.PD15.into(),
            p.PD0.into(),
            p.PD1.into(),
            p.PE7.into(),
            p.PE8.into(),
            p.PE9.into(),
            p.PE10.into(),
            p.PE11.into(),
            p.PE12.into(),
            p.PE13.into(),
            p.PE14.into(),
            p.PE15.into(),
            p.PD8.into(),
            p.PD9.into(),
            p.PD10.into(),
            p.PD4.into(),
            p.PD5.into(),
            p.PD7.into(),
            p.PD11.into(),
        ],
        reset: p.PD3,
        supply: p.PB9,
        backlight: p.PA8,
        backlight_timer: p.TIM1,
    })
    .await;

    spawner.spawn(
        fpga::task(
            link::Pins {
                spi: p.SPI1,
                sck: p.PA5,
                miso: p.PA6,
                mosi: p.PA7,
                cs: fpga_cs,
                config: fpga_config,
            },
            leds::Leds::new(p.PE5, p.PE3),
        )
        .unwrap(),
    );

    // After the LCD, whose timer has the wave of the multimeter.
    spawner.spawn(
        dmm::task(cs7721::Pins {
            usart: p.USART2,
            rx: p.PA3,
            data: p.PE0,
            clock: p.PC4,
            latch_a: p.PE6,
            latch_b: p.PB0,
            wave: p.PB15,
        })
        .unwrap(),
    );

    ui::run(lcd, mcu).await
}
