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
use core::future::{Future, poll_fn};
use core::pin::pin;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use core::task::Poll;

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
use embassy_sync::pipe::Pipe;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Instant, Ticker, Timer, with_deadline, with_timeout};
use embassy_usb::class::cdc_acm::{CdcAcmClass, Sender, State};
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
/// What the host sent, for `scpi`, which reads it with `receive`. The
/// host waits while it is full.
pub static RECEIVED: Pipe<CriticalSectionRawMutex, 128> = Pipe::new();
/// Replies of `scpi` on their way to the host.
static REPLIES: Pipe<CriticalSectionRawMutex, 256> = Pipe::new();
/// How long a reply waits for the host to take it before it is dropped.
const REPLY_PATIENCE: Duration = Duration::from_secs(2);
/// A program has the port open: the host set DTR.
static OPEN: AtomicBool = AtomicBool::new(false);
/// How often the port was opened.
static SESSION: AtomicU32 = AtomicU32::new(0);
/// The session of the line `scpi` answers now (`begin_reply`): its
/// replies are dropped once another program opened the port.
static REPLY_SESSION: AtomicU32 = AtomicU32::new(0);
/// The port was opened: the packet the task is writing is not for the
/// program that has it now.
static OPENED: Signal<CriticalSectionRawMutex, ()> = Signal::new();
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

/// Reads what the host sent, and gives the session it came in: what
/// came before a program opened the port is not for it. The bytes are
/// taken and the session read with interrupts off, so that the port
/// cannot be opened in between.
pub async fn receive(bytes: &mut [u8]) -> (usize, u32) {
    let mut read = pin!(RECEIVED.read(bytes));
    poll_fn(|cx| {
        cortex_m::interrupt::free(|_| {
            read.as_mut()
                .poll(cx)
                .map(|n| (n, SESSION.load(Ordering::Relaxed)))
        })
    })
    .await
}

/// Puts what the host sent in `session` into `RECEIVED`, unless another
/// program opened the port first: false then, and nothing of it is put.
/// That clears the pipe, which wakes this. Runs in the task, as the
/// opening does, so nothing comes between the comparison and the write.
async fn pass_on(mut bytes: &[u8], session: u32) -> bool {
    while !bytes.is_empty() {
        let mut write = pin!(RECEIVED.write(bytes));
        let written = poll_fn(|cx| {
            if SESSION.load(Ordering::Relaxed) != session {
                Poll::Ready(None)
            } else {
                write.as_mut().poll(cx).map(Some)
            }
        });
        match written.await {
            Some(n) => bytes = &bytes[n..],
            None => return false,
        }
    }
    true
}

/// Tells that the replies from now on answer what came in `session`.
/// Once another program opened the port they are not sent: what is left
/// of a reply is not for that one.
pub fn begin_reply(session: u32) {
    REPLY_SESSION.store(session, Ordering::Relaxed);
}

/// Sends a reply to the host, and waits until all of it is on its way.
/// False if the host did not take it in time; what was left of it, and
/// of the replies before it, is dropped then. False too, and nothing
/// sent, once another program opened the port than the one the reply is
/// for (`begin_reply`). Not by DTR: not every program sets it.
pub async fn reply(mut bytes: &[u8]) -> bool {
    let session = REPLY_SESSION.load(Ordering::Relaxed);
    while !bytes.is_empty() {
        let mut write = pin!(REPLIES.write(bytes));
        // The session is compared and the bytes put into the pipe with
        // interrupts off: the task, which clears the pipe when the port
        // is opened, is not to come in between. Its clear wakes this.
        let written = poll_fn(|cx| {
            cortex_m::interrupt::free(|_| {
                if SESSION.load(Ordering::Relaxed) != session {
                    Poll::Ready(None)
                } else {
                    write.as_mut().poll(cx).map(Some)
                }
            })
        });
        match with_timeout(REPLY_PATIENCE, written).await {
            Ok(Some(n)) => bytes = &bytes[n..],
            Ok(None) => return false,
            Err(_) => {
                REPLIES.clear();
                return false;
            }
        }
    }
    true
}

