//! The remote control: SCPI on the serial port of `port.rs`. See
//! `docs/scpi.md` for the commands.
//!
//! The commands and the form of the replies are those of OpenOSC where
//! this firmware has what they are about, and so those of a Rigol
//! DS1000Z, which OpenOSC follows. Lines end with LF or CR LF, `;` is
//! between the commands of a line, and every command is written from the
//! root: `CHAN1:DISP ON;CHAN1:COUP DC`, not `CHAN1:DISP ON;COUP DC`.
//!
//! The task runs in the main executor, so a command may wait; the USB
//! task only moves the bytes. Settings go to `fpga::task` as
//! `fpga::Remote` and are in force when the reply is sent. The keys work
//! at the same time.

use core::fmt::{self, Write};

use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::mutex::{Mutex as AsyncMutex, MutexGuard};
use embassy_time::Duration;

use crate::awg::{self, Parameter, Wave};
use crate::calibration::Factory;
use crate::dmm::{self, Function};
use crate::fpga::{self, Coupling, GeneratorSet, RateLimit, Refused, Remote, Slope, State, Sweep};
use crate::record::RATES;
use crate::reduce::{Mode, Reduction};
use crate::time;
use crate::ui;
use crate::{arbitrary, buzzer, cursors, fft, keys, lcd, measure, port, timebase};

/// Bytes of a line. A longer one is not executed.
const LINE: usize = 128;
/// Errors that are kept for `SYST:ERR?`.
const ERRORS: usize = 8;
/// How often `*OPC?` and `*WAI` look whether the single sweep is over.
const WAIT_PERIOD: Duration = Duration::from_millis(20);
/// How long `WAV:ENV?` and a query after `WAV:SNAP` wait for another
/// capture, besides the time one takes, and how often they look for it.
const FRESH_PATIENCE: Duration = Duration::from_secs(1);
/// How long `WAV:FRAM?` waits for another capture or more of the one it
/// sent, whatever the time one takes: OpenOSC Panel wants the reply to
/// start within 1 s of the query, and the channels are read after the
/// wait.
const FRAME_PATIENCE: Duration = Duration::from_millis(900);
const FRESH_PERIOD: Duration = Duration::from_millis(2);
/// The longest `SYST:KEY` holds a key, in ms.
const KEY_HOLD_MS: i64 = 10_000;
/// What OpenOSC takes for `WAV:POIN`, besides 0, and for `WAV:ENV?`, and
/// what `WAV:ENV?` has without a number. More than a capture has is
/// every point of it.
const POINTS: core::ops::RangeInclusive<i64> = 1..=524_288;
const ENVELOPE_POINTS: usize = 1500;
/// Captures `WAV:FRAM?` and `WAV:ENV?` try to read, one after another,
/// before they give up with `NO_DATA`. `WAV:FRAM?` tries them within
/// `FRAME_PATIENCE`.
const FRAME_TRIES: usize = 3;
/// Bytes of reduced points that are sent at a time.
const CHUNK: usize = 256;

const INVALID_CHARACTER: i16 = -101;
const DATA_TYPE: i16 = -104;
const MISSING_PARAMETER: i16 = -109;
const UNDEFINED_HEADER: i16 = -113;
const SUFFIX_OUT_OF_RANGE: i16 = -114;
const INVALID_UNIT: i16 = -131;
const INVALID_BLOCK: i16 = -161;
const CONFLICT: i16 = -221;
const OUT_OF_RANGE: i16 = -222;
const TOO_MUCH_DATA: i16 = -223;
const ILLEGAL_VALUE: i16 = -224;
const NO_DATA: i16 = -230;
/// No error: the query answers `NAN` and nothing is kept for `SYST:ERR?`.
/// Of `WAV:FRAM?` without a capture to send, which a program asks again.
const NOTHING: i16 = 0;
/// The last sample that `WAV:STAR` and `WAV:STOP` take, as OpenOSC Panel
/// sends it for the end of whatever a capture has.
const LAST_SAMPLE: i64 = 16_777_216;
#[cfg(feature = "fpga-diag")]
const HARDWARE_ERROR: i16 = -240;
const HARDWARE_MISSING: i16 = -241;
const MASS_STORAGE: i16 = -250;
const CALIBRATION_FAILED: i16 = -340;
/// Of this device, as the positive ones are.
const NO_SIGNAL: i16 = 100;
const QUEUE_OVERFLOW: i16 = -350;

/// The text of an error, as the SCPI standard has it.
fn message(code: i16) -> &'static str {
    match code {
        0 => "No error",
        INVALID_CHARACTER => "Invalid character",
        DATA_TYPE => "Data type error",
        MISSING_PARAMETER => "Missing parameter",
        UNDEFINED_HEADER => "Undefined header",
        SUFFIX_OUT_OF_RANGE => "Header suffix out of range",
        INVALID_UNIT => "Invalid suffix",
        INVALID_BLOCK => "Invalid block data",
        CONFLICT => "Settings conflict",
        OUT_OF_RANGE => "Data out of range",
        TOO_MUCH_DATA => "Too much data",
        ILLEGAL_VALUE => "Illegal parameter value",
        NO_DATA => "Data corrupt or stale",
        #[cfg(feature = "fpga-diag")]
        HARDWARE_ERROR => "Hardware error",
        HARDWARE_MISSING => "Hardware missing",
        MASS_STORAGE => "Mass storage error",
        CALIBRATION_FAILED => "Calibration failed",
        NO_SIGNAL => "No signal found",
        QUEUE_OVERFLOW => "Queue overflow",
        _ => "Error",
    }
}

/// Bits of the standard event status register, `*ESR?`.
const ESR_OPERATION_COMPLETE: u8 = 0x01;
const ESR_DEVICE_ERROR: u8 = 0x08;
const ESR_EXECUTION_ERROR: u8 = 0x10;
const ESR_COMMAND_ERROR: u8 = 0x20;
/// Bits of the status byte, `*STB?`.
const STB_ERRORS: u8 = 0x04;
const STB_EVENTS: u8 = 0x20;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Cmd {
    Idn,
    Rst,
    Cls,
    Esr,
    Ese,
    Stb,
    Opc,
    Wai,
    Error,
    Log,
    Run,
    Stop,
    Single,
    TriggerState,
    Display,
    Coupling,
    /// The bandwidth limit of a channel.
    Limit,
    RateLimit,
    /// One channel alone sampled by both halves of the ADC.
    Interleave,
    /// The setting `Open gateware`, and whether that runs.
    OpenGateware,
    FrequencyScale,
    FftWindow,
    FftAverage,
    FftReference,
    FftScale,
    MaxRate,
    /// One capture without a trigger.
    TriggerForce,
    /// The reading of the multimeter as the screen has it.
    Reading,
    Result,
    Capabilities,
    Scale,
    Offset,
    Probe,
    TimeScale,
    TimeOffset,
    /// The same in percent of ten divisions.
    TriggerPosition,
    SampleRate,
    Depth,
    Roll,
    TimeMode,
    Sweep,
    Source,
    Slope,
    Level,
    WaveSource,
    WaveMode,
    WaveFormat,
    WaveStart,
    WaveStop,
    /// How many points are sent, and what of those that are put into
    /// one.
    WavePoints,
    WavePointsMode,
    Preamble,
    Data,
    RawData,
    /// All channels of one capture, and the number of the capture.
    Frame,
    /// The least and the greatest samples of a whole capture.
    Envelope,
    /// The spectrum that is shown.
    Spectrum,
    Sequence,
    /// Has the next query wait for another capture.
    Snap,
    /// The measurements of a channel, all of them or one.
    WaveMeasure,
    Item,
    Frequency,
    Key,
    Screen,
    Brightness,
    BacklightTimer,
    AutoOff,
    Beeper,
    /// The screen stands still for `WAV:FRAM?`.
    RemoteMode,
    Zero,
    /// The copy of the calibration of the factory in the flash.
    Factory,
    FactoryClear,
    /// What an older stock firmware left of it in the flash.
    FactoryStock,
    ZeroClear,
    ZeroInterleave,
    ZeroOffset,
    ZeroGnd,
    ZeroPower,
    ZeroClock,
    AutoScale,
    Storage,
    Stack,
    Persistence,
    /// Which cursors are on.
    CursorMode,
    /// The time of cursor A, 0, or B, 1, after the trigger.
    CursorX(usize),
    /// Its voltage, of the channel the keys act on.
    CursorY(usize),
    /// From A to B.
    CursorDeltaX,
    CursorDeltaY,
    CursorSource,
    /// The scope or the multimeter.
    Mode,
    /// A function of the multimeter.
    Configure(Function),
    Function,
    /// The reading of the multimeter that is here.
    Measure,
    /// The next one.
    Read,
    Packet,
    Hold,
    Relative,
    /// The least and the most reading.
    Statistics,
    StatisticsReset,
    /// The generator: its wave type, a number of it, its output.
    Wave,
    Generator(Parameter),
    Output,
    /// Whether the device has a generator, and taking it for one that
    /// has.
    Present,
    Force,
    /// The table of the arbitrary wave, and how many codes it has.
    ArbData,
    ArbPoints,
    /// The slots of `ARB1` to `ARB4`: saving the table in one, loading
    /// it from one, erasing one, and what they hold.
    ArbSave,
    ArbLoad,
    ArbClear,
    ArbCatalog,
    /// The calibration record that the start-up read from the UFM.
    Ufm,
    /// The IDs and the status of the FPGA's configuration port.
    #[cfg(feature = "fpga-readback")]
    FpgaIds,
    /// A piece of the FPGA's configuration flash.
    #[cfg(feature = "fpga-readback")]
    FpgaConfig,
    /// Loads the gateware into the SRAM of the FPGA; how that went.
    #[cfg(feature = "fpga-diag")]
    FpgaLoad,
    /// Has the FPGA load the design of its flash again.
    #[cfg(feature = "fpga-diag")]
    FpgaRefresh,
    /// Register `16` of `gateware/third.v`.
    #[cfg(feature = "fpga-diag")]
    FpgaTest,
    /// Reads and starts, counted.
    #[cfg(feature = "fpga-diag")]
    FpgaLink,
}

/// The headers. The capitals are the short form; `#` is where the number
/// of a channel goes.
const COMMANDS: [(&str, Cmd); 143] = [
    ("*IDN", Cmd::Idn),
    ("*RST", Cmd::Rst),
    ("*CLS", Cmd::Cls),
    ("*ESR", Cmd::Esr),
    ("*ESE", Cmd::Ese),
    ("*STB", Cmd::Stb),
    ("*OPC", Cmd::Opc),
    ("*WAI", Cmd::Wai),
    ("SYSTem:ERRor", Cmd::Error),
    ("SYSTem:ERRor:NEXT", Cmd::Error),
    ("SYSTem:LOG", Cmd::Log),
    ("RUN", Cmd::Run),
    ("STOP", Cmd::Stop),
    ("SINGle", Cmd::Single),
    ("TRIGger:STATus", Cmd::TriggerState),
    ("CHANnel#:DISPlay", Cmd::Display),
    ("CHANnel#:COUPling", Cmd::Coupling),
    ("CHANnel#:BWLimit", Cmd::Limit),
    ("TFORce", Cmd::TriggerForce),
    ("TRIGger:FORCe", Cmd::TriggerForce),
    ("SYSTem:DMM:READing", Cmd::Reading),
    ("SYSTem:DMM:RESult", Cmd::Result),
    ("SYSTem:CAPabilities", Cmd::Capabilities),
    ("CHANnel#:SCALe", Cmd::Scale),
    ("CHANnel#:OFFSet", Cmd::Offset),
    ("CHANnel#:PROBe", Cmd::Probe),
    ("TIMebase:SCALe", Cmd::TimeScale),
    ("TIMebase:MAIN:SCALe", Cmd::TimeScale),
    ("TIMebase:OFFSet", Cmd::TimeOffset),
    ("TIMebase:MAIN:OFFSet", Cmd::TimeOffset),
    ("TRIGger:POSition", Cmd::TriggerPosition),
    ("ACQuire:SRATe", Cmd::SampleRate),
    ("ACQuire:SRATe:LIMit", Cmd::RateLimit),
    ("ACQuire:INTerleave", Cmd::Interleave),
    ("ACQuire:SRATe:MAXimum", Cmd::MaxRate),
    ("ACQuire:MDEPth", Cmd::Depth),
    ("ACQuire:ROLL", Cmd::Roll),
    ("TIMebase:MODE", Cmd::TimeMode),
    ("TRIGger:SWEep", Cmd::Sweep),
    ("TRIGger:EDGE:SOURce", Cmd::Source),
    ("TRIGger:EDGE:SLOPe", Cmd::Slope),
    ("TRIGger:EDGE:LEVel", Cmd::Level),
    ("WAVeform:SOURce", Cmd::WaveSource),
    ("WAVeform:MODE", Cmd::WaveMode),
    ("WAVeform:FORMat", Cmd::WaveFormat),
    ("WAVeform:STARt", Cmd::WaveStart),
    ("WAVeform:STOP", Cmd::WaveStop),
    ("WAVeform:POINts", Cmd::WavePoints),
    ("WAVeform:POINts:MODE", Cmd::WavePointsMode),
    ("WAVeform:PREamble", Cmd::Preamble),
    ("WAVeform:DATA", Cmd::Data),
    ("WAVeform:RAW", Cmd::RawData),
    ("WAVeform:FRAMe", Cmd::Frame),
    ("WAVeform:ENVelope", Cmd::Envelope),
    ("WAVeform:SPECtrum", Cmd::Spectrum),
    ("WAVeform:SEQuence", Cmd::Sequence),
    ("WAVeform:SNAPshot", Cmd::Snap),
    ("WAVeform:MEASure", Cmd::WaveMeasure),
    ("MEASure:ITEM", Cmd::Item),
    ("MEASurement:ITEM", Cmd::Item),
    ("SOURce:FREQuency", Cmd::Frequency),
    ("SOURce1:FREQuency", Cmd::Frequency),
    ("FREQuency", Cmd::Frequency),
    ("SYSTem:ERRor:ALL", Cmd::Error),
    ("SYSTem:KEY", Cmd::Key),
    ("DISPlay:DATA", Cmd::Screen),
    ("DISPlay:BRIGhtness", Cmd::Brightness),
    ("DISPlay:BRIGhtness:TIMer", Cmd::BacklightTimer),
    ("SYSTem:POWer:TIMer", Cmd::AutoOff),
    ("DISPlay:PERSistence", Cmd::Persistence),
    ("DISPlay:FFT:FREQuency", Cmd::FrequencyScale),
    ("DISPlay:FFT:WINDow", Cmd::FftWindow),
    ("DISPlay:FFT:AVERage", Cmd::FftAverage),
    ("DISPlay:FFT:REFerence", Cmd::FftReference),
    ("DISPlay:FFT:SCALe", Cmd::FftScale),
    ("CURSor:MODE", Cmd::CursorMode),
    ("CURSor:XA", Cmd::CursorX(0)),
    ("CURSor:XB", Cmd::CursorX(1)),
    ("CURSor:YA", Cmd::CursorY(0)),
    ("CURSor:YB", Cmd::CursorY(1)),
    ("CURSor:XDELta", Cmd::CursorDeltaX),
    ("CURSor:YDELta", Cmd::CursorDeltaY),
    ("CURSor:SOURce", Cmd::CursorSource),
    ("SYSTem:REMote", Cmd::RemoteMode),
    ("SYSTem:BEEPer:STATe", Cmd::Beeper),
    ("SYSTem:BEEPer", Cmd::Beeper),
    ("CALibrate:ZERO", Cmd::Zero),
    ("SYSTem:GATeware", Cmd::OpenGateware),
    ("SYSTem:STORage", Cmd::Storage),
    ("SYSTem:STACk", Cmd::Stack),
    ("DIAGnostic:UFM", Cmd::Ufm),
    ("CALibrate:FACTory", Cmd::Factory),
    ("CALibrate:FACTory:CLEar", Cmd::FactoryClear),
    ("CALibrate:FACTory:STOCk", Cmd::FactoryStock),
    ("CALibrate:ZERO:CLEar", Cmd::ZeroClear),
    ("CALibrate:ZERO:INTerleave", Cmd::ZeroInterleave),
    ("CALibrate:ZERO:OFFSet", Cmd::ZeroOffset),
    ("CALibrate:ZERO:GND", Cmd::ZeroGnd),
    ("CALibrate:ZERO:POWer", Cmd::ZeroPower),
    ("CALibrate:ZERO:CLOCk", Cmd::ZeroClock),
    ("AUToscale", Cmd::AutoScale),
    ("SYSTem:MODE", Cmd::Mode),
    ("CONFigure:VOLTage:DC", Cmd::Configure(Function::DcV)),
    ("CONFigure:VOLTage:AC", Cmd::Configure(Function::AcV)),
    ("CONFigure:MVOLtage:DC", Cmd::Configure(Function::DcMv)),
    ("CONFigure:MVOLtage", Cmd::Configure(Function::DcMv)),
    ("CONFigure:RESistance", Cmd::Configure(Function::Resistance)),
    ("CONFigure:CONTinuity", Cmd::Configure(Function::Continuity)),
    ("CONFigure:DIODe", Cmd::Configure(Function::Diode)),
    (
        "CONFigure:CAPacitance",
        Cmd::Configure(Function::Capacitance),
    ),
    ("CONFigure:CURRent:DC", Cmd::Configure(Function::DcA)),
    ("CONFigure:CURRent:AC", Cmd::Configure(Function::AcA)),
    ("CONFigure:MCURrent:DC", Cmd::Configure(Function::DcMa)),
    ("CONFigure:MCURrent:AC", Cmd::Configure(Function::AcMa)),
    ("FUNCtion", Cmd::Function),
    ("MEASure", Cmd::Measure),
    ("FETCh", Cmd::Measure),
    ("READ", Cmd::Read),
    ("SYSTem:DMM:PACKet", Cmd::Packet),
    ("SYSTem:DMM:HOLD", Cmd::Hold),
    ("SYSTem:DMM:RELative", Cmd::Relative),
    ("SYSTem:DMM:STATistics", Cmd::Statistics),
    ("SYSTem:DMM:STATistics:RESet", Cmd::StatisticsReset),
    ("SOURce:FUNCtion", Cmd::Wave),
    ("SOURce:VOLTage", Cmd::Generator(Parameter::Amplitude)),
    ("SOURce:VOLTage:OFFSet", Cmd::Generator(Parameter::Offset)),
    ("SOURce:PULSe:DCYCle", Cmd::Generator(Parameter::Duty)),
    (
        "SOURce:FUNCtion:RAMP:SYMMetry",
        Cmd::Generator(Parameter::Symmetry),
    ),
    ("SOURce:TRAPezoid:RISE", Cmd::Generator(Parameter::Rise)),
    ("SOURce:TRAPezoid:HIGH", Cmd::Generator(Parameter::High)),
    ("SOURce:TRAPezoid:FALL", Cmd::Generator(Parameter::Fall)),
    ("OUTPut", Cmd::Output),
    ("OUTPut:STATe", Cmd::Output),
    ("SYSTem:AWG:PRESent", Cmd::Present),
    ("SYSTem:AWG:FORCe", Cmd::Force),
    ("SYSTem:GENerator:PRESent", Cmd::Present),
    ("SYSTem:GENerator:FORCe", Cmd::Force),
    ("SOURce:ARBitrary:DATA", Cmd::ArbData),
    ("SOURce:ARBitrary:POINts", Cmd::ArbPoints),
    ("SOURce:ARBitrary:SAVE", Cmd::ArbSave),
    ("SOURce:ARBitrary:LOAD", Cmd::ArbLoad),
    ("SOURce:ARBitrary:CLEar", Cmd::ArbClear),
    ("SOURce:ARBitrary:CATalog", Cmd::ArbCatalog),
];

