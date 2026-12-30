//! The version of a build, for the build scripts of the firmware
//! (`build.rs`) and of the flasher (`flasher/dfu/build.rs`), which are
//! released together and have the same one.

use std::env;
use std::path::Path;
use std::process::Command;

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
/// does the same for the names of the files. A `+` at the end tells that
/// the files were not as committed; `-dirty` would not fit into a row of
/// the settings list (`ui::text::LABEL`). Without git, as from an archive
/// of the sources, it is the version of `Cargo.toml`.
///
/// Cargo runs the build script again when the commit, a tag or one of
/// `sources` is another. Once told of a file, it no longer does that for
/// every file of the package by itself.
pub fn version(sources: &[&str]) -> String {
    const RELEASES: &str = "--exclude=*-rc*";
    let describe =
        |arguments: &[&str]| git(&[&["describe", "--tags", "--dirty=+"], arguments].concat());
    let version = describe(&["--exact-match", RELEASES])
        .or_else(|| describe(&["--exact-match"]))
        .or_else(|| describe(&["--always", "--abbrev=7", RELEASES]))
        .unwrap_or_else(|| env::var("CARGO_PKG_VERSION").unwrap());

    for path in sources {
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
    version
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