/// A block that `reply_block` has the task send from where it is, the
/// session it is for, and whether the host took it.
struct Block {
    start: *const u8,
    len: usize,
    session: u32,
}
// Safety: `reply_block` keeps the bytes borrowed until the task is done
// with them: until `BLOCK_SENT`, or, dropped before, until `SENDING` is
// false.
unsafe impl Send for Block {}
static BLOCK: Signal<CriticalSectionRawMutex, Block> = Signal::new();
static BLOCK_SENT: Signal<CriticalSectionRawMutex, bool> = Signal::new();
/// The task took a block and may read its bytes.
static SENDING: AtomicBool = AtomicBool::new(false);

/// Sends many bytes after the replies that were written before, and
/// waits until they are on their way. As `reply`, but the task of this
/// module takes the packets from `bytes` itself, one after the other,
/// and not through the pipe from an executor that has the screen and
/// the scope to wait for. Seen on a device: 3072 bytes take about 5 ms.
/// The task gives up after `REPLY_PATIENCE` from when it took the block,
/// at once while no host is there, and when another program opens the
/// port, so this ends within about twice that. Only from the main
/// executor: see `Taken`.
pub async fn reply_block(bytes: &[u8]) -> bool {
    let session = REPLY_SESSION.load(Ordering::Relaxed);
    if SESSION.load(Ordering::Relaxed) != session {
        return false;
    }
    BLOCK_SENT.reset();
    BLOCK.signal(Block {
        start: bytes.as_ptr(),
        len: bytes.len(),
        session,
    });
    let taken = Taken;
    let sent = BLOCK_SENT.wait().await;
    core::mem::forget(taken);
    sent
}

/// Keeps the bytes of a block from going while the task can read them,
/// if `reply_block` is dropped before the task said it is done: a block
/// it did not take yet is taken back, and one it sends is waited for,
/// which ends within `REPLY_PATIENCE`. The task runs above the main
/// executor and goes on meanwhile; from its own executor this would
/// never end. No caller drops `reply_block` so far.
struct Taken;

impl Drop for Taken {
    fn drop(&mut self) {
        // The task takes the block and sets `SENDING` in one go, which
        // this cannot come in between.
        BLOCK.reset();
        while SENDING.load(Ordering::Acquire) {
            core::hint::spin_loop();
        }
    }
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
        while SESSION.load(Ordering::Relaxed) == session {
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

/// The program that had the port open is gone: DTR went low (also on a
/// bus reset, which clears it in the class), or the cable was taken
/// out. Ends the remote mode, which the program asked for. From the
/// task of USB only: the cable and the DTR line are watched there.
fn closed() {
    OPEN.store(false, Ordering::Relaxed);
    crate::ui::end_remote();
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
                // DTR does not go low with the cable out, and no bus
                // reset comes until it is put back: without this the
                // keys would stay locked in the remote mode.
                if OPEN.load(Ordering::Relaxed) {
                    closed();
                    println!("usb: port open = false, the cable is out");
                }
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
                    // Nothing old to a new reader: not what is in the
                    // pipes, nor what `send` writes, nor what `scpi`
                    // still has to answer (`reply`, `reply_block`).
                    LOG.clear();
                    REPLIES.clear();
                    RECEIVED.clear();
                    SESSION.fetch_add(1, Ordering::Relaxed);
                    OPENED.signal(());
                } else {
                    closed();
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
                        let deadline = Instant::now() + REPLY_PATIENCE;
                        let mut put_ = if block.session == SESSION.load(Ordering::Relaxed) {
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
                let session = SESSION.load(Ordering::Relaxed);
                let deadline = Instant::now() + REPLY_PATIENCE;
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
                let session = SESSION.load(Ordering::Relaxed);
                if !pass_on(&packet[..n], session).await {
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
