//! The virtual device: the firmware as a program on the computer. The
//! modules here of the names of the drivers take their place (see
//! `src/main.rs`); this one starts the tasks, as `src/board.rs` does on
//! the scope, and `fpga.rs` and `signal.rs` are the models of the FPGA
//! and of what is at the inputs.
//!
//! Every task is in one executor here. On the scope USB, the keys and the
//! power key run above the main one.

pub mod files;
pub mod fpga;
pub mod gateware;
pub mod signal;
pub mod websocket;
#[cfg(feature = "window")]
mod window;

use std::ffi::OsString;
use std::net::TcpListener;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use embassy_executor::{Executor, Spawner};

use crate::{
    VERSION, adc, battery, buzzer, cs7721, dmm, keys, lcd, leds, link, matrix, mcu, power, println,
    scpi, storage, ui, usb,
};
use files::Files;
use signal::Signal;

const USAGE: &str = "Usage: hantek2xx2-sim [OPTIONS]
       cargo sim -- [OPTIONS]

The firmware as a virtual device on the computer: the screen and the keys
in a window, and SCPI commands on a TCP port, which is a WebSocket too.

Options:
  --listen ADDRESS    address and port to listen on. Default: 127.0.0.1:5025
  --origin URL        let web pages from URL connect, as https://example.com,
                      or null for a page from a file. Can be given more
                      than once. Pages from this computer and from
                      https://fyfar.github.io can always connect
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
  --battery           start on the battery, not on USB power. The zero of
                      the inputs moves a little on USB power, as on a
                      scope
  --stock-flash       a scope calibrated by an older stock firmware: the
                      factory calibration and the serial number are in
                      the flash of the processor, not in the FPGA
  --gateware          start with the setting Open gateware on: the model is
                      that of the open gateware, and not of Hantek's design
  --flash FILE        keep the settings, the zero calibration, the arbitrary
                      waveforms and the copy of the factory calibration in
                      FILE, and do not keep the signals.
                      Default: all of them are kept in a folder of the
                      user, and saved when the window is closed. With
                      --headless nothing is kept
  --no-flash          start with the default settings and signals, and do
                      not save them
  --no-waits          leave out the waits that the model does not need:
                      for the inputs, relays and clock to settle, and for
                      the start of a capture to be heard. A zero
                      calibration takes seconds, not a minute
  --headless          no window
  --quiet             do not print the console output of the firmware
  -h, --help          print this help
  -V, --version       print the version

Try it with: tools/scpi.py -p socket://127.0.0.1:5025 '*IDN?'";

