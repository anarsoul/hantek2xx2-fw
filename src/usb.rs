//! USB: a serial port (CDC ACM), and the pins that go with the cable. See
//! "Charging" in `docs/power.md`. The driver of the peripheral is
//! `usb_driver.rs`; the stack is embassy-usb.
//!
//! The port is the remote control: what comes in goes to `scpi`, and its
//! replies go out. It carries what the console prints too, while a
//! program has it open, if `set_logging` turned that on; lines of the
//! console and replies are then mixed.
//!
//! The pins, as the stock firmware drives them:
//!
//! - PC1, input: high with external power, which is the cable.
//! - PC15: the pull-up of D+. Off at start, for 200 ms at the least and
//!   until `fpga::task` told what the device is (`identify`), and on
//!   from then on, cable or not; the stock firmware has it follow PC1.
//! - PC0: low from the moment a host gave the device an address until the
//!   cable is pulled, high otherwise. A guess of the docs that it chooses
//!   the charge current.
//! - PC2: low.

use core::fmt::Write as _;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use embassy_executor::{InterruptExecutor, SendSpawner};
use embassy_futures::join::{join, join5};
use embassy_futures::select::{Either3, select3};
use embassy_stm32::Peri;
use embassy_stm32::gpio::{Input, Level, Output, Pull, Speed};
use embassy_stm32::interrupt;
use embassy_stm32::interrupt::{InterruptExt, Priority};
use embassy_stm32::peripherals::{PA11, PA12, PC0, PC1, PC2, PC15, USB};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::pipe::Pipe;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Instant, Ticker, Timer, with_timeout};
use embassy_usb::class::cdc_acm::{CdcAcmClass, State};
use embassy_usb::{Builder, Config, Handler};

use crate::calibration::Serial;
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
/// How long the device stays off the bus for `identify`, which comes
/// 0.7 s after the start (seen on a device). Far longer than that: it is
/// for an FPGA that hangs, and USB is to work then too, without the
/// serial number.
const IDENTITY_TIMEOUT: Duration = Duration::from_secs(5);
/// How often the cable is looked at.
const CABLE_PERIOD: Duration = Duration::from_millis(50);

/// Console output on its way to the host. What does not fit is lost.
static LOG: Pipe<CriticalSectionRawMutex, 1024> = Pipe::new();
/// What the host sent, for `scpi`. The host waits while it is full.
pub static RECEIVED: Pipe<CriticalSectionRawMutex, 128> = Pipe::new();
/// Replies of `scpi` on their way to the host.
static REPLIES: Pipe<CriticalSectionRawMutex, 256> = Pipe::new();
/// How long a reply waits for the host to take it before it is dropped.
const REPLY_PATIENCE: Duration = Duration::from_secs(2);
/// A program has the port open: the host set DTR.
static OPEN: AtomicBool = AtomicBool::new(false);
/// How often the port was opened.
static SESSION: AtomicU32 = AtomicU32::new(0);
/// Console output goes to the host too.
static LOGGING: AtomicBool = AtomicBool::new(false);
/// External power is there.
static EXTERNAL: AtomicBool = AtomicBool::new(false);
/// A host gave the device an address since the cable was put in.
static HOST: AtomicBool = AtomicBool::new(false);

/// Turns the copy of the console output to the host on or off. Off at
/// start, so that a program gets nothing but replies.
pub fn set_logging(on: bool) {
    LOGGING.store(on, Ordering::Relaxed);
}

pub fn logging() -> bool {
    LOGGING.load(Ordering::Relaxed)
}

/// A program has the port open, as far as DTR tells: not every program
/// sets it.
pub fn open() -> bool {
    OPEN.load(Ordering::Relaxed)
}

/// Another number every time a program opens the port: what is left of
/// the line of the one before is not for it.
pub fn session() -> u32 {
    SESSION.load(Ordering::Relaxed)
}

/// Sends a reply to the host, and waits until all of it is on its way.
/// False if the host did not take it in time; what was left of it, and
/// of the replies before it, is dropped then. Not by DTR: not every
/// program sets it.
pub async fn reply(mut bytes: &[u8]) -> bool {
    while !bytes.is_empty() {
        match with_timeout(REPLY_PATIENCE, REPLIES.write(bytes)).await {
            Ok(n) => bytes = &bytes[n..],
            Err(_) => {
                REPLIES.clear();
                return false;
            }
        }
    }
    true
}

/// A block that `reply_block` has the task send from where it is, and
/// whether the host took it.
struct Block(*const u8, usize);
// Safety: `reply_block` keeps the bytes borrowed until `BLOCK_SENT`.
unsafe impl Send for Block {}
static BLOCK: Signal<CriticalSectionRawMutex, Block> = Signal::new();
static BLOCK_SENT: Signal<CriticalSectionRawMutex, bool> = Signal::new();

/// Sends many bytes after the replies that were written before, and
/// waits until they are on their way. As `reply`, but the task of this
/// module takes the packets from `bytes` itself, one after the other,
/// and not through the pipe from an executor that has the screen and
/// the scope to wait for. Seen on a device: 3072 bytes take about 5 ms.
pub async fn reply_block(bytes: &[u8]) -> bool {
    BLOCK_SENT.reset();
    BLOCK.signal(Block(bytes.as_ptr(), bytes.len()));
    // Not given up here: the task reads `bytes` until it says so, and
    // it gives up by itself.
    BLOCK_SENT.wait().await
}

