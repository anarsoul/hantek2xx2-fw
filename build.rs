//! Puts `memory.x` where the linker finds it, passes cortex-m-rt's
//! linker script and makes the version of the firmware, `FW_VERSION`.
//! With the feature `fpga-load` it gets the gateware from the release of
//! hantek2xx2-gw, checks it and puts it where `src/gateware.rs` takes it
//! from. Without that feature it needs no network.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(feature = "fpga-load")]
#[path = "src/bitstream.rs"]
mod bitstream;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // Not for the virtual device on the computer.
    if env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "none") {
        link();
    }

    #[cfg(feature = "fpga-load")]
    gateware();

    version();
}

fn link() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::copy("memory.x", out.join("memory.x")).unwrap();
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rerun-if-changed=memory.x");

    println!("cargo:rustc-link-arg-bins=--nmagic");
    println!("cargo:rustc-link-arg-bins=-Tlink.x");
}

/// The gateware of the image, `gateware.bin`: `third.bit` of the release of
/// hantek2xx2-gw in `fpga/third.release`, or the file that `FPGA_LOAD_BIT`
/// names. No build with one that `bitstream::check` refuses.
#[cfg(feature = "fpga-load")]
fn gateware() {
    println!("cargo:rerun-if-env-changed=FPGA_LOAD_BIT");
    let release = Release::read();
    let path = match env::var_os("FPGA_LOAD_BIT") {
        Some(path) => PathBuf::from(path),
        None => release.file(),
    };
    println!("cargo:rerun-if-changed={}", path.display());
    let file = fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    bitstream::check(&file).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("gateware.bin"), &file).unwrap();
    // `gateware::GENERATOR`: the one design that works a generator.
    if sha256(&file) == release.sha256 {
        println!("cargo:rustc-env=GATEWARE_GENERATOR=1");
    }
}

#[cfg(feature = "fpga-load")]
struct Release {
    tag: String,
    sha256: String,
}

#[cfg(feature = "fpga-load")]
impl Release {
    fn read() -> Self {
        const FILE: &str = "fpga/third.release";
        println!("cargo:rerun-if-changed={FILE}");
        let text = fs::read_to_string(FILE).unwrap_or_else(|e| panic!("{FILE}: {e}"));
        let value = |name: &str| {
            text.lines()
                .filter_map(|line| line.split_once(' '))
                .find(|(key, _)| *key == name)
                .unwrap_or_else(|| panic!("{FILE}: no line \"{name}\""))
                .1
                .trim()
                .to_string()
        };
        Self {
            tag: value("tag"),
            sha256: value("sha256"),
        }
    }

    /// The path of `third.bit` of this release, downloaded if it is not
    /// there yet. Only a file with the SHA-256 of the release gets there.
    fn file(&self) -> PathBuf {
        let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
        let dir = root.join("target/fpga").join(&self.tag);
        let path = dir.join("third.bit");
        if fs::read(&path).is_ok_and(|file| sha256(&file) == self.sha256) {
            return path;
        }

        let url = format!(
            "https://github.com/anarsoul/hantek2xx2-gw/releases/download/{}/third.bit",
            self.tag
        );
        fs::create_dir_all(&dir).unwrap();
        // Another build may do the same at this moment.
        let part = dir.join(format!("third.bit.{}", std::process::id()));
        let done = Command::new("curl")
            .args(["--fail", "--silent", "--show-error", "--location"])
            .args(["--proto", "=https", "--max-time", "120", "--output"])
            .arg(&part)
            .arg(&url)
            .output();
        let error = match done {
            Ok(output) if output.status.success() => None,
            Ok(output) => Some(String::from_utf8_lossy(&output.stderr).trim().to_string()),
            Err(e) => Some(format!("curl: {e}")),
        };
        if let Some(error) = error {
            let _ = fs::remove_file(&part);
            panic!(
                "{url} was not downloaded: {error}\n\
                 Without a network put that file at {}, or name a gateware with FPGA_LOAD_BIT.",
                path.display()
            );
        }
        let found = sha256(&fs::read(&part).unwrap());
        if found != self.sha256 {
            let _ = fs::remove_file(&part);
            panic!(
                "{url} has the SHA-256 {found}, and fpga/third.release has {}. \
                 It is not the file that was tried: do not load it.",
                self.sha256
            );
        }
        fs::rename(&part, &path).unwrap();
        path
    }
}

#[cfg(feature = "fpga-load")]
fn sha256(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let sum = Sha256::digest(data);
    sum.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// What git prints, trimmed, or nothing if it fails or is not there.
fn git(arguments: &[&str]) -> Option<String> {
    let output = Command::new("git").args(arguments).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// The version is what `git describe` says: the last tag, the number of
/// commits since and the commit, as `v0.1.0-12-g4a513f1`, the tag alone
/// when it is the commit that is built, and the commit alone while
/// there is no tag. A `+` at the end tells that the files were not as
/// committed; `-dirty` would not fit into a row of the settings list
/// (`ui::text::LABEL`). Without git, as from an archive of the sources,
/// it is the version of `Cargo.toml`.
fn version() {
    let version = git(&["describe", "--tags", "--always", "--dirty=+", "--abbrev=7"])
        .unwrap_or_else(|| env::var("CARGO_PKG_VERSION").unwrap());
    println!("cargo:rustc-env=FW_VERSION={version}");

    // Made anew when the commit, a tag or a file may be another. With
    // `rerun-if-changed` cargo no longer does that for every file of
    // the package by itself.
    for path in ["src", "Cargo.toml", "Cargo.lock"] {
        println!("cargo:rerun-if-changed={path}");
    }
    if let Some(dir) = git(&["rev-parse", "--git-dir"]) {
        let dir = Path::new(&dir);
        watch(dir, &["HEAD", "index", "refs", "packed-refs"]);
    }
    // The refs are with the main repository when this is a worktree.
    if let Some(dir) = git(&["rev-parse", "--git-common-dir"]) {
        let dir = Path::new(&dir);
        watch(dir, &["refs", "packed-refs"]);
    }
}

/// Has cargo run this again when one of the files changes. One that is
/// not there, as `packed-refs` often, is left out: cargo would take it
/// for changed at every build.
fn watch(dir: &Path, names: &[&str]) {
    for name in names {
        let path = dir.join(name);
        if path.exists() {
            println!("cargo:rerun-if-changed={}", path.display());
        }
    }
}
