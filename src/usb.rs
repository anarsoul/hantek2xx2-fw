//! USB: a serial port (CDC ACM), and the pins that go with the cable. See
//! "Charging" in `docs/power.md`. The driver of the peripheral is
//! `usb_driver.rs`; the stack is embassy-usb.
//!
//! What goes over the port is in `port.rs`; this takes it from there to
//! the host and back.
//!
//! The pins, as the stock firmware drives them:
//!
//! - PC1, input: high with external power. A host may give none, as the
//!   WiFi bridge (hantek2xx2-wifi) does: low does not mean that no host
//!   is there.
//! - PC15: the pull-up of D+. Off at start, for 200 ms at the least and
//!   until `fpga::task` told what the device is (`identify`), and on
//!   from then on, cable or not; the stock firmware has it follow PC1.
//! - PC0: low from the moment a host gave the device an address until the
//!   cable is pulled, high otherwise. A guess of the docs that it chooses
//!   the charge current.
//! - PC2: low.

use core::cell::Cell;
use core::fmt::Write as _;
use core::sync::atomic::{AtomicBool, Ordering};

use embassy_executor::{InterruptExecutor, SendSpawner};
use embassy_futures::join::{join, join5};
use embassy_futures::poll_once;
use embassy_futures::select::{Either, Either3, select, select3};
use embassy_stm32::Peri;
use embassy_stm32::gpio::{Input, Level, Output, Pull, Speed};
use embassy_stm32::interrupt;
use embassy_stm32::interrupt::{InterruptExt, Priority};
use embassy_stm32::peripherals::{PA11, PA12, PC0, PC1, PC2, PC15, USB};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Instant, Ticker, with_deadline, with_timeout};
use embassy_usb::class::cdc_acm::{CdcAcmClass, Sender, State};
use embassy_usb::{Builder, Config, Handler, UsbVersion};

use crate::calibration::Serial;
use crate::port::{self, BLOCK, BLOCK_SENT, LOG, OPENED, REPLIES, REPLY_PATIENCE, SENDING};
use crate::println;
use crate::time;
use crate::usb_driver::{self, Driver};

/// A test number of pid.codes, for devices that are not given away. To
/// be replaced once this firmware is given one of its own; the first
/// release does not wait for that, see `PLAN.md`.
const VENDOR_ID: u16 = 0x1209;
const PRODUCT_ID: u16 = 0x0001;
/// `bcdDevice`. Windows keeps what it learnt of a device by vendor ID,
/// product ID and this number, and may use it again for descriptors that
/// changed since. Raise it with every change of a descriptor or of the
/// answer to a standard request. 0x0010, embassy-usb's, was given until
/// `bMaxPower` became 100 mA.
const DEVICE_RELEASE: u16 = 0x0100;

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
/// After how many looks in a row at the same frame number the host is
/// gone: 200 ms, in which a host begins 200 frames.
const FRAMES_STOPPED: u8 = 4;

/// External power is there.
static EXTERNAL: AtomicBool = AtomicBool::new(false);
/// A host gave the device an address since the cable was put in.
static HOST: AtomicBool = AtomicBool::new(false);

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

/// What became of a packet `put` was to write.
#[derive(PartialEq)]
enum Put {
    Sent,
    /// Not written: the host did not take the one before in time, or
    /// another program opened the port.
    Dropped,
    /// The host is gone (the endpoint is disabled).
    Gone,
}

