//! A driver for the USB device peripheral of the processor, for
//! embassy-usb. Made after the one of embassy-stm32 0.6 (`usb/usb.rs`,
//! MIT or Apache-2.0), which it replaces here, and after what the stock
//! firmware does.
//!
//! Why not embassy's: it is written for ST's part and counts on what
//! that part does by itself. It changes the status bits of an endpoint
//! register, which toggle when 1 is written, from the state the hardware
//! is known to have left them in. The processor of kind 3
//! (`docs/clones.md`), which seems to be an HK32F103, leaves them
//! otherwise. Seen on a device with embassy's driver:
//!
//! - The endpoint registers are not zero when the interrupt of a bus
//!   reset comes.
//! - On the SETUP packet after the address was set, endpoint 0 is VALID
//!   towards the host instead of NAK, and the next IN packet is answered
//!   with what happens to be in the buffer. The maker's application note
//!   19, "HK32F103xC/D/E USB enumeration analysis", has this one.
//! - The host set the address and got no further; the driver then span
//!   in a loop over a SETUP packet that it could not read, and nothing
//!   below it ran any more.
//!
//! So this driver does as the library of ST in the stock firmware does:
//!
//! - The status bits are set from what the register holds at that
//!   moment, see `set`.
//! - A bus reset is dealt with in the interrupt: the endpoint registers
//!   are made zero, endpoint 0 is set up, the device enabled.
//! - A SETUP packet puts both directions of endpoint 0 to NAK, in the
//!   interrupt.
//! - The peripheral is never suspended: the stock handler (`0x0803e4d8`)
//!   knows the transfer and the reset interrupt and nothing else.
//! - An endpoint other than 0 has one direction, see `available`.
//!
//! It works on a processor from ST as well, seen on a device.
//!
//! Control, bulk and interrupt endpoints only; nothing isochronous.

use core::future::poll_fn;
use core::marker::PhantomData;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use core::task::Poll;

use embassy_stm32::interrupt;
use embassy_stm32::interrupt::InterruptExt;
use embassy_stm32::pac;
use embassy_stm32::pac::usb::regs::{Epr, Istr};
use embassy_stm32::pac::usb::vals::{EpType, Stat};
use embassy_stm32::peripherals::{PA11, PA12, USB};
use embassy_stm32::{Peri, rcc};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::signal::Signal;
use embassy_sync::waitqueue::AtomicWaker;
use embassy_time::Duration;
use embassy_usb::driver::{
    self, Direction, EndpointAddress, EndpointAllocError, EndpointError, EndpointInfo,
    EndpointType, Event, Unsupported,
};

use crate::println;
use crate::time;

const EP_COUNT: usize = 8;
/// Bytes of the packet memory, and what the endpoint table takes of it.
const USBRAM_SIZE: u16 = 512;
const TABLE_SIZE: u16 = EP_COUNT as u16 * 8;

/// Bits of an endpoint register that toggle when 1 is written: the data
/// toggles and the status of each direction.
const EPR_TOGGLES: u32 = 0x7070;
/// What the stock firmware writes to `ISTR` to clear `RESET`: a flag is
/// cleared by 0 and left by 1.
const CLEAR_RESET: u32 = 0x0000_fbff;

static BUS_WAKER: AtomicWaker = AtomicWaker::new();
static EP_IN_WAKERS: [AtomicWaker; EP_COUNT] = [const { AtomicWaker::new() }; EP_COUNT];
static EP_OUT_WAKERS: [AtomicWaker; EP_COUNT] = [const { AtomicWaker::new() }; EP_COUNT];
/// A SETUP packet is in the buffer of endpoint 0.
static EP0_SETUP: AtomicBool = AtomicBool::new(false);
/// A packet went from endpoint 0 to the host since the last SETUP.
static EP0_IN_DONE: AtomicBool = AtomicBool::new(false);
/// The driver has a packet waiting in endpoint 0 for the host.
static EP0_ARMED: AtomicBool = AtomicBool::new(false);
/// The bus was reset, and `Bus::poll` has not told the stack yet.
static IRQ_RESET: AtomicBool = AtomicBool::new(false);
/// The reset interrupt was masked, for `reset_gate` to let in again.
static RESET_MASKED: Signal<CriticalSectionRawMutex, ()> = Signal::new();

/// How long the reset interrupt stays masked after a reset. Seen on a
/// device with embassy's driver: the interrupt came again and again
/// with `RESET` set, and nothing else ran.
const RESET_REST: Duration = Duration::from_millis(2);

