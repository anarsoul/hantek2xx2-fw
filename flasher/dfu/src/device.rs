//! Hantek's bootloader on USB: ST's DfuSe, `0483:df11`, interface 0,
//! alternate setting 0 for the internal flash. See "The bootloader as a
//! USB device" in `docs/bootloader.md`; the requests are those of the DFU
//! specification 1.1 and of ST's AN3156.

use std::cell::Cell;
use std::time::{Duration, Instant};

use nusb::descriptors::language_id::US_ENGLISH;
use nusb::transfer::{ControlIn, ControlOut, ControlType, Recipient, TransferError};
use nusb::{DeviceInfo, Interface, MaybeFuture};

use crate::file::{PRODUCT, VENDOR};
use crate::layout::{Layout, PAGE};
use crate::{Error, Flash};

const DNLOAD: u8 = 1;
const UPLOAD: u8 = 2;
const GETSTATUS: u8 = 3;
const CLRSTATUS: u8 = 4;
const ABORT: u8 = 6;

const STATE_IDLE: u8 = 2;
const STATE_DNLOAD_SYNC: u8 = 3;
const STATE_DNBUSY: u8 = 4;
const STATE_DNLOAD_IDLE: u8 = 5;
const STATE_ERROR: u8 = 10;

/// DfuSe's commands, sent as a download of block 0.
const SET_ADDRESS: u8 = 0x21;
const ERASE: u8 = 0x41;

/// The class and subclass of a DFU interface.
const CLASS: u8 = 0xfe;
const SUBCLASS: u8 = 1;
/// The type of the DFU functional descriptor.
const FUNCTIONAL: u8 = 0x21;

const TIMEOUT: Duration = Duration::from_secs(5);
/// The longest an erase or a write may keep the bootloader busy.
const BUSY_LIMIT: Duration = Duration::from_secs(10);

/// The step between blocks of an upload or a download, which the
/// bootloader has as a constant: a block `n` is at `(n - 2) * 1024`
/// from the pointer.
const STRIDE: u32 = 1024;

/// The block number that is at `address` from the pointer, if the
/// pointer is known and is the start of the page of `address`, as after
/// the erase of that page.
fn block_number(pointer: Option<u32>, address: u32) -> Option<u16> {
    let pointer = pointer?;
    if pointer != address / PAGE * PAGE {
        return None;
    }
    let offset = address - pointer;
    if !offset.is_multiple_of(STRIDE) {
        return None;
    }
    u16::try_from(offset / STRIDE + 2).ok()
}

/// A device in DFU mode, found and not yet opened.
pub struct Found {
    info: DeviceInfo,
}

/// The devices in DFU mode on the bus.
pub fn list() -> Result<Vec<Found>, Error> {
    let devices = nusb::list_devices().wait().map_err(usb)?;
    Ok(devices
        .filter(|info| info.vendor_id() == VENDOR && info.product_id() == PRODUCT)
        .map(|info| Found { info })
        .collect())
}

impl Found {
    /// Where the device is, as `--device` takes it: the bus and the
    /// address on it.
    pub fn location(&self) -> String {
        format!("{}:{}", self.info.bus_id(), self.info.device_address())
    }

    /// The product string, where the system has it without asking the
    /// device.
    pub fn product(&self) -> Option<&str> {
        self.info.product_string()
    }

    pub fn open(&self) -> Result<Dfu, Error> {
        Dfu::open(&self.info)
    }
}

/// What the bootloader says of itself.
#[derive(Clone, Debug)]
pub struct Description {
    /// The names of the alternate settings, in their order.
    pub alternates: Vec<String>,
    /// The device version, `bcdDevice`.
    pub version: u16,
    /// The largest transfer, from the functional descriptor.
    pub transfer_size: u16,
}

/// The bootloader, opened, in the idle state.
pub struct Dfu {
    interface: Interface,
    layout: Layout,
    description: Description,
    /// The address pointer of the bootloader, where it is known: set by
    /// a set address and by an erase, kept by everything else.
    pointer: Cell<Option<u32>>,
}

