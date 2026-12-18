//! The window of the virtual device: the screen, the keys of the front
//! panel for the mouse and the keyboard, and the signals at the inputs.
//! The firmware runs in a thread of its own; the window has the main
//! one, which some systems ask for.

use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Key, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2,
    vec2,
};

use crate::sim::signal::{MAX_HZ, MIN_HZ, Signal, Wave};
use crate::{keys, lcd, leds, matrix, power, sim, usb};

/// How often the screen is looked at.
const FRAME: Duration = Duration::from_millis(20);
/// A key is down for this long at the least, so that the scan of `keys`
/// sees a short press: three scans, 20 ms apart, and one to spare.
const PRESS: Duration = Duration::from_millis(80);

const RUN: Color32 = Color32::from_rgb(0x18, 0xc0, 0x58);
const STOP: Color32 = Color32::from_rgb(0xe0, 0x38, 0x30);

/// The keys of the front panel, by name, with those of the keyboard.
const KEYS: [(&str, Key, &str); 19] = [
    ("F1", Key::F1, "F1"),
    ("F2", Key::F2, "F2"),
    ("F3", Key::F3, "F3"),
    ("F4", Key::F4, "F4"),
    ("Scope", Key::S, "S"),
    ("DMM", Key::D, "D"),
    ("AWG", Key::G, "G"),
    ("Menu", Key::M, "M"),
    ("Auto", Key::A, "A"),
    ("Run/Stop", Key::Space, "Space"),
    ("Channel", Key::C, "C"),
    ("Time", Key::T, "T"),
    ("Trig", Key::R, "R"),
    ("Multi", Key::X, "X"),
    ("Enter", Key::Enter, "Enter"),
    ("Up", Key::ArrowUp, "Up"),
    ("Down", Key::ArrowDown, "Down"),
    ("Left", Key::ArrowLeft, "Left"),
    ("Right", Key::ArrowRight, "Right"),
];

/// The size of the part of the front panel that has the keys, in the
/// units of `PLACES`.
const PANEL: Vec2 = vec2(680.0, 530.0);
/// Where the keys are on the scope: left, top, width and height, taken
/// from a photo of a 2C72. `Power` is not one of the matrix.
const PLACES: [(&str, [f32; 4]); 20] = [
    ("F1", [20.0, 16.0, 130.0, 44.0]),
    ("F2", [190.0, 16.0, 130.0, 44.0]),
    ("F3", [360.0, 16.0, 130.0, 44.0]),
    ("F4", [530.0, 16.0, 130.0, 44.0]),
    ("Scope", [20.0, 110.0, 130.0, 58.0]),
    ("DMM", [190.0, 110.0, 130.0, 58.0]),
    ("AWG", [360.0, 110.0, 130.0, 58.0]),
    ("Menu", [530.0, 110.0, 130.0, 58.0]),
    ("Multi", [20.0, 222.0, 130.0, 58.0]),
    ("Enter", [530.0, 222.0, 130.0, 58.0]),
    ("Trig", [20.0, 326.0, 130.0, 58.0]),
    ("Auto", [530.0, 326.0, 130.0, 58.0]),
    ("Up", [277.0, 228.0, 126.0, 64.0]),
    ("Down", [277.0, 350.0, 126.0, 64.0]),
    ("Left", [180.0, 256.0, 64.0, 130.0]),
    ("Right", [436.0, 256.0, 64.0, 130.0]),
    ("Power", [44.0, 440.0, 82.0, 82.0]),
    ("Channel", [190.0, 452.0, 130.0, 58.0]),
    ("Time", [360.0, 452.0, 130.0, 58.0]),
    ("Run/Stop", [554.0, 440.0, 82.0, 82.0]),
];
/// How much of the height below the inputs the screen has.
const SCREEN_PART: f32 = 0.6;

/// The colours of the case and the keys.
const BODY: Color32 = Color32::from_gray(0x1c);
const GREY: Color32 = Color32::from_rgb(0xa8, 0xa6, 0x9e);
const BLUE: Color32 = Color32::from_rgb(0x5a, 0x82, 0xc8);
const DARK: Color32 = Color32::from_gray(0x38);
const INK: Color32 = Color32::from_gray(0x28);

/// What can be chosen for an input.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Output,
    Ground,
    Level,
    Periodic(Wave),
    Noise,
    Pdm,
}

