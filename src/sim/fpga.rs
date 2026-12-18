//! A model of the FPGA behind the frames of its SPI link, by
//! `docs/fpga.md`: the registers, the acquisition and its status, the
//! ring of samples, the generator.
//!
//! It is what the documents say, with their guesses: that the firmware
//! works with it says that the two agree, not that a scope does the same.
//! Keep it in step with the documents. What it leaves out: transfers that
//! are not heard (`docs/quirks.md`), codes the ADC leaves out, and that
//! relays and offsets take a while to settle.
//!
//! Nothing runs between two frames: each works out first what has
//! happened by its time.

use std::time::Instant;

use crate::awg;
use crate::sim::signal::{Generator, Input, Signal, Stage};

/// Bytes of the ring.
const MEMORY: usize = 6144;
/// Pairs of bytes in it, which the addresses count.
const PAIRS: u64 = MEMORY as u64 / 2;

/// How long an auto sweep looks for a trigger before it goes on without:
/// some 1500 samples, 0.53 s at the most. A guess that fits what was
/// seen at 1 ms/div, 100 ms/div and 200 ms/div, see "Register 17" and
/// "Scan and roll".
const AUTO_SAMPLES: f64 = 1500.0;
const AUTO_LONGEST: f64 = 0.53;

/// Samples looked at for the trigger in one go. With more to look at,
/// as after a long time without a frame, those between are left out.
const LOOK: u64 = 1 << 14;

/// As read from a 2C72.
const VERSION: [u8; 8] = [0x02, 0x00, 0x01, 0x09, 0x13, 0x31, 0x07, 0x00];
const GENERATOR: u8 = 0x40;
const WRAPPED: u8 = 0x20;

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    /// The samples before the trigger are taken.
    Filling,
    Waiting,
    /// From the trigger, at this sample, on.
    Triggered {
        at: u64,
        edge: bool,
    },
    Complete {
        at: u64,
        edge: bool,
    },
    /// Without a trigger and without an end.
    Rolling,
}

/// The trigger as it is set, in counts.
#[derive(Clone, Copy, Debug)]
struct Trigger {
    channel: usize,
    falling: bool,
    either: bool,
    forced: bool,
    low: f64,
    level: f64,
    high: f64,
}

/// An acquisition, with what was set when it began.
struct Acquisition {
    /// In s since the model was made, as all times here.
    began: f64,
    /// Samples a second of each channel.
    rate: f64,
    both: bool,
    interleaved: bool,
    /// In samples.
    pre: u64,
    post: u64,
    auto: bool,
    state: State,
    /// Samples looked at for the trigger so far.
    looked: u64,
    /// The signal was below the low threshold, or above the high one.
    armed: (bool, bool),
    /// Bytes that are in the ring.
    written: u64,
    /// Tells its noise from that of the others.
    number: u64,
}

impl Acquisition {
    fn bytes_per_sample(&self) -> u64 {
        if self.both { 2 } else { 1 }
    }

    /// Samples taken by `now`, whole pairs of bytes, no more than the
    /// acquisition has.
    fn taken(&self, now: f64) -> u64 {
        let taken = ((now - self.began) * self.rate).max(0.0) as u64;
        let taken = match self.state {
            State::Triggered { at, .. } | State::Complete { at, .. } => taken.min(at + self.post),
            _ => taken,
        };
        if self.both { taken } else { taken & !1 }
    }

    fn time(&self, sample: u64) -> f64 {
        self.began + sample as f64 / self.rate
    }
}

pub struct Fpga {
    origin: Instant,
    memory: [u8; MEMORY],
    /// Registers `00` to `1f` as they were written, each byte at its
    /// number.
    registers: [u8; 32],
    /// What was written with `c8 07`.
    clock: u8,
    /// The relays of the input stages, where the last pulse put them.
    high: [bool; 2],
    generator: Generator,
    acquisition: Option<Acquisition>,
    count: u64,
    /// Register `01`, which keeps the trigger of before.
    trigger_address: u16,
    signals: [Signal; 2],
    inputs: [Input; 2],
    /// There is a generator, and not the test signal alone.
    present: bool,
}