/// Counters for the console.
static RESETS: AtomicU32 = AtomicU32::new(0);
/// SETUP packets at which endpoint 0 was not at NAK towards the host.
static TX_FIXED: AtomicU32 = AtomicU32::new(0);
/// Packets that went from endpoint 0 to the host without the driver
/// having put one there.
static UNSOLICITED: AtomicU32 = AtomicU32::new(0);
/// SETUP packets that were not 8 bytes long.
static BAD_SETUPS: AtomicU32 = AtomicU32::new(0);

/// Interrupts since `watch` was called last, and the registers when
/// there were too many: `ISTR`, `CNTR`, `FNR`, `EP0R`.
static INTERRUPTS: AtomicU32 = AtomicU32::new(0);
static STORM: AtomicBool = AtomicBool::new(false);
static STORM_REGISTERS: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
/// More interrupts than this between two calls of `watch`, 50 ms apart,
/// is an interrupt that does not go away.
const STORM_INTERRUPTS: u32 = 200_000;

/// Sets the status of the directions of an endpoint, and its `EP_KIND`
/// bit, to what is given, and leaves the rest of the register as it is.
/// The status bits toggle, so what is written depends on what is there:
/// interrupts are off in between, and the hardware changes a status only
/// when a packet is done, which it is not while the status is NAK.
fn set(index: usize, rx: Option<Stat>, tx: Option<Stat>, kind: Option<bool>) {
    cortex_m::interrupt::free(|_| {
        let reg = pac::USB.epr(index);
        let r = reg.read();
        let mut w = r;
        // The two flags are cleared by 0 and kept by 1.
        w.set_ctr_rx(true);
        w.set_ctr_tx(true);
        w.set_dtog_rx(false);
        w.set_dtog_tx(false);
        w.set_stat_rx(Stat::from_bits(match rx {
            Some(s) => r.stat_rx().to_bits() ^ s.to_bits(),
            None => 0,
        }));
        w.set_stat_tx(Stat::from_bits(match tx {
            Some(s) => r.stat_tx().to_bits() ^ s.to_bits(),
            None => 0,
        }));
        if let Some(kind) = kind {
            w.set_ep_kind(kind);
        }
        reg.write_value(w);
    });
}

/// Sets the data toggle of the directions given to DATA0, and leaves the
/// rest of the register as it is: a `DTOG` bit toggles when 1 is written
/// to it, so the bit is written as it was read. The USB specification
/// (9.4.5) has the toggle at DATA0 after `CLEAR_FEATURE(ENDPOINT_HALT)`
/// and after `SET_CONFIGURATION`; the host starts there too. Not for
/// endpoint 0, whose toggles a SETUP packet sets.
fn data0(index: usize, rx: bool, tx: bool) {
    cortex_m::interrupt::free(|_| {
        let reg = pac::USB.epr(index);
        let r = reg.read();
        let mut w = r;
        // The two flags are cleared by 0 and kept by 1.
        w.set_ctr_rx(true);
        w.set_ctr_tx(true);
        w.set_dtog_rx(rx && r.dtog_rx());
        w.set_dtog_tx(tx && r.dtog_tx());
        w.set_stat_rx(Stat::from_bits(0));
        w.set_stat_tx(Stat::from_bits(0));
        reg.write_value(w);
    });
}

