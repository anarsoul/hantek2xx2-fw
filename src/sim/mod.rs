//! The virtual device: the firmware as a program on the computer. The
//! modules here of the names of the drivers take their place (see
//! `src/main.rs`); this one starts the tasks, as `src/board.rs` does on
//! the scope, and `fpga.rs` and `signal.rs` are the models of the FPGA
//! and of what is at the inputs.
//!
//! Every task is in one executor here. On the scope USB, the keys and the
//! power key run above the main one.

pub mod fpga;
pub mod signal;
#[cfg(feature = "window")]
mod window;

use std::net::TcpListener;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use embassy_executor::{Executor, Spawner};

use crate::{
    VERSION, adc, battery, buzzer, cs7721, dmm, keys, lcd, leds, link, matrix, mcu, power, println,
    scpi, storage, ui, usb,
};
use signal::Signal;

const USAGE: &str = "Usage: cargo sim -- [OPTIONS]

The firmware as a virtual device on the computer: the screen and the keys
in a window, and SCPI commands on a TCP port.

Options:
  --listen ADDRESS    address and port to listen on. Default: 127.0.0.1:5025
  --ch1 SIGNAL        signal at the CH1 input. Default: square,1000,2,1
  --ch2 SIGNAL        signal at the CH2 input. Default: out
                      SIGNAL is one of:
                        out              the output of the device: the
                                         generator or the test signal
                        off              0 V
                        dc,VOLTS         a constant level
                        noise,VPP        noise
                        pdm[,VOLTS]      a recorded sound as a stream of
                                         bits, PDM at 4 Mbit/s, from 0 V
                                         to VOLTS, 3.3 V if not given
                        sine,HZ,VPP[,OFFSET], square,... or triangle,...
                                         frequency in Hz, peak-to-peak
                                         voltage and offset in V
  --no-generator      a 2C72, which has no signal generator. Default: a 2D72
  --flash FILE        keep the settings and the zero calibration in FILE.
                      Default: start with the default settings.
                      The settings are saved when the window is closed
  --headless          no window
  --quiet             do not print the console output of the firmware
  -h, --help          print this help
  -V, --version       print the version

Try it with: tools/scpi.py -p socket://127.0.0.1:5025 '*IDN?'";

pub struct Options {
    pub listen: String,
    pub generator: bool,
    pub flash: Option<PathBuf>,
    pub headless: bool,
    pub quiet: bool,
}

static OPTIONS: OnceLock<Options> = OnceLock::new();

pub fn options() -> &'static Options {
    OPTIONS.get().expect("set before anything asks")
}

/// At first as if the test signal of a scope were on CH1, and the output
/// of this one on CH2.
static SIGNALS: Mutex<[Signal; 2]> = Mutex::new([
    Signal::Periodic {
        wave: signal::Wave::Square,
        hz: 1000.0,
        vpp: 2.0,
        offset: 1.0,
    },
    Signal::Output,
]);
/// The signals were changed since the model of the FPGA took them.
static CHANGED: AtomicBool = AtomicBool::new(false);

/// What is at the input of a channel.
pub fn signal(ch: usize) -> Signal {
    SIGNALS.lock().unwrap()[ch]
}

pub fn set_signal(ch: usize, signal: Signal) {
    SIGNALS.lock().unwrap()[ch] = signal;
    CHANGED.store(true, Ordering::Release);
}

fn take_changed() -> bool {
    CHANGED.swap(false, Ordering::Acquire)
}

/// The options, or what to print in place of running.
fn parse(mut arguments: impl Iterator<Item = String>) -> Result<Options, Result<String, String>> {
    let mut options = Options {
        listen: "127.0.0.1:5025".into(),
        generator: true,
        flash: None,
        headless: !cfg!(feature = "window"),
        quiet: false,
    };
    while let Some(argument) = arguments.next() {
        let mut value = || {
            arguments
                .next()
                .ok_or_else(|| Err(format!("{argument} needs a value")))
        };
        match argument.as_str() {
            "--listen" => options.listen = value()?,
            "--ch1" => set_signal(0, value()?.parse().map_err(Err)?),
            "--ch2" => set_signal(1, value()?.parse().map_err(Err)?),
            "--no-generator" => options.generator = false,
            "--flash" => options.flash = Some(value()?.into()),
            "--headless" => options.headless = true,
            "--quiet" => options.quiet = true,
            "-h" | "--help" => return Err(Ok(USAGE.into())),
            "-V" | "--version" => return Err(Ok(format!("hantek2xx2-fw {VERSION}"))),
            _ => return Err(Err(format!("{argument}: not an option, see --help"))),
        }
    }
    Ok(options)
}

pub fn main() -> ExitCode {
    let options = match parse(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(Ok(text)) => {
            // Not the one of the firmware, which looks at the options.
            std::println!("{text}");
            return ExitCode::SUCCESS;
        }
        Err(Err(error)) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
    };
    let options = OPTIONS.get_or_init(|| options);
    let listener = match TcpListener::bind(&options.listen) {
        Ok(listener) => listener,
        Err(e) => {
            eprintln!("{}: {e}", options.listen);
            return ExitCode::FAILURE;
        }
    };
    eprintln!("SCPI on {}", options.listen);
    usb::listen(listener);

    // A panic of the firmware ends the program, as it turns the scope
    // off, whatever thread it is in.
    let print = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        print(info);
        std::process::exit(101);
    }));
    #[cfg(feature = "window")]
    if !options.headless {
        // As much stack as the main thread has.
        let firmware = std::thread::Builder::new().stack_size(8 << 20);
        if let Err(e) = firmware.spawn(|| run()) {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
        return match window::run() {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("The window could not be opened: {e}. Try --headless.");
                ExitCode::FAILURE
            }
        };
    }
    run()
}

/// The tasks of the firmware. Does not return.
fn run() -> ! {
    let executor = Box::leak(Box::new(Executor::new()));
    executor.run(|spawner| spawner.spawn(start(spawner).unwrap()))
}

/// What `board.rs` does on the scope, in the same order.
#[embassy_executor::task]
async fn start(spawner: Spawner) {
    println!("hantek2xx2-fw {}", VERSION);
    let mcu = mcu::detect();
    storage::init();
    if let Some(saved) = storage::settings() {
        buzzer::set_sound(saved.sound);
    }
    spawner.spawn(power::off_task().unwrap());
    spawner.spawn(battery::task(adc::Pins, mcu.kind).unwrap());
    spawner.spawn(usb::task().unwrap());
    spawner.spawn(scpi::task().unwrap());
    spawner.spawn(keys::task(matrix::Pins).unwrap());
    let lcd = lcd::Lcd::new();
    spawner.spawn(crate::fpga::task(link::Pins, leds::Leds).unwrap());
    spawner.spawn(dmm::task(cs7721::Pins).unwrap());
    ui::run(lcd, mcu).await
}
