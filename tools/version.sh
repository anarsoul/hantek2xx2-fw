#!/bin/sh
# The version of the commit that is checked out, as `version.rs` makes it,
# without the mark of changed files: for the names of the files that the
# CI builds.
set -eu
cd "$(dirname "$0")/.."
git describe --tags --exact-match --exclude='*-rc*' 2>/dev/null ||
    git describe --tags --exact-match 2>/dev/null ||
    git describe --tags --always --abbrev=7 --exclude='*-rc*'