#[interrupt]
fn USB_LP_CAN1_RX0() {
    let regs = pac::USB;
    let istr = regs.istr().read();

    if INTERRUPTS.fetch_add(1, Ordering::Relaxed) >= STORM_INTERRUPTS {
        STORM_REGISTERS[0].store(istr.0, Ordering::Relaxed);
        STORM_REGISTERS[1].store(regs.cntr().read().0, Ordering::Relaxed);
        STORM_REGISTERS[2].store(regs.fnr().read().0, Ordering::Relaxed);
        STORM_REGISTERS[3].store(regs.epr(0).read().0, Ordering::Relaxed);
        regs.cntr().write(|w| {
            w.set_fres(true);
            w.set_pdwn(true);
        });
        interrupt::USB_LP_CAN1_RX0.disable();
        STORM.store(true, Ordering::Relaxed);
        return;
    }

    if istr.reset() {
        RESETS.fetch_add(1, Ordering::Relaxed);
        regs.istr().write_value(Istr(CLEAR_RESET));
        // No other reset interrupt until the stack has heard of this
        // one: see `RESET_REST`.
        regs.cntr().modify(|w| w.set_resetm(false));
        RESET_MASKED.signal(());

        // ST's part clears the endpoint registers at a reset; here they
        // are made zero: the toggling bits that are set get a 1.
        for i in 0..EP_COUNT {
            let epr = regs.epr(i).read().0;
            if epr != 0 {
                regs.epr(i).write_value(Epr(epr & EPR_TOGGLES));
            }
        }
        // Endpoint 0 answers NAK until a SETUP packet comes, which is
        // taken whatever the status, and the device has address 0.
        regs.epr(0).write(|w| {
            w.set_ep_type(EpType::CONTROL);
            w.set_stat_rx(Stat::NAK);
            w.set_stat_tx(Stat::NAK);
        });
        regs.daddr().write(|w| {
            w.set_ef(true);
            w.set_add(0);
        });

        EP0_SETUP.store(false, Ordering::Relaxed);
        EP0_IN_DONE.store(false, Ordering::Relaxed);
        EP0_ARMED.store(false, Ordering::Relaxed);
        IRQ_RESET.store(true, Ordering::Relaxed);
        BUS_WAKER.wake();
        for waker in EP_IN_WAKERS.iter().chain(&EP_OUT_WAKERS) {
            waker.wake();
        }
    } else if istr.ctr() {
        let index = istr.ep_id() as usize;
        let r = regs.epr(index).read();
        let mut w = r;
        // Clears the flag that is set, by 0, and leaves the other.
        w.set_ctr_rx(!r.ctr_rx());
        w.set_ctr_tx(!r.ctr_tx());
        w.set_dtog_rx(false);
        w.set_dtog_tx(false);
        w.set_stat_rx(Stat::from_bits(0));
        w.set_stat_tx(Stat::from_bits(0));
        if r.ctr_rx() && index == 0 && r.setup() {
            // A SETUP packet leaves both directions at NAK on ST's
            // part. Not always here, see the top of the file.
            if r.stat_tx() != Stat::NAK {
                TX_FIXED.fetch_add(1, Ordering::Relaxed);
            }
            w.set_stat_rx(Stat::from_bits(r.stat_rx().to_bits() ^ Stat::NAK.to_bits()));
            w.set_stat_tx(Stat::from_bits(r.stat_tx().to_bits() ^ Stat::NAK.to_bits()));
            w.set_ep_kind(false);
            // Should the peripheral answer the host by itself, as it
            // was seen to do after a SETUP packet without a data stage,
            // it is to be with an empty packet, which is what the
            // status stage of such a request is.
            pac::USBRAM.mem(1).write_value(0u16);
            EP0_IN_DONE.store(false, Ordering::Relaxed);
            EP0_ARMED.store(false, Ordering::Relaxed);
            EP0_SETUP.store(true, Ordering::Relaxed);
        }
        if r.ctr_tx() && index == 0 {
            if !EP0_ARMED.swap(false, Ordering::Relaxed) {
                UNSOLICITED.fetch_add(1, Ordering::Relaxed);
            }
            EP0_IN_DONE.store(true, Ordering::Relaxed);
        }
        regs.epr(index).write_value(w);
        if r.ctr_rx() {
            EP_OUT_WAKERS[index].wake();
        }
        if r.ctr_tx() {
            EP_IN_WAKERS[index].wake();
        }
    }
}

/// Lets the reset interrupt in again after the handler masked it. Does
/// not return; to be run beside the stack.
pub async fn reset_gate() -> ! {
    loop {
        RESET_MASKED.wait().await;
        time::after(RESET_REST).await;
        cortex_m::interrupt::free(|_| {
            pac::USB.istr().write_value(Istr(CLEAR_RESET));
            pac::USB.cntr().modify(|w| w.set_resetm(true));
        });
    }
}

/// To be called every 50 ms or so: starts the count of interrupts anew,
/// and tells on the console, once, that USB was turned off because its
/// interrupt did not stop.
pub fn watch(told: &mut bool) {
    INTERRUPTS.store(0, Ordering::Relaxed);
    if STORM.load(Ordering::Relaxed) && !*told {
        *told = true;
        println!(
            "usb: turned off, its interrupt did not stop: ISTR {:04x} CNTR {:04x} FNR {:04x} EP0R {:04x}",
            STORM_REGISTERS[0].load(Ordering::Relaxed),
            STORM_REGISTERS[1].load(Ordering::Relaxed),
            STORM_REGISTERS[2].load(Ordering::Relaxed),
            STORM_REGISTERS[3].load(Ordering::Relaxed),
        );
    }
}

/// Resets of the bus so far.
pub fn resets() -> u32 {
    RESETS.load(Ordering::Relaxed)
}

/// The number of the last frame, 0 to 2047. A host begins one every
/// millisecond, whether there are data or not, unless it suspends the
/// bus: a number that stands still means that no host is there.
pub fn frame() -> u16 {
    pac::USB.fnr().read().fn_()
}