impl Kind {
    const ALL: [Self; 8] = [
        Self::Output,
        Self::Periodic(Wave::Sine),
        Self::Periodic(Wave::Square),
        Self::Periodic(Wave::Triangle),
        Self::Pdm,
        Self::Noise,
        Self::Level,
        Self::Ground,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Output if sim::options().generator => "Generator output",
            Self::Output => "Test signal output",
            Self::Ground => "Ground",
            Self::Level => "DC voltage",
            Self::Periodic(Wave::Sine) => "Sine",
            Self::Periodic(Wave::Square) => "Square",
            Self::Periodic(Wave::Triangle) => "Triangle",
            Self::Noise => "Noise",
            Self::Pdm => "PDM sound, 4 Mbit/s",
        }
    }
}

/// What is set for an input. The values of a kind stay while another one
/// is chosen.
struct Input {
    kind: Kind,
    hz: f64,
    vpp: f64,
    offset: f64,
    level: f64,
    /// The level of a 1 of the PDM.
    high: f64,
}

impl Input {
    fn new(signal: Signal) -> Self {
        let mut input = Self {
            kind: Kind::Output,
            hz: 1000.0,
            vpp: 2.0,
            offset: 0.0,
            level: 1.0,
            high: 3.3,
        };
        match signal {
            Signal::Output => {}
            Signal::Level(0.0) => input.kind = Kind::Ground,
            Signal::Level(level) => (input.kind, input.level) = (Kind::Level, level),
            Signal::Periodic {
                wave,
                hz,
                vpp,
                offset,
            } => {
                input.kind = Kind::Periodic(wave);
                (input.hz, input.vpp, input.offset) = (hz, vpp, offset);
            }
            Signal::Noise(vpp) => (input.kind, input.vpp) = (Kind::Noise, vpp),
            Signal::Pdm(high) => (input.kind, input.high) = (Kind::Pdm, high),
        }
        input
    }