fn usb(error: nusb::Error) -> Error {
    use nusb::ErrorKind;
    let hint = match error.kind() {
        ErrorKind::PermissionDenied if cfg!(target_os = "linux") => {
            " Install the udev rule flasher/60-hantek2xx2-dfu.rules, or run as root."
        }
        ErrorKind::Busy => " Another program has the device open.",
        ErrorKind::Unsupported | ErrorKind::NotFound if cfg!(windows) => {
            " Install the WinUSB driver for the device with Zadig."
        }
        _ => "",
    };
    Error::Usb(format!("{error}.{hint}"))
}

fn transfer(error: TransferError) -> Error {
    Error::Usb(format!("A USB transfer failed: {error}."))
}

/// The DFU status codes, as the specification names them.
fn status_text(status: u8) -> &'static str {
    match status {
        0x01 => "the file is not for this device (errTARGET)",
        0x02 => "the file failed a check (errFILE)",
        0x03 => "the device cannot write the memory (errWRITE)",
        0x04 => "the erase failed (errERASE)",
        0x05 => "the memory is not blank after the erase (errCHECK_ERASED)",
        0x06 => "the write failed (errPROG)",
        0x07 => "the memory did not verify (errVERIFY)",
        0x08 => "the address is out of range (errADDRESS)",
        0x09 => "the download ended too early (errNOTDONE)",
        0x0a => "the firmware is corrupt (errFIRMWARE)",
        0x0b => "a vendor error (errVENDOR)",
        0x0c => "an unexpected USB reset (errUSBR)",
        0x0d => "an unexpected power-on reset (errPOR)",
        0x0e => "an unknown error (errUNKNOWN)",
        0x0f => "an unexpected request (errSTALLEDPKT)",
        _ => "an undefined status",
    }
}

#[derive(Clone, Copy, Debug)]
struct Status {
    status: u8,
    poll: Duration,
    state: u8,
}

impl Dfu {
    fn open(info: &DeviceInfo) -> Result<Dfu, Error> {
        let device = info.open().wait().map_err(usb)?;
        // macOS chooses a configuration only for a device a driver of its
        // own takes: until one is set, there is no interface to claim.
        if device.active_configuration().is_err()
            && let Some(value) = device
                .configurations()
                .next()
                .map(|c| c.configuration_value())
        {
            device.set_configuration(value).wait().map_err(usb)?;
        }
        let config = device
            .active_configuration()
            .map_err(|e| Error::Device(format!("The device has no configuration: {e}.")))?;

        let mut number = None;
        let mut names = Vec::new();
        for alt in config.interface_alt_settings() {
            if alt.class() != CLASS || alt.subclass() != SUBCLASS {
                continue;
            }
            if *number.get_or_insert(alt.interface_number()) != alt.interface_number() {
                continue;
            }
            let name = match alt.string_index() {
                Some(index) => device
                    .get_string_descriptor(index, US_ENGLISH, TIMEOUT)
                    .wait()
                    .map_err(|e| {
                        Error::Device(format!(
                            "The name of alternate setting {} cannot be read: {e}.",
                            alt.alternate_setting()
                        ))
                    })?,
                None => String::new(),
            };
            // The names end with the NUL of a C string: see `Layout::parse`.
            names.push((
                alt.alternate_setting(),
                name.trim_end_matches('\0').to_owned(),
            ));
        }
        let Some(number) = number else {
            return Err(Error::Device("The device has no DFU interface.".into()));
        };
        names.sort_by_key(|(alt, _)| *alt);
        let alternates: Vec<String> = names.into_iter().map(|(_, name)| name).collect();

        // The functional descriptor follows the interface descriptors.
        let functional = config
            .descriptors()
            .find(|d| d.descriptor_type() == FUNCTIONAL && d.descriptor_len() >= 7)
            .ok_or_else(|| Error::Device("The device has no DFU functional descriptor.".into()))?;
        let bytes = functional.as_bytes();
        let transfer_size = u16::from_le_bytes([bytes[5], bytes[6]]);
        // The bootloader finds the address of a block with a step of
        // 1024 bytes of its own, whatever it says the size is.
        if transfer_size != STRIDE as u16 {
            return Err(Error::Device(format!(
                "The bootloader gives a transfer size of {transfer_size} bytes; \
                 that of the scope is {STRIDE}."
            )));
        }

        let layout = Layout::parse(alternates.first().map_or("", String::as_str))?;
        layout.check()?;

        let interface = device
            .detach_and_claim_interface(number)
            .wait()
            .map_err(usb)?;
        if interface.get_alt_setting() != 0 {
            interface.set_alt_setting(0).wait().map_err(usb)?;
        }
        let dfu = Dfu {
            interface,
            layout,
            description: Description {
                alternates,
                version: info.device_version(),
                transfer_size,
            },
            pointer: Cell::new(None),
        };
        dfu.to_idle()?;
        Ok(dfu)
    }

