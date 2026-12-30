//! Makes the version of the flasher, `FLASH_VERSION`: that of the firmware,
//! with which it is released.

#[path = "../../version.rs"]
mod version;

fn main() {
    let sources = [
        "build.rs",
        "../../version.rs",
        "src",
        "../cli",
        "../gui",
        "../Cargo.toml",
        "../Cargo.lock",
    ];
    println!(
        "cargo:rustc-env=FLASH_VERSION={}",
        version::version(&sources)
    );
}
