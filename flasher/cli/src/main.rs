//! `hantek-flash`: the flasher on the command line. See FLASHING.md.

use std::io::Write;
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use dfu::{Dfu, Error, Event, Times};
use hantek2xx2_dfu as dfu;

const USAGE: &str = "Usage: hantek-flash [--device BUS:ADDRESS] COMMAND

Put the scope in DFU mode first: hold F1 while turning it on.

Commands:
  list                    list the devices in DFU mode
  check FILE              tell what a firmware file would write, without
                          a device
  backup FILE             read the whole flash twice into FILE
  flash FILE [--erase-settings] [--no-leave]
                          write a firmware (.dfu or .bin) and start it
  restore FILE [--calibration] [--no-leave]
                          write a backup back, all but the bootloader
                          and the copy of the calibration, and start
                          the firmware in it
  leave                   start the firmware without writing anything

Options:
  --device BUS:ADDRESS    the device to use, as `list` shows it, when
                          more than one is in DFU mode
  --no-leave              stay in DFU mode after writing
  --erase-settings        with `flash`, also erase the settings and the
                          zero calibration that this firmware saved at
                          0x0805e000. It then starts with the defaults
                          and without a zero calibration
  --calibration           with `restore`, write the backup's copy of the
                          calibration at 0x0806f000 too. Only for a
                          backup of this same scope
  --version               print the version
  --help                  print this help";

enum Command {
    List,
    Check(String),
    Backup(String),
    Flash(String),
    Restore(String),
    Leave,
}

struct Arguments {
    command: Command,
    device: Option<String>,
    leave: bool,
    calibration: bool,
    erase_settings: bool,
}

fn parse() -> Result<Option<Arguments>, String> {
    let mut device = None;
    let mut leave = true;
    let mut calibration = false;
    let mut erase_settings = false;
    let mut words = Vec::new();
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--device" => device = Some(arguments.next().ok_or("--device needs BUS:ADDRESS")?),
            "--no-leave" => leave = false,
            "--calibration" => calibration = true,
            "--erase-settings" => erase_settings = true,
            "--help" | "-h" => {
                println!("{USAGE}");
                return Ok(None);
            }
            "--version" | "-V" => {
                println!("hantek-flash {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            other if other.starts_with("--") => return Err(format!("Unknown option: {other}")),
            _ => words.push(argument),
        }
    }
    let mut words = words.into_iter();
    let name = words.next().ok_or("No command given")?;
    let mut file = || words.next().ok_or(format!("`{name}` needs a file name"));
    let command = match name.as_str() {
        "list" => Command::List,
        "check" => Command::Check(file()?),
        "backup" => Command::Backup(file()?),
        "flash" => Command::Flash(file()?),
        "restore" => Command::Restore(file()?),
        "leave" => Command::Leave,
        other => return Err(format!("Unknown command: {other}")),
    };
    if let Some(extra) = words.next() {
        return Err(format!("Too many arguments: {extra}"));
    }
    if !leave && !matches!(command, Command::Flash(_) | Command::Restore(_)) {
        return Err("--no-leave goes with `flash` and `restore`".into());
    }
    if calibration && !matches!(command, Command::Restore(_)) {
        return Err("--calibration goes with `restore`".into());
    }
    if erase_settings && !matches!(command, Command::Flash(_)) {
        return Err("--erase-settings goes with `flash`".into());
    }
    Ok(Some(Arguments {
        command,
        device,
        leave,
        calibration,
        erase_settings,
    }))
}

/// Prints the events of an operation: a line for each step, the
/// progress on it in percent; and adds up the time it took.
struct Reporter {
    step: String,
    percent: Option<u32>,
    times: Times,
    since: Instant,
}

impl Reporter {
    fn new() -> Reporter {
        Reporter {
            step: String::new(),
            percent: None,
            times: Times::default(),
            since: Instant::now(),
        }
    }

    /// The time each phase took, and the time since the start.
    fn times(&mut self) {
        self.end_line();
        eprintln!("{}", self.times.summary(self.since.elapsed()));
    }

    fn end_line(&mut self) {
        if self.percent.take().is_some() {
            eprintln!();
        }
    }

    fn event(&mut self, event: Event) {
        self.times.add(&event);
        match event {
            Event::Step(step) => {
                self.end_line();
                eprintln!("{step}");
                self.step = step;
            }
            Event::Progress { done, total } => {
                let percent = (done as u64 * 100 / total.max(1) as u64) as u32;
                if self.percent != Some(percent) {
                    self.percent = Some(percent);
                    eprint!("\r  {percent:3} %");
                    let _ = std::io::stderr().flush();
                }
            }
            Event::Warning(text) => {
                self.end_line();
                eprintln!("Warning: {text}");
            }
            Event::Took { .. } => {}
        }
    }
}

