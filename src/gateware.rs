//! Loads the open gateware into the SRAM of the FPGA over its configuration
//! port, at start and with the setting `Open gateware` on only. With the
//! feature `fpga-diag` at `DIAG:FPGA:LOAD` too.
//!
//! **An operand of the erase that differs in one bit erases the FPGA for
//! good**, see "Not erasing the FPGA" in `docs/fpga.md`. Hence:
//!
//! - Every frame is one of the constants below, and no function takes an
//!   opcode. The bitstream is a constant too: `build.rs` puts it into the
//!   image, and `bitstream.rs` refuses one with a command that is not for
//!   the SRAM. Nothing of it comes over USB.
//! - The erase, `0e 01`, is the one of the SRAM, and goes out only while
//!   the status says that the SRAM is what the port works on.
//! - None of the frames writes or erases the flash, the UFM or the
//!   feature row. Hantek's design is there still, and `79` or the power
//!   off and on loads it again.
//!
//! The steps are those of figure 9.3 of FPGA-TN-02155-5.1; see "Loading
//! the SRAM" in `docs/fpga.md`. What goes over the wires is a `Port`:
//! `ufm::Wires` on the scope, a model in `sim/gateware.rs` on the computer.

#[cfg(feature = "fpga-diag")]
use core::cell::Cell;
use core::sync::atomic::{AtomicBool, Ordering};

#[cfg(feature = "fpga-diag")]
use embassy_sync::blocking_mutex::Mutex;
#[cfg(feature = "fpga-diag")]
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;

use crate::unpack::unpack;

/// The whole file, as `build.rs` found it good and packed it: without the
/// texts before the preamble a 2C72 did not take it.
static PACKED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/gateware.bin"));

pub const IDCODE: [u8; 4] = [0xe0, 0x00, 0x00, 0x00];
pub const STATUS: [u8; 4] = [0x3c, 0x00, 0x00, 0x00];
/// The FPGA loads what is in its flash: Hantek's design.
pub const REFRESH: [u8; 3] = [0x79, 0x00, 0x00];
/// The port on, offline, for the SRAM: `08` in place of the first `00`
/// is the flash.
pub const ENABLE_SRAM: [u8; 4] = [0xc6, 0x00, 0x00, 0x00];
/// `01` is the SRAM. `02` is the feature row, `04` the flash, `08` the UFM.
pub const ERASE_SRAM: [u8; 4] = [0x0e, 0x01, 0x00, 0x00];
/// The bitstream follows with the chip select low.
pub const BURST: [u8; 4] = [0x7a, 0x00, 0x00, 0x00];
pub const DISABLE: [u8; 3] = [0x26, 0x00, 0x00];
pub const IDLE: [u8; 4] = [0xff; 4];

/// The MachXO2-1200HC.
const CHIP: u32 = 0x012b_a043;

/// The bits of the status, table 9.4: the port is on beside a design that
/// runs, what it works on (0 is the SRAM), a design runs, the port is on.
const TRANSPARENT: u32 = 1;
const TARGET: u32 = 7 << 1;
const DONE: u32 = 1 << 8;
const ENABLED: u32 = 1 << 9;
const BUSY: u32 = 1 << 12;
const FAIL: u32 = 1 << 13;

/// tREFRESH is 1.9 ms typically for the 1200; 200 us after the erase.
const REFRESH_MS: u32 = 10;
const ERASE_MS: u32 = 1;
/// How often the status is asked for while it says busy, 1 ms apart.
const POLLS: u32 = 100;
/// How often the version is read again once the port is off, 1 ms apart. From
/// the release v20261227 on the gateware waits for its PLL: 625 loads into a
/// 2C72 (2026-12-27) had it at the third to the fifth read.
const VERSION_POLLS: u32 = 20;
/// How often the gateware is loaded in all while it does not answer with its
/// version. Seen on a 2C72 (2026-12-26): after about one load in a hundred it
/// does not run, with a status as after a good one. Register 05 is zeros
/// then, for 50 ms too, and the next load is good.
const TRIES: u32 = 3;