/// The waves of the slots, `ARB1` to `ARB4`.
const SLOTS: [Wave; arbitrary::SLOTS] = [Wave::Stock1, Wave::Stock2, Wave::Stock3, Wave::Stock4];

/// The wave types of the generator as `SOUR:FUNC` names them.
const WAVES: [(&str, Wave); 9] = [
    ("SQUare", Wave::Square),
    ("RAMP", Wave::Ramp),
    ("SINusoid", Wave::Sine),
    ("TRAPezoid", Wave::Trapezoid),
    ("ARBitrary", Wave::Arbitrary),
    ("ARB1", Wave::Stock1),
    ("ARB2", Wave::Stock2),
    ("ARB3", Wave::Stock3),
    ("ARB4", Wave::Stock4),
];

/// A function of the multimeter as `FUNC?` names it: the header of its
/// `CONF` command, in the short form.
fn function_name(function: Function) -> &'static str {
    match function {
        Function::DcV => "VOLT:DC",
        Function::AcV => "VOLT:AC",
        Function::DcMv => "MVOL:DC",
        Function::Resistance => "RES",
        Function::Continuity => "CONT",
        Function::Diode => "DIOD",
        Function::Capacitance => "CAP",
        Function::DcA => "CURR:DC",
        Function::AcA => "CURR:AC",
        Function::DcMa => "MCUR:DC",
        Function::AcMa => "MCUR:AC",
    }
}

/// The number OpenOSC has for a function, in `SYST:DMM:RES?`. Its 9 is
/// AC mV and its 12 the temperature, which are not here.
fn function_number(function: Function) -> u8 {
    match function {
        Function::DcV => 0,
        Function::AcV => 1,
        Function::Resistance => 2,
        Function::Continuity => 3,
        Function::Diode => 4,
        Function::Capacitance => 5,
        Function::DcA => 6,
        Function::AcA => 7,
        Function::DcMv => 8,
        Function::DcMa => 10,
        Function::AcMa => 11,
    }
}

/// How a reading is, as OpenOSC numbers it in `SYST:DMM:RES?`.
const HEALTH_OK: u8 = 0;
const HEALTH_NO_DATA: u8 = 1;
const HEALTH_OVERLOAD: u8 = 6;
/// A frame came, but it shows no number.
const HEALTH_NO_READING: u8 = 14;

/// How long `READ?` waits for a new reading. The chip sends three a
/// second.
const READ_WAIT: Duration = Duration::from_secs(2);
/// What SCPI has for a reading that is more than the range holds.
const OVERLOAD: &str = "9.9e+37";

/// Units and their powers of ten. `M` is milli but for Hz, as in SCPI.
const TIME: [(&str, i32); 5] = [("S", 0), ("MS", -3), ("US", -6), ("NS", -9), ("PS", -12)];
const VOLTS: [(&str, i32); 3] = [("V", 0), ("MV", -3), ("UV", -6)];
const FREQUENCY: [(&str, i32); 3] = [("HZ", 0), ("KHZ", 3), ("MHZ", 6)];
const DECIBELS: [(&str, i32); 2] = [("DBV", 0), ("DB", 0)];
const PERCENT: [(&str, i32); 1] = [("%", 0)];

/// Whether `word` is the keyword `pattern`, in its short form (the
/// capitals) or the long one, in any case. With `#` at the end of the
/// pattern a number may follow the word; it is given back, 0 if there
/// is none.
fn keyword(pattern: &str, word: &str) -> Option<usize> {
    let (pattern, word, number) = match pattern.strip_suffix('#') {
        Some(pattern) => {
            let name = word.trim_end_matches(|c: char| c.is_ascii_digit());
            let number = match &word[name.len()..] {
                "" => 0,
                digits => digits.parse().ok()?,
            };
            (pattern, name, number)
        }
        None => (pattern, word, 0),
    };
    let short = pattern.trim_end_matches(|c: char| c.is_ascii_lowercase());
    (word.eq_ignore_ascii_case(short) || word.eq_ignore_ascii_case(pattern)).then_some(number)
}

/// The headers of the feature `fpga-readback`.
#[cfg(feature = "fpga-readback")]
const DIAGNOSTICS: [(&str, Cmd); 2] = [
    ("DIAGnostic:FPGA:ID", Cmd::FpgaIds),
    ("DIAGnostic:FPGA:CONFig", Cmd::FpgaConfig),
];
#[cfg(not(feature = "fpga-readback"))]
const DIAGNOSTICS: [(&str, Cmd); 0] = [];

/// The headers of the feature `fpga-diag`.
#[cfg(feature = "fpga-diag")]
const GATEWARE: [(&str, Cmd); 4] = [
    ("DIAGnostic:FPGA:LOAD", Cmd::FpgaLoad),
    ("DIAGnostic:FPGA:REFResh", Cmd::FpgaRefresh),
    ("DIAGnostic:FPGA:TEST", Cmd::FpgaTest),
    ("DIAGnostic:FPGA:LINK", Cmd::FpgaLink),
];
#[cfg(not(feature = "fpga-diag"))]
const GATEWARE: [(&str, Cmd); 0] = [];

/// The command of a header, without its `?`, and the number in it.
fn find(header: &str) -> Option<(Cmd, usize)> {
    let mut commands = COMMANDS.iter().chain(&DIAGNOSTICS).chain(&GATEWARE);
    commands.find_map(|&(pattern, cmd)| {
        let mut words = header.split(':');
        let mut number = 0;
        for node in pattern.split(':') {
            number += keyword(node, words.next()?)?;
        }
        words.next().is_none().then_some((cmd, number))
    })
}

/// A slot of `ARB1` to `ARB4`, 1 to 4 in `text`, as 0 to 3.
fn slot(text: &str) -> Result<usize, i16> {
    let slot = number(text, &[], 0)?;
    usize::try_from(slot - 1)
        .ok()
        .filter(|&slot| slot < arbitrary::SLOTS)
        .ok_or(OUT_OF_RANGE)
}

/// `a / b` to the nearest whole number; `b` is above 0.
fn div_round(a: i64, b: i64) -> i64 {
    if a >= 0 {
        (a + b / 2) / b
    } else {
        -((-a + b / 2) / b)
    }
}

/// The time of the cursors A and B after the trigger, in ps.
fn cursor_times(settings: &fpga::Settings) -> [i64; 2] {
    let division = timebase::per_division(settings.timebase);
    ui::cursors()
        .x
        .map(|x| cursors::time_ps(x, settings.position, division))
}

/// The voltage of the cursors A and B in uV, of the channel the keys
/// act on.
fn cursor_voltages(settings: &fpga::Settings) -> [i64; 2] {
    let input = &settings.channels[ui::keys_channel()];
    ui::cursors()
        .y
        .map(|y| cursors::voltage_uv(y, input.position, input.division_mv()))
}

/// The frequencies along the spectrum for the cursors: while the scope
/// runs, those of the settings, which the next spectrum has, so that a
/// cursor can be put right after the time base; while stopped, those of
/// the spectrum that stays on the screen. The remote mode draws none.
fn cursor_axis(settings: &fpga::Settings) -> fft::Axis {
    if fpga::status().running || ui::remote() {
        settings.axis()
    } else {
        fpga::spectrum_axis(settings)
    }
}

/// The frequency of the cursors A and B in the spectrum, in mHz: that
/// of the left edge of their column.
fn cursor_frequencies(settings: &fpga::Settings) -> [i64; 2] {
    let axis = cursor_axis(settings);
    ui::cursors()
        .x
        .map(|x| axis.mhz((x - cursors::X_MIN) as u32) as i64)
}

/// The level of the cursors A and B in the spectrum, in hundredths of a
/// dBV.
fn cursor_levels(settings: &fpga::Settings) -> [i64; 2] {
    let (top, count) = settings.fft_grid();
    ui::cursors()
        .y
        .map(|y| i64::from(cursors::level_cdb(y, top, count)))
}

/// Which of `times` the argument `OFF` or a time in seconds is.
fn off_or_time(text: &str, times: &[(&str, Option<Duration>)]) -> Result<u8, i16> {
    let time = if keyword("OFF", text).is_some() {
        None
    } else {
        Some(number(text, &TIME, -3)?)
    };
    times
        .iter()
        .position(|&(_, t)| t.map(|t| t.as_millis() as i64) == time)
        .map(|n| n as u8)
        .ok_or(ILLEGAL_VALUE)
}

/// A decimal number, with an exponent or one of `units` or neither, as a
/// whole number of 10^`exponent`: "1e-3", "2.5 ms", "500mV".
fn number(text: &str, units: &[(&str, i32)], exponent: i32) -> Result<i64, i16> {
    let bytes = text.as_bytes();
    let mut at = 0;
    let negative = match bytes.first() {
        Some(b'-') => {
            at = 1;
            true
        }
        Some(b'+') => {
            at = 1;
            false
        }
        _ => false,
    };
    let mut mantissa: i64 = 0;
    let mut power = -exponent;
    let mut digits = 0;
    let mut fraction = false;
    while let Some(&b) = bytes.get(at) {
        match b {
            b'0'..=b'9' => {
                digits += 1;
                // What a 64 bit number holds; the rest only counts.
                if mantissa < 100_000_000_000_000_000 {
                    mantissa = mantissa * 10 + i64::from(b - b'0');
                    power -= i32::from(fraction);
                } else {
                    power += i32::from(!fraction);
                }
            }
            b'.' if !fraction => fraction = true,
            _ => break,
        }
        at += 1;
    }
    if digits == 0 {
        return Err(DATA_TYPE);
    }
    // An exponent, if digits follow the `e`: no unit begins with one.
    if let Some(b'e' | b'E') = bytes.get(at) {
        let rest = &text[at + 1..];
        let end = rest
            .char_indices()
            .find(|&(i, c)| !(c.is_ascii_digit() || i == 0 && (c == '-' || c == '+')))
            .map_or(rest.len(), |(i, _)| i);
        let given: i32 = rest[..end]
            .trim_start_matches('+')
            .parse()
            .map_err(|_| DATA_TYPE)?;
        power = power.saturating_add(given);
        at += 1 + end;
    }
    let unit = text[at..].trim();
    if !unit.is_empty() {
        let &(_, of_unit) = units
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(unit))
            .ok_or(INVALID_UNIT)?;
        power = power.saturating_add(of_unit);
    }
    let value = match power {
        0.. => 10i64
            .checked_pow(power as u32)
            .and_then(|p| mantissa.checked_mul(p))
            .ok_or(OUT_OF_RANGE)?,
        -18..0 => div_round(mantissa, 10i64.pow(power.unsigned_abs())),
        _ => 0,
    };
    Ok(if negative { -value } else { value })
}

/// A number of 10^exponent as SCPI writes it, with seven digits at the
/// most, rounded: "2.5e-03".
struct Sci(i64, i32);

impl fmt::Display for Sci {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        sci(f, self.0, self.1, 10_000_000)
    }
}

/// As `Sci`, with nine digits at the most, for a sample rate: every one
/// is 10^9 / k Sa/s with a whole k, and nine digits, the most that
/// 250 MSa/s has, make 500 MHz / 7 right to 1 Sa/s.
struct Sci9(i64, i32);

impl fmt::Display for Sci9 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        sci(f, self.0, self.1, 1_000_000_000)
    }
}

/// Writes `value` of 10^`exponent` for `Sci` and `Sci9`, rounded to the
/// digits of a number below `limit`, a power of ten.
fn sci(f: &mut fmt::Formatter<'_>, value: i64, exponent: i32, limit: u64) -> fmt::Result {
    let mut rest = value.unsigned_abs();
    if rest == 0 {
        return f.write_str("0.0e+00");
    }
    // The digits that are too many are rounded away: one is added if
    // the first of them is 5 or more. 9999999.6 gets a digit more by
    // it, which is a zero and is left out below.
    let mut exponent = exponent - 1;
    let mut gone = 0;
    while rest >= limit {
        gone = rest % 10;
        rest /= 10;
        exponent += 1;
    }
    rest += u64::from(gone >= 5);
    let mut digits = [0u8; 20];
    let mut count = 0;
    while rest != 0 {
        digits[count] = b'0' + (rest % 10) as u8;
        rest /= 10;
        count += 1;
    }
    // The first digit is the last of `digits`.
    exponent += count as i32;
    let mut last = 0;
    while last + 1 < count && digits[last] == b'0' {
        last += 1;
    }
    if value < 0 {
        f.write_char('-')?;
    }
    f.write_char(char::from(digits[count - 1]))?;
    f.write_char('.')?;
    if last + 1 == count {
        f.write_char('0')?;
    }
    for &d in digits[last..count - 1].iter().rev() {
        f.write_char(char::from(d))?;
    }
    let sign = if exponent < 0 { '-' } else { '+' };
    write!(f, "e{}{:02}", sign, exponent.unsigned_abs())
}

/// The limit that `ACQ:SRAT:MAX` sets for a rate in Sa/s: the fastest
/// one that is not above the rate asked for; the slowest one if all
/// are. The query's reply had seven digits, cut off, before it had
/// nine, which left it up to a millionth below the rate: that much is
/// allowed, so that such a reply ("1.428571e+08") sent back sets the
/// same limit. One more is allowed for `max_rate`, which is rounded and
/// may be above the rate by a part of 1 Sa/s: "142.857e6" with a
/// millionth is 500 MHz / 7 twice, and is below 142 857 143.
fn rate_limit(asked: i64) -> RateLimit {
    let allowed = asked.saturating_add(asked / 1_000_000).saturating_add(1);
    RateLimit::ALL
        .into_iter()
        .find(|l| l.max_rate() <= allowed)
        .unwrap_or(RateLimit::Grade40)
}

/// The index of the step nearest to `value`, of `count` steps that grow:
/// the nearest as a ratio, so that 3 is nearer to 2 than to 5.
fn nearest(value: u64, count: usize, step: impl Fn(usize) -> u64) -> usize {
    match (0..count).find(|&i| step(i) >= value) {
        None => count - 1,
        Some(0) => 0,
        Some(i) => {
            let square = u128::from(value) * u128::from(value);
            if square < u128::from(step(i - 1)) * u128::from(step(i)) {
                i - 1
            } else {
                i
            }
        }
    }
}