/// Prints the counters and the registers as they are.
pub fn print_state() {
    let regs = pac::USB;
    println!(
        "usb: {} resets, TX put to NAK at {} SETUPs, {} packets not sent by the driver, {} bad SETUPs; ISTR {:04x} CNTR {:04x} FNR {:04x} DADDR {:02x} EP0R {:04x}",
        RESETS.load(Ordering::Relaxed),
        TX_FIXED.load(Ordering::Relaxed),
        UNSOLICITED.load(Ordering::Relaxed),
        BAD_SETUPS.load(Ordering::Relaxed),
        regs.istr().read().0,
        regs.cntr().read().0,
        regs.fnr().read().0,
        regs.daddr().read().0,
        regs.epr(0).read().0,
    );
}

fn convert_type(t: EndpointType) -> EpType {
    match t {
        EndpointType::Bulk => EpType::BULK,
        EndpointType::Control => EpType::CONTROL,
        EndpointType::Interrupt => EpType::INTERRUPT,
        EndpointType::Isochronous => EpType::ISO,
    }
}

/// The length of a receive buffer and the bits that tell the peripheral.
fn calc_out_len(len: u16) -> (u16, u16) {
    match len {
        2..=62 => {
            let len = len.div_ceil(2) * 2;
            (len, (len / 2) << 10)
        }
        63..=1024 => {
            let blocks = len.div_ceil(32);
            (blocks * 32, (blocks - 1) << 10 | 0x8000)
        }
        _ => panic!("invalid OUT length {}", len),
    }
}

/// A piece of the packet memory.
struct Buffer {
    addr: u16,
    len: u16,
}

impl Buffer {
    fn read(&self, buf: &mut [u8]) {
        assert!(buf.len() <= self.len as usize);
        for (i, pair) in buf.chunks_mut(2).enumerate() {
            let val: u16 = pac::USBRAM.mem(self.addr as usize / 2 + i).read();
            pair.copy_from_slice(&val.to_le_bytes()[..pair.len()]);
        }
    }

    fn write(&self, buf: &[u8]) {
        assert!(buf.len() <= self.len as usize);
        for (i, pair) in buf.chunks(2).enumerate() {
            let mut val = [0; 2];
            val[..pair.len()].copy_from_slice(pair);
            pac::USBRAM
                .mem(self.addr as usize / 2 + i)
                .write_value(u16::from_le_bytes(val));
        }
    }
}

#[derive(Clone, Copy)]
struct EndpointData {
    /// Only valid if one of the two is used.
    ep_type: EndpointType,
    used_in: bool,
    used_out: bool,
}

pub struct Driver<'d> {
    phantom: PhantomData<&'d mut USB>,
    alloc: [EndpointData; EP_COUNT],
    /// First free byte of the packet memory.
    mem_free: u16,
}

impl<'d> Driver<'d> {
    /// Turns the peripheral on and leaves it in reset: nothing happens on
    /// the bus until the stack is built. The two pins are taken so that
    /// nothing else has them; the peripheral drives them by itself.
    pub fn new(_usb: Peri<'d, USB>, _dp: Peri<'d, PA12>, _dm: Peri<'d, PA11>) -> Self {
        rcc::enable_and_reset::<USB>();
        let regs = pac::USB;
        regs.cntr().write(|w| {
            w.set_pdwn(false);
            w.set_fres(true);
        });
        // The transceiver takes 1 us to start on ST's part. More here.
        cortex_m::asm::delay(72_000);
        regs.btable().write(|w| w.set_btable(0));

        Self {
            phantom: PhantomData,
            alloc: [EndpointData {
                ep_type: EndpointType::Bulk,
                used_in: false,
                used_out: false,
            }; EP_COUNT],
            mem_free: TABLE_SIZE,
        }
    }

    fn alloc_mem(&mut self, len: u16) -> u16 {
        let addr = self.mem_free;
        assert!(addr + len <= USBRAM_SIZE, "USB packet memory full");
        self.mem_free += len;
        addr
    }

    /// Whether endpoint `index` can take `dir`. Only endpoint 0 has both
    /// directions in its register; every other endpoint has one, so
    /// that what the driver writes for one direction never meets a
    /// packet of the other. Seen on a device of kind 3 with bulk IN and
    /// OUT in one register: after the host wrote while the device
    /// answered, every IN transaction failed (`-71` on Linux) with the
    /// register showing a packet waiting, until the cable was pulled.
    fn available(&self, index: usize, ep_type: EndpointType, dir: Direction) -> bool {
        if (index == 0) != (ep_type == EndpointType::Control) {
            return false;
        }
        let Some(ep) = self.alloc.get(index) else {
            return false;
        };
        let used_dir = match dir {
            Direction::Out => ep.used_out,
            Direction::In => ep.used_in,
        };
        let free = !(ep.used_out || ep.used_in);
        free || (index == 0 && !used_dir)
    }