    pub fn description(&self) -> &Description {
        &self.description
    }

    fn out(&self, request: u8, value: u16, data: &[u8]) -> Result<(), Error> {
        self.interface
            .control_out(
                ControlOut {
                    control_type: ControlType::Class,
                    recipient: Recipient::Interface,
                    request,
                    value,
                    index: self.interface.interface_number() as u16,
                    data,
                },
                TIMEOUT,
            )
            .wait()
            .map_err(transfer)
    }

    fn input(&self, request: u8, value: u16, length: u16) -> Result<Vec<u8>, Error> {
        self.interface
            .control_in(
                ControlIn {
                    control_type: ControlType::Class,
                    recipient: Recipient::Interface,
                    request,
                    value,
                    index: self.interface.interface_number() as u16,
                    length,
                },
                TIMEOUT,
            )
            .wait()
            .map_err(transfer)
    }

    fn status(&self) -> Result<Status, Error> {
        let reply = self.input(GETSTATUS, 0, 6)?;
        if reply.len() < 6 {
            return Err(Error::Device("The device gave a short status.".into()));
        }
        Ok(Status {
            status: reply[0],
            poll: Duration::from_millis(
                u32::from_le_bytes([reply[1], reply[2], reply[3], 0]) as u64
            ),
            state: reply[4],
        })
    }

    /// Brings the bootloader to the idle state from wherever it is: after
    /// an error, a download or an upload.
    fn to_idle(&self) -> Result<(), Error> {
        let status = self.status()?;
        if status.state == STATE_ERROR {
            self.out(CLRSTATUS, 0, &[])?;
        } else if status.state != STATE_IDLE {
            self.out(ABORT, 0, &[])?;
        }
        let status = self.status()?;
        if status.state != STATE_IDLE {
            return Err(Error::Device(format!(
                "The bootloader does not go idle: it is in state {}.",
                status.state
            )));
        }
        Ok(())
    }

    /// Waits for the end of what the last download started: the erase or
    /// the write takes place while the bootloader says it is busy.
    fn finish(&self) -> Result<(), Error> {
        let since = Instant::now();
        loop {
            let status = self.status()?;
            if status.status != 0 {
                let _ = self.out(CLRSTATUS, 0, &[]);
                return Err(Error::Device(format!(
                    "The bootloader reports that {}.",
                    status_text(status.status)
                )));
            }
            match status.state {
                STATE_DNLOAD_IDLE | STATE_IDLE => return Ok(()),
                _ if since.elapsed() > BUSY_LIMIT => {
                    return Err(Error::Device("The bootloader stays busy.".into()));
                }
                // The download is taken in at the request for the status,
                // which tells the time to wait for it.
                STATE_DNLOAD_SYNC | STATE_DNBUSY => {
                    std::thread::sleep(status.poll.max(Duration::from_millis(1)))
                }
                other => {
                    return Err(Error::Device(format!(
                        "The bootloader went into the unexpected state {other}."
                    )));
                }
            }
        }
    }

    fn command(&self, data: &[u8]) -> Result<(), Error> {
        self.out(DNLOAD, 0, data)?;
        self.finish()
    }