/// The header of the BMP file that `DISP:DATA?` gives: the screen with
/// 16 bits a pixel, 5 of red, 6 of green and 5 of blue as the panel has
/// them, the bottom row first.
fn bmp_header() -> [u8; 66] {
    let (width, height) = (u32::from(lcd::WIDTH), u32::from(lcd::HEIGHT));
    let pixels = 2 * width * height;
    let mut header = [0; 66];
    let mut put = |at: usize, value: u32, bytes: usize| {
        header[at..at + bytes].copy_from_slice(&value.to_le_bytes()[..bytes]);
    };
    put(0, 0x4d42, 2); // "BM"
    put(2, 66 + pixels, 4); // the size of the file
    put(10, 66, 4); // where the pixels begin
    put(14, 40, 4); // the size of what follows, to the masks
    put(18, width, 4);
    put(22, height, 4);
    put(26, 1, 2); // planes
    put(28, 16, 2); // bits a pixel
    put(30, 3, 4); // the masks below say where the colours are
    put(34, pixels, 4);
    put(38, 2835, 4); // 72 pixels an inch, both ways
    put(42, 2835, 4);
    put(54, 0xf800, 4);
    put(58, 0x07e0, 4);
    put(62, 0x001f, 4);
    header
}

/// The preamble of what `points` gives of a channel in a capture taken
/// with `settings`, whose point `trigger` is the trigger, 0 without one:
/// `COMMANDS.md` of OpenOSC wants an x origin of 0 then, and the channels
/// are not told apart in time. The fields are
/// those of a Rigol DS1000Z: format (always 0), type, points, count,
/// then the time between two points, the time of the first from the
/// trigger and the reference of the time, then the volts of a count and
/// the offset and the reference of the counts. The voltage of a byte is
/// (byte - offset - reference) * volts of a count. The type is that of
/// OpenOSC, `Mode::kind`, and not of Rigol, where 2 is what is 0 here.
fn preamble(
    out: &mut impl Write,
    settings: &fpga::Settings,
    trigger: i32,
    points: &Reduction,
    channel: usize,
) {
    let period = settings.sample_period() as i64;
    // A trigger is never at the first point where the channels are told
    // apart: 1536 points are before it there.
    let later = if trigger == 0 {
        0
    } else {
        settings.later_ps(channel)
    };
    let first = (points.range.start as i64 - i64::from(trigger)) * period + later;
    let input = settings.channels[channel];
    // 25 counts to a division: 40 uV for every mV/div.
    let count = i64::from(input.division_mv()) * 40;
    let _ = write!(
        out,
        "0,{},{},1,{},{},0,{},{},{}",
        points.mode.kind(),
        points.count(),
        Sci(period * points.stride as i64, -12),
        Sci(first, -12),
        Sci(count, -6),
        input.position,
        fpga::MIDDLE
    );
}

/// What was measured of a channel, and what a count and a sample of it
/// are.
struct Measurement {
    of: measure::Measured,
    /// The count that is 0 V.
    zero: i32,
    division_mv: i32,
    sample_ps: u64,
}

/// A number of a measurement, or `NAN` if there is none.
struct OrNan(Option<Sci>);

impl fmt::Display for OrNan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Some(number) => number.fmt(f),
            None => f.write_str("NAN"),
        }
    }
}

impl Measurement {
    /// A difference of tenths of a count in V: 25 counts to a
    /// division, so a tenth is 4 uV for every mV/div.
    fn volts(&self, tenths: i32) -> OrNan {
        OrNan(Some(Sci(
            i64::from(tenths) * i64::from(self.division_mv) * 4,
            -6,
        )))
    }

    /// A level in tenths of a count, in V from 0 V.
    fn level(&self, tenths: i32) -> OrNan {
        self.volts(tenths - 10 * self.zero)
    }

    /// Hundredths of a sample in s.
    fn time(&self, samples: Option<u32>) -> OrNan {
        OrNan(samples.map(|s| Sci((u64::from(s) * self.sample_ps / 100) as i64, -12)))
    }

    /// In Hz, from the period in ps.
    fn frequency(&self) -> OrNan {
        let ps = self.of.period.map(|s| u64::from(s) * self.sample_ps / 100);
        OrNan(
            ps.filter(|&ps| ps > 0)
                .map(|ps| Sci((1_000_000_000_000_000_000 / ps) as i64, -6)),
        )
    }

    /// The duty cycle in percent.
    fn duty(&self) -> OrNan {
        OrNan(self.of.duty.map(|d| Sci(i64::from(d), -1)))
    }
}

fn on_off(arg: &str) -> Result<bool, i16> {
    match arg {
        "1" => Ok(true),
        "0" => Ok(false),
        _ if keyword("ON", arg).is_some() => Ok(true),
        _ if keyword("OFF", arg).is_some() => Ok(false),
        _ => Err(ILLEGAL_VALUE),
    }
}

/// A channel from the number in a header or in `CHAN<n>`; none is 1.
fn channel(number: usize) -> Result<usize, i16> {
    match number {
        0 | 1 => Ok(0),
        2 => Ok(1),
        _ => Err(SUFFIX_OUT_OF_RANGE),
    }
}

fn channel_arg(arg: &str) -> Result<usize, i16> {
    channel(keyword("CHANnel#", arg).ok_or(ILLEGAL_VALUE)?)
}

/// The letter and the digit of the model. Not D for a generator that
/// `SYST:AWG:FORC` made up.
fn model(serial: &str) -> (char, char) {
    fpga::model(fpga::generator().found, serial)
}

/// Has `fpga::task` do something, and waits for it.
async fn remote(remote: Remote) -> Result<(), i16> {
    fpga::ANSWER.reset();
    fpga::COMMANDS.send(fpga::Command::Remote(remote)).await;
    fpga::ANSWER.wait().await.map_err(|refused| match refused {
        Refused::Conflict => CONFLICT,
        Refused::NoData => NO_DATA,
        Refused::Failed => CALIBRATION_FAILED,
        Refused::NoSignal => NO_SIGNAL,
        Refused::Missing => HARDWARE_MISSING,
        Refused::Range => OUT_OF_RANGE,
    })
}

/// Has `dmm::task` do something, and waits for it: a function takes up
/// to 2 s to be set. A command of the keys before it is done first and
/// does not end the wait.
async fn meter(command: dmm::Command) {
    dmm::ANSWER.reset();
    let request = dmm::Request {
        command,
        remote: true,
    };
    dmm::COMMANDS.send(request).await;
    dmm::ANSWER.wait().await;
}

/// A reply before it is sent. What does not fit is dropped; none is as
/// long.
struct Out<const N: usize = 128> {
    bytes: [u8; N],
    len: usize,
}

impl<const N: usize> Out<N> {
    const fn new() -> Self {
        Self {
            bytes: [0; N],
            len: 0,
        }
    }

    async fn flush(&mut self) {
        if self.len != 0 {
            port::reply(&self.bytes[..self.len]).await;
            self.len = 0;
        }
    }
}

impl<const N: usize> Write for Out<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let n = s.len().min(self.bytes.len() - self.len);
        self.bytes[self.len..self.len + n].copy_from_slice(&s.as_bytes()[..n]);
        self.len += n;
        Ok(())
    }
}

/// Sends what `points` gives of `samples`.
async fn send(samples: &[u8], points: &Reduction) {
    if points.is_none() {
        port::reply_block(&samples[points.range.clone()]).await;
        return;
    }
    let mut chunk = [0; CHUNK];
    let mut from = 0;
    loop {
        let n = points.fill(samples, from, &mut chunk);
        if n == 0 || !port::reply_block(&chunk[..n]).await {
            return;
        }
        from += n / points.mode.bytes();
    }
}

/// The first channel of a frame while the second is read, see
/// `Scpi::frame`.
static FIRST: AsyncMutex<CriticalSectionRawMutex, [u8; fpga::DEPTH]> =
    AsyncMutex::new([0; fpga::DEPTH]);
const _: () = assert!(fpga::DEPTH >= Factory::SIZE);

/// All channels of one capture, read and not sent yet.
struct Frame {
    /// The samples of the first channel when both are on.
    first: Option<MutexGuard<'static, CriticalSectionRawMutex, [u8; fpga::DEPTH]>>,
    /// The samples of the last channel, the only one if one is on.
    last: WaveformGuard,
    points: Reduction,
    channels: [bool; 2],
    settings: fpga::Settings,
    trigger: i32,
    part: Part,
}

/// Why `Scpi::frame` read no frame.
enum Unread {
    /// This capture went while its channels were read.
    Lost(Part),
    Error(i16),
}

impl From<i16> for Unread {
    fn from(code: i16) -> Self {
        Self::Error(code)
    }
}

/// A capture as far as it was taken: its number and how many points it
/// has, `fpga::Status::sequence` and `points`. The parts of a capture
/// that is still taken have one number and more points each time.
type Part = (u32, u16);

type WaveformGuard = MutexGuard<'static, CriticalSectionRawMutex, fpga::Waveform>;

struct Scpi {
    /// The oldest first.
    errors: [i16; ERRORS],
    count: usize,
    esr: u8,
    /// What `*ESE` set. It is only kept: `*STB?` does not depend on it.
    ese: u8,
    /// A reply was written for the line that is executed.
    replied: bool,
    /// The host sent more after the line that is executed, read from
    /// `port::RECEIVED` with it and not executed yet.
    unread: bool,
    out: Out,
    /// What `WAV:PRE?` and `WAV:DATA?` give: the channel, and the first
    /// and the last point, counted from 1.
    wave_source: usize,
    wave_start: usize,
    wave_stop: usize,
    /// How many points these are made into at the most, 0 for all of
    /// them as they are, and how.
    wave_points: usize,
    wave_points_mode: Mode,
    /// The capture `WAV:FRAM?` sent last.
    frame_sent: Option<Part>,
    /// The capture there was at `WAV:SNAP`, until a query waited for
    /// another.
    snapped: Option<Part>,
    /// What a spectrum has to be after for a `WAV:SPEC?` that follows
    /// that `WAV:SNAP`: the capture there was, or without one the
    /// spectrum there was.
    snapped_spectrum: Part,
    /// How the block of the line that is executed went, if it has one:
    /// it is read before the line is, see `task`.
    block: Option<(Kind, Result<usize, arbitrary::Refused>)>,
}

impl Scpi {
    fn new() -> Self {
        Self {
            errors: [0; ERRORS],
            count: 0,
            esr: 0,
            ese: 0,
            replied: false,
            unread: false,
            out: Out::new(),
            frame_sent: None,
            wave_source: 0,
            wave_start: 1,
            wave_stop: fpga::DEPTH,
            wave_points: 0,
            wave_points_mode: Mode::Stride,
            snapped: None,
            snapped_spectrum: (0, 0),
            block: None,
        }
    }

    /// Forgets what a program that opens the port may not know of: one
    /// that does not know `WAV:POIN`, `WAV:STAR` and `WAV:STOP` wants
    /// every point, and `WAV:FRAM?` has no error to tell it that the
    /// window of the program before is after the capture.
    fn begin_session(&mut self) {
        // The errors and events of the program before, those of a wait
        // that this one cut short too, are not for it.
        self.count = 0;
        self.esr = 0;
        self.reset_window();
    }

    /// Every point of a capture for `WAV:PRE?` and `WAV:DATA?`, and no
    /// `WAV:SNAP`.
    fn reset_window(&mut self) {
        self.wave_start = 1;
        self.wave_stop = fpga::DEPTH;
        self.wave_points = 0;
        self.wave_points_mode = Mode::Stride;
        self.snapped = None;
    }

    fn error(&mut self, code: i16) {
        self.esr |= match code {
            -199..=-100 => ESR_COMMAND_ERROR,
            -299..=-200 => ESR_EXECUTION_ERROR,
            _ => ESR_DEVICE_ERROR,
        };
        if self.count < ERRORS {
            self.errors[self.count] = code;
            self.count += 1;
        } else {
            self.errors[ERRORS - 1] = QUEUE_OVERFLOW;
        }
    }

    /// The time of a setting that can be off: `OFF`, or seconds.
    fn answer_time(&mut self, time: Option<Duration>) {
        let _ = match time {
            None => write!(self.answer(), "OFF"),
            Some(time) => write!(self.answer(), "{}", time.as_secs()),
        };
    }

    /// Where a reply is written: after a `;` if it is not the first of
    /// its line. Not inlined: with `Out::write_char` in it, it is 600
    /// bytes in each place.
    #[inline(never)]
    fn answer(&mut self) -> &mut Out {
        if self.replied {
            let _ = self.out.write_char(';');
        }
        self.replied = true;
        &mut self.out
    }

    /// Waits for a single sweep to be over: true when it is. False if
    /// the host opened the port anew, or, with `heard`, sent something
    /// meanwhile, a `STOP` for one: the way out if no trigger comes.
    /// That is for `*OPC?`, whose reply the host waits for; what
    /// follows `*OPC` and `*WAI` is what they are to hold back. What was
    /// sent counts whether it is still in `port::RECEIVED` or was read
    /// with the line of `*OPC?` (`unread`): which of the two depends
    /// only on how the bytes came in packets.
    async fn wait(&self, heard: bool) -> bool {
        let session = port::session();
        loop {
            let status = fpga::status();
            let single = status.settings.trigger.sweep == Sweep::Single;
            if !(status.running && single) {
                return true;
            }
            let sent = self.unread || !port::RECEIVED.is_empty();
            if port::session() != session || heard && sent {
                return false;
            }
            time::after(WAIT_PERIOD).await;
        }
    }

    /// A channel of the capture that is held now, which has a point at
    /// the least: with the corrections, or `raw`, as the FPGA gave it.
    async fn waveform(&self, channel: usize, raw: bool) -> Result<WaveformGuard, i16> {
        remote(Remote::Waveform { channel, raw }).await?;
        let waveform = fpga::WAVEFORM.lock().await;
        if waveform.points == 0 {
            return Err(NO_DATA);
        }
        Ok(waveform)
    }

    /// Those of `points` points that `WAV:STAR` and `WAV:STOP` choose.
    fn window(&self, points: usize) -> Result<core::ops::Range<usize>, i16> {
        let range = self.wave_start - 1..self.wave_stop.min(points);
        if range.is_empty() {
            return Err(NO_DATA);
        }
        Ok(range)
    }

    /// What `WAV:DATA?` and `WAV:FRAM?` send of `points` points.
    fn reduction(&self, points: usize) -> Result<Reduction, i16> {
        let range = self.window(points)?;
        Ok(Reduction::new(
            range,
            self.wave_points,
            self.wave_points_mode,
        ))
    }

    /// After a `WAV:SNAP`: waits for the capture that it wants.
    async fn snapped(&mut self) -> Result<(), i16> {
        if self.snapped.is_some() {
            self.fresh(self.snapped, None).await?;
            self.snapped = None;
        }
        Ok(())
    }

    /// Waits for a capture other than `than`, or for more points of it,
    /// for `patience`, or without one as long as a capture takes and
    /// `FRESH_PATIENCE` more. A scope that is stopped has no other: the
    /// one it holds will do.
    async fn fresh(&self, than: Option<Part>, patience: Option<Duration>) -> Result<(), i16> {
        let session = port::session();
        let began = time::now();
        loop {
            let status = fpga::status();
            if status.held && Some((status.sequence, status.points)) != than {
                return Ok(());
            }
            if !status.running {
                return if status.held { Ok(()) } else { Err(NO_DATA) };
            }
            let patience =
                patience.unwrap_or_else(|| FRESH_PATIENCE + status.settings.capture_time());
            if began.elapsed() >= patience || port::session() != session {
                return Err(NO_DATA);
            }
            time::after(FRESH_PERIOD).await;
        }
    }

    /// After a `WAV:SNAP` when there was the capture `snap`, or without
    /// a capture the spectrum of `snap`: waits for a spectrum of a
    /// capture after it, or of a later part of it, as `fresh` waits for
    /// the capture. Not every capture that is read
    /// makes a spectrum: in the remote mode the scope reads them all and
    /// makes a spectrum at most every 33 ms. Without the spectrum on, or
    /// with the scope stopped, there is nothing to wait for:
    /// `Remote::Spectrum` answers.
    async fn fresh_spectrum(snap: Option<Part>) -> Result<(), i16> {
        let Some((snap, points)) = snap else {
            return Ok(());
        };
        let session = port::session();
        let began = time::now();
        loop {
            let status = fpga::status();
            // After `snap`, which the numbers pass on wrapping.
            let (of, part) = status.spectrum;
            if of.wrapping_sub(snap) as i32 > 0
                || of == snap && part > points
                || !status.running
                || !status.settings.fft()
            {
                return Ok(());
            }
            let patience = FRESH_PATIENCE + status.settings.capture_time();
            if began.elapsed() >= patience || port::session() != session {
                return Err(NO_DATA);
            }
            time::after(FRESH_PERIOD).await;
        }
    }

    /// Waits for a capture that was not sent yet and sends it, see
    /// `frame`. A capture that went while its channels were read is not
    /// sent: another is waited for, `FRAME_TRIES` times at the most.
    async fn next_frame(&mut self, envelope: Option<usize>) -> Result<(), i16> {
        let mut than = self.snapped.or(self.frame_sent);
        // A part that only has more points after `WAV:STOP` is sent too:
        // its first line tells a program how far the capture is.
        let began = time::now();
        for _ in 0..FRAME_TRIES {
            // A frame has `FRAME_PATIENCE` for all its tries.
            let patience = match envelope {
                Some(_) => None,
                None => Some(
                    FRAME_PATIENCE
                        .checked_sub(began.elapsed())
                        .unwrap_or(Duration::from_ticks(0)),
                ),
            };
            self.fresh(than, patience).await?;
            self.snapped = None;
            remote(Remote::Lease(true)).await?;
            let read = match self.frame(envelope).await {
                // The lease lasts while the block is sent, though the
                // channels are in RAM: in the remote mode the task would
                // read the next capture meanwhile, which takes the time
                // of the processor from the USB, and fewer frames come.
                Ok(frame) => Ok(self.send_frame(&frame).await),
                Err(unread) => Err(unread),
            };
            let _ = remote(Remote::Lease(false)).await;
            match read {
                Ok(part) => {
                    self.frame_sent = Some(part);
                    return Ok(());
                }
                Err(Unread::Lost(part)) => than = Some(part),
                Err(Unread::Error(code)) => return Err(code),
            }
        }
        Err(NO_DATA)
    }