/// Writes a packet that is for the program of `session`, if the host
/// takes the one before by `deadline` and that program still has the
/// port. Waiting for the endpoint to take a packet changes nothing in it,
/// so a write that is given up leaves nothing half done.
async fn put<'d>(
    sender: &mut Sender<'d, Driver<'d>>,
    bytes: &[u8],
    session: u32,
    deadline: Instant,
) -> Put {
    // First, so that a packet is not written in the poll that tells that
    // the port was opened.
    let opened = async {
        while port::session() == session {
            OPENED.wait().await;
        }
    };
    match select(opened, with_deadline(deadline, sender.write_packet(bytes))).await {
        Either::Second(Ok(Ok(()))) => Put::Sent,
        Either::Second(Ok(Err(_))) => Put::Gone,
        Either::First(()) | Either::Second(Err(_)) => Put::Dropped,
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
        time::after(DETACH),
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
    config.device_release = DEVICE_RELEASE;
    // 100 mA, as the stock application. The charging draws more than any
    // value here, whether the host configures the device or not, so a
    // higher one protects nothing; it only lets a host refuse the
    // configuration on a port with less to give. With 500 mA the scope
    // did not start on one USB 3.0 port of Windows 11 (code 10); whether
    // that was the reason is a guess.
    config.max_power = 100;
    // The device has a battery, and the stock application says so too
    // (`bmAttributes` 0xc0).
    config.self_powered = true;
    // 2.0 as the stock application, not embassy's 2.1: there is nothing
    // in a BOS descriptor for a host to read.
    config.bcd_usb = UsbVersion::Two;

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

    // The port was closed because the host was gone, and DTR did not go
    // low since.
    let host_gone = Cell::new(false);

    // The pins of the cable, and what there is to tell of the bus.
    let cable = async {
        let mut ticker = Ticker::every(CABLE_PERIOD);
        let mut storm_told = false;
        let mut resets = 0;
        let mut told = time::now();
        let mut frame = usb_driver::frame();
        let mut same = 0u8;
        loop {
            usb_driver::watch(&mut storm_told);
            let now = usb_driver::resets();
            if now != resets && told.elapsed() >= Duration::from_secs(1) {
                resets = now;
                told = time::now();
                usb_driver::print_state();
            }

            let on = external.is_high();
            if on != EXTERNAL.swap(on, Ordering::Relaxed) {
                println!("usb: external power = {}", on);
            }
            if !on {
                HOST.store(false, Ordering::Relaxed);
            }

            let last = core::mem::replace(&mut frame, usb_driver::frame());
            same = if frame == last {
                same.saturating_add(1)
            } else {
                0
            };
            // DTR does not go low with the cable out, and no bus reset
            // comes until it is put back: without this the keys would
            // stay locked in the remote mode. Not by PC1 alone: a host
            // that gives no power is still there.
            if !on && same >= FRAMES_STOPPED && port::open() {
                port::closed();
                host_gone.set(true);
                println!("usb: port open = false, the host is gone");
            }
            // The host only suspended the bus: DTR is as it was, and
            // nothing comes that would wake `open` below. After a bus
            // reset DTR is low, and the next program is for `open`.
            if same == 0 && host_gone.get() && control_changed.dtr() {
                host_gone.set(false);
                port::resumed();
                println!("usb: port open = true, the host is back");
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
            if !dtr {
                host_gone.set(false);
            }
            if dtr != port::open() {
                if dtr {
                    host_gone.set(false);
                    port::opened();
                } else {
                    port::closed();
                }
                println!("usb: port open = {}", dtr);
            }
        }
    };

    // Replies and console output to the host, replies first. Every
    // packet is given up if the host does not take it within
    // `REPLY_PATIENCE`, or once another program opened the port.
    let send = async {
        // One byte less than a packet: a transfer that ends with a full
        // packet is not over for the host until an empty one follows.
        let mut packet = [0; PACKET - 1];
        let mut printed = [0; PACKET - 1];
        loop {
            // A block that comes meanwhile is not sent: `reply_block`
            // is not to wait for a host that may never come.
            while let Either::Second(_) = select(sender.wait_connection(), BLOCK.wait()).await {
                BLOCK_SENT.signal(false);
            }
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
                    Either3::Third(block) => {
                        // In the poll that took the block: see `Taken`.
                        SENDING.store(true, Ordering::Release);
                        let deadline = time::now() + REPLY_PATIENCE;
                        let mut put_ = if block.session == port::session() {
                            Put::Sent
                        } else {
                            Put::Dropped
                        };
                        // What was replied before it goes first.
                        while put_ == Put::Sent
                            && let Ok(n) = REPLIES.try_read(&mut packet)
                        {
                            put_ = put(&mut sender, &packet[..n], block.session, deadline).await;
                        }
                        // Safety: `reply_block` has the bytes borrowed
                        // until `BLOCK_SENT`, or `SENDING` is false.
                        let bytes = unsafe { core::slice::from_raw_parts(block.start, block.len) };
                        // Full packets: a reply always goes on after a
                        // block, with the end of its line at least.
                        for part in bytes.chunks(PACKET) {
                            if put_ != Put::Sent {
                                break;
                            }
                            put_ = put(&mut sender, part, block.session, deadline).await;
                        }
                        BLOCK_SENT.signal(put_ == Put::Sent);
                        SENDING.store(false, Ordering::Release);
                        if put_ == Put::Gone {
                            break;
                        }
                        continue;
                    }
                };
                // Read after the bytes, in the same poll: the port can
                // have been opened only before they were, which emptied
                // the pipes.
                let session = port::session();
                let deadline = time::now() + REPLY_PATIENCE;
                if put(&mut sender, &packet[..n], session, deadline).await == Put::Gone {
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
                let session = port::session();
                if !port::pass_on(&packet[..n], session).await {
                    // The endpoint may hold the packet after this one,
                    // which came before the port was opened too: the
                    // host sends nothing new while the endpoint is full.
                    // Taken if it is there, not waited for.
                    let _ = poll_once(receiver.read_packet(&mut packet));
                }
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
