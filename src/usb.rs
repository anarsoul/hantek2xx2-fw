//! USB: a serial port (CDC ACM), and the pins that go with the cable. See
//! "Charging" in `docs/power.md`. The driver of the peripheral is
//! `usb_driver.rs`; the stack is embassy-usb.
//!
//! The port carries what the console prints while a program has it open.
//! What comes in is dropped so far; SCPI is to take it.
//!
//! The pins, as the stock firmware drives them:
//!
//! - PC1, input: high with external power, which is the cable.
//! - PC15: the pull-up of D+. Off for 200 ms at start and on from then
//!   on, cable or not; the stock firmware has it follow PC1.
//! - PC0: low from the moment a host gave the device an address until the
//!   cable is pulled, high otherwise. A guess of the docs that it chooses
//!   the charge current.
//! - PC2: low.

use core::sync::atomic::{AtomicBool, Ordering};

use embassy_executor::InterruptExecutor;
use embassy_futures::join::{join, join5};
use embassy_stm32::Peri;
use embassy_stm32::gpio::{Input, Level, Output, Pull, Speed};
use embassy_stm32::interrupt;
use embassy_stm32::interrupt::{InterruptExt, Priority};
use embassy_stm32::peripherals::{PA11, PA12, PC0, PC1, PC2, PC15, USB};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::pipe::Pipe;
use embassy_time::{Duration, Instant, Ticker, Timer};
use embassy_usb::class::cdc_acm::{CdcAcmClass, State};
use embassy_usb::{Builder, Config, Handler};

use crate::println;
use crate::usb_driver::{self, Driver};

/// A test number of pid.codes, for devices that are not given away. To
/// be replaced before this firmware is.
const VENDOR_ID: u16 = 0x1209;
const PRODUCT_ID: u16 = 0x0001;

/// Bytes of an endpoint packet at full speed.
const PACKET: usize = 64;

/// How long the pull-up of D+ is off at start, for the host to see the
/// device gone after the bootloader or a reset. The stock time.
const DETACH: Duration = Duration::from_millis(200);
/// How often the cable is looked at.
const CABLE_PERIOD: Duration = Duration::from_millis(50);

/// Console output on its way to the host. What does not fit is lost.
static LOG: Pipe<CriticalSectionRawMutex, 1024> = Pipe::new();
/// A program has the port open: the host set DTR.
static OPEN: AtomicBool = AtomicBool::new(false);
/// External power is there.
static EXTERNAL: AtomicBool = AtomicBool::new(false);
/// A host gave the device an address since the cable was put in.
static HOST: AtomicBool = AtomicBool::new(false);

/// Takes console output for the host. Does not wait: what the port has
/// no room for is dropped, and all of it while nobody has the port open.
pub fn log(mut bytes: &[u8]) {
    if !OPEN.load(Ordering::Relaxed) {
        return;
    }
    while !bytes.is_empty() {
        match LOG.try_write(bytes) {
            Ok(n) => bytes = &bytes[n..],
            Err(_) => return,
        }
    }
}

/// Whether there is external power, as of the last look at PC1. False
/// until the task has run once.
pub fn external_power() -> bool {
    EXTERNAL.load(Ordering::Relaxed)
}

pub struct Pins {
    pub usb: Peri<'static, USB>,
    pub dp: Peri<'static, PA12>,
    pub dm: Peri<'static, PA11>,
    pub pull_up: Peri<'static, PC15>,
    pub external: Peri<'static, PC1>,
    pub charge: Peri<'static, PC0>,
    pub charge_low: Peri<'static, PC2>,
}

/// Told by the USB stack what the host does.
struct Events;

impl Handler for Events {
    fn addressed(&mut self, addr: u8) {
        HOST.store(true, Ordering::Relaxed);
        println!("usb: address {}", addr);
    }

    fn configured(&mut self, configured: bool) {
        println!("usb: configured = {}", configured);
    }

    fn suspended(&mut self, suspended: bool) {
        println!("usb: suspended = {}", suspended);
    }
}

/// Runs the USB task from an interrupt, above everything the main
/// executor runs and below the interrupt of USB itself and the power
/// key. The host waits some milliseconds for an answer at places, most
/// of all for the new address to be in force after it set one, and the
/// tasks of the main executor take longer than that over a capture or a
/// line of text on the screen. Seen on a device: from the main executor
/// the host got as far as setting the address, and no further. UART4
/// is not connected to anything on the board; only its interrupt is
/// used.
static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
unsafe fn UART4() {
    // SAFETY: this is the interrupt the executor was started with.
    unsafe { EXECUTOR.on_interrupt() }
}

