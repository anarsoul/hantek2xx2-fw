//! Puts `memory.x` where the linker finds it, passes cortex-m-rt's
//! linker script and makes the version of the firmware, `FW_VERSION`.
//! With the feature `fpga-load` it checks the gateware and puts it where
//! `src/gateware.rs` takes it from.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "src/bitstream.rs"]
mod bitstream;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // Not for the virtual device on the computer.
    if env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "none") {
        link();
    }

    if env::var_os("CARGO_FEATURE_FPGA_LOAD").is_some() {
        gateware();
    }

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

/// The part of the bitstream that goes to the FPGA, into `gateware.bin`.
/// No build with one that `bitstream::check` refuses.
fn gateware() {
    println!("cargo:rerun-if-env-changed=FPGA_LOAD_BIT");
    let path = env::var("FPGA_LOAD_BIT").unwrap_or_else(|_| "fpga/first.bit".to_string());
    println!("cargo:rerun-if-changed={path}");
    let file = fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    bitstream::check(&file).unwrap_or_else(|e| panic!("{path}: {e}"));
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("gateware.bin"), &file).unwrap();
    // `gateware::GENERATOR`: the one design that works a generator.
    println!("cargo:rerun-if-changed=fpga/third.bit");
    if fs::read("fpga/third.bit").is_ok_and(|third| third == file) {
        println!("cargo:rustc-env=GATEWARE_GENERATOR=1");
    }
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
