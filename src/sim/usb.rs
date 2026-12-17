//! The serial port of the virtual device: a TCP port. A connection is a
//! session of `port.rs`, as a program that opens the port of the scope;
//! one at a time, the next one waits. The bytes are those of the CDC ACM
//! port.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::Mutex;
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::thread;
use std::time::Duration as StdDuration;

use embassy_futures::join::join3;
use embassy_futures::select::{Either3, select3};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Channel;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Instant, Timer, with_timeout};

use crate::calibration::Serial;
use crate::port::{self, BLOCK, BLOCK_SENT, LOG, REPLIES, REPLY_PATIENCE};
use crate::println;

/// Bytes passed on at once, as a packet of USB.
const PACKET: usize = 64;
/// How long a program that closed its side still gets replies, as `nc`
/// with a pipe at its input: its commands are answered.
const LINGER: StdDuration = StdDuration::from_millis(100);
/// As in `src/usb.rs`.
const IDENTITY_TIMEOUT: Duration = Duration::from_secs(5);
const FULL: Duration = Duration::from_millis(1);

/// What the thread of the TCP port tells the task.
enum Event {
    /// The number of the connection. What the task sends goes to
    /// `replies`, for a thread that writes it. `done` is dropped when the
    /// task has opened the port.
    Opened {
        connection: u32,
        replies: SyncSender<Vec<u8>>,
        done: SyncSender<()>,
    },
    Closed,
}

static EVENTS: Channel<CriticalSectionRawMutex, Event, 2> = Channel::new();

/// What the programs sent, each with the number of its connection. Apart
/// from `EVENTS`, and without a limit: `scpi` takes no input while it
/// waits for a capture, and the end of the connection is to be seen then
/// too.
static INPUT: Mutex<VecDeque<(u32, Vec<u8>)>> = Mutex::new(VecDeque::new());
/// Something was put into `INPUT`.
static INPUT_ADDED: Signal<CriticalSectionRawMutex, ()> = Signal::new();

/// The cable is in: the virtual device is not on its battery.
pub fn external_power() -> bool {
    true
}

/// The FPGA told what the device is.
static IDENTIFIED: Signal<CriticalSectionRawMutex, ()> = Signal::new();

/// There is no device descriptor to put it in, but a program is not
/// answered before this, or `IDENTITY_TIMEOUT`, as on the scope.
pub fn identify(_: Option<Serial>, _: bool) {
    IDENTIFIED.signal(());
}

/// Hands an event to the task, from a thread of its own.
fn tell(mut event: Event) {
    while let Err(embassy_sync::channel::TrySendError::Full(back)) = EVENTS.try_send(event) {
        event = back;
        thread::sleep(StdDuration::from_millis(1));
    }
}

/// Serves one connection to its end.
fn serve(mut stream: TcpStream, connection: u32) -> std::io::Result<()> {
    stream.set_nodelay(true)?;
    let mut to = stream.try_clone()?;
    let (sender, replies) = mpsc::sync_channel::<Vec<u8>>(64);
    let writer = thread::spawn(move || {
        for bytes in replies {
            if to.write_all(&bytes).is_err() {
                break;
            }
        }
    });
    let (done, opened) = mpsc::sync_channel(0);
    tell(Event::Opened {
        connection,
        replies: sender,
        done,
    });
    // Until `done` is dropped: no input comes before its connection.
    let _ = opened.recv();
    let mut bytes = [0; PACKET];
    while let Ok(n @ 1..) = stream.read(&mut bytes) {
        INPUT
            .lock()
            .unwrap()
            .push_back((connection, bytes[..n].to_vec()));
        INPUT_ADDED.signal(());
    }
    thread::sleep(LINGER);
    tell(Event::Closed);
    // The writer may hang on a program that does not read.
    let _ = stream.shutdown(Shutdown::Both);
    let _ = writer.join();
    Ok(())
}

/// Takes the connections of `listener`, one after the other.
pub fn listen(listener: TcpListener) {
    thread::spawn(move || {
        for (connection, stream) in (1..).zip(listener.incoming()) {
            if let Err(e) = stream.and_then(|stream| serve(stream, connection)) {
                eprintln!("port: {e}");
            }
        }
    });
}

/// Sends bytes to the program that is connected, if there is one and it
/// takes them by `deadline`.
async fn put(to: &Option<SyncSender<Vec<u8>>>, mut bytes: Vec<u8>, deadline: Instant) -> bool {
    let Some(to) = to else {
        return false;
    };
    loop {
        match to.try_send(bytes) {
            Ok(()) => return true,
            Err(TrySendError::Disconnected(_)) => return false,
            Err(TrySendError::Full(back)) => {
                if Instant::now() >= deadline {
                    return false;
                }
                bytes = back;
                Timer::after(FULL).await;
            }
        }
    }
}

/// The task of `port.rs`.
#[embassy_executor::task]
pub async fn task() {
    if with_timeout(IDENTITY_TIMEOUT, IDENTIFIED.wait())
        .await
        .is_err()
    {
        println!("port: not told what the device is");
    }

    let program: RefCell<Option<SyncSender<Vec<u8>>>> = RefCell::new(None);

    // The connection opened last.
    let current = Cell::new(0);

    let open = async {
        loop {
            match EVENTS.receive().await {
                Event::Opened {
                    connection,
                    replies,
                    done,
                } => {
                    *program.borrow_mut() = Some(replies);
                    current.set(connection);
                    // Ends a `pass_on` of the connection before.
                    port::opened();
                    println!("port: open = true");
                    drop(done);
                }
                Event::Closed => {
                    *program.borrow_mut() = None;
                    port::closed();
                    println!("port: open = false");
                }
            }
        }
    };

    // As on the scope, what a program sent before it closed the port is
    // still passed on, until another one opens it.
    let receive = async {
        loop {
            let next = INPUT.lock().unwrap().pop_front();
            match next {
                Some((connection, bytes)) if connection == current.get() => {
                    port::pass_on(&bytes, port::session()).await;
                }
                Some(_) => {}
                None => INPUT_ADDED.wait().await,
            }
        }
    };

    // Replies first, then the console.
    let send = async {
        let mut replies = [0; PACKET];
        let mut printed = [0; PACKET];
        loop {
            let next = select3(
                REPLIES.read(&mut replies),
                LOG.read(&mut printed),
                BLOCK.wait(),
            )
            .await;
            // Of the same poll as the bytes, so that they are not for a
            // program that came later.
            let to = program.borrow().clone();
            let deadline = Instant::now() + REPLY_PATIENCE;
            match next {
                Either3::First(n) => {
                    put(&to, replies[..n].to_vec(), deadline).await;
                }
                Either3::Second(n) => {
                    put(&to, printed[..n].to_vec(), deadline).await;
                }
                Either3::Third(block) => {
                    let current = block.session == port::session();
                    // SAFETY: `reply_block` has the bytes borrowed until
                    // it is polled again at the least. They are copied
                    // here, in the poll that took the block, so there is
                    // no need for `port::SENDING`.
                    let bytes =
                        unsafe { std::slice::from_raw_parts(block.start, block.len) }.to_vec();
                    // What was replied before it goes first.
                    let mut before = Vec::new();
                    while let Ok(n) = REPLIES.try_read(&mut replies) {
                        before.extend_from_slice(&replies[..n]);
                    }
                    before.extend(bytes);
                    BLOCK_SENT.signal(current && put(&to, before, deadline).await);
                }
            }
        }
    };

    join3(open, receive, send).await;
}