    fn alloc_endpoint<D: Dir>(
        &mut self,
        ep_type: EndpointType,
        ep_addr: Option<EndpointAddress>,
        max_packet_size: u16,
        interval_ms: u8,
    ) -> Result<Endpoint<'d, D>, EndpointAllocError> {
        if ep_type == EndpointType::Isochronous {
            return Err(EndpointAllocError);
        }
        let index = match ep_addr {
            Some(addr) => self
                .available(addr.index(), ep_type, D::dir())
                .then_some(addr.index()),
            None => (0..EP_COUNT).find(|&i| self.available(i, ep_type, D::dir())),
        }
        .ok_or(EndpointAllocError)?;

        self.alloc[index].ep_type = ep_type;
        let buf = match D::dir() {
            Direction::Out => {
                self.alloc[index].used_out = true;
                let (len, len_bits) = calc_out_len(max_packet_size);
                let addr = self.alloc_mem(len);
                pac::USBRAM.mem(index * 4 + 2).write_value(addr);
                pac::USBRAM.mem(index * 4 + 3).write_value(len_bits);
                Buffer { addr, len }
            }
            Direction::In => {
                self.alloc[index].used_in = true;
                let len = max_packet_size.div_ceil(2) * 2;
                let addr = self.alloc_mem(len);
                // The length is written with each packet.
                pac::USBRAM.mem(index * 4).write_value(addr);
                Buffer { addr, len }
            }
        };

        Ok(Endpoint {
            phantom: PhantomData,
            info: EndpointInfo {
                addr: EndpointAddress::from_parts(index, D::dir()),
                ep_type,
                max_packet_size,
                interval_ms,
            },
            buf,
        })
    }
}

impl<'d> driver::Driver<'d> for Driver<'d> {
    type EndpointOut = Endpoint<'d, Out>;
    type EndpointIn = Endpoint<'d, In>;
    type ControlPipe = ControlPipe<'d>;
    type Bus = Bus<'d>;

    fn alloc_endpoint_in(
        &mut self,
        ep_type: EndpointType,
        ep_addr: Option<EndpointAddress>,
        max_packet_size: u16,
        interval_ms: u8,
    ) -> Result<Self::EndpointIn, EndpointAllocError> {
        self.alloc_endpoint(ep_type, ep_addr, max_packet_size, interval_ms)
    }

    fn alloc_endpoint_out(
        &mut self,
        ep_type: EndpointType,
        ep_addr: Option<EndpointAddress>,
        max_packet_size: u16,
        interval_ms: u8,
    ) -> Result<Self::EndpointOut, EndpointAllocError> {
        self.alloc_endpoint(ep_type, ep_addr, max_packet_size, interval_ms)
    }

    fn start(mut self, control_max_packet_size: u16) -> (Self::Bus, Self::ControlPipe) {
        // Infallible: nothing has endpoint 0 yet.
        let ep_out = self
            .alloc_endpoint(EndpointType::Control, None, control_max_packet_size, 0)
            .unwrap();
        let ep_in = self
            .alloc_endpoint(EndpointType::Control, None, control_max_packet_size, 0)
            .unwrap();

        let mut ep_types = [EpType::BULK; EP_COUNT];
        for (ep_type, alloc) in ep_types.iter_mut().zip(&self.alloc) {
            *ep_type = convert_type(alloc.ep_type);
        }

        // Out of reset as the library of ST does it: everything off, the
        // flags cleared, among them the `RESET` that the forced reset
        // set, and then the two interrupts that are used.
        let regs = pac::USB;
        regs.cntr().write(|_| {});
        regs.istr().write_value(Istr(0));
        interrupt::USB_LP_CAN1_RX0.unpend();
        // SAFETY: the handler above is all that runs in it.
        unsafe { interrupt::USB_LP_CAN1_RX0.enable() };
        regs.cntr().write(|w| {
            w.set_resetm(true);
            w.set_ctrm(true);
        });

        (
            Bus {
                phantom: PhantomData,
                ep_types,
                inited: false,
            },
            ControlPipe {
                max_packet_size: control_max_packet_size,
                ep_in,
                ep_out,
            },
        )
    }
}

pub struct Bus<'d> {
    phantom: PhantomData<&'d mut USB>,
    ep_types: [EpType; EP_COUNT],
    inited: bool,
}