    fn set_address(&self, address: u32) -> Result<(), Error> {
        let mut data = [SET_ADDRESS, 0, 0, 0, 0];
        data[1..].copy_from_slice(&address.to_le_bytes());
        self.pointer.set(None);
        self.command(&data)?;
        self.pointer.set(Some(address));
        Ok(())
    }
}

impl Flash for Dfu {
    fn layout(&self) -> &Layout {
        &self.layout
    }

    fn block(&self) -> u32 {
        self.description.transfer_size as u32
    }

    fn read(
        &mut self,
        address: u32,
        length: u32,
        progress: &mut dyn FnMut(u32),
    ) -> Result<Vec<u8>, Error> {
        self.layout.readable(address, length)?;
        let block = self.block();
        self.set_address(address)?;
        // An upload starts from the idle state.
        self.out(ABORT, 0, &[])?;
        let mut data = Vec::with_capacity(length as usize);
        let mut number: u16 = 2;
        while (data.len() as u32) < length {
            let size = block.min(length - data.len() as u32);
            let reply = self.input(UPLOAD, number, size as u16)?;
            if reply.len() as u32 != size {
                return Err(Error::Device(format!(
                    "The bootloader gave {} bytes at {:#010x} where {size} were asked for.",
                    reply.len(),
                    address + data.len() as u32
                )));
            }
            data.extend_from_slice(&reply);
            number = number
                .checked_add(1)
                .ok_or_else(|| Error::Refused("A read of this length is not possible.".into()))?;
            progress(data.len() as u32);
        }
        // A block shorter than the transfer size ends the upload by
        // itself; a full one leaves the bootloader in the upload state.
        self.to_idle()?;
        Ok(data)
    }

    fn erase(&mut self, address: u32) -> Result<(), Error> {
        // The one place an erase is sent: never a page of the bootloader,
        // never a mass erase (the command without an address).
        self.layout.writable(address, PAGE)?;
        if !address.is_multiple_of(PAGE) {
            return Err(Error::Refused(format!(
                "{address:#010x} is not the start of a page."
            )));
        }
        let mut data = [ERASE, 0, 0, 0, 0];
        data[1..].copy_from_slice(&address.to_le_bytes());
        // The erase sets the pointer to its address too.
        self.pointer.set(None);
        self.command(&data)?;
        self.pointer.set(Some(address));
        Ok(())
    }

    fn write(&mut self, address: u32, data: &[u8]) -> Result<(), Error> {
        // The one place a write is sent.
        self.layout.writable(address, data.len() as u32)?;
        if data.len() as u32 > self.block() {
            return Err(Error::Refused(
                "A block is larger than the transfer size.".into(),
            ));
        }
        // After the erase of its page, a block is written without a set
        // address: that is a wait of 100 ms less.
        let number = match block_number(self.pointer.get(), address) {
            Some(number) => number,
            None => {
                self.set_address(address)?;
                2
            }
        };
        self.out(DNLOAD, number, data)?;
        self.finish()
    }

    fn leave(&mut self) -> Result<(), Error> {
        self.set_address(crate::layout::APP_START)?;
        self.out(DNLOAD, 2, &[])?;
        // The bootloader leaves at this request, or right after it: what
        // it answers, if anything, does not matter.
        let _ = self.status();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_from_the_pointer() {
        assert_eq!(block_number(None, 0x0800_5000), None);
        assert_eq!(block_number(Some(0x0800_5000), 0x0800_5000), Some(2));
        assert_eq!(block_number(Some(0x0800_5000), 0x0800_5400), Some(3));
        assert_eq!(block_number(Some(0x0800_5000), 0x0800_5200), None);
        // Not the page of the address: a set address first.
        assert_eq!(block_number(Some(0x0800_5000), 0x0800_5800), None);
        assert_eq!(block_number(Some(0x0800_5800), 0x0800_5000), None);
        assert_eq!(block_number(Some(0x0800_0000), 0x0800_5000), None);
    }
}
