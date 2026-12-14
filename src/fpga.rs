//! The link to the FPGA: SPI1 and the chip select of its registers, PA4,
//! and the scope that is made with it. See `docs/fpga.md`.
//!
//! One fixed set-up so far: channel 1 alone, DC, 500 mV/div, 1 ms/div,
//! trigger on its rising edge, auto sweep, and the generator putting out
//! the test signal of the models without one, 1 kHz square.
//! Of the calibration only the offset of the middle is used.
//!
//! The other chip select, PB4, is the configuration port, which can erase
//! the FPGA. It is in `ufm::Port`, which reads the calibration with it
//! and can do nothing else; this module lends it the SPI once, at start.
//! See "Not erasing the FPGA" in `docs/fpga.md`.

use core::cell::RefCell;

use embassy_stm32::Peri;
use embassy_stm32::gpio::Output;
use embassy_stm32::mode::Blocking;
use embassy_stm32::peripherals::{PA5, PA6, PA7, SPI1};
use embassy_stm32::spi::mode::Master;
use embassy_stm32::spi::{Config, Spi};
use embassy_stm32::time::Hertz;
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Channel;
use embassy_time::{Duration, Instant, Ticker, Timer};

use crate::calibration::Calibration;
use crate::println;
use crate::ufm;
use crate::ui::{EVENTS, Event};

/// First bytes of the frames, see "Framing on PA4" in `docs/fpga.md`.
const WRITE: u8 = 0xa8;
const READ: u8 = 0xa0;
const READ_SAMPLES: [u8; 2] = [0xa4, 0x01];
const CLOCK: [u8; 2] = [0xc8, 0x07];
const WAVE_TABLE: [u8; 2] = [0x50, 0x00];

/// Registers written.
const REG_CH1: u8 = 0x00;
const REG_CH2: u8 = 0x01;
const REG_TRIGGER: u8 = 0x02;
const REG_LEVEL: u8 = 0x03;
const REG_PRE: u8 = 0x06;
const REG_POST: u8 = 0x08;
const REG_CH1_OFFSET: u8 = 0x0a;
const REG_CH2_OFFSET: u8 = 0x0c;
const REG_MODE: u8 = 0x0e;
const REG_DIVIDER: u8 = 0x0f;
const REG_START: u8 = 0x17;
const REG_GEN_FREQUENCY: u8 = 0x18;
const REG_GEN_AMPLITUDE: u8 = 0x1c;
const REG_GEN_OFFSET: u8 = 0x1e;

/// Registers read.
const REG_STATUS: u8 = 0x00;
const REG_END: u8 = 0x03;
const REG_VERSION: u8 = 0x05;

/// Bit of the status: the capture is complete.
const STATUS_COMPLETE: u8 = 0x02;

/// Bits of the trigger and control register: the trigger is on channel
/// 1, and the output of the generator is on. Rising edge is no bit.
const TRIGGER_CH1: u8 = 0x01;
const GENERATOR_ON: u8 = 0x40;

/// Trigger level in ADC counts: some 1 V above the middle at 500 mV/div,
/// half way up the test signal.
const TRIGGER_LEVEL: u8 = 180;
/// Counts each way of the level, as the stock firmware has it.
const TRIGGER_HYSTERESIS: u8 = 10;

/// The test signal, which is what the stock firmware makes of the
/// generator on a model without one: a square wave of 1 kHz, 1.0 V, offset
/// 1.0 V. See "The generator" in `docs/fpga.md` for the formulas.
///
/// Phase increment: frequency * 2^32 / 250 MHz.
const GEN_FREQUENCY_1KHZ: u32 = (1000u64 * (1 << 32) / 250_000_000) as u32;
/// Amplitude: volts / 2.5 * 32767.
const GEN_AMPLITUDE_1V: u16 = 13107;
/// Offset: 32767 less volts / 2.5 * 32767. With the amplitude above the
/// output goes from 0 V to 2 V, seen on a device.
const GEN_OFFSET_1V: u16 = 32767 - 13107;
/// Samples of one period.
const GEN_SAMPLES: usize = 512;

