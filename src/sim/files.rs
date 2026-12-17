//! What the virtual device keeps between two runs: where the files are,
//! and the signals at the inputs. The flash is in `flash.rs`.

use std::ffi::OsString;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use super::signal::Signal;

/// The files of a virtual device. Without one, that is not kept.
#[derive(Debug, Default, PartialEq)]
pub struct Files {
    pub flash: Option<PathBuf>,
    pub signals: Option<PathBuf>,
}

impl Files {
    /// Those of a run that has none in its options. A 2C72 and a 2D72 are
    /// two devices, each with its own.
    pub fn own(generator: bool, variable: impl Fn(&str) -> Option<OsString>) -> Option<Self> {
        let folder = state_folder(variable)?
            .join("hantek2xx2-fw")
            .join(if generator { "2d72" } else { "2c72" });
        Some(Self {
            flash: Some(folder.join("flash.bin")),
            signals: Some(folder.join("signals.txt")),
        })
    }
}

/// Where programs keep such files on this system, from the environment
/// variables.
fn state_folder(variable: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    // A relative path there is to be ignored, says the specification of
    // XDG; an empty one is relative.
    let folder = |name| {
        variable(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    if cfg!(windows) {
        folder("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        folder("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        folder("XDG_STATE_HOME").or_else(|| folder("HOME").map(|home| home.join(".local/state")))
    }
}

/// Writes a file whole or not at all: under another name first. Makes its
/// folder.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    // A link stays one: the file it leads to is replaced.
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.into());
    let mut new = path.clone().into_os_string();
    new.push(".new");
    fs::write(&new, bytes)?;
    fs::rename(&new, &path)
}

/// The signals of CH1 and CH2, a line each, as `--ch1` takes them. `None`
/// if there is no file yet.
pub fn read_signals(path: &Path) -> Result<Option<[Signal; 2]>, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let signals = text
        .lines()
        .map(str::parse)
        .collect::<Result<Vec<Signal>, _>>()?;
    match signals[..] {
        [ch1, ch2] => Ok(Some([ch1, ch2])),
        _ => Err("not two signals".into()),
    }
}

pub fn write_signals(path: &Path, [ch1, ch2]: [Signal; 2]) -> io::Result<()> {
    write(path, format!("{ch1}\n{ch2}\n").as_bytes())
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A folder for the files of a test, not there yet.
    pub fn folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("hantek2xx2-fw-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        folder
    }

    #[test]
    #[cfg(all(unix, not(target_os = "macos")))]
    fn place() {
        let with = |state: Option<&'static str>, home: Option<&'static str>| {
            let own = Files::own(true, move |name| match name {
                "XDG_STATE_HOME" => state.map(Into::into),
                "HOME" => home.map(Into::into),
                _ => None,
            });
            own.map(|files| files.flash.unwrap())
        };
        let at_home = Some("/home/a/.local/state/hantek2xx2-fw/2d72/flash.bin".into());
        assert_eq!(with(None, Some("/home/a")), at_home);
        assert_eq!(with(Some(""), Some("/home/a")), at_home);
        assert_eq!(
            with(Some("/state"), Some("/home/a")),
            Some("/state/hantek2xx2-fw/2d72/flash.bin".into())
        );
        assert_eq!(with(None, None), None);
    }

    #[test]
    fn signals_are_kept() {
        let folder = folder("signals");
        let path = folder.join("a").join("signals.txt");
        assert_eq!(read_signals(&path), Ok(None));
        for text in [["sine,1234.5,0.3,-1", "off"], ["pdm,1.8", "out"]] {
            let signals = text.map(|text| text.parse().unwrap());
            write_signals(&path, signals).unwrap();
            assert_eq!(read_signals(&path), Ok(Some(signals)));
        }
        for text in ["", "off\n", "off\nramp\n", "off\noff\noff\n"] {
            fs::write(&path, text).unwrap();
            assert!(read_signals(&path).is_err(), "{text}");
        }
        fs::remove_dir_all(folder).unwrap();
    }
}