impl Fpga {
    pub fn new() -> Self {
        Self::with(
            [super::signal(0), super::signal(1)],
            super::options().generator,
        )
    }

    fn with(signals: [Signal; 2], present: bool) -> Self {
        let generator = Generator::new();
        let stage = Stage {
            byte: 0,
            high: true,
            offset: 0x8000,
            both: false,
            interleaved: false,
            clock: 49,
        };
        Self {
            origin: Instant::now(),
            memory: [0x80; MEMORY],
            registers: [0; 32],
            clock: 49,
            high: [true; 2],
            inputs: [0, 1].map(|ch| Input::new(ch, signals[ch], &generator, stage)),
            signals,
            present,
            generator,
            acquisition: None,
            count: 0,
            trigger_address: 0,
        }
    }

    fn now(&self) -> f64 {
        self.origin.elapsed().as_secs_f64()
    }

    fn register16(&self, at: usize) -> u16 {
        u16::from_le_bytes([self.registers[at], self.registers[at + 1]])
    }

    /// A frame that only writes.
    pub fn write(&mut self, frame: &[u8]) {
        let now = self.now();
        let count = self.count;
        self.write_at(frame, now);
        // What the model took to work out is not a part of the
        // acquisition: the fastest is complete after 12 us.
        if self.count != count {
            let now = self.now();
            if let Some(a) = &mut self.acquisition {
                a.began = now;
            }
        }
    }

    fn write_at(&mut self, frame: &[u8], now: f64) {
        // The samples up to here are of what was set before.
        self.advance(now);
        self.fill(now);
        match *frame {
            [0xa8, reg, ref value @ ..] if usize::from(reg) + value.len() <= 32 => {
                let reg = usize::from(reg);
                self.registers[reg..reg + value.len()].copy_from_slice(value);
                match reg {
                    0x00 | 0x01 => {
                        // A pulse on a coil: bit 0 for the scales up to
                        // 200 mV/div, bit 3 for the others.
                        match value[0] & 0x09 {
                            0x01 => self.high[reg] = false,
                            0x08 => self.high[reg] = true,
                            _ => {}
                        }
                    }
                    0x02 => self.generator.on = value[0] & GENERATOR != 0,
                    0x17 => return self.start(value[0], now),
                    0x18 => {
                        self.generator.word =
                            u32::from_le_bytes(*self.registers[0x18..].first_chunk().unwrap());
                    }
                    0x1c => self.generator.amplitude = self.register16(0x1c),
                    0x1e => self.generator.offset = self.register16(0x1e),
                    _ => {}
                }
            }
            [0xc8, 0x07, value] => self.clock = value,
            [0x50, 0x00, ref table @ ..] if table.len() == 2 * awg::SAMPLES => {
                for (sample, bytes) in self.generator.table.iter_mut().zip(table.chunks(2)) {
                    let code = i16::from_be_bytes([bytes[0], bytes[1]]);
                    *sample = f64::from(code) / 32767.0;
                }
            }
            _ => eprintln!("fpga: a frame that is not known: {frame:02x?}"),
        }
        self.update();
    }

    /// Both channels are on, by register `0e`.
    fn both(&self) -> bool {
        self.registers[0x0e] & 0x0c == 0x0c
    }

    fn interleaved(&self) -> bool {
        self.registers[0x0e] & 0x01 != 0 && !self.both()
    }

    /// Works the inputs out anew, for registers or signals that may be
    /// others.
    fn update(&mut self) {
        self.inputs = [0, 1].map(|ch| {
            let stage = Stage {
                byte: self.registers[ch],
                high: self.high[ch],
                offset: self.register16(0x0a + 2 * ch),
                both: self.both(),
                interleaved: self.interleaved(),
                clock: self.clock,
            };
            Input::new(ch, self.signals[ch], &self.generator, stage)
        });
    }

