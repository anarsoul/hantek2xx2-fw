//! Puts `memory.x` where the linker finds it, passes cortex-m-rt's
//! linker script and makes the version of the firmware, `FW_VERSION`.
//! It checks the gateware, `fpga/third.bit`, packs it and puts it where
//! `src/gateware.rs` takes it from.

use std::env;
use std::fs;
use std::path::PathBuf;

#[path = "src/bitstream.rs"]
mod bitstream;
#[path = "src/unpack.rs"]
mod unpack;
#[path = "version.rs"]
mod version;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // Not for the virtual device on the computer.
    if env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "none") {
        link();
    }

    gateware();

    println!(
        "cargo:rustc-env=FW_VERSION={}",
        version::version(&["version.rs", "src", "Cargo.toml", "Cargo.lock"])
    );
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