/// Bits of the input stage registers. `STAGE_COIL_HIGH` is the relay coil
/// of the scales from 500 mV/div up; that of the lower ones is bit 0.
const STAGE_OFF: u8 = 0x02;
const STAGE_COIL_HIGH: u8 = 0x08;
/// Coupling 1 of the stock firmware. A guess that it is DC: the menu
/// goes AC, DC, GND, and the self-calibration uses 1.
const STAGE_DC: u8 = 0x10;
/// Gain code of 500 mV/div, scale index 5, which is on the high coil.
const STAGE_GAIN_500MV: u8 = 0x80;

/// How long a relay coil is driven, and the wait after. The stock times;
/// 1 ms each was enough on one device, see `docs/quirks.md`.
const RELAY_PULSE: Duration = Duration::from_millis(50);
const RELAY_REST: Duration = Duration::from_millis(50);
/// After the clock divider is changed.
const CLOCK_SETTLE: Duration = Duration::from_millis(50);

/// Bytes of the sample memory, a ring.
const MEMORY: usize = 6144;
/// Samples of a capture: before and after the trigger.
const PRE: u16 = 1536;
const POST: u16 = 1536;
const DEPTH: usize = (PRE + POST) as usize;

/// Index of 500 mV/div in the tables of the calibration.
const SCALE_500MV: usize = 5;

/// Offset DAC value that puts the trace of channel 1 at the middle at
/// 500 mV/div on the one 2C72 whose calibration was read, see
/// `docs/calibration.md`. Used if this device gives none.
const OFFSET_MIDDLE: u16 = 33400;

/// How often a read that was not answered is tried, in all.
const ATTEMPTS: u32 = 3;

/// Columns of the trace on the screen: 12 divisions of 25. At 1 ms/div
/// there are 100 samples to a division, 4 to a column.
pub const COLUMNS: usize = 300;
const SAMPLES_PER_COLUMN: usize = 4;

/// The least and the greatest sample of every column of the last capture
/// sent to the screen, around the trigger.
pub static TRACE: Mutex<CriticalSectionRawMutex, RefCell<[(u8, u8); COLUMNS]>> =
    Mutex::new(RefCell::new([(0, 0); COLUMNS]));

/// At most this often is a capture sent to the screen.
const SCREEN_PERIOD: Duration = Duration::from_millis(100);

pub enum Command {
    /// The `Run/Stop` key.
    RunStop,
}

pub static COMMANDS: Channel<CriticalSectionRawMutex, Command, 4> = Channel::new();

pub struct Pins {
    pub spi: Peri<'static, SPI1>,
    pub sck: Peri<'static, PA5>,
    pub miso: Peri<'static, PA6>,
    pub mosi: Peri<'static, PA7>,
    /// Chip select of the registers, low active. Comes high from `main`.
    pub cs: Output<'static>,
    /// The configuration port, with its chip select PB4.
    pub config: ufm::Port,
    /// The two LEDs of the `Run/Stop` key: PE5 on while running, PE3 on
    /// while stopped.
    pub led_run: Output<'static>,
    pub led_stop: Output<'static>,
}

/// What became of the reads so far. See "One transfer in two hundred is
/// not answered" in `docs/quirks.md`.
#[derive(Clone, Copy, Default)]
pub struct Counters {
    /// Transfers that read something, every attempt counted.
    pub transfers: u32,
    /// Transfers in which every byte read was `0xff`.
    pub unanswered: u32,
    /// Reads given up after `ATTEMPTS` transfers.
    pub failed: u32,
    /// Captures read and found good.
    pub captures: u32,
    /// Captures dropped: no end address in range, or zero in every second
    /// byte.
    pub dropped: u32,
}

