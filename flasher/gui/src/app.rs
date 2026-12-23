//! The window: the device in DFU mode, the four things to do with it, the
//! progress and a log. The work runs in a thread of its own and tells
//! the window what it does through a channel; another thread looks for
//! the device once a second. Until a backup was saved, the window asks
//! for one (`config`).

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use eframe::egui;
use hantek2xx2_dfu as dfu;

use crate::config::Config;

enum Message {
    Devices(Result<Vec<String>, String>),
    Event(dfu::Event),
    /// The lines for the log, or the error, and whether the work was a
    /// backup.
    Done(Result<Vec<String>, String>, bool),
}

enum Work {
    Backup(PathBuf),
    /// The firmware, and whether to erase the settings of this firmware.
    Flash(dfu::Image, bool),
    /// The backup.
    Restore(Vec<u8>),
    Start,
}

/// What waits for the user to say yes, and the device it was asked for:
/// `App::chosen` can become another one meanwhile (`App::receive`).
struct Asking {
    location: String,
    write: Write,
}

enum Write {
    /// The file, the firmware in it, and whether to erase the settings
    /// and the zero calibration of this firmware: no unless the user
    /// ticks it.
    Flash(PathBuf, dfu::Image, bool),
    /// The file and its bytes.
    Restore(PathBuf, Vec<u8>),
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Info,
    Warning,
    Error,
}

pub struct App {
    sender: Sender<Message>,
    receiver: Receiver<Message>,
    devices: Result<Vec<String>, String>,
    chosen: Option<String>,
    busy: bool,
    step: String,
    progress: Option<f32>,
    log: Vec<(Kind, String)>,
    asking: Option<Asking>,
    start_after: bool,
    closing_refused: bool,
    config: Config,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> App {
        let (sender, receiver) = channel();
        let poller = sender.clone();
        let ctx = cc.egui_ctx.clone();
        std::thread::spawn(move || {
            loop {
                let found = dfu::list()
                    .map(|found| found.iter().map(dfu::Found::location).collect())
                    .map_err(|e| e.to_string());
                if poller.send(Message::Devices(found)).is_err() {
                    return;
                }
                ctx.request_repaint();
                std::thread::sleep(Duration::from_secs(1));
            }
        });
        App {
            sender,
            receiver,
            devices: Ok(Vec::new()),
            chosen: None,
            busy: false,
            step: String::new(),
            progress: None,
            log: Vec::new(),
            asking: None,
            start_after: true,
            closing_refused: false,
            config: Config::load(),
        }
    }

    /// Changes the config and saves it; an error only goes to the log, and
    /// the window keeps the change until it is closed.
    fn configure(&mut self, change: impl FnOnce(&mut Config)) {
        let before = self.config;
        change(&mut self.config);
        if self.config != before
            && let Err(text) = self.config.save()
        {
            self.note(
                Kind::Warning,
                format!("The settings were not saved: {text}"),
            );
        }
    }

    /// The write of a firmware warns that there is no backup.
    fn warn_no_backup(&self) -> bool {
        !self.config.backup_made && !self.config.write_without_backup
    }

    fn note(&mut self, kind: Kind, text: impl Into<String>) {
        self.log.push((kind, text.into()));
    }

    fn receive(&mut self) {
        while let Ok(message) = self.receiver.try_recv() {
            match message {
                Message::Devices(found) => {
                    if let Ok(found) = &found
                        && !self.chosen.as_ref().is_some_and(|c| found.contains(c))
                    {
                        self.chosen = found.first().cloned();
                    }
                    self.devices = found;
                }
                Message::Event(dfu::Event::Step(step)) => {
                    self.note(Kind::Info, step.clone());
                    self.step = step;
                    self.progress = None;
                }
                Message::Event(dfu::Event::Progress { done, total }) => {
                    self.progress = Some(done as f32 / total.max(1) as f32);
                }
                Message::Event(dfu::Event::Warning(text)) => self.note(Kind::Warning, text),
                Message::Event(dfu::Event::Took { .. }) => {}
                Message::Done(result, backup) => {
                    self.busy = false;
                    self.progress = None;
                    self.step.clear();
                    match result {
                        Ok(lines) => {
                            for line in lines {
                                self.note(Kind::Info, line);
                            }
                            if backup {
                                self.configure(|c| c.backup_made = true);
                            }
                        }
                        Err(text) => self.note(Kind::Error, text),
                    }
                }
            }
        }
    }