    fn signal(&self) -> Signal {
        match self.kind {
            Kind::Output => Signal::Output,
            Kind::Ground => Signal::Level(0.0),
            Kind::Level => Signal::Level(self.level),
            Kind::Periodic(wave) => Signal::Periodic {
                wave,
                hz: self.hz,
                vpp: self.vpp,
                offset: self.offset,
            },
            Kind::Noise => Signal::Noise(self.vpp),
            Kind::Pdm => Signal::Pdm(self.high),
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, ch: usize) {
        let before = self.signal();
        ui.label(format!("CH{} input", ch + 1));
        egui::ComboBox::from_id_salt(ch)
            .width(160.0)
            .selected_text(self.kind.label())
            .show_ui(ui, |ui| {
                for kind in Kind::ALL {
                    ui.selectable_value(&mut self.kind, kind, kind.label());
                }
            });
        ui.horizontal(|ui| match self.kind {
            Kind::Output | Kind::Ground => {}
            Kind::Level => volts(ui, "", &mut self.level, -100.0),
            Kind::Periodic(_) => {
                let speed = self.hz * 0.01;
                ui.add(
                    egui::DragValue::new(&mut self.hz)
                        .speed(speed)
                        .range(MIN_HZ..=MAX_HZ)
                        .custom_formatter(|hz, _| hertz(hz))
                        .custom_parser(parse_hertz),
                )
                .on_hover_text("Frequency. Drag it, or click it and enter a value, as 2.5 kHz.");
                volts(ui, " p-p", &mut self.vpp, 0.0);
                ui.label("offset");
                volts(ui, "", &mut self.offset, -100.0);
            }
            Kind::Noise => volts(ui, " p-p", &mut self.vpp, 0.0),
            Kind::Pdm => volts(ui, " high", &mut self.high, 0.0),
        });
        ui.end_row();
        if self.signal() != before {
            sim::set_signal(ch, self.signal());
        }
    }
}

fn volts(ui: &mut egui::Ui, of: &str, value: &mut f64, least: f64) {
    ui.add(
        egui::DragValue::new(value)
            .speed(0.02)
            .range(least..=200.0)
            .max_decimals(3)
            .suffix(format!(" V{of}")),
    );
}

fn hertz(hz: f64) -> String {
    let (value, unit) = match hz {
        1e6.. => (hz / 1e6, "MHz"),
        1e3.. => (hz / 1e3, "kHz"),
        _ => (hz, "Hz"),
    };
    let text = format!("{value:.4}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    format!("{text} {unit}")
}

fn parse_hertz(text: &str) -> Option<f64> {
    let text = text.trim().to_ascii_lowercase();
    let text = text.strip_suffix("hz").unwrap_or(&text).trim_end();
    let (number, factor) = match text.strip_suffix('k') {
        Some(number) => (number, 1e3),
        None => match text.strip_suffix('m') {
            Some(number) => (number, 1e6),
            None => (text, 1.0),
        },
    };
    let hz = number.trim_end().parse::<f64>().ok()? * factor;
    hz.is_finite().then_some(hz)
}

struct App {
    screen: egui::TextureHandle,
    /// What `screen` has.
    shown: Vec<u16>,
    inputs: [Input; 2],
    /// When each of `KEYS` was last seen pressed.
    pressed: [Option<Instant>; KEYS.len()],
    /// The keys that the mouse has down in this frame.
    held: [bool; KEYS.len()],
    /// Those that the keyboard has down, and were not pressed to type a
    /// value in.
    typed: [bool; KEYS.len()],
    typing: bool,
    closing: bool,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        cc.egui_ctx.set_theme(egui::Theme::Dark);
        Self {
            screen: cc.egui_ctx.load_texture(
                "screen",
                egui::ColorImage::filled([1, 1], Color32::BLACK),
                egui::TextureOptions::NEAREST,
            ),
            shown: Vec::new(),
            inputs: [0, 1].map(|ch| Input::new(sim::signal(ch))),
            pressed: [None; KEYS.len()],
            held: [false; KEYS.len()],
            typed: [false; KEYS.len()],
            typing: false,
            closing: false,
        }
    }

    /// The screen, in the middle of `room` and as large as it has place
    /// for.
    fn screen(&mut self, ui: &mut egui::Ui, room: Rect) {
        let (frame, backlight) = lcd::frame();
        if self.shown != frame {
            let pixels = frame.iter().map(|&pixel| colour(pixel)).collect();
            let size = [usize::from(lcd::WIDTH), usize::from(lcd::HEIGHT)];
            self.screen.set(
                egui::ColorImage::new(size, pixels),
                egui::TextureOptions::NEAREST,
            );
            self.shown = frame.to_vec();
        }
        // Whole pixels of the display for one of the scope, where there
        // are two or more: the dots of the grid stay alike.
        let per_point = ui.ctx().pixels_per_point();
        let own = vec2(lcd::WIDTH.into(), lcd::HEIGHT.into());
        let scale = (room.width() / own.x).min(room.height() / own.y) * per_point;
        let scale = if scale >= 2.0 { scale.floor() } else { scale } / per_point;
        let place = Rect::from_center_size(room.center(), own * scale);
        // The least backlight is still to be read.
        let light = (255.0 * (0.3 + 0.7 * backlight)) as u8;
        egui::Image::new((self.screen.id(), place.size()))
            .tint(Color32::from_gray(light))
            .paint_at(ui, place);
    }

    /// A key of the front panel; `scale` is of `PANEL`.
    fn key(&mut self, ui: &mut egui::Ui, place: Rect, scale: f32, name: &str) {
        let n = KEYS.iter().position(|key| key.0 == name);
        let hint = match n {
            Some(n) if name == "Multi" => {
                format!("Multi-function key. Key on the keyboard: {}", KEYS[n].2)
            }
            Some(n) => format!("Key on the keyboard: {}", KEYS[n].2),
            None => "Turn the virtual device off. This closes the window.".into(),
        };
        let button = ui
            .interact(place, ui.scope_id().with(name), egui::Sense::click())
            .on_hover_text(hint);
        button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), name));
        // The keyboard is for the keys of the scope.
        button.surrender_focus();
        let mut down = button.is_pointer_button_down_on();
        match n {
            Some(n) => {
                self.held[n] = down || button.clicked();
                down = self.down(n);
            }
            None if button.clicked() => power::press(),
            None => {}
        }

        let (face, ink) = match name {
            "Scope" | "DMM" | "AWG" | "Menu" => (BLUE, Color32::WHITE),
            "Up" | "Down" | "Left" | "Right" | "Enter" => (DARK, Color32::WHITE),
            "Power" => (STOP, Color32::WHITE),
            "Run/Stop" => (if leds::run() { RUN } else { STOP }, Color32::WHITE),
            _ => (GREY, INK),
        };
        let face = if down {
            face.lerp_to_gamma(Color32::BLACK, 0.35)
        } else if button.hovered() {
            face.lerp_to_gamma(Color32::WHITE, 0.15)
        } else {
            face
        };
        // The arrows are round on the side they point to.
        let (near, far) = ((10.0 * scale) as u8, (34.0 * scale) as u8);
        let corners = |nw, ne, sw, se| CornerRadius { nw, ne, sw, se };
        let corners = match name {
            "Up" => corners(far, far, near, near),
            "Down" => corners(near, near, far, far),
            "Left" => corners(far, near, far, near),
            "Right" => corners(near, far, near, far),
            _ => CornerRadius::same(near),
        };
        let painter = ui.painter();
        let rim = Stroke::new(1.5, Color32::BLACK);
        painter.rect(place, corners, face, rim, StrokeKind::Outside);

        let centre = place.center();
        let at = |x: f32, y: f32| centre + vec2(x, y) * scale;
        let shape = |points: Vec<Pos2>| Shape::convex_polygon(points, ink, Stroke::NONE);
        let line = Stroke::new(5.0 * scale, ink);
        match name {
            "Up" => {
                painter.add(shape(vec![at(0.0, -14.0), at(20.0, 13.0), at(-20.0, 13.0)]));
            }
            "Down" => {
                painter.add(shape(vec![
                    at(0.0, 14.0),
                    at(-20.0, -13.0),
                    at(20.0, -13.0),
                ]));
            }
            "Left" => {
                painter.add(shape(vec![at(-14.0, 0.0), at(13.0, -20.0), at(13.0, 20.0)]));
            }
            "Right" => {
                painter.add(shape(vec![
                    at(14.0, 0.0),
                    at(-13.0, 20.0),
                    at(-13.0, -20.0),
                ]));
            }
            // A head and shoulders.
            "Multi" => {
                painter.circle_filled(at(0.0, -8.0), 9.0 * scale, ink);
                let shoulders = Rect::from_min_max(at(-17.0, 3.0), at(17.0, 17.0));
                let round = (12.0 * scale) as u8;
                painter.rect_filled(shoulders, corners_top(round), ink);
            }
            "Power" => {
                // A ring that is open at the top, and a line in it.
                let ring = (0..=20).map(|i| {
                    let turn = (-50.0 + 280.0 * i as f32 / 20.0).to_radians();
                    at(17.0 * turn.cos(), 2.0 + 17.0 * turn.sin())
                });
                painter.add(Shape::line(ring.collect(), line));
                painter.line_segment([at(0.0, -20.0), at(0.0, -1.0)], line);
            }
            "Run/Stop" => {
                for x in [-15.0, -5.0] {
                    painter.line_segment([at(x, -15.0), at(x, 15.0)], line);
                }
                painter.add(shape(vec![at(2.0, -15.0), at(19.0, 0.0), at(2.0, 15.0)]));
            }
            _ => {
                let font = FontId::proportional(27.0 * scale);
                painter.text(centre, Align2::CENTER_CENTER, name, font, ink);
            }
        }
    }

    fn down(&self, n: usize) -> bool {
        self.pressed[n].is_some_and(|at| at.elapsed() < PRESS)
    }

    /// The keys, where they are on the scope.
    fn front_panel(&mut self, ui: &mut egui::Ui, room: Rect) {
        let scale = (room.width() / PANEL.x).min(room.height() / PANEL.y);
        let origin = Align2::CENTER_CENTER
            .align_size_within_rect(PANEL * scale, room)
            .min;
        let place = |[x, y, width, height]: [f32; 4]| {
            Rect::from_min_size(origin + vec2(x, y) * scale, vec2(width, height) * scale)
        };
        // The line around the two rows below the screen.
        let frame = place([1.0, 1.0, PANEL.x - 2.0, 192.0]);
        let line = Stroke::new(1.0, Color32::from_gray(0x48));
        ui.painter()
            .rect_stroke(frame, 14.0 * scale, line, StrokeKind::Inside);
        for (name, at) in PLACES {
            self.key(ui, place(at), scale, name);
        }
    }

    /// Gives the keys of the mouse and of the keyboard to the scan.
    fn scan(&mut self, ctx: &egui::Context) {
        // The `Enter` that ends a value is not for the scope either.
        let typing = ctx.egui_wants_keyboard_input();
        let was_typing = std::mem::replace(&mut self.typing, typing);
        let now = Instant::now();
        let mut keys = 0;
        for (n, &(name, key, _)) in KEYS.iter().enumerate() {
            let (pressed, down) = ctx.input(|i| (i.key_pressed(key), i.key_down(key)));
            if pressed && !typing && !was_typing {
                self.typed[n] = true;
            }
            if self.typed[n] || self.held[n] {
                self.pressed[n] = Some(now);
            }
            self.typed[n] &= down;
            if self.down(n)
                && let Some(code) = keys::code(name)
            {
                keys |= 1 << code;
            }
        }
        matrix::set(keys);
    }
}