/// What register 05 of `gateware/third.v` begins with, whose registers are
/// Hantek's: "GW", and its number. No other gateware is gone on with.
const VERSION: [u8; 4] = [0x47, 0x57, 0x03, 0x01];

/// Whether `version`, register 05, is that of a gateware that is not
/// Hantek's.
pub fn is_open(version: &[u8]) -> bool {
    version.starts_with(&VERSION[..2])
}
/// Its register that Hantek's design does not have.
pub const REG_TEST: u8 = 0x16;
/// A register of it that Hantek's design does not have. Read, it is the
/// address of the sample of the trigger in bytes. Written, it is how long an
/// auto sweep waits for its trigger, in periods of 65536 clocks of 62.5 MHz.
pub const REG_EDGE: u8 = 0x13;
pub const REG_AUTO_WAIT: u8 = REG_EDGE;
/// The bits of `REG_TEST`: the clock of the half of the ADC for channel 1
/// inverted, the pattern in place of the ADC, the clock of the half for
/// channel 2 inverted.
#[cfg(feature = "fpga-diag")]
pub const TEST_BITS: u8 = 0x07;
/// Which edges of the clocks of the ADC are right at a clock, `c8 07`, for
/// `REG_TEST`. Seen on a 2C72 (2026-12-24): the codes come some 10 ns after the
/// edge that takes them, a period of 100 MHz. There more than one code in a
/// hundred around 128 was wrong with the clocks as they are, and none with both
/// inverted; at 125 MHz it is the other way round. Slower, both are right, and
/// the halves are nearer to half a period apart with both inverted.
pub fn clock_edges(clock: u8) -> u8 {
    if clock <= 3 { 0 } else { 0x05 }
}

/// Such a period in ns.
const AUTO_WAIT_NS: u64 = 1_048_576;
/// The least of them, 105 ms, which the design begins with.
const AUTO_WAIT_LEAST: u64 = 100;

/// How long an auto sweep waits for its trigger, for `REG_AUTO_WAIT`:
/// `samples` of `period` ps, but no less than 105 ms.
pub fn auto_wait(samples: u64, period: u64) -> u16 {
    (samples * (period / 1000) / AUTO_WAIT_NS).clamp(AUTO_WAIT_LEAST, 0xffff) as u16
}

/// What Hantek's design would have in its register 01 for the address `edge`
/// of the sample of the trigger: a capture ends the samples after the trigger
/// and a pair of bytes less behind it. `single`: a sample is a byte, and the
/// last pair of a capture is made whole. The ring has `memory` bytes; `None`
/// if the address is not in it.
pub fn trigger_address(edge: u16, single: bool, memory: usize) -> Option<u16> {
    let edge = usize::from(edge);
    let odd = if single { edge % 2 } else { 0 };
    (edge < memory).then_some(((edge / 2 + 1 + odd) % (memory / 2)) as u16)
}

/// What is asked for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Task {
    Load,
    /// The design in the flash again.
    Refresh,
}

