//! What the window remembers between runs: whether a backup was made, and
//! whether the user chose to write without one. A file of lines
//! `name = true`, in the folder for settings of the system, written as
//! soon as something changes.

use std::path::PathBuf;

const NAME: &str = "hantek-flash-gui";

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Config {
    /// A backup was saved to a file by this program.
    pub backup_made: bool,
    /// The user chose to write without a backup: the window does not ask
    /// again.
    pub write_without_backup: bool,
}

impl Config {
    /// The saved one, or the default if there is none or it cannot be
    /// read.
    pub fn load() -> Config {
        path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .map_or_else(Config::default, |text| Config::parse(&text))
    }

    /// Saves it; the error says why it could not be.
    pub fn save(&self) -> Result<(), String> {
        let path = path().ok_or("There is no folder for the settings.")?;
        let failed = |e: std::io::Error| format!("{}: {e}", path.display());
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(failed)?;
        }
        // Written beside it and renamed, so that a crash leaves the old
        // file or the new one.
        let new = path.with_extension("new");
        std::fs::write(&new, self.text()).map_err(failed)?;
        std::fs::rename(&new, &path).map_err(failed)
    }

    /// Lines it does not know, and values other than `true`, are left out.
    fn parse(text: &str) -> Config {
        let mut config = Config::default();
        for line in text.lines() {
            let Some((name, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim() == "true";
            match name.trim() {
                "backup_made" => config.backup_made = value,
                "write_without_backup" => config.write_without_backup = value,
                _ => {}
            }
        }
        config
    }

    fn text(&self) -> String {
        format!(
            "backup_made = {}\nwrite_without_backup = {}\n",
            self.backup_made, self.write_without_backup
        )
    }
}

/// The file: in `$XDG_CONFIG_HOME` or `~/.config` on Linux,
/// `~/Library/Application Support` on macOS, `%APPDATA%` on Windows.
fn path() -> Option<PathBuf> {
    use std::env::{home_dir, var_os};
    let absolute = |p: PathBuf| p.is_absolute().then_some(p);
    let folder = if cfg!(windows) {
        var_os("APPDATA").map(PathBuf::from).and_then(absolute)
    } else if cfg!(target_os = "macos") {
        home_dir().map(|home| home.join("Library").join("Application Support"))
    } else {
        var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .and_then(absolute)
            .or_else(|| home_dir().map(|home| home.join(".config")))
    }?;
    Some(folder.join(NAME).join("config"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        for backup_made in [false, true] {
            for write_without_backup in [false, true] {
                let config = Config {
                    backup_made,
                    write_without_backup,
                };
                assert_eq!(Config::parse(&config.text()), config);
            }
        }
    }

    #[test]
    fn unknown_and_broken_lines() {
        let config =
            Config::parse("other = true\nbackup_made=true\nnonsense\nwrite_without_backup = yes\n");
        assert_eq!(
            config,
            Config {
                backup_made: true,
                write_without_backup: false
            }
        );
        assert_eq!(Config::parse(""), Config::default());
    }
}