    /// Reads all channels that are on of the capture that is held, which
    /// `Remote::Lease` keeps meanwhile: the first into `FIRST`, the last
    /// stays in `fpga::WAVEFORM`. Of `WAV:DATA?`, or of the whole capture
    /// the least and the greatest of `envelope` buckets at the most.
    async fn frame(&self, envelope: Option<usize>) -> Result<Frame, Unread> {
        let points = |waveform: &WaveformGuard| match envelope {
            Some(buckets) => Ok(Reduction::new(0..waveform.points, buckets, Mode::Peak)),
            None => self.reduction(waveform.points),
        };
        // The first channel may be off.
        let (channel, waveform) = match self.waveform(0, false).await {
            Ok(waveform) => (0, waveform),
            Err(_) => (1, self.waveform(1, false).await?),
        };
        let reduction = points(&waveform)?;
        let channels = waveform.settings().channels.map(|c| c.on);
        let (settings, trigger, sequence) =
            (*waveform.settings(), waveform.trigger, waveform.sequence);
        let part = (sequence, waveform.points as u16);
        if !channels[channel] {
            return Err(Unread::Error(NO_DATA));
        }
        let mut first = None;
        let mut last = waveform;
        if channels == [true; 2] {
            // CH1 had no capture though it is on.
            if channel == 1 {
                return Err(Unread::Lost(part));
            }
            let mut copy = FIRST.lock().await;
            let n = last.points;
            copy[..n].copy_from_slice(&last.samples[..n]);
            first = Some(copy);
            // So that `Remote::Waveform` can fill it again.
            drop(last);
            last = match self.waveform(1, false).await {
                Ok(waveform) => waveform,
                Err(_) => return Err(Unread::Lost(part)),
            };
            // A key changed a setting, or `fpga::LEASE` ended and another
            // capture was read, or another part of this one, which has
            // its number.
            if (last.sequence, last.points as u16) != part
                || points(&last).as_ref() != Ok(&reduction)
            {
                return Err(Unread::Lost(part));
            }
        }
        Ok(Frame {
            first,
            last,
            points: reduction,
            channels,
            settings,
            trigger,
            part,
        })
    }

    /// Sends what `frame` read, as OpenOSC does: a block with a line of
    /// the number of the capture and the number of channels, a line for
    /// each channel with its name and its preamble, and then the points
    /// of each. After the number of channels the line has what OpenOSC
    /// Panel places `WAV:STAR` and `WAV:STOP` by: the samples that the
    /// capture has so far, the time between two of them and the samples
    /// of a complete one. Which capture it was, and how much of it.
    async fn send_frame(&mut self, frame: &Frame) -> Part {
        self.send_frame_head(frame).await;
        if let Some(first) = &frame.first {
            send(&first[..], &frame.points).await;
        }
        send(&frame.last.samples, &frame.points).await;
        frame.part
    }

    /// The lines of `send_frame` before the points. Apart from it, so
    /// that the RAM of the task has no room for `head` besides that for
    /// the chunks of the points, which are sent after it.
    async fn send_frame_head(&mut self, frame: &Frame) {
        let mut head: Out<160> = Out::new();
        let count = frame.channels.iter().filter(|&&on| on).count();
        let _ = writeln!(
            head,
            "{},{},{},{},{}",
            frame.part.0,
            count,
            frame.part.1,
            Sci(frame.settings.sample_period() as i64, -12),
            fpga::DEPTH
        );
        for channel in (0..2).filter(|&ch| frame.channels[ch]) {
            let _ = write!(head, "CHAN{},", channel + 1);
            preamble(
                &mut head,
                &frame.settings,
                frame.trigger,
                &frame.points,
                channel,
            );
            let _ = head.write_char('\n');
        }
        let length = head.len + count * frame.points.bytes();
        let _ = write!(self.answer(), "#9{:09}", length);
        self.out.flush().await;
        head.flush().await;
    }

    /// Sends the spectrum that `Remote::Spectrum` put into `spectrum`, as
    /// OpenOSC does: a block with a line of the revision of the format,
    /// the channel, the number of bins, the frequency of a bin, that of
    /// the peak or `NAN`, volts to a count, the window and the number of
    /// spectra averaged (`MAX` for max hold), then the amplitude of each
    /// bin in counts from 0 Hz on, as float32.
    async fn send_spectrum(&mut self, spectrum: &fpga::Waveform) {
        let settings = spectrum.settings();
        let channel = usize::from(!settings.channels[0].on);
        let input = settings.channels[channel];
        // A frequency of `milli` thousandths of a bin, in nHz: the
        // sample rate is 10^12 / the period in ps.
        let per_bin = u128::from(settings.sample_period()) * fft::POINTS as u128;
        let nano_hz = |milli: u32| (u128::from(milli) * 10u128.pow(18) / per_bin.max(1)) as i64;
        let mut head: Out<96> = Out::new();
        let _ = write!(
            head,
            "1,CHAN{},{},{},",
            channel + 1,
            fft::BINS,
            Sci(nano_hz(1000), -9)
        );
        match fft::peak_of(|k| spectrum.level(k), fft::BINS, settings.fft_window) {
            Some((milli, _)) => write!(head, "{},", Sci(nano_hz(milli), -9)),
            None => head.write_str("NAN,"),
        }
        .ok();
        // A count is a 25th of a division.
        let _ = write!(
            head,
            "{},{},",
            Sci(i64::from(input.division_mv()) * 40, -6),
            ["RECT", "HANN", "FLAT"][usize::from(settings.fft_window.index())]
        );
        let _ = match spectrum.spectra {
            fft::MAX_HOLD => writeln!(head, "MAX"),
            n => writeln!(head, "{}", n),
        };
        let length = head.len + 4 * fft::BINS;
        let _ = write!(self.answer(), "#9{:09}", length);
        self.out.flush().await;
        head.flush().await;
        // Made a chunk at a time, while the one before is sent.
        let mut chunk = [0u8; CHUNK];
        let per_chunk = CHUNK / 4;
        for first in (0..fft::BINS).step_by(per_chunk) {
            for (k, bytes) in (first..fft::BINS).zip(chunk.as_chunks_mut::<4>().0) {
                let bits = fft::amplitude_f32_bits(spectrum.level(k));
                *bytes = bits.to_le_bytes();
            }
            let n = 4 * per_chunk.min(fft::BINS - first);
            if !port::reply_block(&chunk[..n]).await {
                return;
            }
        }
    }

    /// A copy of the calibration of the factory as a block.
    async fn send_factory(&mut self, bytes: &[u8; Factory::SIZE]) {
        let _ = write!(self.answer(), "#3{}", bytes.len());
        self.out.flush().await;
        port::reply_block(bytes).await;
    }

    /// A table of an arbitrary wave as a block of codes of 16 bits, the
    /// low byte first: `points` of them, which `code` gives; `#10` for
    /// none.
    async fn send_table(&mut self, points: usize, code: impl Fn(usize) -> u16) {
        let length = 2 * points;
        let digits = if length == 0 { 1 } else { length.ilog10() + 1 };
        let _ = write!(self.answer(), "#{}{}", digits, length);
        self.out.flush().await;
        let mut chunk = [0u8; CHUNK];
        let per_chunk = CHUNK / 2;
        for first in (0..points).step_by(per_chunk) {
            let codes = (first..points).zip(chunk.as_chunks_mut::<2>().0);
            for (n, bytes) in codes {
                *bytes = code(n).to_le_bytes();
            }
            let n = 2 * per_chunk.min(points - first);
            if !port::reply_block(&chunk[..n]).await {
                return;
            }
        }
    }

    /// Measures the points of a channel of the capture that is held:
    /// all of them, or those that `WAV:STAR` and `WAV:STOP` choose.
    async fn measure(&self, channel: usize, record: bool) -> Result<Measurement, i16> {
        let waveform = self.waveform(channel, false).await?;
        let range = if record {
            0..waveform.points
        } else {
            self.window(waveform.points)?
        };
        let input = waveform.settings().channels[channel];
        let zero = fpga::MIDDLE + i32::from(input.position);
        Ok(Measurement {
            of: measure::measure(|i| waveform.samples[i], range, zero),
            zero,
            division_mv: input.division_mv(),
            sample_ps: waveform.settings().sample_period(),
        })
    }

    /// A measurement as OpenOSC has it: frequency, peak to peak, RMS,
    /// period, mean, minimum, maximum, RMS without the mean, duty cycle,
    /// rising edges, a field kept free, the counter, amplitude, top and
    /// base, which are not measured here, whether a sample is at the end
    /// of the range, and where the frequency is from.
    async fn send_measurement(&mut self, m: &Measurement) {
        let _ = write!(
            self.answer(),
            "{},{},{},{},",
            m.frequency(),
            m.volts(i32::from(m.of.max) * 10 - i32::from(m.of.min) * 10),
            m.volts(m.of.rms as i32),
            m.time(m.of.period),
        );
        self.out.flush().await;
        let _ = write!(
            self.out,
            "{},{},{},{},",
            m.level(m.of.mean),
            m.level(i32::from(m.of.min) * 10),
            m.level(i32::from(m.of.max) * 10),
            m.volts(m.of.ac_rms as i32),
        );
        self.out.flush().await;
        let _ = write!(
            self.out,
            "{},{},NAN,NAN,NAN,NAN,NAN,{},{}",
            m.duty(),
            m.of.edges,
            u8::from(m.of.clipped),
            if m.of.period.is_some() {
                "EDGE"
            } else {
                "NONE"
            }
        );
    }

    /// The screen as a BMP file in a block as that of `WAV:DATA?`: the
    /// header from here, and `ui` reads the panel and sends the rows.
    async fn send_screen(&mut self) {
        let header = bmp_header();
        let pixels = 2 * usize::from(lcd::WIDTH) * usize::from(lcd::HEIGHT);
        let _ = write!(self.answer(), "#9{:09}", header.len() + pixels);
        self.out.flush().await;
        port::reply(&header).await;
        ui::SCREEN_SENT.reset();
        ui::EVENTS.send(ui::Event::Screen).await;
        ui::SCREEN_SENT.wait().await;
    }

