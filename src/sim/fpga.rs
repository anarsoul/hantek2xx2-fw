//! A model of the FPGA behind the frames of its SPI link, by
//! `docs/fpga.md`: the registers, the acquisition and its status, the
//! ring of samples, the generator.
//!
//! It is what the documents say, with their guesses: that the firmware
//! works with it says that the two agree, not that a scope does the same.
//! Keep it in step with the documents. What it leaves out: transfers that
//! are not heard (`docs/quirks.md`), codes the ADC leaves out, that
//! relays and offsets take a while to settle, a write of register `0f`
//! that no other follows, and the last sample of a capture, which Hantek's
//! design writes twice.
//!
//! With the feature `fpga-load` it is `gateware/third.v` of hantek2xx2-gw
//! too, by the text at the top of that file, once `configured` says so:
//! another version, the address of the trigger, the wait of the auto
//! sweep in register `13`, the wave table with the codes of the DAC and
//! the test signal, and the pattern of register `16`. The edges of the
//! clock of the ADC in that register and that it takes back the coils of
//! the relays are left out.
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
/// so many periods of `AUTO_CLOCK` after a capture with a trigger, and so
/// many samples after one without. See "The sweep" in `docs/fpga.md`.
const AUTO_COUNT: u32 = 2048;
/// In Hz, the top bit of a counter of 16 bits at 250 MHz.
const AUTO_CLOCK: f64 = 250e6 / 65536.0;

/// The bits of register `0f` that the divider has.
const DIVIDER: u32 = 0x0fff_ffff;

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
    rising: bool,
    falling: bool,
    forced: bool,
    /// No edge triggers.
    ignored: bool,
    low: f64,
    level: f64,
    high: f64,
}

/// The comparator of the trigger: whether the signal is taken as up, and
/// whether it went past the threshold on its side since it came there. If it
/// did, the level brings it to the other side, and else only the threshold
/// there.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Comparator {
    up: bool,
    far: bool,
}