/// The one device in DFU mode, or the one `--device` names.
fn open(device: Option<&str>) -> Result<Dfu, String> {
    let found = dfu::list().map_err(|e| e.to_string())?;
    let chosen = match device {
        Some(location) => found
            .iter()
            .find(|f| f.location() == location)
            .ok_or(format!(
                "No device in DFU mode at {location}. `hantek-flash list` shows where they are."
            ))?,
        None => match found.as_slice() {
            [] => {
                return Err(
                    "No device in DFU mode. Hold F1 while turning the scope on, \
                            and connect it to this computer."
                        .into(),
                );
            }
            [one] => one,
            _ => {
                return Err("More than one device is in DFU mode. \
                            Choose one with --device, as `hantek-flash list` shows them."
                    .into());
            }
        },
    };
    let opened = chosen.open().map_err(|e| e.to_string())?;
    eprintln!(
        "Device at {}, flash of {} KB",
        chosen.location(),
        dfu::Flash::layout(&opened).size() / 1024
    );
    Ok(opened)
}

fn read_file(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

fn run(arguments: Arguments) -> Result<(), String> {
    let mut reporter = Reporter::new();
    let failed = |e: Error| e.to_string();
    let device = arguments.device.as_deref();
    match arguments.command {
        Command::List => {
            let found = dfu::list().map_err(failed)?;
            if found.is_empty() {
                println!("No device in DFU mode. Hold F1 while turning the scope on.");
            }
            for f in found {
                match f.open() {
                    Ok(opened) => {
                        // Only alternate setting 0, the internal flash, is
                        // real: the others ("SPI Flash", "NOR Flash") are
                        // left over from ST's example, see "The bootloader
                        // as a USB device" in docs/bootloader.md.
                        let d = opened.description();
                        let layout = dfu::Flash::layout(&opened);
                        println!(
                            "{}  bootloader version {:04x}, flash of {} KB at {:#010x}",
                            f.location(),
                            d.version,
                            layout.size() / 1024,
                            layout.start
                        );
                        println!("  {}", d.alternates[0]);
                    }
                    Err(error) => println!("{}  cannot be opened: {error}", f.location()),
                }
            }
        }
        Command::Check(path) => {
            let image = dfu::Image::parse(&read_file(&path)?).map_err(failed)?;
            for element in &image.elements {
                println!(
                    "{} bytes at {:#010x} to {:#010x}",
                    element.data.len(),
                    element.address,
                    element.end()
                );
            }
            println!("{path} can be written with `hantek-flash flash`.");
        }
        Command::Backup(path) => {
            // A backup is the one copy of what a device had: never
            // written over.
            if Path::new(&path).exists() {
                return Err(format!(
                    "{path} exists already. Choose another name for the backup."
                ));
            }
            let mut flash = open(device)?;
            let data = dfu::backup(&mut flash, &mut |e| reporter.event(e)).map_err(failed)?;
            reporter.end_line();
            let mut file = std::fs::File::create_new(&path).map_err(|e| format!("{path}: {e}"))?;
            file.write_all(&data)
                .and_then(|()| file.sync_all())
                .map_err(|e| format!("{path}: {e}"))?;
            eprintln!("Saved {} bytes to {path}. Keep this file.", data.len());
            reporter.times();
        }
        Command::Flash(path) => {
            let image = dfu::Image::parse(&read_file(&path)?).map_err(failed)?;
            let mut flash = open(device)?;
            eprintln!("Writing {} bytes from {path}", image.size());
            let done =
                dfu::write_image(&mut flash, &image, &mut |e| reporter.event(e)).map_err(failed)?;
            reporter.end_line();
            eprintln!("{}", done.summary());
            if arguments.erase_settings {
                let erased =
                    dfu::erase_settings(&mut flash, &mut |e| reporter.event(e)).map_err(failed)?;
                reporter.end_line();
                eprintln!("{}", dfu::erased_summary(&erased));
            }
            reporter.times();
            if arguments.leave {
                dfu::start_firmware(&mut flash, &mut |e| reporter.event(e)).map_err(failed)?;
            }
        }
        Command::Restore(path) => {
            let data = read_file(&path)?;
            let mut flash = open(device)?;
            let done = dfu::restore(&mut flash, &data, arguments.calibration, &mut |e| {
                reporter.event(e)
            })
            .map_err(failed)?;
            reporter.end_line();
            eprintln!("The backup was restored. {}", done.summary());
            reporter.times();
            if arguments.leave {
                dfu::start_firmware(&mut flash, &mut |e| reporter.event(e)).map_err(failed)?;
            }
        }
        Command::Leave => {
            let mut flash = open(device)?;
            dfu::start_firmware(&mut flash, &mut |e| reporter.event(e)).map_err(failed)?;
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let arguments = match parse() {
        Ok(Some(arguments)) => arguments,
        Ok(None) => return ExitCode::SUCCESS,
        Err(text) => {
            eprintln!("{text}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(text) => {
            eprintln!("\n{text}");
            ExitCode::FAILURE
        }
    }
}