/// The wires. One call is one frame, from the chip select PB4 going low
/// to its going high.
pub trait Port {
    fn send(&mut self, frame: &'static [u8]);
    /// The frame, and `data` after it; whether all of it went out.
    fn send_with(&mut self, frame: &'static [u8; 4], data: impl Iterator<Item = u8>) -> bool;
    /// The frame, and the 32 bits that come after it, high byte first.
    fn ask(&mut self, frame: &'static [u8; 4]) -> u32;
    /// Register 05 of the design that runs, over the chip select of the
    /// registers; all `ff` if it does not answer.
    fn version(&mut self) -> [u8; 8];
    async fn wait(&mut self, ms: u32);
}

/// How it went: the step that was not as it should be, or the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The gateware runs, by its register 05.
    Loaded,
    /// The design in the flash was loaded again, as asked.
    Refreshed,
    /// Not the FPGA that this is for, or no answer. Nothing was done.
    Chip,
    /// The first refresh. The SRAM was not erased.
    Refresh,
    /// The port is not on for the SRAM. The SRAM was not erased.
    Enable,
    Erase,
    Load,
    /// The status is good, and what runs is not the gateware.
    Version,
}

#[cfg(feature = "fpga-diag")]
impl Outcome {
    pub fn name(self) -> &'static str {
        match self {
            Outcome::Loaded => "LOADED",
            Outcome::Refreshed => "REFRESHED",
            Outcome::Chip => "FAIL_ID",
            Outcome::Refresh => "FAIL_REFR",
            Outcome::Enable => "FAIL_ENAB",
            Outcome::Erase => "FAIL_ERAS",
            Outcome::Load => "FAIL_LOAD",
            Outcome::Version => "FAIL_VERS",
        }
    }
}

/// What the port said after each step, 0 for a step that was not reached.
#[derive(Clone, Copy, Debug)]
pub struct Report {
    pub outcome: Outcome,
    pub id: u32,
    pub start: u32,
    /// How often it was loaded. What follows is of the last time.
    pub tries: u32,
    pub refreshed: u32,
    pub enabled: u32,
    pub erased: u32,
    /// All of the bitstream went out.
    pub sent: bool,
    /// Right after the bitstream, and when it had DONE or a fault, or
    /// after `POLLS`.
    pub first: u32,
    pub loaded: u32,
    /// After the port was turned off, and register 05 then.
    pub after: u32,
    pub runs: [u8; 8],
    /// How many reads of it before that one were not the version of the
    /// gateware, 1 ms apart.
    pub waited: u32,
    /// After the refresh that follows a fault.
    pub restored: u32,
    /// Register 05 at the end, all `ff` if it was not answered.
    pub version: [u8; 8],
}

impl Report {
    const fn new() -> Self {
        Self {
            outcome: Outcome::Chip,
            id: 0,
            start: 0,
            tries: 0,
            refreshed: 0,
            enabled: 0,
            erased: 0,
            sent: false,
            first: 0,
            loaded: 0,
            after: 0,
            runs: [0xff; 8],
            waited: 0,
            restored: 0,
            version: [0xff; 8],
        }
    }