/// Starts USB.
pub fn start(pins: Pins) {
    interrupt::UART4.set_priority(Priority::P9);
    let spawner = EXECUTOR.start(interrupt::UART4);
    spawner.spawn(task(pins).unwrap());
}

#[embassy_executor::task]
async fn task(pins: Pins) {
    let mut pull_up = Output::new(pins.pull_up, Level::Low, Speed::Low);
    let external = Input::new(pins.external, Pull::Down);
    let mut charge = Output::new(pins.charge, Level::High, Speed::Low);
    let _charge_low = Output::new(pins.charge_low, Level::Low, Speed::Low);

    let mut config = Config::new(VENDOR_ID, PRODUCT_ID);
    config.manufacturer = Some("hantek2xx2-fw");
    config.product = Some("Hantek 2xx2 oscilloscope");
    // What a host gives without asking: the battery charges from it.
    config.max_power = 500;

    let mut config_descriptor = [0; 128];
    let mut bos_descriptor = [0; 16];
    let mut control = [0; 64];
    let mut state = State::new();
    let mut events = Events;

    // Below the power key, which is to work whatever USB does (see
    // `power::start`), and above everything else: the driver has to
    // answer a SETUP packet before the host goes on.
    interrupt::USB_LP_CAN1_RX0.set_priority(Priority::P8);
    let driver = Driver::new(pins.usb, pins.dp, pins.dm);
    let mut builder = Builder::new(
        driver,
        config,
        &mut config_descriptor,
        &mut bos_descriptor,
        &mut [],
        &mut control,
    );
    builder.handler(&mut events);
    let class = CdcAcmClass::new(&mut builder, &mut state, PACKET as u16);
    let (mut sender, mut receiver, control_changed) = class.split_with_control();

    // For the battery task, which must not take a device without a
    // battery for one with an empty battery.
    EXTERNAL.store(external.is_high(), Ordering::Relaxed);

    // The pull-up is on before the USB peripheral is let out of its
    // reset, which `build` does, and stays on. A precaution: without it
    // a host pulls both lines low, which is a bus reset for as long as
    // it lasts. Whether that would do harm was not tried.
    Timer::after(DETACH).await;
    pull_up.set_high();
    let mut device = builder.build();

    // The pins of the cable, and what there is to tell of the bus.
    let cable = async {
        let mut ticker = Ticker::every(CABLE_PERIOD);
        let mut storm_told = false;
        let mut resets = 0;
        let mut told = Instant::now();
        loop {
            usb_driver::watch(&mut storm_told);
            let now = usb_driver::resets();
            if now != resets && told.elapsed() >= Duration::from_secs(1) {
                resets = now;
                told = Instant::now();
                usb_driver::print_state();
            }

            let on = external.is_high();
            if on != EXTERNAL.swap(on, Ordering::Relaxed) {
                println!("usb: external power = {}", on);
            }
            if !on {
                HOST.store(false, Ordering::Relaxed);
            }
            charge.set_level((!HOST.load(Ordering::Relaxed)).into());
            ticker.next().await;
        }
    };

    // Whether a program has the port open.
    let open = async {
        loop {
            control_changed.control_changed().await;
            let dtr = control_changed.dtr();
            if dtr != OPEN.swap(dtr, Ordering::Relaxed) {
                if dtr {
                    // Nothing old to a new reader.
                    LOG.clear();
                }
                println!("usb: port open = {}", dtr);
            }
        }
    };

    // Console output to the host.
    let send = async {
        // One byte less than a packet: a transfer that ends with a full
        // packet is not over for the host until an empty one follows.
        let mut packet = [0; PACKET - 1];
        loop {
            sender.wait_connection().await;
            loop {
                let n = LOG.read(&mut packet).await;
                if sender.write_packet(&packet[..n]).await.is_err() {
                    break;
                }
            }
        }
    };

    // What the host sends: read, so that it does not wait, and dropped.
    let receive = async {
        let mut packet = [0; PACKET];
        loop {
            receiver.wait_connection().await;
            while receiver.read_packet(&mut packet).await.is_ok() {}
        }
    };

    join5(
        device.run(),
        join(cable, usb_driver::reset_gate()),
        open,
        send,
        receive,
    )
    .await;
}
