//! The serial port of the remote control, without the wire: what came in,
//! what is to go out, and which program has it open. `usb.rs` carries it
//! over USB.
//!
//! What comes in goes to `scpi`, and its replies go out. The port carries
//! what the console prints too, while a program has it open, if
//! `set_logging` turned that on; lines of the console and replies are
//! then mixed.
//!
//! "The task" below is that of `usb.rs`, which runs above the main
//! executor. On the computer it is that of `src/sim/usb.rs`, with a TCP
//! port.

use core::future::{Future, poll_fn};
use core::pin::pin;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use core::task::Poll;

use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::pipe::Pipe;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, with_timeout};

/// Console output on its way to the host. What does not fit is lost.
pub static LOG: Pipe<CriticalSectionRawMutex, 1024> = Pipe::new();
/// What the host sent, for `scpi`, which reads it with `receive`. The
/// host waits while it is full.
pub static RECEIVED: Pipe<CriticalSectionRawMutex, 128> = Pipe::new();
/// Replies of `scpi` on their way to the host.
pub static REPLIES: Pipe<CriticalSectionRawMutex, 256> = Pipe::new();
/// How long a reply waits for the host to take it before it is dropped.
pub const REPLY_PATIENCE: Duration = Duration::from_secs(2);
/// A program has the port open: the host set DTR.
static OPEN: AtomicBool = AtomicBool::new(false);
/// How often the port was opened.
static SESSION: AtomicU32 = AtomicU32::new(0);
/// The session of the line `scpi` answers now (`begin_reply`): its
/// replies are dropped once another program opened the port.
static REPLY_SESSION: AtomicU32 = AtomicU32::new(0);
/// The port was opened: the packet the task is writing is not for the
/// program that has it now.
pub static OPENED: Signal<CriticalSectionRawMutex, ()> = Signal::new();
/// Console output goes to the host too.
static LOGGING: AtomicBool = AtomicBool::new(false);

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
        critical_section::with(|_| {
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
pub async fn pass_on(mut bytes: &[u8], session: u32) -> bool {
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
            critical_section::with(|_| {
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
pub struct Block {
    pub start: *const u8,
    pub len: usize,
    pub session: u32,
}
// Safety: `reply_block` keeps the bytes borrowed until the task is done
// with them: until `BLOCK_SENT`, or, dropped before, until `SENDING` is
// false.
unsafe impl Send for Block {}
pub static BLOCK: Signal<CriticalSectionRawMutex, Block> = Signal::new();
pub static BLOCK_SENT: Signal<CriticalSectionRawMutex, bool> = Signal::new();
/// The task took a block and may read its bytes.
pub static SENDING: AtomicBool = AtomicBool::new(false);

/// Sends many bytes after the replies that were written before, and
/// waits until they are on their way. As `reply`, but the task of `usb`
/// takes the packets from `bytes` itself, one after the other,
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

/// A program opened the port. Nothing old to it: not what is in the
/// pipes, nor what the task writes, nor what `scpi` still has to answer
/// (`reply`, `reply_block`). From the task only.
pub fn opened() {
    OPEN.store(true, Ordering::Relaxed);
    LOG.clear();
    REPLIES.clear();
    RECEIVED.clear();
    SESSION.fetch_add(1, Ordering::Relaxed);
    OPENED.signal(());
}

/// The host is back after `closed`, and the program that had the port
/// open still has it: the bus was only suspended. Nothing is cleared and
/// no session begins, unlike in `opened`: a command of that program may
/// be here already. From the task only.
#[cfg(target_os = "none")]
pub fn resumed() {
    OPEN.store(true, Ordering::Relaxed);
}

/// The program that had the port open is gone: DTR went low (also on a
/// bus reset, which clears it in the class), or the host is gone, as
/// with the cable out. Ends the remote mode, which the program asked
/// for. From the task only: the host and the DTR line are watched there.
pub fn closed() {
    OPEN.store(false, Ordering::Relaxed);
    crate::ui::end_remote();
}