    fn start(&mut self, value: u8, now: f64) {
        let (both, interleaved) = (self.both(), self.interleaved());
        let divider = u32::from_le_bytes(*self.registers[0x0f..].first_chunk().unwrap());
        let ratio = (f64::from(self.clock) + 1.0) * (f64::from(divider) + 1.0);
        // With the interleaved sampling the two counts are of pairs.
        let factor: u32 = if interleaved { 2 } else { 1 };
        self.count += 1;
        self.update();
        self.acquisition = Some(Acquisition {
            began: now,
            rate: 500e6 / ratio * f64::from(factor),
            both,
            interleaved,
            pre: u64::from(self.register16(0x06)) * u64::from(factor),
            post: u64::from(self.register16(0x08)) * u64::from(factor),
            auto: value & 0x01 != 0,
            state: if value & 0x02 != 0 {
                State::Rolling
            } else {
                State::Filling
            },
            looked: 0,
            armed: (false, false),
            written: 0,
            number: self.count,
        });
    }

    fn trigger(&self) -> Trigger {
        let control = self.registers[0x02];
        Trigger {
            channel: usize::from(control & 0x01 == 0),
            falling: control & 0x08 != 0,
            either: control & 0x10 != 0,
            forced: control & 0x04 != 0,
            low: f64::from(self.registers[0x03]),
            level: f64::from(self.registers[0x04]),
            high: f64::from(self.registers[0x05]),
        }
    }

    /// Brings the state of the acquisition to what it is at `now`.
    fn advance(&mut self, now: f64) {
        let trigger = self.trigger();
        let input = &self.inputs[trigger.channel];
        let Some(a) = &mut self.acquisition else {
            return;
        };
        let taken = a.taken(now);
        if a.state == State::Filling && taken >= a.pre {
            a.state = State::Waiting;
            a.looked = a.pre;
        }
        if a.state == State::Waiting {
            let wait = AUTO_SAMPLES.min(AUTO_LONGEST * a.rate) as u64;
            let gives_up = a.pre + wait;
            let until = if a.auto { taken.min(gives_up) } else { taken };
            // A channel that is off has no signal to trigger on.
            let found = if trigger.forced {
                Some((a.pre, false))
            } else {
                look(a, input, &trigger, until).map(|at| (at, true))
            };
            let found = found.or((a.auto && taken >= gives_up).then_some((gives_up, false)));
            if let Some((at, edge)) = found {
                a.state = State::Triggered { at, edge };
                self.trigger_address = (at * a.bytes_per_sample() / 2 % PAIRS) as u16;
            }
        }
        if let State::Triggered { at, edge } = a.state
            && ((now - a.began) * a.rate) as u64 >= at + a.post
        {
            a.state = State::Complete { at, edge };
        }
    }

    /// Writes the samples taken by `now` into the ring.
    fn fill(&mut self, now: f64) {
        let Some(a) = &mut self.acquisition else {
            return;
        };
        let end = a.taken(now) * a.bytes_per_sample();
        // What is gone round already is not worked out.
        let begin = a.written.max(end.saturating_sub(MEMORY as u64));
        for byte in begin..end {
            let (ch, sample) = if a.both {
                ((byte % 2) as usize, byte / 2)
            } else {
                // Channel 1 if neither is on.
                (usize::from(self.registers[0x0e] & 0x0c == 0x08), byte)
            };
            let odd = a.interleaved && byte % 2 == 1;
            let n = byte.wrapping_add(a.number << 40);
            self.memory[byte as usize % MEMORY] = self.inputs[ch].sample(a.time(sample), n, odd);
        }
        a.written = end;
    }

    fn status(&self) -> u8 {
        let bits = match self.acquisition.as_ref().map(|a| a.state) {
            // As after power-on.
            None => 0x13,
            Some(State::Rolling) => 0x00,
            Some(State::Filling) => 0x04,
            Some(State::Waiting) => 0x08,
            Some(State::Triggered { edge, .. }) => 0x0c | u8::from(edge),
            Some(State::Complete { edge, .. }) => 0x12 | u8::from(edge),
        };
        let generator = if self.present { GENERATOR } else { 0 };
        bits | generator
    }

    /// A frame that reads.
    pub fn read(&mut self, head: &[u8], value: &mut [u8]) {
        let now = self.now();
        if super::take_changed() {
            self.advance(now);
            self.fill(now);
            self.signals = [super::signal(0), super::signal(1)];
            self.update();
        }
        self.read_at(head, value, now);
    }