    /// Executes one command. What is kept over more than one wait here
    /// has a place of its own in the RAM of the task for good, whichever
    /// command is executed: a command with a large one has a function
    /// of its own.
    async fn execute(&mut self, cmd: Cmd, n: usize, query: bool, arg: &str) -> Result<(), i16> {
        // A value for every command that sets something.
        let value = || {
            if arg.is_empty() {
                Err(MISSING_PARAMETER)
            } else {
                Ok(arg)
            }
        };
        let status = fpga::status();
        let settings = status.settings;
        match (cmd, query) {
            (Cmd::Idn, true) => {
                let serial = status.serial;
                let serial = serial.as_ref().map_or("0", |s| s.as_str());
                let (letter, digit) = model(serial);
                let _ = write!(
                    self.answer(),
                    "hantek2xx2-fw,2{}{}2,{},{}",
                    letter,
                    digit,
                    serial,
                    crate::VERSION
                );
            }
            // The fields and their words are those of OpenOSC Panel's
            // `COMMANDS.md`, as of 2026-12-21. `FW`, `GEN`, `CODES`,
            // `BWL`, `TRIGREC` and `WAVE`, `ENV`, `FRAM`, `SPEC` in `DATA`
            // are for other programs: `PIN` is what zoyi_gui knows for a
            // square wave of which only the frequency and the duty cycle
            // can be set, OpenOSC itself has `DAC` and `SERIAL`. No
            // `HPOS`: there `TRIG:POS` is where the trigger is in the
            // record, here where it is on the screen. No `TRI`, which
            // is a ramp of 50 % here. The levels of the generator are
            // in mV of the peak: 2 mV peak-to-peak.
            (Cmd::Capabilities, true) => {
                // Not the `status` from above: borrowed here, all of its
                // 272 bytes would be kept over the waits below, in the
                // RAM of the task for good.
                let (letter, digit) = {
                    let serial = fpga::status().serial;
                    model(serial.as_ref().map_or("0", |s| s.as_str()))
                };
                let generator = fpga::generator().present;
                let _ = write!(
                    self.answer(),
                    "MODEL=2{}{}2,FW={},CHAN=2,GEN={},DATA=WIN;SHOT;MEAS;WAVE;ENV;FRAM;SPEC",
                    letter,
                    digit,
                    crate::VERSION,
                    if generator { "AWG" } else { "PIN" }
                );
                self.out.flush().await;
                for more in [
                    ",CODES=25,TIMEBASE=5e-9..500",
                    ",VDIV=0.01;0.02;0.05;0.1;0.2;0.5;1;2;5;10,PROBE=1;10;100;1000",
                    ",COUP=DC;AC;GND,BWL=20M,SLOPE=POS;NEG;RFAL",
                    ",ROLL=0.1,REM=1,TRIGREC=FIXED,TRIG=FORCE,SCOPE=AUTO;HOFF",
                    ",DMMF=VDC;VAC;RES;CONT;DIOD;CAP;ADC;AAC;MVDC;MADC;MAAC",
                    ",DMMX=HOLD;REL,MODE=1,GATE=1",
                    if generator {
                        ",GENF=SIN:1..2.5e7;SQU:1..1e7;RAMP:1..1e6,DUTY=0..100:1\
                         ,GENLEV=0..5:0.002,GENOFF=-2.5..2.5:0.001"
                    } else {
                        ",GENF=SQU:1..1e7,DUTY=0..100:1"
                    },
                ] {
                    let _ = self.out.write_str(more);
                    self.out.flush().await;
                }
            }
            (Cmd::Rst, false) => {
                // The errors and the event register stay, for `*CLS`: a
                // program may ask for them after it.
                self.wave_source = 0;
                self.reset_window();
                ui::set_remote(false).await;
                meter(dmm::Command::On(false)).await;
                meter(dmm::Command::Function(Function::DcV)).await;
                remote(Remote::Generator(GeneratorSet::Mode(false))).await?;
                remote(Remote::Generator(GeneratorSet::Reset)).await?;
                remote(Remote::Reset).await?;
                ui::request_cursors(cursors::Cursors::START).await;
            }
            (Cmd::Cls, false) => {
                self.count = 0;
                self.esr = 0;
            }
            (Cmd::Esr, true) => {
                let esr = core::mem::take(&mut self.esr);
                let _ = write!(self.answer(), "{}", esr);
            }
            // A program finds its way back to the replies after a timeout
            // with it: it sets a number and reads until it comes back.
            (Cmd::Ese, false) => {
                let ese = number(value()?, &[], 0)?;
                self.ese = u8::try_from(ese).map_err(|_| OUT_OF_RANGE)?;
            }
            (Cmd::Ese, true) => {
                let ese = self.ese;
                let _ = write!(self.answer(), "{}", ese);
            }
            (Cmd::Stb, true) => {
                let errors = if self.count != 0 { STB_ERRORS } else { 0 };
                let events = if self.esr != 0 { STB_EVENTS } else { 0 };
                let _ = write!(self.answer(), "{}", errors | events);
            }
            (Cmd::Opc, false) => {
                if self.wait(false).await {
                    self.esr |= ESR_OPERATION_COMPLETE;
                }
            }
            (Cmd::Opc, true) => {
                let done = self.wait(true).await;
                let _ = self.answer().write_char(if done { '1' } else { '0' });
            }
            (Cmd::Wai, false) => {
                self.wait(false).await;
            }
            (Cmd::Error, true) => {
                let code = if self.count == 0 {
                    0
                } else {
                    let code = self.errors[0];
                    self.errors.copy_within(1.., 0);
                    self.count -= 1;
                    code
                };
                let _ = write!(self.answer(), "{},\"{}\"", code, message(code));
            }
            (Cmd::Log, false) => port::set_logging(on_off(value()?)?),
            (Cmd::Log, true) => {
                let _ = write!(self.answer(), "{}", u8::from(port::logging()));
            }
            (Cmd::Run, false) => remote(Remote::Run(true)).await?,
            (Cmd::Stop, false) => remote(Remote::Run(false)).await?,
            (Cmd::Single, false) => remote(Remote::Single).await?,
            (Cmd::TriggerState, true) => {
                let _ = self.answer().write_str(match status.state {
                    State::Stopped => "STOP",
                    State::Waiting => "WAIT",
                    State::Auto => "AUTO",
                    State::Triggered => "TD",
                    State::Roll => "RUN",
                    State::Calibrating | State::Searching => "WAIT",
                });
            }
            (Cmd::Display, false) => {
                let on = on_off(value()?)?;
                let channel = channel(n)?;
                remote(Remote::Display { channel, on }).await?;
            }
            (Cmd::Display, true) => {
                let on = settings.channels[channel(n)?].on;
                let _ = write!(self.answer(), "{}", u8::from(on));
            }
            (Cmd::Coupling, false) => {
                let arg = value()?;
                let coupling = [Coupling::Dc, Coupling::Ac, Coupling::Gnd]
                    .into_iter()
                    .find(|c| arg.eq_ignore_ascii_case(c.name()))
                    .ok_or(ILLEGAL_VALUE)?;
                let channel = channel(n)?;
                remote(Remote::Coupling { channel, coupling }).await?;
            }
            // As a Rigol DS1000Z has it, `20M` and `OFF`, and `ON` too.
            (Cmd::Limit, false) => {
                let arg = value()?;
                let on = if arg.eq_ignore_ascii_case("20M") {
                    true
                } else {
                    on_off(arg)?
                };
                remote(Remote::Limit {
                    channel: channel(n)?,
                    on,
                })
                .await?;
            }
            (Cmd::Limit, true) => {
                let on = settings.channels[channel(n)?].limit;
                let _ = self.answer().write_str(if on { "20M" } else { "OFF" });
            }
            (Cmd::TriggerForce, false) => remote(Remote::Force).await?,
            // The digits with their sign, how many of them are after
            // the decimal point, the power of ten of the prefix, the
            // unit and what else the screen shows, with spaces between.
            (Cmd::Reading, true) => {
                let meter = dmm::status();
                let reading = meter.reading.ok_or(NO_DATA)?;
                let out = self.answer();
                let _ = match reading.digits {
                    Some(digits) => {
                        write!(out, "{}{}", if reading.negative { "-" } else { "" }, digits)
                    }
                    None => out.write_str("OL"),
                };
                let _ = write!(
                    out,
                    ",{},{},{},",
                    reading.decimals,
                    reading.prefix,
                    reading.unit.name()
                );
                let flags = [
                    (reading.dc, "DC"),
                    (reading.ac, "AC"),
                    (reading.auto, "AUTO"),
                    (meter.hold, "HOLD"),
                    (meter.relative, "REL"),
                    (reading.diode, "DIOD"),
                    (reading.continuity, "CONT"),
                    (reading.low_battery, "BAT"),
                ];
                let mut first = true;
                for (_, name) in flags.iter().filter(|(on, _)| *on) {
                    let _ = write!(out, "{}{}", if first { "" } else { " " }, name);
                    first = false;
                }
            }
            // As OpenOSC has it: the function, the reading, how it is, a
            // second reading and its quantity, the range, which are not
            // known here, auto range, hold, relative mode, the number
            // of the reading and its time in us. Not an error without a
            // reading: the function is told then too.
            (Cmd::Result, true) => {
                let meter = dmm::status();
                let value = meter.reading.and_then(|r| r.value());
                let health = match (meter.frame, meter.reading) {
                    (None, _) => HEALTH_NO_DATA,
                    (_, None) => HEALTH_NO_READING,
                    _ if value.is_none() => HEALTH_OVERLOAD,
                    _ => HEALTH_OK,
                };
                // Never 0, a range that was chosen by hand: nothing here
                // does that, and a function with one range has no `AUTO`.
                let auto = if meter.reading.is_some_and(|r| r.auto) {
                    1
                } else {
                    -1
                };
                let _ = write!(
                    self.answer(),
                    "{},{},{},NAN,0,0,{},{},{},{},{}",
                    function_number(meter.function),
                    OrNan(value.map(|(value, exponent)| Sci(i64::from(value), exponent))),
                    health,
                    auto,
                    u8::from(meter.hold),
                    u8::from(meter.relative),
                    meter.sequence,
                    meter.time
                );
            }
            (Cmd::Coupling, true) => {
                let coupling = settings.channels[channel(n)?].coupling;
                let _ = self.answer().write_str(coupling.name());
            }
            (Cmd::Scale, false) => {
                let uv = number(value()?, &VOLTS, -6)?;
                if uv <= 0 {
                    return Err(OUT_OF_RANGE);
                }
                let channel = channel(n)?;
                // At the tip of the probe, as all voltages are.
                let probe = settings.channels[channel].probe() as u64;
                let scale = nearest(uv as u64, fpga::SCALES, |i| {
                    fpga::SCALE_MV[i] as u64 * 1000 * probe
                }) as u8;
                remote(Remote::Scale { channel, scale }).await?;
            }
            (Cmd::Scale, true) => {
                let mv = settings.channels[channel(n)?].division_mv();
                let _ = write!(self.answer(), "{}", Sci(i64::from(mv), -3));
            }
            // What 0 V is above the middle of the screen, as a voltage
            // of the channel's V/div: a division is 25 counts.
            (Cmd::Offset, false) => {
                let uv = number(value()?, &VOLTS, -6)?;
                let channel = channel(n)?;
                let division = i64::from(settings.channels[channel].division_mv()) * 1000;
                let limit = i64::from(fpga::VERTICAL_LIMIT);
                if uv.abs() > (limit + 1) * division / 25 {
                    return Err(OUT_OF_RANGE);
                }
                let position = div_round(uv * 25, division);
                if position.abs() > limit {
                    return Err(OUT_OF_RANGE);
                }
                let position = position as i8;
                remote(Remote::Vertical { channel, position }).await?;
            }
            (Cmd::Offset, true) => {
                let input = &settings.channels[channel(n)?];
                let uv = i64::from(input.position) * i64::from(input.division_mv()) * 40;
                let _ = write!(self.answer(), "{}", Sci(uv, -6));
            }
            (Cmd::Probe, false) => {
                let ratio = number(value()?, &[], 0)?;
                let probe = fpga::PROBES
                    .iter()
                    .position(|&p| i64::from(p) == ratio)
                    .ok_or(ILLEGAL_VALUE)? as u8;
                let channel = channel(n)?;
                remote(Remote::Probe { channel, probe }).await?;
            }
            (Cmd::Probe, true) => {
                let probe = settings.channels[channel(n)?].probe();
                let _ = write!(self.answer(), "{}", probe);
            }
            (Cmd::TimeScale, false) => {
                let ps = number(value()?, &TIME, -12)?;
                if ps <= 0 {
                    return Err(OUT_OF_RANGE);
                }
                let timebase = nearest(ps as u64, timebase::COUNT, |i| {
                    timebase::per_division(i as u8) * 1000
                }) as u8;
                remote(Remote::Timebase(timebase)).await?;
            }
            (Cmd::TimeScale, true) => {
                let ns = timebase::per_division(settings.timebase) as i64;
                let _ = write!(self.answer(), "{}", Sci(ns, -9));
            }
            // The time of the middle of the screen, counted from the
            // trigger: above 0 with the trigger left of the middle.
            (Cmd::TimeOffset, false) => {
                let ps = number(value()?, &TIME, -12)?;
                let column = timebase::per_division(settings.timebase) as i64 * 40;
                let limit = i64::from(fpga::POSITION_LIMIT);
                if ps.abs() > (limit + 1) * column {
                    return Err(OUT_OF_RANGE);
                }
                let position = -div_round(ps, column);
                if position.abs() > limit {
                    return Err(OUT_OF_RANGE);
                }
                remote(Remote::Position(position as i16)).await?;
            }
            (Cmd::TimeOffset, true) => {
                let column = timebase::per_division(settings.timebase) as i64 * 40;
                let ps = -i64::from(settings.position) * column;
                let _ = write!(self.answer(), "{}", Sci(ps, -12));
            }
            // As OpenOSC has it, where the screen is ten divisions: 0 at
            // the left of them, 50 in the middle. A column of the screen
            // is 0.4 percent. The keys and `TIM:OFFS` go further, and
            // the query tells so.
            (Cmd::TriggerPosition, false) => {
                let tenths = number(value()?, &PERCENT, -1)?;
                if !(0..=1000).contains(&tenths) {
                    return Err(OUT_OF_RANGE);
                }
                let position = div_round(tenths - 500, 4);
                remote(Remote::Position(position as i16)).await?;
            }
            (Cmd::TriggerPosition, true) => {
                let tenths = 500 + 4 * i64::from(settings.position);
                let _ = write!(self.answer(), "{}", Sci(tenths, -1));
            }
            (Cmd::SampleRate, true) => {
                let period = settings.sample_period().max(1) as i64;
                let rate = Sci9(1_000_000_000_000_000_000 / period, -6);
                let _ = write!(self.answer(), "{}", rate);
            }
            (Cmd::RateLimit, false) => {
                let limit = if on_off(value()?)? {
                    RateLimit::Grade100
                } else {
                    RateLimit::Off
                };
                remote(Remote::RateLimit(limit)).await?;
            }
            (Cmd::OpenGateware, false) => crate::gateware::set_wanted(on_off(value()?)?),
            (Cmd::OpenGateware, true) => {
                use crate::gateware::{runs, wanted};
                let _ = write!(self.answer(), "{},{}", u8::from(wanted()), u8::from(runs()));
            }
            (Cmd::Interleave, false) => {
                remote(Remote::Interleave(on_off(value()?)?)).await?;
            }
            (Cmd::Interleave, true) => {
                let _ = write!(self.answer(), "{}", u8::from(settings.interleave));
            }
            (Cmd::FrequencyScale, false) => {
                let arg = value()?;
                let log = ["LINear", "LOGarithmic"]
                    .iter()
                    .position(|name| keyword(name, arg).is_some())
                    .ok_or(ILLEGAL_VALUE)?;
                remote(Remote::LogFrequency(log == 1)).await?;
            }
            (Cmd::FftWindow, false) => {
                let arg = value()?;
                let window = ["RECTangular", "HANNing", "FLATtop"]
                    .iter()
                    .position(|name| keyword(name, arg).is_some())
                    .and_then(|n| fft::Window::from_index(n as u8))
                    .ok_or(ILLEGAL_VALUE)?;
                remote(Remote::FftWindow(window)).await?;
            }
            (Cmd::FftWindow, true) => {
                let _ = write!(
                    self.answer(),
                    "{}",
                    ["RECT", "HANN", "FLAT"][usize::from(settings.fft_window.index())]
                );
            }
            (Cmd::FftAverage, false) => {
                let arg = value()?;
                let n = if keyword("OFF", arg).is_some() {
                    1
                } else if keyword("MAXimum", arg).is_some() {
                    fft::MAX_HOLD
                } else {
                    match arg.parse::<u8>() {
                        Ok(n) if n != fft::MAX_HOLD => n,
                        _ => return Err(ILLEGAL_VALUE),
                    }
                };
                if !fft::AVERAGES.contains(&n) {
                    return Err(ILLEGAL_VALUE);
                }
                remote(Remote::FftAverage(n)).await?;
            }
            (Cmd::FftAverage, true) => {
                let _ = match settings.fft_average {
                    1 => write!(self.answer(), "OFF"),
                    fft::MAX_HOLD => write!(self.answer(), "MAX"),
                    n => write!(self.answer(), "{}", n),
                };
            }
            (Cmd::FftReference, false) => {
                let cdb = number(value()?, &DECIBELS, -2)?;
                let range = i64::from(fft::REFERENCE_LOWEST)..=i64::from(fft::REFERENCE_HIGHEST);
                if !range.contains(&cdb) {
                    return Err(OUT_OF_RANGE);
                }
                remote(Remote::FftReference(cdb as i16)).await?;
            }
            (Cmd::FftReference, true) => {
                let cdb = i64::from(settings.fft_reference);
                let _ = write!(self.answer(), "{}", Sci(cdb, -2));
            }
            (Cmd::FftScale, false) => {
                let db = number(value()?, &DECIBELS, 0)?;
                let db = u8::try_from(db)
                    .ok()
                    .filter(|db| fft::SCALES.contains(db))
                    .ok_or(ILLEGAL_VALUE)?;
                remote(Remote::FftScale(db)).await?;
            }
            (Cmd::FftScale, true) => {
                let _ = write!(self.answer(), "{}", settings.fft_scale);
            }
            (Cmd::FrequencyScale, true) => {
                let _ = write!(
                    self.answer(),
                    "{}",
                    ["LIN", "LOG"][usize::from(settings.log_frequency)]
                );
            }
            (Cmd::RateLimit, true) => {
                let on = settings.rate_limit != RateLimit::Off;
                let _ = write!(self.answer(), "{}", u8::from(on));
            }
            (Cmd::MaxRate, false) => {
                let limit = rate_limit(number(value()?, &[], 0)?);
                remote(Remote::RateLimit(limit)).await?;
            }
            (Cmd::MaxRate, true) => {
                let _ = write!(self.answer(), "{}", Sci9(settings.rate_limit.max_rate(), 0));
            }
            (Cmd::Depth, true) => {
                let _ = write!(self.answer(), "{}", fpga::DEPTH);
            }
            (Cmd::Roll, false) => remote(Remote::Roll(on_off(value()?)?)).await?,
            (Cmd::TimeMode, false) => {
                let arg = value()?;
                if keyword("XY", arg).is_some() {
                    remote(Remote::Xy(true)).await?;
                } else if keyword("ROLL", arg).is_some() {
                    remote(Remote::Roll(true)).await?;
                } else if keyword("FFT", arg).is_some() {
                    remote(Remote::Fft(true)).await?;
                } else if keyword("MAIN", arg).is_some() {
                    remote(Remote::Xy(false)).await?;
                    remote(Remote::Fft(false)).await?;
                    remote(Remote::Roll(false)).await?;
                } else {
                    return Err(ILLEGAL_VALUE);
                }
            }
            (Cmd::TimeMode, true) => {
                let _ = self.answer().write_str(match settings.view {
                    fpga::View::Yt => "MAIN",
                    fpga::View::Roll => "ROLL",
                    fpga::View::Xy => "XY",
                    fpga::View::Fft => "FFT",
                });
            }
            (Cmd::Roll, true) => {
                let _ = write!(self.answer(), "{}", u8::from(settings.roll()));
            }
            (Cmd::Sweep, false) => {
                let arg = value()?;
                let sweep = if keyword("AUTO", arg).is_some() {
                    Sweep::Auto
                } else if keyword("NORMal", arg).is_some() {
                    Sweep::Normal
                } else if keyword("SINGle", arg).is_some() {
                    Sweep::Single
                } else {
                    return Err(ILLEGAL_VALUE);
                };
                remote(Remote::Sweep(sweep)).await?;
            }
            (Cmd::Sweep, true) => {
                let _ = self.answer().write_str(match settings.trigger.sweep {
                    Sweep::Auto => "AUTO",
                    Sweep::Normal => "NORM",
                    Sweep::Single => "SING",
                });
            }
            (Cmd::Source, false) => remote(Remote::Source(channel_arg(value()?)?)).await?,
            (Cmd::Source, true) => {
                let _ = write!(self.answer(), "CHAN{}", settings.trigger_channel() + 1);
            }
            (Cmd::Slope, false) => {
                let arg = value()?;
                let slope = if keyword("POSitive", arg).is_some() {
                    Slope::Rising
                } else if keyword("NEGative", arg).is_some() {
                    Slope::Falling
                } else if keyword("RFALl", arg).is_some() {
                    Slope::Either
                } else {
                    return Err(ILLEGAL_VALUE);
                };
                remote(Remote::Slope(slope)).await?;
            }
            (Cmd::Slope, true) => {
                let _ = self.answer().write_str(match settings.trigger.slope {
                    Slope::Rising => "POS",
                    Slope::Falling => "NEG",
                    Slope::Either => "RFAL",
                });
            }
            // 0 V is the position of the channel above the middle of the
            // screen, and a division 25 counts.
            (Cmd::Level, false) => {
                let uv = number(value()?, &VOLTS, -6)?;
                let input = &settings.channels[settings.trigger_channel()];
                let division = i64::from(input.division_mv()) * 1000;
                let limit = i64::from(fpga::LEVEL_LIMIT);
                // Far off: the product below is not to overflow.
                if uv.abs() > 3 * (limit + 1) * division / 25 {
                    return Err(OUT_OF_RANGE);
                }
                let level = div_round(uv * 25, division) + i64::from(input.position);
                if level.abs() > limit {
                    return Err(OUT_OF_RANGE);
                }
                remote(Remote::Level(level as i8)).await?;
            }
            (Cmd::Level, true) => {
                let uv = settings.trigger_level_uv();
                let _ = write!(self.answer(), "{}", Sci(uv, -6));
            }
            (Cmd::WaveSource, false) => self.wave_source = channel_arg(value()?)?,
            (Cmd::WaveSource, true) => {
                let n = self.wave_source + 1;
                let _ = write!(self.answer(), "CHAN{}", n);
            }
            // All of them are the whole capture.
            (Cmd::WaveMode, false) => {
                let arg = value()?;
                if !["NORMal", "MAXimum", "RAW"]
                    .iter()
                    .any(|mode| keyword(mode, arg).is_some())
                {
                    return Err(ILLEGAL_VALUE);
                }
            }
            (Cmd::WaveMode, true) => {
                let _ = self.answer().write_str("RAW");
            }
            (Cmd::WaveFormat, false) => {
                keyword("BYTE", value()?).ok_or(ILLEGAL_VALUE)?;
            }
            (Cmd::WaveFormat, true) => {
                let _ = self.answer().write_str("BYTE");
            }
            (Cmd::WaveStart | Cmd::WaveStop, false) => {
                let point = number(value()?, &[], 0)?;
                // A last point after the end of the capture is its end,
                // and a first one there has no point to send.
                let most = if cmd == Cmd::WaveStop {
                    i64::MAX
                } else {
                    LAST_SAMPLE
                };
                if !(1..=most).contains(&point) {
                    return Err(OUT_OF_RANGE);
                }
                match cmd {
                    Cmd::WaveStart => self.wave_start = point as usize,
                    _ => self.wave_stop = point.min(fpga::DEPTH as i64) as usize,
                }
            }
            (Cmd::WaveStart, true) => {
                let point = self.wave_start;
                let _ = write!(self.answer(), "{}", point);
            }
            (Cmd::WaveStop, true) => {
                let point = self.wave_stop;
                let _ = write!(self.answer(), "{}", point);
            }
            (Cmd::WavePoints, false) => {
                let points = number(value()?, &[], 0)?;
                if points != 0 && !POINTS.contains(&points) {
                    return Err(OUT_OF_RANGE);
                }
                self.wave_points = points as usize;
            }
            (Cmd::WavePoints, true) => {
                let points = self.wave_points;
                let _ = write!(self.answer(), "{}", points);
            }
            (Cmd::WavePointsMode, false) => {
                let arg = value()?;
                self.wave_points_mode = [
                    ("STRide", Mode::Stride),
                    ("PEAK", Mode::Peak),
                    ("MEAN", Mode::Mean),
                ]
                .iter()
                .find(|(name, _)| keyword(name, arg).is_some())
                .ok_or(ILLEGAL_VALUE)?
                .1;
            }
            (Cmd::WavePointsMode, true) => {
                let mode = self.wave_points_mode.name();
                let _ = self.answer().write_str(mode);
            }
            // As OpenOSC has it: that of the bytes of `WAV:DATA?` after a
            // `WAV:POIN`, and that of the whole capture, whatever
            // `WAV:STAR` and `WAV:STOP` are, without one.
            (Cmd::Preamble, true) => {
                self.snapped().await?;
                let channel = self.wave_source;
                let waveform = self.waveform(channel, false).await?;
                let points = if self.wave_points == 0 {
                    Reduction::none(0..waveform.points)
                } else {
                    self.reduction(waveform.points)?
                };
                let (settings, trigger) = (*waveform.settings(), waveform.trigger);
                drop(waveform);
                preamble(self.answer(), &settings, trigger, &points, channel);
            }
            // A block of IEEE 488.2: `#9`, the number of bytes in nine
            // digits, the bytes.
            // `WAV:RAW?` has the bytes of the FPGA, without the gain and
            // without what is added to the interleaved samples, and
            // every one of them: for finding out what the ADC does.
            (Cmd::Data | Cmd::RawData, true) => {
                self.snapped().await?;
                let raw = matches!(cmd, Cmd::RawData);
                let waveform = self.waveform(self.wave_source, raw).await?;
                let points = if raw {
                    Reduction::none(self.window(waveform.points)?)
                } else {
                    self.reduction(waveform.points)?
                };
                let _ = write!(self.answer(), "#9{:09}", points.bytes());
                self.out.flush().await;
                send(&waveform.samples, &points).await;
            }
            // Without a capture to send the reply is `NAN` and no error:
            // OpenOSC Panel asks again.
            (Cmd::Frame, true) => self.next_frame(None).await.map_err(|code| match code {
                NO_DATA => NOTHING,
                code => code,
            })?,
            (Cmd::Envelope, true) => {
                let buckets = if arg.is_empty() {
                    ENVELOPE_POINTS
                } else {
                    let buckets = number(arg, &[], 0)?;
                    if !POINTS.contains(&buckets) {
                        return Err(OUT_OF_RANGE);
                    }
                    buckets as usize
                };
                self.next_frame(Some(buckets)).await?;
            }
            (Cmd::Spectrum, true) => {
                let snap = self.snapped.map(|_| self.snapped_spectrum);
                self.snapped().await?;
                Self::fresh_spectrum(snap).await?;
                remote(Remote::Spectrum).await?;
                let spectrum = fpga::WAVEFORM.lock().await;
                self.send_spectrum(&spectrum).await;
            }
            (Cmd::Sequence, true) => {
                self.snapped().await?;
                let _ = write!(self.answer(), "{}", fpga::status().sequence);
            }
            (Cmd::Snap, false) => {
                let part = (status.sequence, status.points);
                self.snapped = Some(part);
                // Without a capture the spectrum there is may be of
                // this number, with more points than none: only one
                // made after it is new.
                self.snapped_spectrum = if status.held { part } else { status.spectrum };
            }
            (Cmd::WaveMeasure, true) => {
                let record = if arg.is_empty() || keyword("SCReen", arg).is_some() {
                    false
                } else if keyword("RECord", arg).is_some() {
                    true
                } else {
                    return Err(ILLEGAL_VALUE);
                };
                self.snapped().await?;
                let m = self.measure(self.wave_source, record).await?;
                self.send_measurement(&m).await;
            }
            // As a Rigol DS1000Z has it, of the whole capture.
            (Cmd::Item, true) => {
                let (item, source) = match arg.split_once(',') {
                    Some((item, source)) => (item.trim(), channel_arg(source.trim())?),
                    None => (value()?, self.wave_source),
                };
                let is = |name: &str| keyword(name, item).is_some();
                self.snapped().await?;
                let m = self.measure(source, true).await?;
                let (min, max) = (i32::from(m.of.min) * 10, i32::from(m.of.max) * 10);
                let out = self.answer();
                let _ = if is("VMAX") {
                    write!(out, "{}", m.level(max))
                } else if is("VMIN") {
                    write!(out, "{}", m.level(min))
                } else if is("VPP") {
                    write!(out, "{}", m.volts(max - min))
                } else if is("VAVG") {
                    write!(out, "{}", m.level(m.of.mean))
                } else if is("VRMS") {
                    write!(out, "{}", m.volts(m.of.rms as i32))
                } else if is("FREQuency") {
                    write!(out, "{}", m.frequency())
                } else if is("PERiod") {
                    write!(out, "{}", m.time(m.of.period))
                } else if is("RTIMe") {
                    write!(out, "{}", m.time(m.of.rise))
                } else if is("FTIMe") {
                    write!(out, "{}", m.time(m.of.fall))
                } else if is("PDUTy") {
                    write!(out, "{}", m.duty())
                } else {
                    // Nothing was written: the reply is `NAN`.
                    self.replied = false;
                    return Err(ILLEGAL_VALUE);
                };
            }
            // Of the generator, or without one of the test signal.
            (Cmd::Frequency, false) => {
                let hz = number(value()?, &FREQUENCY, 0)?;
                let hz = i32::try_from(hz).map_err(|_| OUT_OF_RANGE)?;
                let set = GeneratorSet::Value(Parameter::Frequency, hz);
                remote(Remote::Generator(set)).await?;
            }
            (Cmd::Frequency, true) => {
                let hz = fpga::generator().settings.frequency;
                let _ = write!(self.answer(), "{}", hz);
            }
            // As the key scan tells it, but for the beep: down, and up
            // after the time given, if any. What the key does comes
            // after the reply, see `ui`.
            (Cmd::Key, false) => {
                let (name, hold) = match value()?.split_once(',') {
                    Some((name, ms)) => (name.trim(), number(ms.trim(), &[], 0)?),
                    None => (value()?, 0),
                };
                let key = keys::code(name).ok_or(ILLEGAL_VALUE)?;
                if !(0..=KEY_HOLD_MS).contains(&hold) {
                    return Err(OUT_OF_RANGE);
                }
                ui::EVENTS.send(ui::Event::Key { key, down: true }).await;
                // Released at once when another program opens the port:
                // that one is not to wait for the key of this one.
                let session = port::session();
                let until = time::now() + Duration::from_millis(hold as u64);
                while port::session() == session {
                    let left = until.saturating_duration_since(time::now());
                    if left == Duration::from_ticks(0) {
                        break;
                    }
                    time::after(left.min(WAIT_PERIOD)).await;
                }
                ui::EVENTS.send(ui::Event::Key { key, down: false }).await;
            }
            (Cmd::Screen, true) => {
                self.send_screen().await;
            }
            // In percent, in the ten steps of the setting.
            (Cmd::Brightness, false) => {
                let percent = number(value()?, &[], 0)?;
                if !(5..=100).contains(&percent) {
                    return Err(OUT_OF_RANGE);
                }
                let steps = div_round(percent, 10) as u8;
                ui::request_backlight(steps).await;
            }
            (Cmd::Brightness, true) => {
                let _ = write!(self.answer(), "{}", ui::backlight());
            }
            // `OFF`, or the time in seconds, one that can be set.
            (Cmd::BacklightTimer, false) => {
                let time = off_or_time(value()?, &ui::BACKLIGHT_TIMES)?;
                ui::request_backlight_timer(time).await;
            }
            (Cmd::BacklightTimer, true) => {
                let time = ui::BACKLIGHT_TIMES[usize::from(ui::backlight_timer())].1;
                self.answer_time(time);
            }
            // As the backlight timer.
            (Cmd::AutoOff, false) => {
                let time = off_or_time(value()?, &ui::POWER_OFF_TIMES)?;
                ui::request_auto_off(time).await;
            }
            (Cmd::AutoOff, true) => {
                let time = ui::POWER_OFF_TIMES[usize::from(ui::auto_off())].1;
                self.answer_time(time);
            }
            // `OFF`, `INF`, or the time in seconds, one that can be set.
            (Cmd::Persistence, false) => {
                let arg = value()?;
                let time = if keyword("OFF", arg).is_some() {
                    None
                } else if keyword("INFinite", arg).is_some() {
                    Some(None)
                } else {
                    Some(Some(number(arg, &TIME, -3)?))
                };
                let mode = ui::PERSISTENCE
                    .iter()
                    .position(|&(_, t)| t.map(|t| t.map(|t| t.as_millis() as i64)) == time)
                    .ok_or(ILLEGAL_VALUE)?;
                ui::request_persistence(mode as u8).await;
            }
            (Cmd::Persistence, true) => {
                let _ = match ui::PERSISTENCE[usize::from(ui::persistence())].1 {
                    None => write!(self.answer(), "OFF"),
                    Some(None) => write!(self.answer(), "INF"),
                    Some(Some(time)) => write!(self.answer(), "{}", time.as_secs()),
                };
            }
            (Cmd::CursorMode, false) => {
                let arg = value()?;
                let mode = ["OFF", "TIME", "VOLTage", "BOTH"]
                    .iter()
                    .position(|name| keyword(name, arg).is_some())
                    .ok_or(ILLEGAL_VALUE)?;
                let mut cursors = ui::cursors();
                cursors.mode = cursors::Mode::ALL[mode];
                ui::request_cursors(cursors).await;
            }
            (Cmd::CursorMode, true) => {
                let name = ["OFF", "TIME", "VOLT", "BOTH"][usize::from(ui::cursors().mode.index())];
                let _ = write!(self.answer(), "{}", name);
            }
            // A cursor is on a column of the screen: the nearest one.
            // With the spectrum: Hz, the left edge of the column.
            (Cmd::CursorX(which), false) if settings.fft() => {
                let mhz = number(value()?, &FREQUENCY, -3)?;
                let column = u64::try_from(mhz)
                    .ok()
                    .and_then(|mhz| cursor_axis(&settings).column(mhz))
                    .ok_or(OUT_OF_RANGE)?;
                let mut cursors = ui::cursors();
                cursors.x[which] = column as i16 + cursors::X_MIN;
                ui::request_cursors(cursors).await;
            }
            (Cmd::CursorX(which), true) if settings.fft() => {
                let _ = write!(
                    self.answer(),
                    "{}",
                    Sci(cursor_frequencies(&settings)[which], -3)
                );
            }
            (Cmd::CursorDeltaX, true) if settings.fft() => {
                let [a, b] = cursor_frequencies(&settings);
                let _ = write!(self.answer(), "{}", Sci(b - a, -3));
            }
            // And dBV, a count being a 25th of a division.
            (Cmd::CursorY(which), false) if settings.fft() => {
                let cdb = number(value()?, &DECIBELS, -2)?;
                let (top, count) = settings.fft_grid();
                let mut cursors = ui::cursors();
                cursors.y[which] = cursors::level_y(cdb, top, count).ok_or(OUT_OF_RANGE)?;
                ui::request_cursors(cursors).await;
            }
            (Cmd::CursorY(which), true) if settings.fft() => {
                let _ = write!(
                    self.answer(),
                    "{}",
                    Sci(cursor_levels(&settings)[which], -2)
                );
            }
            (Cmd::CursorDeltaY, true) if settings.fft() => {
                let [a, b] = cursor_levels(&settings);
                let _ = write!(self.answer(), "{}", Sci(b - a, -2));
            }
            (Cmd::CursorX(which), false) => {
                let ps = number(value()?, &TIME, -12)?;
                let division = timebase::per_division(settings.timebase);
                let mut cursors = ui::cursors();
                cursors.x[which] =
                    cursors::time_x(ps, settings.position, division).ok_or(OUT_OF_RANGE)?;
                ui::request_cursors(cursors).await;
            }
            (Cmd::CursorX(which), true) => {
                let [a, b] = cursor_times(&settings);
                let _ = write!(self.answer(), "{}", Sci([a, b][which], -12));
            }
            (Cmd::CursorY(which), false) => {
                let uv = number(value()?, &VOLTS, -6)?;
                let input = &settings.channels[ui::keys_channel()];
                let mut cursors = ui::cursors();
                cursors.y[which] = cursors::voltage_y(uv, input.position, input.division_mv())
                    .ok_or(OUT_OF_RANGE)?;
                ui::request_cursors(cursors).await;
            }
            (Cmd::CursorY(which), true) => {
                let _ = write!(
                    self.answer(),
                    "{}",
                    Sci(cursor_voltages(&settings)[which], -6)
                );
            }
            (Cmd::CursorDeltaX, true) => {
                let [a, b] = cursor_times(&settings);
                let _ = write!(self.answer(), "{}", Sci(b - a, -12));
            }
            (Cmd::CursorDeltaY, true) => {
                let [a, b] = cursor_voltages(&settings);
                let _ = write!(self.answer(), "{}", Sci(b - a, -6));
            }
            (Cmd::CursorSource, true) => {
                let _ = write!(self.answer(), "CHAN{}", ui::keys_channel() + 1);
            }
            (Cmd::Storage, true) => crate::storage::describe(&mut self.answer()),
            (Cmd::Stack, true) => {
                let _ = write!(self.answer(), "{}", crate::stack::unused());
            }
            // The copy came before the line, see `task`. It is used from
            // the next start.
            (Cmd::Factory, false) => {
                let (_, block) = self
                    .block
                    .take_if(|(kind, _)| *kind == Kind::Factory)
                    .ok_or(DATA_TYPE)?;
                block.map_err(|_| INVALID_BLOCK)?;
                let first = FIRST.try_lock().map_err(|_| OUT_OF_RANGE)?;
                let factory = Factory::of(&first[..Factory::SIZE]).ok_or(OUT_OF_RANGE)?;
                crate::storage::save_factory(&factory).map_err(|_| MASS_STORAGE)?;
            }
            (Cmd::Factory, true) => {
                let factory = crate::storage::factory().ok_or(NO_DATA)?;
                self.send_factory(factory.bytes()).await;
            }
            (Cmd::FactoryStock, true) => {
                let bytes = crate::storage::stock_factory().ok_or(NO_DATA)?;
                self.send_factory(&bytes).await;
            }
            (Cmd::FactoryClear, false) => {
                crate::storage::clear_factory().map_err(|_| MASS_STORAGE)?;
            }
            // The copy in RAM: nothing goes to the UFM again.
            (Cmd::Ufm, true) => {
                let record = fpga::CALIBRATION.try_get().ok_or(NO_DATA)?.bytes();
                let _ = write!(self.answer(), "#3{}", record.len());
                self.out.flush().await;
                port::reply_block(record).await;
            }
            // Each field in hexadecimal as it came, high byte first:
            // IDCODE, USERCODE, TraceID, the status before and after
            // the enable, the feature row, FEABITS, the OTP fuses.
            #[cfg(feature = "fpga-readback")]
            (Cmd::FpgaIds, true) => {
                remote(Remote::ConfigIds).await?;
                let ids = fpga::WAVEFORM.lock().await;
                let fields = [
                    ("ID", 0..4),
                    ("USER", 4..8),
                    ("TRACE", 8..16),
                    ("STAT", 16..20),
                    ("STAT_EN", 20..24),
                    ("FEAT", 24..32),
                    ("FEABITS", 32..34),
                    ("OTP", 34..35),
                ];
                let answer = self.answer();
                let mut separator = "";
                for (name, range) in fields {
                    let _ = write!(answer, "{}{} ", separator, name);
                    for byte in &ids.samples[range] {
                        let _ = write!(answer, "{:02X}", byte);
                    }
                    separator = ",";
                }
            }
            // A block of up to 1024 bytes: `ufm::CHUNK`.
            #[cfg(feature = "fpga-readback")]
            (Cmd::FpgaConfig, true) => {
                let chunk = number(arg, &[], 0)?;
                if !(0..crate::ufm::CHUNKS as i64).contains(&chunk) {
                    return Err(OUT_OF_RANGE);
                }
                remote(Remote::ConfigRead(chunk as u8)).await?;
                let data = fpga::WAVEFORM.lock().await;
                let n = data.points;
                let _ = write!(self.answer(), "#4{:04}", n);
                self.out.flush().await;
                port::reply_block(&data.samples[..n]).await;
            }
            #[cfg(feature = "fpga-diag")]
            (Cmd::FpgaLoad | Cmd::FpgaRefresh, false) => {
                use crate::gateware::Task;
                let task = match cmd {
                    Cmd::FpgaRefresh => Task::Refresh,
                    _ => Task::Load,
                };
                remote(Remote::Gateware(task)).await?;
                let report = crate::gateware::REPORT.lock(|r| r.get());
                if !report.is_some_and(|report| report.good()) {
                    return Err(HARDWARE_ERROR);
                }
            }
            #[cfg(feature = "fpga-diag")]
            (Cmd::FpgaTest, false) => {
                let bits = u8::try_from(number(arg, &[], 0)?)
                    .ok()
                    .filter(|bits| bits & !crate::gateware::TEST_BITS == 0)
                    .ok_or(OUT_OF_RANGE)?;
                remote(Remote::GatewareTest(bits)).await?;
            }
            // At most as many as take some seconds.
            #[cfg(feature = "fpga-diag")]
            (Cmd::FpgaLink, true) => {
                let count = u32::try_from(number(arg, &[], 0)?)
                    .ok()
                    .filter(|count| (1..=5000).contains(count))
                    .ok_or(OUT_OF_RANGE)?;
                remote(Remote::GatewareLink(count)).await?;
                let test = crate::gateware::LINK.lock(|l| l.get()).ok_or(NO_DATA)?;
                let _ = write!(
                    self.answer(),
                    "{},{},{},{},{},{}",
                    test.reads,
                    test.unanswered,
                    test.wrong,
                    test.starts,
                    test.unheard,
                    test.incomplete
                );
            }
            // The outcome, then the status after each step, 0 if it was
            // not reached, and the version, all in hexadecimal.
            #[cfg(feature = "fpga-diag")]
            (Cmd::FpgaLoad, true) => {
                let report = crate::gateware::REPORT.lock(|r| r.get()).ok_or(NO_DATA)?;
                let _ = write!(
                    self.answer(),
                    "{},ID {:08X},START {:08X},REFR {:08X},ENAB {:08X}",
                    report.outcome.name(),
                    report.id,
                    report.start,
                    report.refreshed,
                    report.enabled
                );
                self.out.flush().await;
                let _ = write!(
                    self.out,
                    ",ERAS {:08X},SENT {},FIRST {:08X},LOAD {:08X},AFTER {:08X},REST {:08X}",
                    report.erased,
                    u8::from(report.sent),
                    report.first,
                    report.loaded,
                    report.after,
                    report.restored
                );
                self.out.flush().await;
                for (name, version) in [("RUNS", report.runs), ("VERS", report.version)] {
                    let _ = write!(self.out, ",{} ", name);
                    for byte in version {
                        let _ = write!(self.out, "{:02X}", byte);
                    }
                }
                let _ = write!(self.out, ",WAIT {},TRY {}", report.waited, report.tries);
            }
            (Cmd::Zero, false) => remote(Remote::ZeroCalibration).await?,
            (Cmd::ZeroClear, false) => remote(Remote::ZeroClear).await?,
            (Cmd::ZeroInterleave, true) => {
                let status = fpga::status();
                let answer = self.answer();
                let mut separator = "";
                for (found, input) in status.interleave.iter().zip(&status.settings.channels) {
                    for rate in 0..RATES {
                        let pair = found.map(|f| f[rate].pair(usize::from(input.scale)));
                        for half in 0..2 {
                            let _ = answer.write_str(separator);
                            separator = ",";
                            let _ = match pair.map(|pair| pair[half]) {
                                Some(t) => write!(
                                    answer,
                                    "{}{}.{}",
                                    if t < 0 { "-" } else { "" },
                                    t.unsigned_abs() / 10,
                                    t.unsigned_abs() % 10
                                ),
                                None => answer.write_str("NAN"),
                            };
                        }
                    }
                }
            }
            (Cmd::ZeroOffset, true) => {
                let answer = self.answer();
                let mut separator = "";
                for found in fpga::status().offsets {
                    for value in [found.map(|f| f.0), found.map(|f| f.1)] {
                        let _ = answer.write_str(separator);
                        separator = ",";
                        let _ = match value {
                            Some(v) => write!(answer, "{}", v),
                            None => answer.write_str("NAN"),
                        };
                    }
                }
            }
            (Cmd::ZeroClock, true) => {
                let answer = self.answer();
                let mut separator = "";
                for shift in fpga::status().clocks.iter().flatten() {
                    let _ = answer.write_str(separator);
                    separator = ",";
                    let _ = match shift {
                        Some(s) => write!(answer, "{}", s),
                        None => answer.write_str("NAN"),
                    };
                }
            }
            (Cmd::ZeroGnd, true) => {
                let answer = self.answer();
                for (ch, level) in fpga::status().gnd.iter().enumerate() {
                    let _ = answer.write_str(if ch == 0 { "" } else { "," });
                    let _ = match level {
                        Some(l) => write!(answer, "{}", l),
                        None => answer.write_str("NAN"),
                    };
                }
            }
            (Cmd::ZeroPower, true) => {
                let status = fpga::status();
                let supply = |external| if external { "EXT" } else { "BATT" };
                let answer = self.answer();
                let _ = write!(
                    answer,
                    "{},{}",
                    supply(status.external),
                    status.power.map_or("NONE", supply)
                );
                for shift in status.shift {
                    let _ = match shift {
                        Some(s) => write!(answer, ",{}", s),
                        None => answer.write_str(",NAN"),
                    };
                }
            }
            (Cmd::AutoScale, false) => remote(Remote::AutoSet).await?,
            // The multimeter takes the place of the generator by itself.
            (Cmd::Mode, false) => {
                let arg = value()?;
                if keyword("DMM", arg).is_some() {
                    meter(dmm::Command::On(true)).await;
                } else if keyword("SCOPe", arg).is_some() {
                    meter(dmm::Command::On(false)).await;
                    remote(Remote::Generator(GeneratorSet::Mode(false))).await?;
                } else if keyword("GENerator", arg).is_some() || keyword("AWG", arg).is_some() {
                    meter(dmm::Command::On(false)).await;
                    remote(Remote::Generator(GeneratorSet::Mode(true))).await?;
                } else {
                    return Err(ILLEGAL_VALUE);
                }
            }
            (Cmd::Mode, true) => {
                let name = match (dmm::status().on, fpga::generator().on) {
                    (true, _) => "DMM",
                    (false, true) => "GEN",
                    (false, false) => "SCOP",
                };
                let _ = self.answer().write_str(name);
            }
            // Without a generator the output has the test signal, of
            // which the frequency and the duty cycle can be set; the
            // rest is refused, and the queries tell what it is.
            (Cmd::Wave, false) => {
                let arg = value()?;
                let &(_, wave) = WAVES
                    .iter()
                    .find(|(name, _)| keyword(name, arg).is_some())
                    .ok_or(ILLEGAL_VALUE)?;
                remote(Remote::Generator(GeneratorSet::Wave(Some(wave)))).await?;
            }
            // The table came before the line, see `task`.
            (Cmd::ArbData, false) => {
                let (_, block) = self
                    .block
                    .take_if(|(kind, _)| *kind == Kind::Table)
                    .ok_or(DATA_TYPE)?;
                // A model without a generator keeps no table.
                remote(Remote::Generator(GeneratorSet::Table(Wave::Arbitrary)))
                    .await
                    .inspect_err(|_| arbitrary::clear())?;
                block.map_err(|refused| match refused {
                    arbitrary::Refused::Length => TOO_MUCH_DATA,
                    arbitrary::Refused::Code => OUT_OF_RANGE,
                    arbitrary::Refused::Short => INVALID_BLOCK,
                })?;
            }
            // With a slot, the table saved there, and the loaded one
            // stays as it is; the shape of a slot that plays its shape,
            // as a table of 512 codes. A model without a generator has
            // no slots to play.
            (Cmd::ArbData, true) if !arg.is_empty() => {
                let slot = slot(arg)?;
                if !fpga::generator().present {
                    return Err(HARDWARE_MISSING);
                }
                // Which of the two is found once, not for each code.
                let saved = arbitrary::slot_points(slot);
                let points = if saved == 0 { awg::SAMPLES } else { saved };
                self.send_table(points, |n| match saved {
                    0 => arbitrary::shape_code(slot, n),
                    _ => arbitrary::slot_code(slot, n),
                })
                .await
            }
            (Cmd::ArbData, true) => self.send_table(arbitrary::points(), arbitrary::code).await,
            (Cmd::ArbPoints, true) => {
                let _ = write!(self.answer(), "{}", arbitrary::points());
            }
            (Cmd::ArbSave | Cmd::ArbLoad | Cmd::ArbClear, false) => {
                let slot = slot(value()?)?;
                // Before the flash is written, or the slot read.
                if !fpga::generator().present {
                    return Err(HARDWARE_MISSING);
                }
                let failed = |e| match e {
                    arbitrary::SlotError::Empty => CONFLICT,
                    arbitrary::SlotError::Flash => MASS_STORAGE,
                };
                let wave = match cmd {
                    Cmd::ArbSave => {
                        arbitrary::save(slot).map_err(failed)?;
                        SLOTS[slot]
                    }
                    Cmd::ArbClear => {
                        arbitrary::erase(slot).map_err(failed)?;
                        SLOTS[slot]
                    }
                    _ => {
                        arbitrary::load(slot).map_err(failed)?;
                        Wave::Arbitrary
                    }
                };
                // Put out anew if that wave plays. A model without a
                // generator keeps no table, as with `SOUR:ARB:DATA`.
                remote(Remote::Generator(GeneratorSet::Table(wave)))
                    .await
                    .inspect_err(|_| {
                        if wave == Wave::Arbitrary {
                            arbitrary::clear()
                        }
                    })?;
            }
            (Cmd::ArbCatalog, true) => {
                let answer = self.answer();
                for slot in 0..arbitrary::SLOTS {
                    let comma = if slot == 0 { "" } else { "," };
                    let _ = write!(answer, "{}{}", comma, arbitrary::slot_points(slot));
                }
            }
            (Cmd::Wave, true) => {
                let wave = fpga::generator().settings.wave;
                let name = WAVES.iter().find(|&&(_, w)| w == wave).map_or("", |w| w.0);
                let short = name.trim_end_matches(|c: char| c.is_ascii_lowercase());
                let _ = self.answer().write_str(short);
            }
            // Voltages in mV, the others in percent. `SOUR:VOLT` is the
            // peak-to-peak voltage, and the setting the peak: half of
            // it, a whole number of mV.
            (Cmd::Generator(parameter), false) => {
                let number = match parameter {
                    Parameter::Amplitude => match number(value()?, &VOLTS, -3)? {
                        negative if negative < 0 => return Err(OUT_OF_RANGE),
                        mv => (mv + 1) / 2,
                    },
                    Parameter::Offset => number(value()?, &VOLTS, -3)?,
                    _ => number(value()?, &PERCENT, 0)?,
                };
                let number = i32::try_from(number).map_err(|_| OUT_OF_RANGE)?;
                let set = GeneratorSet::Value(parameter, number);
                remote(Remote::Generator(set)).await?;
            }
            (Cmd::Generator(parameter), true) => {
                let number = i64::from(fpga::generator().settings.get(parameter));
                let _ = match parameter {
                    Parameter::Amplitude => write!(self.answer(), "{}", Sci(2 * number, -3)),
                    Parameter::Offset => write!(self.answer(), "{}", Sci(number, -3)),
                    _ => write!(self.answer(), "{}", number),
                };
            }
            (Cmd::Output, false) => {
                let output = on_off(value()?)?;
                remote(Remote::Generator(GeneratorSet::Output(Some(output)))).await?;
            }
            (Cmd::Output, true) => {
                let output = fpga::generator().settings.output;
                let _ = write!(self.answer(), "{}", u8::from(output));
            }
            (Cmd::Present, true) => {
                let _ = write!(self.answer(), "{}", u8::from(fpga::generator().present));
            }
            (Cmd::Force, false) => {
                let force = on_off(value()?)?;
                remote(Remote::Generator(GeneratorSet::Force(force))).await?;
            }
            (Cmd::Force, true) => {
                let _ = write!(self.answer(), "{}", u8::from(fpga::generator().forced));
            }
            (Cmd::Configure(function), false) => meter(dmm::Command::Function(function)).await,
            (Cmd::Function, true) => {
                let _ = self
                    .answer()
                    .write_str(function_name(dmm::status().function));
            }
            (Cmd::Measure | Cmd::Read, true) => {
                let mut meter = dmm::status();
                if cmd == Cmd::Read {
                    let (session, frames) = (port::session(), meter.frames);
                    let until = time::now() + READ_WAIT;
                    while meter.frames == frames
                        && time::now() < until
                        && port::session() == session
                    {
                        time::after(WAIT_PERIOD).await;
                        meter = dmm::status();
                    }
                    if meter.frames == frames {
                        return Err(NO_DATA);
                    }
                }
                let reading = meter.reading.ok_or(NO_DATA)?;
                let _ = match reading.value() {
                    Some((value, exponent)) => {
                        write!(self.answer(), "{}", Sci(i64::from(value), exponent))
                    }
                    None => self.answer().write_str(OVERLOAD),
                };
            }
            (Cmd::Hold, false) => {
                let hold = on_off(value()?)?;
                if !dmm::status().on {
                    return Err(CONFLICT);
                }
                meter(dmm::Command::Hold(hold)).await;
            }
            (Cmd::Hold, true) => {
                let _ = write!(self.answer(), "{}", u8::from(dmm::status().hold));
            }
            // Not without a reading to take for the reference.
            (Cmd::Relative, false) => {
                let relative = on_off(value()?)?;
                meter(dmm::Command::Relative(relative)).await;
                if dmm::status().relative != relative {
                    return Err(NO_DATA);
                }
            }
            (Cmd::Relative, true) => {
                let _ = write!(self.answer(), "{}", u8::from(dmm::status().relative));
            }
            (Cmd::Statistics, true) => {
                // As OpenOSC has it: how many, the least, the most, the
                // mean, the quantity, which is not told here, and the
                // number of the last reading.
                let meter = dmm::status();
                let statistics = meter.statistics;
                let sci = |(value, exponent)| Sci(i64::from(value), exponent);
                let _ = write!(
                    self.answer(),
                    "{},{},{},{},0,{}",
                    statistics.map_or(0, |s| s.count),
                    OrNan(statistics.map(|s| sci(s.min))),
                    OrNan(statistics.map(|s| sci(s.max))),
                    OrNan(statistics.map(|s| {
                        let (mean, exponent) = s.mean();
                        Sci(mean, exponent)
                    })),
                    meter.sequence
                );
            }
            (Cmd::StatisticsReset, false) => meter(dmm::Command::ResetStatistics).await,
            (Cmd::Packet, true) => {
                let frame = dmm::status().frame.ok_or(NO_DATA)?;
                let out = self.answer();
                for byte in frame {
                    let _ = write!(out, "{:02X}", byte);
                }
            }
            (Cmd::RemoteMode, false) => {
                let on = on_off(value()?)?;
                ui::set_remote(on).await;
                if !on {
                    remote(Remote::Redraw).await?;
                }
            }
            (Cmd::RemoteMode, true) => {
                let _ = write!(self.answer(), "{}", u8::from(ui::remote()));
            }
            (Cmd::Beeper, false) => buzzer::set_sound(on_off(value()?)?),
            (Cmd::Beeper, true) => {
                let _ = write!(self.answer(), "{}", u8::from(buzzer::sound()));
            }
            _ => return Err(UNDEFINED_HEADER),
        }
        Ok(())
    }