/// What is known of a capture besides its samples.
#[derive(Clone, Copy)]
pub struct Capture {
    pub min: u8,
    pub max: u8,
    pub mean: u8,
    /// The first sample at or above the trigger level after one below it,
    /// the nearest to where the trigger should be and within 16 samples
    /// of it, counted from there. `None` if there is no such edge.
    pub edge: Option<i8>,
    /// The sample nearest to where the signal crossed the trigger level,
    /// on a straight line between that sample and the one before it;
    /// counted as `edge` is. 0 if there is no edge.
    pub crossing: i8,
}

struct Fpga {
    spi: Spi<'static, Blocking, Master>,
    cs: Output<'static>,
    counters: Counters,
    /// Offset DAC values for the middle of the two channels.
    offsets: [u16; 2],
}

impl Fpga {
    fn new(
        spi: Peri<'static, SPI1>,
        sck: Peri<'static, PA5>,
        mosi: Peri<'static, PA7>,
        miso: Peri<'static, PA6>,
        cs: Output<'static>,
    ) -> Self {
        // As the stock firmware: mode 0, MSB first, PCLK2/4.
        let mut config = Config::default();
        config.frequency = Hertz::mhz(18);
        Self {
            spi: Spi::new_blocking(spi, sck, mosi, miso, config),
            cs,
            counters: Counters::default(),
            offsets: [OFFSET_MIDDLE; 2],
        }
    }

    /// Reads the UFM through the configuration port, again if that
    /// fails. Between two frames of the registers, so PA4 is high.
    async fn calibration(&mut self, config: &mut ufm::Port) -> Result<Calibration, ufm::Error> {
        let mut record = [0; ufm::SIZE];
        let mut result = Ok(());
        for _ in 0..ATTEMPTS {
            self.cs.set_high();
            result = config.read(&mut self.spi, &mut record).await;
            if result.is_ok() {
                break;
            }
        }
        result.map(|()| Calibration::new(record))
    }

    /// Takes from the calibration what the fixed set-up needs: the
    /// offsets of the middle with one channel on, at 500 mV/div.
    fn calibrate(&mut self, calibration: &Calibration) {
        for (ch, offset) in self.offsets.iter_mut().enumerate() {
            if let Some(bias) = calibration.bias_zero(0, ch, SCALE_500MV) {
                *offset = bias;
            }
        }
    }

    /// One frame that only writes. The FPGA gives no sign of having heard
    /// it.
    fn send(&mut self, frame: &[u8]) {
        self.cs.set_low();
        // Cannot fail in a way that matters: the only error is an overrun,
        // and every byte is read before the next is sent.
        let _ = self.spi.blocking_write(frame);
        self.cs.set_high();
    }

    /// Writes a register of 1 to 4 bytes, low byte first.
    fn write(&mut self, reg: u8, value: &[u8]) {
        let mut frame = [WRITE, reg, 0, 0, 0, 0];
        frame[2..2 + value.len()].copy_from_slice(value);
        self.send(&frame[..2 + value.len()]);
    }

    /// One frame that reads: the head, then `value` clocked in with `ff`
    /// going out. False if every byte read was `0xff`, which is the FPGA
    /// not answering.
    fn receive(&mut self, head: &[u8], value: &mut [u8]) -> bool {
        value.fill(0xff);
        self.cs.set_low();
        let _ = self.spi.blocking_write(head);
        let _ = self.spi.blocking_transfer_in_place(value);
        self.cs.set_high();
        self.counters.transfers += 1;
        let answered = value.iter().any(|&b| b != 0xff);
        if !answered {
            self.counters.unanswered += 1;
        }
        answered
    }

    /// Reads a register, again if it is not answered. False if it never
    /// was; `value` is all `0xff` then.
    fn read(&mut self, reg: u8, value: &mut [u8]) -> bool {
        // The third byte is ignored by the FPGA; the stock firmware sends
        // the first again.
        let head = [READ, reg, READ];
        for _ in 0..ATTEMPTS {
            if self.receive(&head, value) {
                return true;
            }
        }
        self.counters.failed += 1;
        false
    }

    fn status(&mut self) -> Option<u8> {
        let mut value = [0];
        self.read(REG_STATUS, &mut value).then_some(value[0])
    }