/// Takes console output for the host. Does not wait: what the port has
/// no room for is dropped, and all of it while nobody has the port open
/// or logging is off.
pub fn log(mut bytes: &[u8]) {
    if !OPEN.load(Ordering::Relaxed) || !LOGGING.load(Ordering::Relaxed) {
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

/// What the strings of the device descriptor are made of.
struct Identity {
    serial: Option<Serial>,
    generator: bool,
}

static IDENTITY: Signal<CriticalSectionRawMutex, Identity> = Signal::new();

/// Tells the serial number and whether there is a generator, for the
/// strings of the device descriptor, by which a host tells one device
/// from another without opening the port. The device is not on the bus
/// before this, or `IDENTITY_TIMEOUT`; later it changes nothing.
pub fn identify(serial: Option<Serial>, generator: bool) {
    IDENTITY.signal(Identity { serial, generator });
}

/// A product string: `Hantek 2C72`.
struct Product {
    text: [u8; 16],
    len: usize,
}

impl Product {
    fn as_str(&self) -> &str {
        core::str::from_utf8(&self.text[..self.len]).unwrap_or("Hantek 2xx2")
    }
}

impl core::fmt::Write for Product {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let end = self.len + s.len();
        self.text
            .get_mut(self.len..end)
            .ok_or(core::fmt::Error)?
            .copy_from_slice(s.as_bytes());
        self.len = end;
        Ok(())
    }
}

/// Starts USB, and gives the spawner of its executor: the key scan runs
/// there too, since a redraw or a read of a capture in the main executor
/// made a scan take so long that a short press was not seen (seen on a
/// device).
pub fn start(pins: Pins) -> SendSpawner {
    interrupt::UART4.set_priority(Priority::P9);
    let spawner = EXECUTOR.start(interrupt::UART4);
    spawner.spawn(task(pins).unwrap());
    spawner
}

#[embassy_executor::task]
async fn task(pins: Pins) {
    let mut pull_up = Output::new(pins.pull_up, Level::Low, Speed::Low);
    let external = Input::new(pins.external, Pull::Down);
    let mut charge = Output::new(pins.charge, Level::High, Speed::Low);
    let _charge_low = Output::new(pins.charge_low, Level::Low, Speed::Low);

    // For the battery task, which must not take a device without a
    // battery for one with an empty battery.
    EXTERNAL.store(external.is_high(), Ordering::Relaxed);

    // Off the bus, the pull-up of D+ off, until it is known what the
    // strings are to say: a host reads them once, when the device
    // appears.
    let (_, identity) = join(
        Timer::after(DETACH),
        with_timeout(IDENTITY_TIMEOUT, IDENTITY.wait()),
    )
    .await;
    let identity = identity.unwrap_or_else(|_| {
        println!("usb: not told what the device is, no serial number");
        Identity {
            serial: None,
            generator: false,
        }
    });
    let serial = identity.serial.as_ref().map(|s| s.as_str());
    let (letter, digit) = crate::fpga::model(identity.generator, serial.unwrap_or(""));
    let mut product = Product {
        text: [0; 16],
        len: 0,
    };
    let _ = write!(product, "Hantek 2{}{}2", letter, digit);

    let mut config = Config::new(VENDOR_ID, PRODUCT_ID);
    config.manufacturer = Some("hantek2xx2-fw");
    config.product = Some(product.as_str());
    // None for a device without one, not a string that two devices
    // would share.
    config.serial_number = serial.filter(|s| !s.is_empty());
    println!(
        "usb: {}, serial number {}",
        product.as_str(),
        config.serial_number.unwrap_or("none")
    );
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

    // The pull-up is on before the USB peripheral is let out of its
    // reset, which `build` does, and stays on. A precaution: without it
    // a host pulls both lines low, which is a bus reset for as long as
    // it lasts. Whether that would do harm was not tried.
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
                    REPLIES.clear();
                    SESSION.fetch_add(1, Ordering::Relaxed);
                } else {
                    // The program that asked for it is gone.
                    crate::ui::end_remote();
                }
                println!("usb: port open = {}", dtr);
            }
        }
    };

    // Replies and console output to the host, replies first.
    let send = async {
        // One byte less than a packet: a transfer that ends with a full
        // packet is not over for the host until an empty one follows.
        let mut packet = [0; PACKET - 1];
        let mut printed = [0; PACKET - 1];
        loop {
            sender.wait_connection().await;
            loop {
                let next = select3(
                    REPLIES.read(&mut packet),
                    LOG.read(&mut printed),
                    BLOCK.wait(),
                );
                let n = match next.await {
                    Either3::First(n) => n,
                    Either3::Second(n) => {
                        packet[..n].copy_from_slice(&printed[..n]);
                        n
                    }
                    Either3::Third(Block(start, len)) => {
                        // What was replied before it goes first.
                        let mut ok = true;
                        while ok && let Ok(n) = REPLIES.try_read(&mut packet) {
                            ok = sender.write_packet(&packet[..n]).await.is_ok();
                        }
                        // Safety: `reply_block` has the bytes borrowed
                        // and waits for `BLOCK_SENT`.
                        let bytes = unsafe { core::slice::from_raw_parts(start, len) };
                        let began = Instant::now();
                        // Full packets: a reply always goes on after a
                        // block, with the end of its line at least.
                        for part in bytes.chunks(PACKET) {
                            ok = ok
                                && began.elapsed() < REPLY_PATIENCE
                                && with_timeout(REPLY_PATIENCE, sender.write_packet(part))
                                    .await
                                    .is_ok_and(|sent| sent.is_ok());
                        }
                        BLOCK_SENT.signal(ok);
                        if ok {
                            continue;
                        }
                        break;
                    }
                };
                if sender.write_packet(&packet[..n]).await.is_err() {
                    break;
                }
            }
        }
    };

    // What the host sends, for `scpi`.
    let receive = async {
        let mut packet = [0; PACKET];
        loop {
            receiver.wait_connection().await;
            while let Ok(n) = receiver.read_packet(&mut packet).await {
                RECEIVED.write_all(&packet[..n]).await;
            }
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
