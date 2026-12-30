//! Puts `memory.x` where the linker finds it, passes cortex-m-rt's
//! linker script and makes the version of the firmware, `FW_VERSION`.
//! It checks the gateware, `fpga/third.bit`, packs it and puts it where
//! `src/gateware.rs` takes it from.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "src/bitstream.rs"]
mod bitstream;
#[path = "src/unpack.rs"]
mod unpack;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // Not for the virtual device on the computer.
    if env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "none") {
        link();
    }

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

/// The gateware of the image, `gateware.bin`: `fpga/third.bit`, packed. No
/// build with one that `bitstream::check` refuses.
fn gateware() {
    const FILE: &str = "fpga/third.bit";
    println!("cargo:rerun-if-changed={FILE}");
    let file = fs::read(FILE).unwrap_or_else(|e| panic!("{FILE}: {e}"));
    bitstream::check(&file).unwrap_or_else(|e| panic!("{FILE}: {e}"));
    let packed = bitstream::pack(&file);
    // What the FPGA gets is what was checked.
    assert!(unpack::unpack(&packed).eq(file), "{FILE}: packed wrong");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("gateware.bin"), packed).unwrap();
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
/// there is no tag. The tag of a pre-release, as `v0.1.0-rc1`, counts
/// only on its own commit, and there only without the tag of a release:
/// `v0.1.0-rc1-12-g4a513f1` would not fit either. `tools/version.sh`
/// does the same for the names of the files. A `+` at the end tells that the files were not as
/// committed; `-dirty` would not fit into a row of the settings list
/// (`ui::text::LABEL`). Without git, as from an archive of the sources,
/// it is the version of `Cargo.toml`.
fn version() {
    const RELEASES: &str = "--exclude=*-rc*";
    let describe = |arguments: &[&str]| {
        git(&[&["describe", "--tags", "--dirty=+"], arguments].concat())
    };
    let version = describe(&["--exact-match", RELEASES])
        .or_else(|| describe(&["--exact-match"]))
        .or_else(|| describe(&["--always", "--abbrev=7", RELEASES]))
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