/// The corners of something round at the top only.
fn corners_top(radius: u8) -> CornerRadius {
    CornerRadius {
        nw: radius,
        ne: radius,
        sw: 0,
        se: 0,
    }
}

/// RGB565 to the colours of the window.
fn colour(pixel: u16) -> Color32 {
    let part = |shift: u32, bits: u32| {
        let most = (1 << bits) - 1;
        (u32::from(pixel >> shift) & most) * 255 / most
    };
    Color32::from_rgb(part(11, 5) as u8, part(5, 6) as u8, part(0, 5) as u8)
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ctx.request_repaint_after(FRAME);
        // Closing the window is the power key, which saves the settings.
        // The second time it closes whatever the firmware does.
        if power::is_off() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if ctx.input(|i| i.viewport().close_requested()) && !self.closing {
            self.closing = true;
            power::press();
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }

        // At the top, as the sockets of the scope.
        egui::Panel::top("inputs").show(ui, |ui| {
            ui.add_space(6.0);
            egui::Grid::new("inputs")
                .min_row_height(24.0)
                .show(ui, |ui| {
                    for (ch, input) in self.inputs.iter_mut().enumerate() {
                        input.ui(ui, ch);
                    }
                    ui.label("Supply");
                    let mut external = usb::external_power();
                    if ui
                        .checkbox(&mut external, "USB power")
                        .on_hover_text(
                            "Powered by USB or by the battery. \
                             The zero of the inputs moves a little on USB power, as on a scope.",
                        )
                        .changed()
                    {
                        usb::set_external_power(external);
                    }
                    ui.end_row();
                });
            ui.add_space(6.0);
        });
        let body = egui::Frame::central_panel(ui.style()).fill(BODY);
        egui::CentralPanel::default().frame(body).show(ui, |ui| {
            let room = ui.available_rect_before_wrap();
            let (screen, keys) = room.split_top_bottom_at_fraction(SCREEN_PART);
            self.screen(ui, screen);
            self.front_panel(ui, keys.with_min_y(keys.min.y + 8.0));
            ui.allocate_rect(room, egui::Sense::hover());
        });
        self.scan(&ctx);
    }
}