    pub fn good(&self) -> bool {
        matches!(self.outcome, Outcome::Loaded | Outcome::Refreshed)
    }
}

/// The setting `Open gateware`: for the next start.
static WANTED: AtomicBool = AtomicBool::new(false);
/// What it was at this start.
static AT_START: AtomicBool = AtomicBool::new(false);
/// The gateware runs.
static RUNS: AtomicBool = AtomicBool::new(false);

/// The setting as it was saved, before `fpga::task` starts.
pub fn start(on: bool) {
    WANTED.store(on, Ordering::Relaxed);
    AT_START.store(on, Ordering::Relaxed);
}

pub fn wanted() -> bool {
    WANTED.load(Ordering::Relaxed)
}

pub fn set_wanted(on: bool) {
    WANTED.store(on, Ordering::Relaxed);
}

/// The setting was changed: the next start has another design.
pub fn restart_needed() -> bool {
    wanted() != AT_START.load(Ordering::Relaxed)
}

pub fn runs() -> bool {
    RUNS.load(Ordering::Relaxed)
}

pub fn set_runs(on: bool) {
    RUNS.store(on, Ordering::Relaxed);
}

/// The setting is on, and Hantek's design runs all the same: the load failed.
pub fn not_loaded() -> bool {
    // It runs because `DIAG:FPGA:REFR` asked for it.
    #[cfg(feature = "fpga-diag")]
    if REPORT.lock(|r| r.get().is_some_and(|r| r.outcome == Outcome::Refreshed)) {
        return false;
    }
    wanted() && !runs()
}

/// What `Remote::GatewareLink` counted.
#[cfg(feature = "fpga-diag")]
#[derive(Clone, Copy, Debug, Default)]
pub struct LinkTest {
    /// Reads of register 05, those that were not answered, and those that
    /// had another version. The last byte is not looked at: with Hantek's
    /// design it changes, `00`, `84` or `85` on a 2C72.
    pub reads: u32,
    pub unanswered: u32,
    pub wrong: u32,
    /// Starts, each written once: those that were not heard, and those
    /// whose capture did not become complete.
    pub starts: u32,
    pub unheard: u32,
    pub incomplete: u32,
}

/// The last one, for `DIAG:FPGA:LINK?`.
#[cfg(feature = "fpga-diag")]
pub static LINK: Mutex<CriticalSectionRawMutex, Cell<Option<LinkTest>>> =
    Mutex::new(Cell::new(None));

/// The last load or refresh since the start, for `DIAG:FPGA:LOAD?`.
#[cfg(feature = "fpga-diag")]
pub static REPORT: Mutex<CriticalSectionRawMutex, Cell<Option<Report>>> =
    Mutex::new(Cell::new(None));

/// The status, when it is not busy any more or after `POLLS`.
async fn status(port: &mut impl Port) -> u32 {
    let mut status = port.ask(&STATUS);
    for _ in 0..POLLS {
        if status & BUSY == 0 {
            break;
        }
        port.wait(1).await;
        status = port.ask(&STATUS);
    }
    status
}

/// Whether the bits of `mask` are `want`, and neither busy nor a fault. A
/// line that nothing drives, all ones, is both.
fn is(status: u32, mask: u32, want: u32) -> bool {
    status & (mask | BUSY | FAIL) == want
}

/// Has the FPGA load the design in its flash; its status after it.
async fn restart(port: &mut impl Port) -> u32 {
    port.send(&REFRESH);
    port.wait(REFRESH_MS).await;
    status(port).await
}

/// Steps 2 to 5, the status of each into `report`.
async fn steps(port: &mut impl Port, report: &mut Report) -> Outcome {
    report.refreshed = restart(port).await;
    if !is(report.refreshed, DONE, DONE) {
        return Outcome::Refresh;
    }

    port.send(&ENABLE_SRAM);
    report.enabled = status(port).await;
    // The one thing between the erase and the flash if the frame before
    // was not taken as it is meant.
    if !is(report.enabled, TARGET | TRANSPARENT | ENABLED, ENABLED) {
        return Outcome::Enable;
    }

    port.send(&ERASE_SRAM);
    port.wait(ERASE_MS).await;
    report.erased = status(port).await;
    if !is(report.erased, DONE, 0) {
        return Outcome::Erase;
    }

    report.sent = port.send_with(&BURST, unpack(PACKED));
    // Seen on a 2C72 after a bitstream that it did not take: all zeros
    // right after it, and the fault later.
    report.first = port.ask(&STATUS);
    report.loaded = report.first;
    for _ in 0..POLLS {
        if report.loaded & BUSY == 0 && report.loaded & (DONE | FAIL) != 0 {
            break;
        }
        port.wait(1).await;
        report.loaded = port.ask(&STATUS);
    }
    if !is(report.loaded, DONE, DONE) {
        return Outcome::Load;
    }
    Outcome::Loaded
}

/// Loads the gateware into the SRAM, again if it was taken and does not run.
/// After a fault the design in the flash is loaded again.
async fn load(port: &mut impl Port) -> Report {
    let mut report = Report::new();
    report.id = port.ask(&IDCODE);
    report.start = port.ask(&STATUS);
    if report.id != CHIP {
        return report;
    }
    loop {
        report = Report {
            id: report.id,
            start: report.start,
            tries: report.tries + 1,
            ..Report::new()
        };
        try_load(port, &mut report).await;
        if report.outcome != Outcome::Version || report.tries == TRIES {
            break;
        }
    }
    if !report.good() {
        report.restored = restart(port).await;
    }
    report
}

/// Every step of a load once, the refresh before the erase among them, and
/// what runs then.
async fn try_load(port: &mut impl Port, report: &mut Report) {
    report.outcome = steps(port, report).await;
    port.send(&DISABLE);
    port.send(&IDLE);
    if matches!(report.outcome, Outcome::Loaded | Outcome::Load) {
        port.wait(1).await;
        report.after = port.ask(&STATUS);
        report.runs = port.version();
        // Its first answers can be zeros.
        while !report.runs.starts_with(&VERSION) && report.waited < VERSION_POLLS {
            port.wait(1).await;
            report.waited += 1;
            report.runs = port.version();
        }
        // A gateware that answers runs, whatever the port said, and nothing
        // else is to run.
        if report.runs.starts_with(&VERSION) {
            report.outcome = Outcome::Loaded;
        } else if report.outcome == Outcome::Loaded {
            report.outcome = Outcome::Version;
        }
    }
}

/// Loads the design in the flash again: nothing is erased here.
async fn refresh(port: &mut impl Port) -> Report {
    let mut report = Report::new();
    report.id = port.ask(&IDCODE);
    report.start = port.ask(&STATUS);
    if report.id != CHIP {
        return report;
    }
    report.refreshed = restart(port).await;
    report.outcome = if is(report.refreshed, DONE, DONE) {
        Outcome::Refreshed
    } else {
        Outcome::Refresh
    };
    report
}

/// Does what is asked for.
pub async fn run(port: &mut impl Port, task: Task) -> Report {
    match task {
        Task::Load => load(port).await,
        Task::Refresh => refresh(port).await,
    }
}

#[cfg(test)]
mod tests {
    use embassy_futures::block_on;