    /// One command: a header, and after a space what it is given.
    async fn unit(&mut self, unit: &str) {
        let (header, arg) = match unit.find(|c: char| c.is_ascii_whitespace()) {
            Some(at) => (&unit[..at], unit[at..].trim()),
            None => (unit, ""),
        };
        let header = header.strip_prefix(':').unwrap_or(header);
        let (header, query) = match header.strip_suffix('?') {
            Some(header) => (header, true),
            None => (header, false),
        };
        let result = match find(header) {
            Some((cmd, n)) => self.execute(cmd, n, query, arg).await,
            None => Err(UNDEFINED_HEADER),
        };
        if let Err(code) = result {
            if code != NOTHING {
                self.error(code);
            }
            // So that the program that asked does not wait for nothing.
            if query {
                let _ = self.answer().write_str("NAN");
            }
        }
    }

    /// Answers `NAN` for each of the queries of a line that is not
    /// executed, so that the program that sent them does not wait for
    /// nothing, as `unit` does for a query that fails.
    async fn refuse(&mut self, queries: u16) {
        if queries == 0 {
            return;
        }
        self.replied = false;
        for _ in 0..queries {
            let _ = self.answer().write_str("NAN");
            self.out.flush().await;
        }
        let _ = self.out.write_char('\n');
        self.out.flush().await;
    }