    fn read_at(&mut self, head: &[u8], value: &mut [u8], now: f64) {
        self.advance(now);
        let taken = self
            .acquisition
            .as_ref()
            .map_or(0, |a| a.taken(now) * a.bytes_per_sample());
        let mut answer = |bytes: &[u8]| {
            for (to, byte) in value.iter_mut().zip(bytes) {
                *to = *byte;
            }
        };
        match *head {
            [0xa0, 0x00, _] => {
                let rolled = !matches!(
                    self.acquisition.as_ref().map(|a| a.state),
                    None | Some(State::Complete { .. })
                ) && taken >= MEMORY as u64;
                answer(&[self.status() | if rolled { WRAPPED } else { 0 }]);
            }
            [0xa0, 0x01, _] => answer(&self.trigger_address.to_le_bytes()),
            [0xa0, 0x03, _] => answer(&((taken / 2 % PAIRS) as u16).to_le_bytes()),
            [0xa0, 0x05, _] => answer(&VERSION),
            [0xa4, 0x01, low, high, ..] => {
                self.fill(now);
                let start = usize::from(u16::from_le_bytes([low, high]));
                for (i, to) in value.iter_mut().enumerate() {
                    *to = self.memory[(start + i) % MEMORY];
                }
            }
            _ => eprintln!("fpga: a read that is not known: {head:02x?}"),
        }
    }
}