    /// Asks before `write` goes to the device chosen now.
    fn ask(&mut self, write: Write) {
        if let Some(location) = self.chosen.clone() {
            self.asking = Some(Asking { location, write });
        }
    }

    fn spawn(&mut self, ctx: &egui::Context, location: String, work: Work) {
        let sender = self.sender.clone();
        let ctx = ctx.clone();
        let start_after = self.start_after;
        let backup = matches!(work, Work::Backup(_));
        self.busy = true;
        self.closing_refused = false;
        std::thread::spawn(move || {
            let mut report = |event| {
                let _ = sender.send(Message::Event(event));
                ctx.request_repaint();
            };
            let result = run(&location, work, start_after, &mut report);
            let _ = sender.send(Message::Done(result, backup));
            ctx.request_repaint();
        });
    }

    fn ask_backup(&mut self, ctx: &egui::Context) {
        let Some(location) = self.chosen.clone() else {
            return;
        };
        let Some(path) = rfd::FileDialog::new()
            .set_title("Save the backup of the flash")
            .set_file_name(format!("hantek2xx2-backup-{}.bin", today()))
            .add_filter("Backup", &["bin"])
            .save_file()
        else {
            return;
        };
        self.spawn(ctx, location, Work::Backup(path));
    }

    fn ask_flash(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Choose the firmware")
            .add_filter("Firmware", &["dfu", "bin"])
            .pick_file()
        else {
            return;
        };
        match std::fs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| dfu::Image::parse(&bytes).map_err(|e| e.to_string()))
        {
            Ok(image) => self.ask(Write::Flash(path, image, false)),
            Err(text) => self.note(Kind::Error, format!("{}: {text}", name(&path))),
        }
    }

    fn ask_restore(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Choose the backup")
            .add_filter("Backup", &["bin"])
            .pick_file()
        else {
            return;
        };
        match std::fs::read(&path) {
            Ok(bytes) => self.ask(Write::Restore(path, bytes)),
            Err(e) => self.note(Kind::Error, format!("{}: {e}", name(&path))),
        }
    }

    fn device(&mut self, ui: &mut egui::Ui) {
        match &self.devices {
            Err(text) => {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    format!("USB devices cannot be listed: {text}"),
                );
            }
            Ok(found) if found.is_empty() => {
                ui.label("No scope in DFU mode. Hold F1 while turning the scope on, and connect it to this computer.");
            }
            Ok(found) if found.len() == 1 => {
                ui.label(format!("Scope in DFU mode at USB {}.", found[0]));
            }
            Ok(found) => {
                let found = found.clone();
                ui.horizontal(|ui| {
                    ui.label("More than one device is in DFU mode. Use the one at USB");
                    egui::ComboBox::from_id_salt("device")
                        .selected_text(self.chosen.clone().unwrap_or_default())
                        .show_ui(ui, |ui| {
                            for location in found {
                                ui.selectable_value(
                                    &mut self.chosen,
                                    Some(location.clone()),
                                    location,
                                );
                            }
                        });
                });
            }
        }
    }

    fn backup_reminder(&self, ui: &mut egui::Ui) {
        if !self.config.backup_made {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "No backup of the flash was made with this program. A backup brings the stock \
                 firmware back with its settings: use \"Back up the flash\" before the first \
                 write of this firmware, and keep the file.",
            );
        }
    }

    fn actions(&mut self, ui: &mut egui::Ui) {
        let ready = !self.busy && self.chosen.is_some();
        ui.add_enabled_ui(ready, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .button("Back up the flash")
                    .on_hover_text("Read the whole flash twice into a file. Do this before the first write, and keep the file.")
                    .clicked()
                {
                    self.ask_backup(ui.ctx());
                }
                if ui
                    .button("Write firmware")
                    .on_hover_text("Write a firmware from a .dfu or .bin file.")
                    .clicked()
                {
                    self.ask_flash();
                }
                if ui
                    .button("Restore a backup")
                    .on_hover_text("Write a backup of the whole flash back. The bootloader is not written.")
                    .clicked()
                {
                    self.ask_restore();
                }
                if ui
                    .button("Start the firmware")
                    .on_hover_text("Leave DFU mode without writing anything.")
                    .clicked()
                    && let Some(location) = self.chosen.clone()
                {
                    self.spawn(ui.ctx(), location, Work::Start);
                }
            });
            ui.checkbox(&mut self.start_after, "Start the firmware after a write");
        });
    }

    fn confirm(&mut self, ctx: &egui::Context) {
        let warn = self.warn_no_backup();
        let Some(Asking { location, write }) = &mut self.asking else {
            return;
        };
        let gone = gone(&self.devices, location);
        let device = if gone {
            format!(
                "The scope at USB {location} is no longer in DFU mode. \
                 Cancel, and choose the device again."
            )
        } else {
            format!("The scope at USB {location} is written.")
        };
        let mut warning = None;
        let (title, text, button, tick) = match write {
            Write::Flash(path, image, erase) => (
                format!("Write {}?", name(path)),
                format!(
                    "{} bytes are written from {:#010x}. The firmware in the scope is replaced.",
                    image.size(),
                    dfu::APP_START
                ),
                if warn {
                    warning = Some(
                        "No backup of the flash was made. Without a backup, the stock firmware \
                         comes back without its settings and saved waveforms. To keep them, \
                         cancel, and use \"Back up the flash\" first.",
                    );
                    "Write without a backup"
                } else {
                    "Write"
                },
                Some((
                    erase,
                    "Also erase the settings and the zero calibration",
                    "Erase what this firmware saved at 0x0807c000: it then starts with the \
                     default settings, and its zero calibration has to be run again. The \
                     calibration of the scope is not touched.",
                )),
            ),
            Write::Restore(path, _) => (
                format!("Restore {}?", name(path)),
                format!(
                    "Everything from {:#010x} to the end of the flash becomes what the backup holds: \
                     the firmware and its settings, or those of the stock firmware. \
                     The bootloader is not written.",
                    dfu::APP_START
                ),
                "Restore",
                None,
            ),
        };
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("confirm")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.heading(title);
            if let Some(warning) = warning {
                ui.add_space(6.0);
                ui.colored_label(ui.visuals().warn_fg_color, warning);
            }
            ui.add_space(6.0);
            if gone {
                ui.colored_label(ui.visuals().error_fg_color, device);
            } else {
                ui.label(device);
            }
            ui.add_space(6.0);
            ui.label(text);
            if let Some((value, label, hover)) = tick {
                ui.add_space(6.0);
                ui.checkbox(value, label).on_hover_text(hover);
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.add_enabled(!gone, egui::Button::new(button)).clicked() {
                    answer = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    answer = Some(false);
                }
            });
        });
        match answer {
            Some(true) => {
                let Some(Asking { location, write }) = self.asking.take() else {
                    return;
                };
                let work = match write {
                    Write::Flash(_, image, erase) => {
                        if warn {
                            self.configure(|c| c.write_without_backup = true);
                        }
                        Work::Flash(image, erase)
                    }
                    Write::Restore(_, bytes) => Work::Restore(bytes),
                };
                self.spawn(ctx, location, work);
            }
            Some(false) => self.asking = None,
            None => {}
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.receive();
        let ctx = ui.ctx().clone();

        // A write cut short leaves a firmware that does not start; the
        // bootloader is still there, but there is no need for that.
        if ctx.input(|i| i.viewport().close_requested()) && self.busy {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.closing_refused = true;
        }

        egui::Panel::top("device").show(ui, |ui| {
            ui.add_space(6.0);
            self.device(ui);
            ui.add_space(6.0);
            self.backup_reminder(ui);
            self.actions(ui);
            ui.add_space(6.0);
        });
        egui::Panel::bottom("progress").show(ui, |ui| {
            ui.add_space(4.0);
            if self.closing_refused {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    "Wait until the work ends before closing the window.",
                );
            }
            if self.busy {
                ui.label(&self.step);
                ui.add(egui::ProgressBar::new(self.progress.unwrap_or(0.0)).show_percentage());
            } else {
                ui.label("Ready.");
            }
            ui.add_space(4.0);
        });
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .stick_to_bottom(true)
                .auto_shrink(false)
                .show(ui, |ui| {
                    for (kind, text) in &self.log {
                        let color = match kind {
                            Kind::Info => ui.visuals().text_color(),
                            Kind::Warning => ui.visuals().warn_fg_color,
                            Kind::Error => ui.visuals().error_fg_color,
                        };
                        ui.colored_label(color, text);
                    }
                });
        });
        self.confirm(&ctx);
    }
}