/// An acquisition, with what was set when it began.
struct Acquisition {
    /// In s since the model was made, as all times here.
    began: f64,
    /// Samples a second of each channel.
    rate: f64,
    both: bool,
    interleaved: bool,
    /// How much earlier channel 2 is sampled than channel 1 with both on,
    /// in s: half a period of the clock of the ADC. See "The clocks of
    /// the two halves" in `docs/fpga.md`.
    earlier: f64,
    /// In samples.
    pre: u64,
    post: u64,
    auto: bool,
    /// The wait of the auto sweep of `gateware/third.v`, in periods.
    patience: Option<u16>,
    state: State,
    /// Samples looked at for the trigger so far.
    looked: u64,
    comparator: Comparator,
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
            State::Triggered { at, .. } | State::Complete { at, .. } => taken.min(self.end(at)),
            _ => taken,
        };
        if self.both { taken } else { taken & !1 }
    }

    /// The samples of an acquisition that was triggered at `at`: a pair of
    /// bytes is always written whole.
    fn end(&self, at: u64) -> u64 {
        let end = at + self.post;
        if self.both {
            end
        } else {
            end.next_multiple_of(2)
        }
    }

    /// How many samples an auto sweep waits, after a capture with a trigger
    /// or without.
    fn wait(&self, after_trigger: bool) -> u64 {
        if let Some(periods) = self.patience {
            (f64::from(periods) * 65536.0 / 62.5e6 * self.rate) as u64
        } else if after_trigger {
            (f64::from(AUTO_COUNT) / AUTO_CLOCK * self.rate) as u64
        } else {
            u64::from(AUTO_COUNT) * if self.interleaved { 2 } else { 1 }
        }
    }

    /// When a sample of a channel, 0 or 1, is taken.
    fn time(&self, sample: u64, ch: usize) -> f64 {
        let earlier = if ch == 1 { self.earlier } else { 0.0 };
        self.began + sample as f64 / self.rate - earlier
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
    /// The last capture had a trigger, as the one after power-on has.
    after_trigger: bool,
    signals: [Signal; 2],
    inputs: [Input; 2],
    /// There is a generator, and not the test signal alone.
    present: bool,
    /// It is `gateware/third.v`, and not Hantek's design.
    third: bool,
    /// Register `13` of that, as it is read.
    edge: u16,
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
            after_trigger: true,
            third: false,
            edge: 0,
        }
    }

    /// The FPGA was loaded, with `gateware/third.v` or with Hantek's design:
    /// nothing is as it was written, but for the relays, which latch.
    #[cfg(feature = "fpga-load")]
    pub fn configured(&mut self, third: bool) {
        let new = Self::with(self.signals, self.present);
        *self = Self {
            origin: self.origin,
            high: self.high,
            count: self.count,
            third,
            ..new
        };
        if third {
            self.clock = 3;
            // The inputs at DC and GND, the offsets in the middle, 105 ms.
            self.registers[..2].fill(0xf0);
            self.registers[0x0a..0x0e].copy_from_slice(&[0xff, 0x7f, 0xff, 0x7f]);
            self.registers[0x13..0x15].copy_from_slice(&[100, 0]);
            // The amplitude and the offset are in the table. The test signal
            // comes out whatever bit 6 of `02` is.
            self.generator.amplitude = 0x7fff;
            self.generator.offset = 0x7fff;
            self.generator.on = !self.present;
            let middle = self.word(0x7ff0);
            self.generator.table.fill(middle);
        }
        self.update();
    }

    /// What a word of the table of `gateware/third.v` is as a sample of
    /// `Generator`: the code of the DAC, or for a model without one the test
    /// signal, 0 V or 2 V.
    #[cfg(feature = "fpga-load")]
    fn word(&self, word: u16) -> f64 {
        if self.present {
            (f64::from(word & 0xfff0) - 32767.0) / 32767.0
        } else {
            f64::from(word & 1) * -2.0 / 2.5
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
                    // Not there: they are in the table.
                    0x1c.. if self.third => {}
                    0x00 | 0x01 => {
                        // A pulse on a coil: bit 0 for the scales up to
                        // 200 mV/div, bit 3 for the others.
                        match value[0] & 0x09 {
                            0x01 => self.high[reg] = false,
                            0x08 => self.high[reg] = true,
                            _ => {}
                        }
                    }
                    0x02 => {
                        let test = self.third && !self.present;
                        self.generator.on = test || value[0] & GENERATOR != 0;
                    }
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
            [0xc8, 0x07, value] if !self.third || (3..64).contains(&value) => self.clock = value,
            #[cfg(feature = "fpga-load")]
            [0x50, 0x00, ref table @ ..] if self.third && table.len() == 2 * awg::SAMPLES => {
                for (at, bytes) in table.chunks(2).enumerate() {
                    let word = u16::from_be_bytes([bytes[0], bytes[1]]);
                    self.generator.table[at] = self.word(word);
                }
            }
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
        let divider = u32::from_le_bytes(*self.registers[0x0f..].first_chunk().unwrap()) & DIVIDER;
        let ratio = (f64::from(self.clock) + 1.0) * (f64::from(divider) + 1.0);
        // With the interleaved sampling the two counts are of pairs.
        let factor: u32 = if interleaved { 2 } else { 1 };
        self.count += 1;
        self.update();
        // After power-on all thresholds are 0, and every code is above.
        let up = Comparator {
            up: true,
            far: true,
        };
        let comparator = self.acquisition.as_ref().map_or(up, |a| a.comparator);
        self.acquisition = Some(Acquisition {
            began: now,
            rate: 500e6 / ratio * f64::from(factor),
            both,
            interleaved,
            earlier: if both {
                (f64::from(self.clock) + 1.0) / 500e6 / 2.0
            } else {
                0.0
            },
            pre: u64::from(self.register16(0x06)) * u64::from(factor),
            post: u64::from(self.register16(0x08)) * u64::from(factor),
            auto: value & 0x01 != 0,
            patience: self.third.then(|| self.register16(0x13)),
            state: if value & 0x02 != 0 {
                State::Rolling
            } else {
                State::Filling
            },
            looked: 0,
            comparator,
            written: 0,
            number: self.count,
        });
    }

    fn trigger(&self) -> Trigger {
        let control = self.registers[0x02];
        Trigger {
            channel: usize::from(control & 0x01 == 0),
            // With both bits it is a rising edge.
            rising: control & 0x18 != 0x08,
            falling: matches!(control & 0x18, 0x08 | 0x10),
            forced: control & 0x04 != 0,
            ignored: control & 0x02 != 0,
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
        }
        if a.state == State::Waiting {
            let gives_up = a.pre + a.wait(self.after_trigger);
            let until = if a.auto { taken.min(gives_up) } else { taken };
            // A channel that is off has no signal to trigger on.
            // Without an edge too only once the sample is written: register
            // 03 is never behind 01 in Hantek's design.
            let found = if trigger.forced {
                (taken > a.pre).then_some((a.pre, false))
            } else {
                look(a, input, &trigger, until).map(|at| (at, true))
            };
            let found = found.or((a.auto && taken > gives_up).then_some((gives_up, false)));
            if let Some((mut at, edge)) = found {
                if self.third {
                    // With the interleaved sampling a pair is one sample.
                    if a.interleaved {
                        at &= !1;
                    }
                    let odd = u64::from(a.interleaved && trigger.channel == 0);
                    self.edge = ((at * a.bytes_per_sample() + odd) % MEMORY as u64) as u16;
                }
                a.state = State::Triggered { at, edge };
                self.after_trigger = edge;
                // The address after the pair of the edge.
                let address = at * a.bytes_per_sample() / 2 + 1;
                self.trigger_address = (address % PAIRS) as u16;
            }
        }
        if let State::Triggered { at, edge } = a.state
            && ((now - a.began) * a.rate) as u64 >= a.end(at)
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
                // Channel 2 if neither is on.
                (usize::from(self.registers[0x0e] & 0x04 == 0), byte)
            };
            let odd = a.interleaved && byte % 2 == 1;
            let n = byte.wrapping_add(a.number << 40);
            let place = byte as usize % MEMORY;
            self.memory[place] = if self.third && self.registers[0x16] & 2 != 0 {
                (place ^ place >> 8) as u8
            } else {
                self.inputs[ch].sample(a.time(sample, ch), n, odd)
            };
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
                let rolled = taken >= MEMORY as u64;
                answer(&[self.status() | if rolled { WRAPPED } else { 0 }]);
            }
            #[cfg(feature = "fpga-load")]
            [0xa0, 0x05, _] if self.third => answer(&super::gateware::THIRD_VERSION),
            [0xa0, 0x01, _] if self.third => answer(&(self.edge / 2).to_le_bytes()),
            [0xa0, 0x13, _] if self.third => answer(&self.edge.to_le_bytes()),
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
/// to `until`: the first from `pre` on where the comparator goes to the other
/// side as asked for. Those before `pre` move the comparator too.
fn look(a: &mut Acquisition, input: &Input, trigger: &Trigger, until: u64) -> Option<u64> {
    if a.looked >= until {
        return None;
    }
    // A signal that is slow for the sample rate is looked at in steps:
    // an edge between two of them is found after. What does not trigger
    // in a while does not later either, as it is much the same.
    let (step, enough) = match input.pace() {
        _ if input.flat() => (1, 1),
        Some((step, enough)) if step * a.rate >= 2.0 => {
            ((step * a.rate) as u64, (enough * a.rate) as u64)
        }
        _ => (1, LOOK),
    };
    if until - a.looked > enough {
        a.looked = until - enough;
    }
    let (began, rate, noise) = (a.time(0, trigger.channel), a.rate, a.number << 40);
    let level = |n: u64| {
        let time = began + n as f64 / rate;
        input
            .level(time, n.wrapping_add(noise))
            .round()
            .clamp(0.0, 255.0)
    };
    let mut n = a.looked;
    let mut found = None;
    while n < until {
        if let Some(threshold) = a.comparator.takes(level(n), trigger) {
            let rising = a.comparator.up;
            let wanted = if rising {
                trigger.rising
            } else {
                trigger.falling
            };
            if wanted && !trigger.ignored && n >= a.pre {
                // Between the last look and this one the signal goes one way.
                let (mut before, mut after) = (n.saturating_sub(step).max(a.pre), n);
                while after - before > 1 {
                    let middle = before + (after - before) / 2;
                    if (level(middle) >= threshold) == rising {
                        after = middle;
                    } else {
                        before = middle;
                    }
                }
                found = Some(after);
                break;
            }
        }
        n += step;
    }
    a.looked = n;
    found
}