    fn version(&mut self) -> Option<[u8; 8]> {
        let mut value = [0; 8];
        self.read(REG_VERSION, &mut value).then_some(value)
    }

    /// Where the capture ends, in pairs of bytes, 0 to 3072. Read again
    /// if it is anything else.
    fn end(&mut self) -> Option<u16> {
        for _ in 0..ATTEMPTS {
            let mut value = [0; 2];
            if self.read(REG_END, &mut value) {
                let end = u16::from_le_bytes(value);
                if usize::from(end) <= MEMORY / 2 {
                    return Some(end);
                }
            }
        }
        None
    }

    /// Reads samples from a byte address of the ring. Samples that are
    /// all `0xff` are read once more and then taken as they are: a trace
    /// that is off the top reads so too.
    fn samples(&mut self, address: u16, samples: &mut [u8]) {
        let [low, high] = address.to_le_bytes();
        // The last four bytes are ignored by the FPGA.
        let head = [
            READ_SAMPLES[0],
            READ_SAMPLES[1],
            low,
            high,
            READ_SAMPLES[0],
            READ_SAMPLES[1],
            READ_SAMPLES[0],
            READ_SAMPLES[1],
        ];
        if !self.receive(&head, samples) {
            self.receive(&head, samples);
        }
    }

    /// Sets the generator to the test signal. Its output is turned on by
    /// the trigger and control register, after this.
    fn test_signal(&mut self) {
        self.write(REG_GEN_FREQUENCY, &GEN_FREQUENCY_1KHZ.to_le_bytes());
        self.write(REG_GEN_AMPLITUDE, &GEN_AMPLITUDE_1V.to_le_bytes());
        self.write(REG_GEN_OFFSET, &GEN_OFFSET_1V.to_le_bytes());
        // One period of a square wave, 16 bits a sample, high byte first,
        // negated as the stock firmware writes it: the first half high.
        self.cs.set_low();
        let _ = self.spi.blocking_write(&WAVE_TABLE);
        for i in 0..GEN_SAMPLES {
            let sample: i16 = if i <= GEN_SAMPLES / 2 { -32767 } else { 32767 };
            let _ = self.spi.blocking_write(&sample.to_be_bytes());
        }
        self.cs.set_high();
    }

    /// Writes an input stage register the way the stock firmware does:
    /// with the bit of its relay coil, then without. The relay latches.
    async fn input_stage(&mut self, reg: u8, value: u8, coil: u8) {
        self.write(reg, &[value | coil]);
        Timer::after(RELAY_PULSE).await;
        self.write(reg, &[value]);
        Timer::after(RELAY_REST).await;
    }

    /// The whole set-up, in the order of the stock firmware's run. See
    /// "Run and stop" in `docs/fpga.md`.
    async fn set_up(&mut self) {
        // 500 MHz / 50 / 100: 100 kS/s, which is 1 ms/div.
        self.send(&[CLOCK[0], CLOCK[1], 49]);
        Timer::after(CLOCK_SETTLE).await;
        self.write(REG_DIVIDER, &99u32.to_le_bytes());
        // Channel 1 on, alone, not interleaved.
        self.write(REG_MODE, &[0x04]);

        self.input_stage(REG_CH1, STAGE_DC | STAGE_GAIN_500MV, STAGE_COIL_HIGH)
            .await;
        self.input_stage(
            REG_CH2,
            STAGE_OFF | STAGE_DC | STAGE_GAIN_500MV,
            STAGE_COIL_HIGH,
        )
        .await;

        self.test_signal();
        // Trigger on channel 1, rising edge, and the test signal on.
        self.write(REG_TRIGGER, &[TRIGGER_CH1 | GENERATOR_ON]);
        self.write(
            REG_LEVEL,
            &[
                TRIGGER_LEVEL - TRIGGER_HYSTERESIS,
                TRIGGER_LEVEL,
                TRIGGER_LEVEL + TRIGGER_HYSTERESIS,
            ],
        );
        self.write(REG_PRE, &PRE.to_le_bytes());
        self.write(REG_POST, &POST.to_le_bytes());
        self.write(REG_CH1_OFFSET, &self.offsets[0].to_le_bytes());
        self.write(REG_CH2_OFFSET, &self.offsets[1].to_le_bytes());
    }