/// Looks for the trigger in the samples that were not looked at yet, up
/// to `until`: the first that is past the level, after one that was past
/// the threshold on the other side.
fn look(a: &mut Acquisition, input: &Input, trigger: &Trigger, until: u64) -> Option<u64> {
    if a.looked >= until {
        return None;
    }
    if input.flat() {
        a.looked = until;
        return None;
    }
    // A signal that is slow for the sample rate is looked at in steps:
    // an edge between two of them is found after. What does not trigger
    // in a while does not later either, as it is much the same.
    let (step, enough) = match input.pace() {
        Some((step, enough)) if step * a.rate >= 2.0 => {
            ((step * a.rate) as u64, (enough * a.rate) as u64)
        }
        _ => (1, LOOK),
    };
    if until - a.looked > enough {
        a.looked = until - enough;
    }
    let (began, rate, noise) = (a.began, a.rate, a.number << 40);
    let level = |n: u64| {
        let time = began + n as f64 / rate;
        input.level(time, n.wrapping_add(noise)).clamp(0.0, 255.0)
    };
    let mut n = a.looked;
    let mut found = None;
    while n < until {
        let value = level(n);
        let (low, high) = a.armed;
        let rising = low && value >= trigger.level && (trigger.either || !trigger.falling);
        let falling = high && value <= trigger.level && (trigger.either || trigger.falling);
        if rising || falling {
            // Between the last look and this one the signal goes one way.
            let (mut before, mut after) = (n.saturating_sub(step).max(a.pre), n);
            while after - before > 1 {
                let middle = before + (after - before) / 2;
                let past = if rising {
                    level(middle) >= trigger.level
                } else {
                    level(middle) <= trigger.level
                };
                if past {
                    after = middle;
                } else {
                    before = middle;
                }
            }
            found = Some(after);
            break;
        }
        a.armed = (low || value <= trigger.low, high || value >= trigger.high);
        n += step;
    }
    a.looked = n;
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRE: usize = 1536;

    /// A model set up at 100 kS/s, 500 mV/div, DC, with the level at 1 V.
    fn model(signals: [&str; 2], channels: u8, control: u8) -> Fpga {
        let mut fpga = Fpga::with(signals.map(|s| s.parse().unwrap()), true);
        for frame in [
            &[0xa8, 0x00, 0x98][..],
            &[0xa8, 0x01, 0x98],
            &[0xa8, 0x0a, 0x77, 0x82],
            &[0xa8, 0x0c, 0x77, 0x82],
            &[0xa8, 0x06, 0x00, 0x06],
            &[0xa8, 0x08, 0x00, 0x06],
            &[0xa8, 0x0e, channels],
            &[0xa8, 0x0f, 99, 0, 0, 0],
            &[0xc8, 0x07, 49],
            &[0xa8, 0x03, 166, 176, 186],
            &[0xa8, 0x02, control],
        ] {
            fpga.write_at(frame, 0.0);
        }
        fpga
    }

    fn read<const N: usize>(fpga: &mut Fpga, reg: u8, now: f64) -> [u8; N] {
        let mut value = [0xff; N];
        fpga.read_at(&[0xa0, reg, 0xa0], &mut value, now);
        value
    }

    /// The last bytes before the end address.
    fn samples(fpga: &mut Fpga, bytes: usize, now: f64) -> Vec<u8> {
        let end = usize::from(u16::from_le_bytes(read(fpga, 0x03, now))) * 2;
        let [low, high] = (((end + MEMORY - bytes) % MEMORY) as u16).to_le_bytes();
        let mut value = vec![0xff; bytes];
        fpga.read_at(&[0xa4, 1, low, high, 0xa4, 1, 0xa4, 1], &mut value, now);
        value
    }

    #[test]
    fn triggers_at_pre() {
        // Rising, falling, at a few places of the start in the period.
        for (control, start) in [(0x01, 1.0), (0x09, 1.0), (0x01, 1.00033), (0x09, 1.0007)] {
            let mut fpga = model(["sine,1000,2,1", "off"], 0x04, control);
            fpga.write_at(&[0xa8, 0x17, 0], start);
            assert_eq!(read(&mut fpga, 0x00, start + 0.001), [0x44]);
            // Looked at now and then, as the firmware does.
            for ms in 10..40 {
                read::<1>(&mut fpga, 0x00, start + f64::from(ms) / 1000.0);
            }
            assert_eq!(read(&mut fpga, 0x00, start + 0.04), [0x53]);
            let samples = samples(&mut fpga, 2 * PRE, start + 0.05);
            let past = |i: usize| (samples[i] >= 176) != (control == 0x09);
            let edge = (PRE - 3..PRE + 3).find(|&i| !past(i - 1) && past(i));
            assert!(edge.is_some(), "{:?}", &samples[PRE - 5..PRE + 5]);
        }
    }

    #[test]
    fn waits_for_its_trigger() {
        // Auto goes on without after 15 ms, normal does not.
        for (value, status) in [(1, 0x52), (0, 0x48 | WRAPPED)] {
            let mut fpga = model(["off", "off"], 0x04, 0x01);
            fpga.write_at(&[0xa8, 0x17, value], 1.0);
            assert_eq!(read(&mut fpga, 0x00, 1.016), [0x48]);
            assert_eq!(read(&mut fpga, 0x00, 1.2), [status]);
        }
        // Forced, at once.
        let mut fpga = model(["off", "off"], 0x04, 0x05);
        fpga.write_at(&[0xa8, 0x17, 0], 1.0);
        assert_eq!(read(&mut fpga, 0x00, 1.032), [0x52]);
    }

    #[test]
    fn both_channels_in_turn() {
        let mut fpga = model(["dc,1", "off"], 0x0c, 0x01);
        // 0 V at the middle of each, at 500 mV/div with both on.
        for (ch, register) in [0x0a, 0x0c].into_iter().enumerate() {
            let [low, high] = (crate::ufm::offset(1, ch, 5).0 as u16).to_le_bytes();
            fpga.write_at(&[0xa8, register, low, high], 0.0);
        }
        fpga.write_at(&[0xa8, 0x17, 1], 1.0);
        for pair in samples(&mut fpga, MEMORY, 1.2).chunks(2) {
            assert!(pair[0].abs_diff(176) <= 2 && pair[1].abs_diff(128) <= 1);
        }
    }

    #[test]
    fn roll_goes_round() {
        let mut fpga = model(["off", "off"], 0x04, 0x01);
        fpga.write_at(&[0xa8, 0x17, 3], 1.0);
        for (time, pairs, status) in [(0.02, 1000, 0x40), (0.1, 5000 % 3072, 0x60)] {
            let at = u16::from_le_bytes(read(&mut fpga, 0x03, 1.0 + time + 1e-7));
            assert_eq!(at, pairs);
            assert_eq!(read(&mut fpga, 0x00, 1.0 + time), [status]);
        }
    }
}