    use super::*;
    use crate::sim::gateware::{Fault, Model};

    const ERASE: &[u8] = &ERASE_SRAM;
    const FILE: &[u8] = include_bytes!("../fpga/third.bit");

    /// The frames of a load without a fault, but for those that ask.
    #[test]
    fn loads() {
        let mut port = Model::new(None);
        let report = block_on(load(&mut port));
        assert_eq!(report.outcome, Outcome::Loaded);
        assert!(port.loaded());
        let mut burst = vec![0x7a, 0, 0, 0];
        burst.extend(FILE);
        let want: [&[u8]; 6] = [
            &[0x79, 0, 0],
            &[0xc6, 0, 0, 0],
            &[0x0e, 1, 0, 0],
            &burst,
            &[0x26, 0, 0],
            &[0xff, 0xff, 0xff, 0xff],
        ];
        assert_eq!(port.sent, want);
        assert!(report.sent);
        assert!(FILE.starts_with(&[0xff, 0x00]));
    }

    /// A port that says nothing for a while after the bitstream, or not at
    /// all while the gateware answers.
    #[test]
    fn silent() {
        for fault in [Fault::SilentAtFirst, Fault::SilentAfterLoad] {
            let mut port = Model::new(Some(fault));
            let report = block_on(load(&mut port));
            assert_eq!(report.outcome, Outcome::Loaded, "{fault:?}");
            assert_eq!(report.first, 0, "{fault:?}");
            assert!(port.loaded(), "{fault:?}");
        }
    }

    /// A gateware that answers late is waited for, and one that does not run
    /// is loaded again: every step of it, from the refresh on, `TRIES` times
    /// at the most. No other fault is tried again.
    #[test]
    fn tries() {
        for (fault, outcome, tries, waited) in [
            (None, Outcome::Loaded, 1, 0),
            (Some(Fault::LateVersion), Outcome::Loaded, 1, 3),
            (Some(Fault::NoVersionOnce), Outcome::Loaded, 2, 0),
            (
                Some(Fault::NoVersion),
                Outcome::Version,
                TRIES,
                VERSION_POLLS,
            ),
            (Some(Fault::NotDone), Outcome::Load, 1, VERSION_POLLS),
            (Some(Fault::NotErased), Outcome::Erase, 1, 0),
            (Some(Fault::Flash), Outcome::Enable, 1, 0),
        ] {
            let mut port = Model::new(fault);
            let report = block_on(load(&mut port));
            assert_eq!(report.outcome, outcome, "{fault:?}");
            assert_eq!(report.tries, tries, "{fault:?}");
            assert_eq!(report.waited, waited, "{fault:?}");
            assert_eq!(port.loaded(), outcome == Outcome::Loaded, "{fault:?}");
            if matches!(outcome, Outcome::Loaded | Outcome::Version) {
                // The refresh after a failure is the one frame more.
                let more = usize::from(outcome == Outcome::Version);
                assert_eq!(port.sent.len(), 6 * tries as usize + more, "{fault:?}");
                for frames in port.sent.as_chunks::<6>().0 {
                    let heads: Vec<&[u8]> = frames.iter().map(|f| &f[..3]).collect();
                    let want: [&[u8]; 6] = [
                        &REFRESH,
                        &ENABLE_SRAM[..3],
                        &ERASE_SRAM[..3],
                        &BURST[..3],
                        &DISABLE,
                        &IDLE[..3],
                    ];
                    assert_eq!(heads, want, "{fault:?}");
                }
            }
        }
    }