    /// Starts an acquisition, auto sweep. A guess of `docs/fpga.md` that
    /// it is this write that does it.
    fn start(&mut self) {
        self.write(REG_START, &[0x01]);
    }

    /// Reads the capture that the status says is complete. `None` if the
    /// FPGA gave no end address or the samples are not what one channel
    /// gives.
    fn capture(&mut self, samples: &mut [u8; DEPTH]) -> Option<Capture> {
        let Some(end) = self.end() else {
            self.counters.dropped += 1;
            return None;
        };
        // One channel: every byte is a sample, and the capture is the
        // last `DEPTH` bytes before the end.
        let start = (usize::from(end) * 2 + MEMORY - DEPTH) % MEMORY;
        self.samples(start as u16, samples);

        // A capture the FPGA took of both channels in turn while one was
        // off, see "A write may not be heard either" in `docs/quirks.md`.
        let (even, odd) = samples
            .as_chunks::<2>()
            .0
            .iter()
            .fold((true, true), |(e, o), pair| {
                (e && pair[0] == 0, o && pair[1] == 0)
            });
        if even || odd {
            self.counters.dropped += 1;
            return None;
        }

        let mut min = u8::MAX;
        let mut max = u8::MIN;
        let mut sum = 0u32;
        for &s in samples.iter() {
            min = min.min(s);
            max = max.max(s);
            sum += u32::from(s);
        }
        let pre = usize::from(PRE);
        let edge = (pre - 16..pre + 16)
            .filter(|&i| samples[i - 1] < TRIGGER_LEVEL && samples[i] >= TRIGGER_LEVEL)
            .min_by_key(|&i| i.abs_diff(pre));
        let crossing = edge.map_or(pre, |i| {
            let below = TRIGGER_LEVEL - samples[i - 1];
            let step = samples[i] - samples[i - 1];
            // Less than half way up the step: nearer to the sample before.
            if u16::from(below) * 2 < u16::from(step) {
                i - 1
            } else {
                i
            }
        });
        let from_pre = |i: usize| (i as i32 - i32::from(PRE)) as i8;
        self.counters.captures += 1;
        Some(Capture {
            edge: edge.map(from_pre),
            crossing: from_pre(crossing),
            min,
            max,
            mean: (sum / DEPTH as u32) as u8,
        })
    }
}

/// A capture as columns of the screen, with the sample `crossing` after
/// where the trigger should be as the first of the column right of the
/// middle.
///
/// The edge that triggered is not at a fixed sample: it falls on `PRE` or
/// one before, as it comes against the sample clock (seen on a device).
/// Counting from where the edge was found keeps the trace still. The
/// crossing is put at the border of two columns: a square wave of 1 kHz
/// has an edge every 12.5 columns, so with the rising ones at a border
/// the falling ones are in the middle of a column, and neither changes
/// its column for a sample more or less.
fn to_trace(samples: &[u8; DEPTH], crossing: i8) {
    let middle = (i32::from(PRE) + i32::from(crossing)) as usize;
    let first = middle - COLUMNS * SAMPLES_PER_COLUMN / 2;
    TRACE.lock(|trace| {
        let mut trace = trace.borrow_mut();
        for (n, column) in trace.iter_mut().enumerate() {
            // With the last sample of the column before, so that the
            // trace is one line: a step between two columns would leave
            // a gap otherwise, and an edge would be drawn or not as it
            // falls.
            let from = first + n * SAMPLES_PER_COLUMN;
            let chunk = &samples[from - 1..from + SAMPLES_PER_COLUMN];
            let min = chunk.iter().copied().min().unwrap_or(0);
            let max = chunk.iter().copied().max().unwrap_or(0);
            *column = (min, max);
        }
    });
}