impl<'d> driver::Bus for Bus<'d> {
    async fn poll(&mut self) -> Event {
        poll_fn(|cx| {
            BUS_WAKER.register(cx.waker());

            // There is no pin that tells of the cable; `usb.rs` has one,
            // which the stack does not need.
            if !self.inited {
                self.inited = true;
                return Poll::Ready(Event::PowerDetected);
            }

            if IRQ_RESET.swap(false, Ordering::Relaxed) {
                // Endpoint 0 and the address were done in the interrupt.
                // The others are off until the host sets a
                // configuration.
                let regs = pac::USB;
                for (i, &ep_type) in self.ep_types.iter().enumerate().skip(1) {
                    regs.epr(i).write(|w| {
                        w.set_ea(i as u8);
                        w.set_ep_type(ep_type);
                    });
                }
                return Poll::Ready(Event::Reset);
            }

            Poll::Pending
        })
        .await
    }

    fn endpoint_set_stalled(&mut self, ep_addr: EndpointAddress, stalled: bool) {
        let index = ep_addr.index();
        let r = pac::USB.epr(index).read();
        match ep_addr.direction() {
            Direction::In => {
                if !stalled && index != 0 {
                    data0(index, false, true);
                }
                match (stalled, r.stat_tx()) {
                    (_, Stat::DISABLED) => {}
                    (true, _) => set(index, None, Some(Stat::STALL), None),
                    (false, Stat::STALL) => set(index, None, Some(Stat::NAK), None),
                    (false, _) => {}
                }
                EP_IN_WAKERS[index].wake();
            }
            Direction::Out => {
                // Before the endpoint is VALID, so that no packet is
                // taken with the toggle of before.
                if !stalled && index != 0 {
                    data0(index, true, false);
                }
                match (stalled, r.stat_rx()) {
                    (_, Stat::DISABLED) => {}
                    (true, _) => set(index, Some(Stat::STALL), None, None),
                    (false, Stat::STALL) => set(index, Some(Stat::VALID), None, None),
                    (false, _) => {}
                }
                EP_OUT_WAKERS[index].wake();
            }
        }
    }

    fn endpoint_is_stalled(&mut self, ep_addr: EndpointAddress) -> bool {
        let epr = pac::USB.epr(ep_addr.index()).read();
        match ep_addr.direction() {
            Direction::In => epr.stat_tx() == Stat::STALL,
            Direction::Out => epr.stat_rx() == Stat::STALL,
        }
    }

    fn endpoint_set_enabled(&mut self, ep_addr: EndpointAddress, enabled: bool) {
        let index = ep_addr.index();
        match ep_addr.direction() {
            Direction::In => {
                let stat = if enabled { Stat::NAK } else { Stat::DISABLED };
                if enabled && index != 0 {
                    data0(index, false, true);
                }
                set(index, None, Some(stat), None);
                EP_IN_WAKERS[index].wake();
            }
            Direction::Out => {
                let stat = if enabled { Stat::VALID } else { Stat::DISABLED };
                if enabled && index != 0 {
                    data0(index, true, false);
                }
                set(index, Some(stat), None, None);
                EP_OUT_WAKERS[index].wake();
            }
        }
    }

    async fn enable(&mut self) {}

    async fn disable(&mut self) {}

    async fn remote_wakeup(&mut self) -> Result<(), Unsupported> {
        Err(Unsupported)
    }
}

pub trait Dir {
    fn dir() -> Direction;
}

pub enum In {}

impl Dir for In {
    fn dir() -> Direction {
        Direction::In
    }
}

pub enum Out {}

impl Dir for Out {
    fn dir() -> Direction {
        Direction::Out
    }
}

pub struct Endpoint<'d, D> {
    phantom: PhantomData<(&'d mut USB, D)>,
    info: EndpointInfo,
    buf: Buffer,
}

impl<'d, D> Endpoint<'d, D> {
    /// Puts a packet into the buffer for the host to fetch.
    fn write_data(&mut self, buf: &[u8]) {
        self.buf.write(buf);
        pac::USBRAM
            .mem(self.info.addr.index() * 4 + 1)
            .write_value(buf.len() as u16);
    }

    /// Takes the packet that the host sent out of the buffer.
    fn read_data(&mut self, buf: &mut [u8]) -> Result<usize, EndpointError> {
        let count: u16 = pac::USBRAM.mem(self.info.addr.index() * 4 + 3).read();
        let len = usize::from(count & 0x3ff);
        if len > buf.len() {
            return Err(EndpointError::BufferOverflow);
        }
        self.buf.read(&mut buf[..len]);
        Ok(len)
    }
}