fn name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// Whether the device at `location` went away. Not known while the
/// devices cannot be listed: `open` looks for it again before a write.
fn gone(devices: &Result<Vec<String>, String>, location: &str) -> bool {
    devices
        .as_ref()
        .is_ok_and(|found| !found.iter().any(|f| f == location))
}

/// The device at `location`, opened.
fn open(location: &str, report: &mut dyn FnMut(dfu::Event)) -> Result<dfu::Dfu, String> {
    let found = dfu::list().map_err(|e| e.to_string())?;
    let device = found
        .iter()
        .find(|f| f.location() == location)
        .ok_or("The scope is no longer in DFU mode.")?;
    report(dfu::Event::Step(format!(
        "Opening the scope at USB {location}"
    )));
    device.open().map_err(|e| e.to_string())
}

/// Does the work; what it gives are the last lines of the log: what was
/// done, and the time it took when something was read or written.
fn run(
    location: &str,
    work: Work,
    start_after: bool,
    report: &mut dyn FnMut(dfu::Event),
) -> Result<Vec<String>, String> {
    let since = Instant::now();
    let times = Cell::new(dfu::Times::default());
    let mut report = |event: dfu::Event| {
        let mut added = times.get();
        added.add(&event);
        times.set(added);
        report(event);
    };
    let report = &mut report;
    // Taken before the firmware is started, which is not timed.
    let took = || times.get().summary(since.elapsed());
    let failed = |e: dfu::Error| e.to_string();
    let mut flash = open(location, report)?;
    match work {
        Work::Backup(path) => {
            let data = dfu::backup(&mut flash, report).map_err(failed)?;
            // A backup is the one copy of what a device had: never
            // written over.
            std::fs::File::create_new(&path)
                .and_then(|mut file| {
                    use std::io::Write;
                    file.write_all(&data)?;
                    file.sync_all()
                })
                .map_err(|e| match e.kind() {
                    std::io::ErrorKind::AlreadyExists => {
                        format!(
                            "{} exists already. Choose another name for the backup.",
                            path.display()
                        )
                    }
                    _ => format!("{}: {e}", path.display()),
                })?;
            Ok(vec![
                format!(
                    "Saved {} bytes to {}. Keep this file.",
                    data.len(),
                    path.display()
                ),
                took(),
            ])
        }
        Work::Flash(image, erase) => {
            let done = dfu::write_image(&mut flash, &image, report).map_err(failed)?;
            let mut lines = vec![done.summary()];
            if erase {
                let erased = dfu::erase_settings(&mut flash, report).map_err(failed)?;
                lines.push(dfu::erased_summary(&erased));
            }
            let took = took();
            if start_after {
                dfu::start_firmware(&mut flash, report).map_err(failed)?;
                lines.push("The firmware was started.".into());
            }
            lines.push(took);
            Ok(lines)
        }
        Work::Restore(bytes) => {
            let done = dfu::restore(&mut flash, &bytes, report).map_err(failed)?;
            let text = format!("The backup was restored. {}", done.summary());
            let took = took();
            if start_after {
                dfu::start_firmware(&mut flash, report).map_err(failed)?;
                Ok(vec![format!("{text} The firmware was started."), took])
            } else {
                Ok(vec![text, took])
            }
        }
        Work::Start => {
            dfu::start_firmware(&mut flash, report).map_err(failed)?;
            Ok(vec!["The firmware was started.".into()])
        }
    }
}

/// Today's date, UTC, as 2026-12-15, for the name of a backup.
fn today() -> String {
    let days = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86_400) as i64;
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::gone;

    #[test]
    fn device_of_the_question() {
        let both = Ok(vec!["1:4".to_string(), "1:5".to_string()]);
        assert!(!gone(&both, "1:5"));
        // Another device is left: not the one that was asked for.
        assert!(gone(&Ok(vec!["1:4".to_string()]), "1:5"));
        assert!(gone(&Ok(Vec::new()), "1:5"));
        assert!(!gone(&Err("no permission".to_string()), "1:5"));
    }
}