/// Sets the scope up and runs it: reads every capture, sends some to the
/// screen, starts the next. `Run/Stop` stops and starts it.
#[embassy_executor::task]
pub async fn task(pins: Pins) {
    let mut fpga = Fpga::new(pins.spi, pins.sck, pins.mosi, pins.miso, pins.cs);
    let mut led_run = pins.led_run;
    let mut led_stop = pins.led_stop;
    // Held for good: dropping it would turn PB4 into an input.
    let mut config = pins.config;
    let mut samples = [0u8; DEPTH];

    // First, as in the stock firmware.
    let serial = match fpga.calibration(&mut config).await {
        Ok(calibration) => {
            calibration.print();
            fpga.calibrate(&calibration);
            calibration.serial()
        }
        Err(e) => {
            println!("calibration: not read from the UFM: {:?}", e);
            None
        }
    };
    println!("scope: offsets {} {}", fpga.offsets[0], fpga.offsets[1]);

    let version = fpga.version();
    match version {
        Some(v) => println!("FPGA version: {:02x?}", v),
        None => println!("FPGA version: no answer"),
    }
    EVENTS.send(Event::Fpga { version, serial }).await;
    match fpga.status() {
        Some(s) => println!("FPGA status at start: {:02x}", s),
        None => println!("FPGA status at start: no answer"),
    }

    fpga.set_up().await;
    fpga.start();
    let mut running = true;
    led_stop.set_low();
    led_run.set_high();
    println!("scope: running");

    let mut ticker = Ticker::every(Duration::from_millis(5));
    let mut status = None;
    let mut last = None;
    let mut shown = Instant::now();
    let mut reported = Instant::now();
    // Where the edge was in the captures since the last report: the
    // earliest, the latest, and how many had none.
    let mut edges = (i8::MAX, i8::MIN, 0u32);
    loop {
        ticker.next().await;

        while let Ok(Command::RunStop) = COMMANDS.try_receive() {
            running = !running;
            if running {
                // The relays too, as the stock firmware does on a run.
                fpga.set_up().await;
                fpga.start();
                led_stop.set_low();
                led_run.set_high();
                println!("scope: running");
            } else {
                led_run.set_low();
                led_stop.set_high();
                println!("scope: stopped");
            }
        }

        if running {
            status = fpga.status();
            if status.is_some_and(|s| s & STATUS_COMPLETE != 0) {
                let capture = fpga.capture(&mut samples);
                // Not the whole restart of the stock firmware: no relay
                // pulses, as when it runs on its own screen.
                fpga.start();
                if let Some(capture) = capture {
                    last = Some(capture);
                    match capture.edge {
                        Some(e) => edges = (edges.0.min(e), edges.1.max(e), edges.2),
                        None => edges.2 += 1,
                    }
                    if shown.elapsed() >= SCREEN_PERIOD {
                        shown = Instant::now();
                        to_trace(&samples, capture.crossing);
                        // The screen can do without one if it is busy.
                        let _ = EVENTS.try_send(Event::Capture(capture));
                    }
                }
            }
        }

        if reported.elapsed() >= Duration::from_secs(1) {
            reported = Instant::now();
            let c = fpga.counters;
            match (status, last) {
                (Some(s), Some(l)) => println!(
                    "scope: status {:02x}, {} captures, {} dropped, min {} max {} mean {}, edge {}..{} ({} without); {} transfers, {} unanswered, {} failed",
                    s,
                    c.captures,
                    c.dropped,
                    l.min,
                    l.max,
                    l.mean,
                    edges.0,
                    edges.1,
                    edges.2,
                    c.transfers,
                    c.unanswered,
                    c.failed
                ),
                _ => println!(
                    "scope: status {:02x?}, no capture; {} transfers, {} unanswered, {} failed",
                    status, c.transfers, c.unanswered, c.failed
                ),
            }
            edges = (i8::MAX, i8::MIN, 0);
            let _ = EVENTS.try_send(Event::FpgaStatus {
                status,
                counters: c,
            });
        }
    }
}