pub struct Options {
    pub listen: String,
    /// Of web pages, besides those that `websocket.rs` knows.
    pub origins: Vec<String>,
    pub generator: bool,
    /// `--battery`: not on external power at start.
    pub battery: bool,
    /// `--stock-flash`: `CaliParam` at `0x08059800`, not in the UFM.
    pub stock_flash: bool,
    /// `--gateware`: the setting `Open gateware` on, whatever is saved.
    pub gateware: bool,
    pub files: Files,
    /// The signals of `--ch1` and `--ch2`.
    signals: [Option<Signal>; 2],
    pub headless: bool,
    pub quiet: bool,
    /// `--no-waits`: see `fpga::model_wait`.
    pub no_waits: bool,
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

/// Takes the signals of the last run, and over them those of the options.
fn load_signals(options: &Options) {
    let mut signals = *SIGNALS.lock().unwrap();
    if let Some(path) = &options.files.signals {
        match files::read_signals(path) {
            Ok(Some(saved)) => signals = saved,
            Ok(None) => {}
            Err(e) => eprintln!("{}: {e}. The default signals are used.", path.display()),
        }
    }
    for (ch, signal) in signals.into_iter().enumerate() {
        set_signal(ch, options.signals[ch].unwrap_or(signal));
    }
}

/// Keeps the signals for the next run.
pub fn save_signals() {
    if let Some(path) = &options().files.signals
        && let Err(e) = files::write_signals(path, [signal(0), signal(1)])
    {
        eprintln!("{}: {e}", path.display());
    }
}

/// Something that the inputs depend on changed, besides the signals.
pub fn inputs_changed() {
    CHANGED.store(true, Ordering::Release);
}

fn take_changed() -> bool {
    CHANGED.swap(false, Ordering::Acquire)
}

/// The options, or what to print in place of running. `variable` is an
/// environment variable.
fn parse(
    mut arguments: impl Iterator<Item = String>,
    variable: impl Fn(&str) -> Option<OsString>,
) -> Result<Options, Result<String, String>> {
    let mut options = Options {
        listen: "127.0.0.1:5025".into(),
        origins: Vec::new(),
        generator: true,
        battery: false,
        stock_flash: false,
        gateware: false,
        files: Files::default(),
        signals: [None; 2],
        headless: !cfg!(feature = "window"),
        quiet: false,
        no_waits: false,
    };
    let mut keep = true;
    while let Some(argument) = arguments.next() {
        let mut value = || {
            arguments
                .next()
                .ok_or_else(|| Err(format!("{argument} needs a value")))
        };
        match argument.as_str() {
            "--listen" => options.listen = value()?,
            "--origin" => options.origins.push(value()?),
            "--ch1" => options.signals[0] = Some(value()?.parse().map_err(Err)?),
            "--ch2" => options.signals[1] = Some(value()?.parse().map_err(Err)?),
            "--no-generator" => options.generator = false,
            "--battery" => options.battery = true,
            "--stock-flash" => options.stock_flash = true,
            "--gateware" => options.gateware = true,
            "--flash" => options.files.flash = Some(value()?.into()),
            "--no-flash" => keep = false,
            "--headless" => options.headless = true,
            "--quiet" => options.quiet = true,
            "--no-waits" => options.no_waits = true,
            "-h" | "--help" => return Err(Ok(USAGE.into())),
            "-V" | "--version" => return Err(Ok(format!("hantek2xx2-fw {VERSION}"))),
            _ => return Err(Err(format!("{argument}: not an option, see --help"))),
        }
    }
    if !keep && options.files.flash.is_some() {
        return Err(Err("--flash and --no-flash do not go together".into()));
    }
    if keep && options.files.flash.is_none() && !options.headless {
        match Files::own(options.generator, variable) {
            Some(files) => options.files = files,
            None => eprintln!("No folder of the user is known. The settings will not be saved."),
        }
    }
    Ok(options)
}

pub fn main() -> ExitCode {
    let options = match parse(std::env::args().skip(1), |name| std::env::var_os(name)) {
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
    load_signals(options);
    if options.battery {
        usb::set_external_power(false);
    }
    let listener = match TcpListener::bind(&options.listen) {
        Ok(listener) => listener,
        Err(e) => {
            eprintln!("{}: {e}", options.listen);
            return ExitCode::FAILURE;
        }
    };
    // The port that was taken, also for `:0`: `tools/test-sim.py` reads
    // it here.
    match listener.local_addr() {
        Ok(address) => eprintln!("SCPI on {address}"),
        Err(_) => eprintln!("SCPI on {}", options.listen),
    }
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
        crate::gateware::start(saved.gateware);
    }
    if options().gateware {
        crate::gateware::start(true);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn files(arguments: &[&str]) -> Result<Files, String> {
        let home = std::env::temp_dir().into_os_string();
        parse(arguments.iter().map(|a| a.to_string()), |_| {
            Some(home.clone())
        })
        .map(|options| options.files)
        .map_err(|e| e.unwrap_err())
    }

    #[test]
    fn what_is_kept() {
        let given = Files {
            flash: Some("a.bin".into()),
            signals: None,
        };
        assert_eq!(files(&["--flash", "a.bin"]).unwrap(), given);
        assert_eq!(files(&["--headless", "--flash", "a.bin"]).unwrap(), given);
        assert_eq!(files(&["--headless"]).unwrap(), Files::default());
        assert_eq!(files(&["--no-flash"]).unwrap(), Files::default());
        assert!(files(&["--no-flash", "--flash", "a.bin"]).is_err());
    }

    #[test]
    #[cfg(feature = "window")]
    fn each_model_has_its_files() {
        let own = files(&[]).unwrap();
        assert!(own.flash.is_some() && own.signals.is_some());
        let other = files(&["--no-generator"]).unwrap();
        assert!(own.flash != other.flash && own.signals != other.signals);
    }
}