/// Shows the window until the device is off.
pub fn run() -> Result<(), String> {
    let model = if sim::options().generator {
        "2D72"
    } else {
        "2C72"
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(format!("Hantek {model}, virtual"))
            .with_app_id("hantek2xx2-fw")
            .with_inner_size([660.0, 896.0])
            .with_min_inner_size([440.0, 480.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "hantek2xx2-fw",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_has_a_code() {
        let mut codes: Vec<_> = KEYS.iter().map(|key| keys::code(key.0).unwrap()).collect();
        codes.sort();
        assert_eq!(codes, (0..19).collect::<Vec<_>>());
    }

    #[test]
    fn every_key_has_a_place() {
        let panel = Rect::from_min_size(Pos2::ZERO, PANEL);
        let places = PLACES.map(|(name, [x, y, width, height])| {
            let place = Rect::from_min_size(Pos2::new(x, y), vec2(width, height));
            assert!(panel.contains_rect(place), "{name}");
            (name, place)
        });
        for (i, (name, place)) in places.iter().enumerate() {
            let known = KEYS.iter().any(|key| key.0 == *name);
            assert!(known || *name == "Power", "{name}");
            for (other, its) in &places[i + 1..] {
                assert!(name != other && !place.intersects(*its), "{name}, {other}");
            }
        }
    }

    #[test]
    fn frequencies() {
        for (hz, text) in [(0.5, "0.5 Hz"), (1000.0, "1 kHz"), (2.5e6, "2.5 MHz")] {
            assert_eq!(hertz(hz), text);
            assert_eq!(parse_hertz(text), Some(hz));
        }
        assert_eq!(parse_hertz("20k"), Some(20e3));
        assert_eq!(parse_hertz("a lot"), None);
    }

    #[test]
    fn colours() {
        assert_eq!(colour(0xffff), Color32::WHITE);
        assert_eq!(colour(0xf800), Color32::from_rgb(255, 0, 0));
    }

    #[test]
    fn signals_there_and_back() {
        for text in ["out", "off", "dc,2", "sine,50,3,1", "noise,1", "pdm,1.8"] {
            let signal: Signal = text.parse().unwrap();
            assert_eq!(Input::new(signal).signal(), signal);
        }
    }
}