    /// After each fault the erase was sent only where it may be, and the
    /// design in the flash runs again.
    #[test]
    fn faults() {
        for (fault, outcome, erased) in [
            (Fault::OtherChip, Outcome::Chip, false),
            (Fault::NoAnswer, Outcome::Chip, false),
            (Fault::NotRefreshed, Outcome::Refresh, false),
            (Fault::Flash, Outcome::Enable, false),
            (Fault::Transparent, Outcome::Enable, false),
            (Fault::NotEnabled, Outcome::Enable, false),
            (Fault::BusyAfterEnable, Outcome::Enable, false),
            (Fault::NotErased, Outcome::Erase, true),
            (Fault::FailAfterErase, Outcome::Erase, true),
            (Fault::NotDone, Outcome::Load, true),
            (Fault::FailAfterLoad, Outcome::Load, true),
            (Fault::OtherVersion, Outcome::Version, true),
            (Fault::NoVersion, Outcome::Version, true),
        ] {
            let mut port = Model::new(Some(fault));
            let report = block_on(load(&mut port));
            assert_eq!(report.outcome, outcome, "{fault:?}");
            assert_eq!(port.sent.iter().any(|f| f == ERASE), erased, "{fault:?}");
            assert!(!port.loaded(), "{fault:?}");
            if outcome == Outcome::Chip {
                assert!(port.sent.is_empty(), "{fault:?}");
            } else {
                assert_eq!(port.sent.last().unwrap(), &REFRESH, "{fault:?}");
            }
        }
    }

    /// With `post` samples after the trigger the end of a capture, as the
    /// gateware has it, is `post` and a pair less behind the address.
    #[test]
    fn ends() {
        let pairs = 3072;
        for edge in 0..6144u16 {
            for post in [1536, 2812] {
                let single = usize::from(trigger_address(edge, true, 6144).unwrap());
                let end = (usize::from(edge) + post).div_ceil(2) % pairs;
                assert_eq!((single + post / 2 - 1) % pairs, end, "{edge}");
                let both = usize::from(trigger_address(edge, false, 6144).unwrap());
                let end = (usize::from(edge) / 2 + post) % pairs;
                assert_eq!((both + post - 1) % pairs, end, "{edge}");
            }
        }
        assert_eq!(trigger_address(6144, true, 6144), None);
    }

    #[test]
    fn waits() {
        // 125 MS/s, 100 ms/div with 100 samples, 500 s/div.
        assert_eq!(auto_wait(1024, 8_000), 100);
        assert_eq!(auto_wait(1024, 1_000_000_000), 976);
        assert_eq!(auto_wait(1024, 5_000_000_000_000), 0xffff);
    }

    #[test]
    fn versions() {
        assert!(is_open(&crate::sim::gateware::OPEN_VERSION));
        assert!(!is_open(&crate::sim::gateware::HANTEK_VERSION));
        assert!(!is_open(&[0xff; 8]));
    }

    #[test]
    fn refreshes() {
        let mut port = Model::new(None);
        assert_eq!(block_on(refresh(&mut port)).outcome, Outcome::Refreshed);
        assert_eq!(port.sent, [REFRESH]);
        let mut port = Model::new(Some(Fault::OtherChip));
        assert_eq!(block_on(refresh(&mut port)).outcome, Outcome::Chip);
        assert!(port.sent.is_empty());
    }
}