    /// Executes the commands of a line that came in `session`, as long
    /// as no other program opened the port: a wait, as that of `*WAI`,
    /// ends then, and the commands after it are not for that program.
    async fn line(&mut self, line: &str, session: u32) {
        self.replied = false;
        for unit in line.split(';') {
            if port::session() != session {
                return;
            }
            let unit = unit.trim();
            if !unit.is_empty() {
                self.unit(unit).await;
                self.out.flush().await;
            }
        }
        if self.replied {
            let _ = self.out.write_char('\n');
            self.out.flush().await;
        }
    }
}

/// How long the bytes of a block may take to come, from one to the
/// next. A program that sends fewer than its header says would have the
/// lines after it taken for the table.
const BLOCK_PATIENCE: Duration = Duration::from_secs(2);

/// What a block is: the table of `SOUR:ARB:DATA`, the copy of the
/// calibration of the factory of `CAL:FACT`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Table,
    Factory,
}

/// Where the bytes of a block go.
enum Loader {
    Table(arbitrary::Loader),
    /// Into the start of `FIRST`, which nothing else needs between the
    /// lines: the bytes of the block and those that came. A query of a
    /// frame in the same line, before `CAL:FACT`, writes over them, and
    /// what is there then is no calibration: `Factory::of` refuses it.
    /// `lost` is a byte that `FIRST` did not take, as something else
    /// had it: the block is refused then, since what `FIRST` has is not
    /// what was sent.
    Factory {
        bytes: usize,
        received: usize,
        lost: bool,
    },
}