impl<'d> driver::Endpoint for Endpoint<'d, In> {
    fn info(&self) -> &EndpointInfo {
        &self.info
    }

    async fn wait_enabled(&mut self) {
        let index = self.info.addr.index();
        poll_fn(|cx| {
            EP_IN_WAKERS[index].register(cx.waker());
            if pac::USB.epr(index).read().stat_tx() == Stat::DISABLED {
                Poll::Pending
            } else {
                Poll::Ready(())
            }
        })
        .await;
    }
}

impl<'d> driver::Endpoint for Endpoint<'d, Out> {
    fn info(&self) -> &EndpointInfo {
        &self.info
    }

    async fn wait_enabled(&mut self) {
        let index = self.info.addr.index();
        poll_fn(|cx| {
            EP_OUT_WAKERS[index].register(cx.waker());
            if pac::USB.epr(index).read().stat_rx() == Stat::DISABLED {
                Poll::Pending
            } else {
                Poll::Ready(())
            }
        })
        .await;
    }
}

impl<'d> driver::EndpointOut for Endpoint<'d, Out> {
    async fn read(&mut self, buf: &mut [u8]) -> Result<usize, EndpointError> {
        let index = self.info.addr.index();
        // NAK: the peripheral took a packet and holds the host off.
        let stat = poll_fn(|cx| {
            EP_OUT_WAKERS[index].register(cx.waker());
            let stat = pac::USB.epr(index).read().stat_rx();
            if matches!(stat, Stat::NAK | Stat::DISABLED) {
                Poll::Ready(stat)
            } else {
                Poll::Pending
            }
        })
        .await;
        if stat == Stat::DISABLED {
            return Err(EndpointError::Disabled);
        }

        let len = self.read_data(buf)?;
        set(index, Some(Stat::VALID), None, None);
        Ok(len)
    }
}

impl<'d> driver::EndpointIn for Endpoint<'d, In> {
    async fn write(&mut self, buf: &[u8]) -> Result<(), EndpointError> {
        if buf.len() > self.info.max_packet_size as usize {
            return Err(EndpointError::BufferOverflow);
        }
        let index = self.info.addr.index();
        // NAK: the packet before this one is gone.
        let stat = poll_fn(|cx| {
            EP_IN_WAKERS[index].register(cx.waker());
            let stat = pac::USB.epr(index).read().stat_tx();
            if matches!(stat, Stat::NAK | Stat::DISABLED) {
                Poll::Ready(stat)
            } else {
                Poll::Pending
            }
        })
        .await;
        if stat == Stat::DISABLED {
            return Err(EndpointError::Disabled);
        }

        self.write_data(buf);
        set(index, None, Some(Stat::VALID), None);
        Ok(())
    }
}

pub struct ControlPipe<'d> {
    max_packet_size: u16,
    ep_in: Endpoint<'d, In>,
    ep_out: Endpoint<'d, Out>,
}

/// What ended a wait on endpoint 0.
enum Ended {
    /// The status is NAK: the packet is through.
    Done,
    /// Another SETUP packet came, or the bus was reset: what was going
    /// on is over.
    Aborted,
}

impl<'d> ControlPipe<'d> {
    /// Waits until a direction of endpoint 0 is at NAK.
    async fn wait(&mut self, dir: Direction) -> Ended {
        poll_fn(|cx| {
            EP_IN_WAKERS[0].register(cx.waker());
            EP_OUT_WAKERS[0].register(cx.waker());
            if EP0_SETUP.load(Ordering::Relaxed) || IRQ_RESET.load(Ordering::Relaxed) {
                return Poll::Ready(Ended::Aborted);
            }
            let epr = pac::USB.epr(0).read();
            let stat = match dir {
                Direction::In => epr.stat_tx(),
                Direction::Out => epr.stat_rx(),
            };
            if stat == Stat::NAK {
                Poll::Ready(Ended::Done)
            } else {
                Poll::Pending
            }
        })
        .await
    }
}