impl Comparator {
    /// Takes the next code. If it brings the comparator to the other side,
    /// returns the threshold that it passed.
    fn takes(&mut self, code: f64, trigger: &Trigger) -> Option<f64> {
        let Trigger {
            low, level, high, ..
        } = *trigger;
        let passed = if self.up {
            [(self.far && code < level, level), (code < low, low)]
        } else {
            [(self.far && code >= level, level), (code >= high, high)]
        };
        let passed = passed.into_iter().find(|p| p.0).map(|p| p.1);
        if passed.is_some() {
            self.up = !self.up;
            self.far = false;
        }
        self.far |= if self.up { code >= high } else { code < low };
        passed
    }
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
        // After power-on auto goes on without after 0.54 s, normal does not.
        for (value, status) in [(1, 0x52 | WRAPPED), (0, 0x48 | WRAPPED)] {
            let mut fpga = model(["off", "off"], 0x04, 0x01);
            fpga.write_at(&[0xa8, 0x17, value], 1.0);
            assert_eq!(read(&mut fpga, 0x00, 1.016), [0x48]);
            assert_eq!(read(&mut fpga, 0x00, 1.5), [0x48 | WRAPPED]);
            assert_eq!(read(&mut fpga, 0x00, 1.6), [status]);
            // After a capture without a trigger, after 2048 samples.
            fpga.write_at(&[0xa8, 0x17, 1], 2.0);
            assert_eq!(read(&mut fpga, 0x00, 2.035), [0x48]);
            let short = [0x4c, 0x52];
            if value == 1 {
                assert_eq!(read(&mut fpga, 0x00, 2.037), [short[0]]);
                assert_eq!(read(&mut fpga, 0x00, 2.053), [short[1]]);
            } else {
                assert_eq!(read(&mut fpga, 0x00, 2.053), [0x48]);
            }
        }
        // Forced, at once.
        let mut fpga = model(["off", "off"], 0x04, 0x05);
        fpga.write_at(&[0xa8, 0x17, 0], 1.0);
        assert_eq!(read(&mut fpga, 0x00, 1.032), [0x52]);
    }

    #[test]
    fn written_up_to_the_trigger() {
        // Register 03 is not behind 01 at any time after the trigger, with an
        // edge, forced and at the end of the wait, with one channel and both.
        for channels in [0x04, 0x0c] {
            for (control, start) in [(0x01, 0), (0x05, 0), (0x03, 1)] {
                let mut fpga = model(["sine,1000,2,1", "off"], channels, control);
                fpga.write_at(&[0xa8, 0x17, start], 1.0);
                let mut seen = 0;
                for n in 0..70_000 {
                    let now = 1.0 + f64::from(n) * 1e-5;
                    if read::<1>(&mut fpga, 0x00, now)[0] >> 2 & 7 == 3 {
                        let [trigger, end] =
                            [0x01, 0x03].map(|r| u16::from_le_bytes(read(&mut fpga, r, now)));
                        let since = (u64::from(end) + PAIRS - u64::from(trigger)) % PAIRS;
                        assert!(since <= 1536, "{channels:02x} {control:02x}: {since}");
                        seen += 1;
                    }
                }
                assert!(seen > 100);
            }
        }
    }

    #[test]
    fn ignores_edges() {
        // Bit 1 of register 02, with a signal that triggers without it.
        for (control, status) in [(0x01, 0x53), (0x03, 0x48)] {
            let mut fpga = model(["sine,1000,2,1", "off"], 0x04, control);
            fpga.write_at(&[0xa8, 0x17, 0], 1.0);
            assert_eq!(read(&mut fpga, 0x00, 1.04), [status]);
        }
    }

    /// The codes at which the comparator goes to the other side, from up.
    fn passes(codes: &[u8]) -> Vec<usize> {
        let trigger = Trigger {
            channel: 0,
            rising: true,
            falling: true,
            forced: false,
            ignored: false,
            low: 100.0,
            level: 128.0,
            high: 150.0,
        };
        let mut comparator = Comparator {
            up: true,
            far: true,
        };
        (0..codes.len())
            .filter(|&n| comparator.takes(f64::from(codes[n]), &trigger).is_some())
            .collect()
    }

    #[test]
    fn two_thresholds() {
        // As `xo2 capture` of hantek2xx2-gw has them. Past the low one, up at
        // the level, else at the high one.
        assert_eq!(passes(&[200, 99, 110, 127, 128]), [1, 4]);
        assert_eq!(passes(&[200, 100, 128, 149, 150]), [1, 4]);
        assert_eq!(passes(&[200, 128, 200]), []);
        // The same down.
        assert_eq!(passes(&[200, 99, 150, 128, 127]), [1, 2, 4]);
        assert_eq!(passes(&[200, 99, 149, 100, 99]), [1, 2, 4]);
        // Up at the level and not past the high one: 120 is not down again.
        assert_eq!(passes(&[200, 99, 130, 120, 160]), [1, 2]);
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