impl Loader {
    fn new(kind: Kind, bytes: usize) -> Self {
        match kind {
            Kind::Table => Loader::Table(arbitrary::Loader::new(bytes)),
            Kind::Factory => Loader::Factory {
                bytes,
                received: 0,
                lost: false,
            },
        }
    }

    fn complete(&self) -> bool {
        match self {
            Loader::Table(loader) => loader.complete(),
            Loader::Factory {
                bytes, received, ..
            } => received == bytes,
        }
    }

    fn push(&mut self, byte: u8) {
        match self {
            Loader::Table(loader) => loader.push(byte),
            Loader::Factory { received, lost, .. } => {
                if *received < Factory::SIZE {
                    match FIRST.try_lock() {
                        Ok(mut first) => first[*received] = byte,
                        Err(_) => *lost = true,
                    }
                }
                *received += 1;
            }
        }
    }

    /// How the block went, for `Scpi::block`.
    fn finish(self) -> (Kind, Result<usize, arbitrary::Refused>) {
        match self {
            Loader::Table(loader) => (Kind::Table, loader.finish()),
            Loader::Factory {
                bytes,
                received,
                lost,
            } => (
                Kind::Factory,
                if received != bytes || lost {
                    Err(arbitrary::Refused::Short)
                } else if bytes != Factory::SIZE {
                    Err(arbitrary::Refused::Length)
                } else {
                    Ok(bytes)
                },
            ),
        }
    }
}

/// Where the reader of the lines is in a definite-length block of IEEE
/// 488.2, `#<digits><length><bytes>`, as `SOUR:ARB:DATA` takes it. Its
/// bytes do not go into the line, which is executed when its LF comes
/// after them, with `Scpi::block` telling how the block went.
enum Input {
    Text,
    /// After the `#`: the number of digits of the length.
    Digits,
    /// The digits of the length, so many still to come.
    Length {
        left: u32,
        bytes: usize,
    },
    /// The bytes, into the table or the copy of the calibration.
    Data(Loader),
}

/// Empties the table of a block that is refused where no command of the
/// line can tell the generator, and has it put out what that leaves: the
/// offset, while the arbitrary wave plays. The screen is drawn anew too.
async fn refuse_table() {
    arbitrary::clear();
    let _ = remote(Remote::Generator(GeneratorSet::Table(Wave::Arbitrary))).await;
}

/// The longest header that `Header` keeps: `:SOURce:ARBitrary:DATA` is 22.
const HEADER: usize = 32;

/// The unit of the line so far, as far as it can be the header of
/// `SOUR:ARB:DATA`: its first word and whether spaces came after it. It
/// is fed every byte outside a block, also past the `LINE` bytes of a
/// line that is too long, so that a block is found wherever it begins
/// and its bytes are never taken for commands; and so that the queries
/// of a line that is not executed can be counted, to answer each.
struct Header {
    word: [u8; HEADER],
    len: usize,
    /// Spaces came after the word.
    ended: bool,
    /// More came after those, or the word is too long for a header.
    more: bool,
    /// The word, as far as it came, ends with `?`: `Scpi::unit` takes
    /// the unit for a query.
    query: bool,
}

impl Header {
    const NEW: Self = Self {
        word: [0; HEADER],
        len: 0,
        ended: false,
        more: false,
        query: false,
    };

    fn push(&mut self, b: u8) {
        match b {
            b';' | b'\n' => *self = Self::NEW,
            // As `Scpi::unit` has spaces.
            _ if b.is_ascii_whitespace() => self.ended |= self.len > 0,
            _ if self.ended => self.more = true,
            _ if self.len == HEADER => {
                self.more = true;
                self.query = b == b'?';
            }
            _ => {
                self.query = b == b'?';
                self.word[self.len] = b;
                self.len += 1;
            }
        }
    }

    /// Whether a `#` now begins a block, and of which kind: the unit is
    /// the header of `SOUR:ARB:DATA` or of `CAL:FACT` and the spaces
    /// after it. SCPI has a space between a header and its value, so
    /// `SOUR:ARB:DATA#` takes no block.
    fn takes_block(&self) -> Option<Kind> {
        if !self.ended || self.more {
            return None;
        }
        let word = core::str::from_utf8(&self.word[..self.len]).ok()?;
        let header = word.strip_prefix(':').unwrap_or(word);
        match find(header) {
            Some((Cmd::ArbData, _)) => Some(Kind::Table),
            Some((Cmd::Factory, _)) => Some(Kind::Factory),
            _ => None,
        }
    }
}

/// Executes the lines the host sends. Does not return.
#[embassy_executor::task]
pub async fn task() {
    let mut scpi = Scpi::new();
    let mut line = [0u8; LINE];
    let mut len = 0;
    let mut too_long = false;
    let mut input = Input::Text;
    // The blocks begun in the line; more than one refuses it, and so
    // does one whose length cannot be read: `u8::MAX` then.
    let mut blocks = 0u8;
    // The kind of the block begun last, and whether one of them was a
    // table: only then has the table of the generator to be emptied
    // when the line is not executed.
    let mut kind = Kind::Table;
    let mut table = false;
    let mut header = Header::NEW;
    // The queries of the line so far, answered with `NAN` if it is not
    // executed.
    let mut queries = 0u16;
    let mut session = port::session();
    let mut bytes = [0u8; 64];
    loop {
        let (n, now) = if matches!(input, Input::Data(_)) {
            let wait = time::after(BLOCK_PATIENCE);
            match embassy_futures::select::select(port::receive(&mut bytes), wait).await {
                embassy_futures::select::Either::First(received) => received,
                embassy_futures::select::Either::Second(()) => {
                    // The rest of the block did not come: the line is
                    // dropped, and the table with it.
                    if let Input::Data(loader) = core::mem::replace(&mut input, Input::Text) {
                        let _ = loader.finish();
                    }
                    if table {
                        refuse_table().await;
                    }
                    table = false;
                    scpi.error(INVALID_BLOCK);
                    // The queries before the block; what the line has
                    // after it never came.
                    scpi.refuse(queries).await;
                    scpi.block = None;
                    blocks = 0;
                    header = Header::NEW;
                    queries = 0;
                    len = 0;
                    too_long = false;
                    continue;
                }
            }
        } else {
            port::receive(&mut bytes).await
        };
        // What another program left of a line is not for this one.
        if now != session {
            session = now;
            scpi.begin_session();
            // A block of the line, whole or not, that its command will
            // not take now.
            if let Input::Data(loader) = core::mem::replace(&mut input, Input::Text) {
                let _ = loader.finish();
            }
            if blocks > 0 && table {
                refuse_table().await;
            }
            table = false;
            scpi.block = None;
            blocks = 0;
            header = Header::NEW;
            queries = 0;
            len = 0;
            too_long = false;
        }
        // Replies to these bytes go to the program that sent them, or
        // nowhere.
        port::begin_reply(session);
        for (i, &b) in bytes[..n].iter().enumerate() {
            // The bytes of a block, and its header, which stays in the
            // line.
            match &mut input {
                Input::Data(loader) => {
                    loader.push(b);
                    if loader.complete()
                        && let Input::Data(loader) = core::mem::replace(&mut input, Input::Text)
                    {
                        scpi.block = Some(loader.finish());
                    }
                    continue;
                }
                Input::Digits => {
                    input = match b {
                        b'1'..=b'9' => Input::Length {
                            left: u32::from(b - b'0'),
                            bytes: 0,
                        },
                        // `#0`, a block that ends with the line, is not
                        // taken: what is left of it is text, and the
                        // line is not executed, so that none of it is
                        // taken for a command. The table is emptied as
                        // by any refused block.
                        _ => {
                            if table {
                                arbitrary::clear();
                            }
                            scpi.block = Some((kind, Err(arbitrary::Refused::Short)));
                            blocks = u8::MAX;
                            Input::Text
                        }
                    };
                }
                Input::Length { left, bytes } if b.is_ascii_digit() => {
                    *bytes = bytes
                        .saturating_mul(10)
                        .saturating_add(usize::from(b - b'0'));
                    *left -= 1;
                    if *left == 0 {
                        let loader = Loader::new(kind, *bytes);
                        input = if loader.complete() {
                            scpi.block = Some(loader.finish());
                            Input::Text
                        } else {
                            Input::Data(loader)
                        };
                    }
                }
                Input::Length { .. } => {
                    if table {
                        arbitrary::clear();
                    }
                    scpi.block = Some((kind, Err(arbitrary::Refused::Short)));
                    blocks = u8::MAX;
                    input = Input::Text;
                }
                Input::Text if b == b'#' => {
                    if let Some(taken) = header.takes_block() {
                        kind = taken;
                        table |= taken == Kind::Table;
                        blocks = blocks.saturating_add(1);
                        input = Input::Digits;
                    }
                }
                Input::Text => {}
            }
            if b == b';' || b == b'\n' {
                queries = queries.saturating_add(u16::from(header.query));
            }
            header.push(b);
            if b != b'\n' {
                if len < LINE {
                    line[len] = b;
                    len += 1;
                } else {
                    too_long = true;
                }
                continue;
            }
            input = Input::Text;
            scpi.unread = i + 1 < n;
            let refused = if too_long {
                Some(TOO_MUCH_DATA)
            } else if blocks > 1 {
                // `Scpi::block` has the outcome of one block.
                Some(INVALID_BLOCK)
            } else {
                match core::str::from_utf8(&line[..len]) {
                    Ok(text) => {
                        scpi.line(text, session).await;
                        None
                    }
                    Err(_) => Some(INVALID_CHARACTER),
                }
            };
            if let Some(code) = refused {
                scpi.error(code);
                scpi.refuse(queries).await;
            }
            queries = 0;
            // A block that no command took, as the line was not executed:
            // its table, loaded or refused, is not what the generator
            // plays, so none is.
            if scpi.block.take().is_some() && table {
                refuse_table().await;
            }
            table = false;
            blocks = 0;
            len = 0;
            too_long = false;
            // Another program opened the port while the line was
            // executed: the lines that were read with it are dropped.
            if port::session() != session {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Header, RateLimit, Sci, Sci9, number, rate_limit};

    /// What `ACQ:SRAT:MAX` sets, and that the reply of the query, of
    /// now and of before, sets the same limit.
    #[test]
    fn rate_limits() {
        for (text, limit) in [
            ("250e6", RateLimit::Off),
            ("1e9", RateLimit::Off),
            ("2.5e+08", RateLimit::Off),
            ("249e6", RateLimit::Grade100),
            ("2.0e+08", RateLimit::Grade100),
            ("2.2e8", RateLimit::Grade100),
            ("150e6", RateLimit::Grade80),
            ("1.42857143e+08", RateLimit::Grade80),
            ("1.428571e+08", RateLimit::Grade80),
            ("142.857e6", RateLimit::Grade80),
            ("142.9e6", RateLimit::Grade80),
            ("142.8e6", RateLimit::Grade40),
            ("80e6", RateLimit::Grade40),
            ("7.6923077e+07", RateLimit::Grade40),
            ("7.692307e+07", RateLimit::Grade40),
            ("76.923e6", RateLimit::Grade40),
            ("1", RateLimit::Grade40),
            ("0", RateLimit::Grade40),
        ] {
            let asked = number(text, &[], 0).unwrap_or(-1);
            assert!(rate_limit(asked) == limit, "{text}");
        }
        for limit in RateLimit::ALL {
            let reply = format!("{}", Sci9(limit.max_rate(), 0));
            let asked = number(&reply, &[], 0).unwrap_or(-1);
            assert!(rate_limit(asked) == limit, "{reply}");
        }
    }

    #[test]
    fn sci() {
        for (value, exponent, seven, nine) in [
            (0, -3, "0.0e+00", "0.0e+00"),
            (25, -4, "2.5e-03", "2.5e-03"),
            (-1000, -3, "-1.0e+00", "-1.0e+00"),
            (250_000_000, 0, "2.5e+08", "2.5e+08"),
            // 500 MHz / 7 and twice that, 500 MHz / 13, in uSa/s.
            (71_428_571_428_571, -6, "7.142857e+07", "7.14285714e+07"),
            (142_857_142_857_142, -6, "1.428571e+08", "1.42857143e+08"),
            (38_461_538_461_538, -6, "3.846154e+07", "3.84615385e+07"),
            (142_857_143, 0, "1.428571e+08", "1.42857143e+08"),
            (200_000, -6, "2.0e-01", "2.0e-01"),
            // Rounding that gives a digit more.
            (99_999_996, -1, "1.0e+07", "9.9999996e+06"),
            (-9_999_999_996, 0, "-1.0e+10", "-1.0e+10"),
            (i64::MAX, 0, "9.223372e+18", "9.22337204e+18"),
            (i64::MIN, 0, "-9.223372e+18", "-9.22337204e+18"),
        ] {
            assert_eq!(format!("{}", Sci(value, exponent)), seven);
            assert_eq!(format!("{}", Sci9(value, exponent)), nine);
        }
    }

    /// The queries `Header` counts in `line`, as the task does.
    fn queries(line: &[u8]) -> u16 {
        let mut header = Header::NEW;
        let mut queries = 0;
        for &b in line {
            if b == b';' || b == b'\n' {
                queries += u16::from(header.query);
            }
            header.push(b);
        }
        queries
    }

    #[test]
    fn query_count() {
        let long = [[b'S'; 40].as_slice(), b"?\n"].concat();
        for (line, n) in [
            (&b"*IDN?\n"[..], 1),
            (b"*IDN?\r\n", 1),
            (b"  :CHAN1:SCAL?  \n", 1),
            (b"*IDN?;*OPC?;MEAS:ITEM? VPP,CHAN1\n", 3),
            (b"*IDN?;;*RST;TIM:SCAL 1e-3\n", 1),
            (b"*RST\n", 0),
            (b"SOUR:ARB:DATA #0;OUTP?\n", 1),
            (b"\xff*IDN?\n", 1),
            (b"TIM:SCAL ?\n", 0),
            (b"\n", 0),
            (&long, 1),
        ] {
            assert_eq!(queries(line), n, "{}", line.escape_ascii());
        }
    }

    /// Whether `Header` takes a block at the `#` after `before`.
    fn takes(before: &[u8]) -> bool {
        let mut header = Header::NEW;
        for &b in before {
            header.push(b);
        }
        header.takes_block() == Some(super::Kind::Table)
    }

    /// `CAL:FACT` takes a block of its own kind, its query and the
    /// commands under it none.
    #[test]
    fn header_of_the_factory_copy() {
        let kind = |before: &[u8]| {
            let mut header = Header::NEW;
            for &b in before {
                header.push(b);
            }
            header.takes_block()
        };
        assert_eq!(kind(b"CAL:FACT "), Some(super::Kind::Factory));
        assert_eq!(kind(b":CALibrate:FACTory  "), Some(super::Kind::Factory));
        assert_eq!(kind(b"CAL:FACT? "), None);
        assert_eq!(kind(b"CAL:FACT:CLE "), None);
        assert_eq!(kind(b"CAL:FACT:STOC "), None);
        assert_eq!(kind(b"CAL:FACT"), None);
    }

    #[test]
    fn header() {
        for before in [
            &b"SOUR:ARB:DATA "[..],
            b":SOUR:ARB:DATA ",
            b"   SOUR:ARB:DATA  ",
            b"SOURce:ARBitrary:DATA ",
            b"sour:arb:data ",
            b"SOUR:ARB:DATA\t",
            b"SOUR:ARB:DATA\r",
            b"SOUR:ARB:DATA\x0c",
            b"*CLS;SOUR:ARB:DATA ",
            b"OUTP ON; SOUR:ARB:DATA ",
        ] {
            assert!(takes(before), "{}", before.escape_ascii());
        }
        let long = [b'S'; 33];
        for before in [
            &b"SOUR:ARB:DATA"[..],
            b":SOUR:ARB:DATA",
            b"SOUR:ARB:DATA? ",
            b"SOUR:ARB:DATA x ",
            b"SOUR:ARB:POIN ",
            b"SOUR:ARB:DATA \n",
            b"OUTP ON ",
            b"",
            &long,
        ] {
            assert!(!takes(before), "{}", before.escape_ascii());
        }
    }
}