impl<'d> ControlPipe<'d> {
    /// The status stage of a request without data to the host: an empty
    /// packet to the host, waited for until it is out.
    ///
    /// Seen on a device of kind 3: after the SETUP packet of such a
    /// request the peripheral answers the host by itself, within 60 us,
    /// though the register says NAK, and the packet put there afterwards
    /// is never fetched. The interrupt handler sees to it that what goes
    /// out then is an empty packet too; here it counts as the status
    /// stage.
    ///
    /// The other direction stays at NAK while the packet waits, as the
    /// library of ST in the stock firmware leaves it, and is not put to
    /// STALL as embassy's driver does. Seen in a trace of Windows 11 on
    /// a port of an xHCI of AMD, which asks for the packet at the next
    /// frame, 0.3 to 0.5 ms after the SETUP packet and so after the
    /// packet was put here: `SET_CONFIGURATION` was answered with a
    /// STALL, three times of three, and passed with NAK here. Why is a
    /// guess: that the processor in that scope, of kind 3 too, answers
    /// so for both directions when one of them is at STALL. A host that
    /// asks at once gets the packet that the peripheral sends by
    /// itself, and never came this far.
    async fn status(&mut self) -> Ended {
        if !EP0_IN_DONE.load(Ordering::Relaxed) {
            self.ep_in.write_data(&[]);
            EP0_ARMED.store(true, Ordering::Relaxed);
            set(0, Some(Stat::NAK), Some(Stat::VALID), None);
        }
        let ended = poll_fn(|cx| {
            EP_IN_WAKERS[0].register(cx.waker());
            EP_OUT_WAKERS[0].register(cx.waker());
            if EP0_SETUP.load(Ordering::Relaxed) || IRQ_RESET.load(Ordering::Relaxed) {
                Poll::Ready(Ended::Aborted)
            } else if EP0_IN_DONE.load(Ordering::Relaxed) {
                Poll::Ready(Ended::Done)
            } else {
                Poll::Pending
            }
        })
        .await;
        if let Ended::Done = ended {
            // Nothing is to wait there for the host any more, whoever
            // sent the packet.
            EP0_ARMED.store(false, Ordering::Relaxed);
            set(0, Some(Stat::STALL), Some(Stat::NAK), None);
        }
        ended
    }
}

impl<'d> driver::ControlPipe for ControlPipe<'d> {
    fn max_packet_size(&self) -> usize {
        usize::from(self.max_packet_size)
    }

    async fn setup(&mut self) -> [u8; 8] {
        loop {
            poll_fn(|cx| {
                EP_OUT_WAKERS[0].register(cx.waker());
                if EP0_SETUP.load(Ordering::Relaxed) {
                    Poll::Ready(())
                } else {
                    Poll::Pending
                }
            })
            .await;

            let mut buf = [0; 8];
            let len = self.ep_out.read_data(&mut buf);
            // Before the next wait in any case: a packet that cannot be
            // read is dropped, not read again and again.
            EP0_SETUP.store(false, Ordering::Relaxed);
            if len == Ok(8) {
                return buf;
            }
            BAD_SETUPS.fetch_add(1, Ordering::Relaxed);
        }
    }

    async fn data_out(
        &mut self,
        buf: &mut [u8],
        first: bool,
        last: bool,
    ) -> Result<usize, EndpointError> {
        // The host may send now. Should it go on to the status stage
        // before the last packet, it gets a STALL; after the last one it
        // is held off until `accept` or `reject`.
        if first || last {
            let tx = if last { Stat::NAK } else { Stat::STALL };
            set(0, first.then_some(Stat::VALID), Some(tx), None);
        }

        if let Ended::Aborted = self.wait(Direction::Out).await {
            return Err(EndpointError::Disabled);
        }
        let len = self.ep_out.read_data(buf)?;
        // After the last packet the host is held off, not refused: see
        // `status`, which comes next.
        let rx = if last { Stat::NAK } else { Stat::VALID };
        set(0, Some(rx), None, None);
        Ok(len)
    }

    async fn data_in(&mut self, data: &[u8], first: bool, last: bool) -> Result<(), EndpointError> {
        if data.len() > self.ep_in.info.max_packet_size as usize {
            return Err(EndpointError::BufferOverflow);
        }

        // With the last packet the peripheral takes the status stage by
        // itself: an empty packet from the host, and no other
        // (`EP_KIND`). Before that the host gets a STALL for one.
        if first || last {
            let rx = if last { Stat::VALID } else { Stat::STALL };
            set(0, Some(rx), None, Some(last));
        }

        if let Ended::Aborted = self.wait(Direction::In).await {
            return Err(EndpointError::Disabled);
        }
        self.ep_in.write_data(data);
        EP0_ARMED.store(true, Ordering::Relaxed);
        set(0, None, Some(Stat::VALID), Some(last));
        Ok(())
    }

    async fn accept(&mut self) {
        self.status().await;
    }

    async fn reject(&mut self) {
        set(0, Some(Stat::STALL), Some(Stat::STALL), None);
    }

    async fn accept_set_address(&mut self, addr: u8) {
        // Not before the status stage is through, which still goes to
        // the old address, and not at all if it did not get through.
        if let Ended::Done = self.status().await {
            pac::USB.daddr().write(|w| {
                w.set_ef(true);
                w.set_add(addr);
            });
        }
    }
}
