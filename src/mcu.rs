//! Which make of processor this is. Not every unit has an STM32 from ST,
//! and they differ: see `docs/clones.md`. The test is the one of the stock
//! firmware, on the identification registers of the CoreSight ROM table.

/// The four kinds the stock firmware tells apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Kind 0: STMicroelectronics, or anything not known.
    St,
    /// Kind 1: ARM's own JEP106 code left in the table.
    Arm,
    /// Kind 2: GigaDevice.
    GigaDevice,
    /// Kind 3: no JEP106 code at all. Its internal reference is 0.8 V.
    NoJep106,
}

#[derive(Clone, Copy, Debug)]
pub struct Mcu {
    /// The number the stock firmware prints as `j_id`.
    pub j_id: u32,
    pub kind: Kind,
}

pub fn detect() -> Mcu {
    let [pidr0, pidr1, pidr2, pidr4] = registers();

    let j_id = if pidr2 & 0x08 != 0 {
        (pidr4 & 0x0f) << 8 | (pidr2 & 0x07) << 5 | (pidr1 & 0xff) >> 3 | 1
    } else {
        (pidr2 == 0x05 && pidr1 == 0x54 && pidr0 == 0xab) as u32
    };

    let kind = match j_id {
        0x477 => Kind::Arm,
        0x7a3 => Kind::GigaDevice,
        1 => Kind::NoJep106,
        _ => Kind::St,
    };

    Mcu { j_id, kind }
}

/// PIDR0, 1, 2 and 4 of the ROM table.
#[cfg(target_os = "none")]
fn registers() -> [u32; 4] {
    [0xe00f_ffe0, 0xe00f_ffe4, 0xe00f_ffe8, 0xe00f_ffd0].map(|address: usize| {
        // SAFETY: read-only registers every Cortex-M3 has.
        unsafe { (address as *const u32).read_volatile() }
    })
}

/// Those of an STM32F103VE from ST, for the virtual device.
#[cfg(not(target_os = "none"))]
fn registers() -> [u32; 4] {
    [0x14, 0x04, 0x0a, 0x00]
}
