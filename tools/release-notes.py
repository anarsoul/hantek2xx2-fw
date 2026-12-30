#!/usr/bin/env python3
"""Prints the notes of a release, its section of RELEASES.md.

    tools/release-notes.py v0.1.0-rc1

A pre-release, vX.Y.Z-rcN, has the notes of vX.Y.Z. Fails if the tag has
another form, if it is not the version in Cargo.toml and
flasher/Cargo.toml, or if there are no notes. .github/workflows/release.yml
runs it before it builds, and for the text of the release.
"""

import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FILES = "https://github.com/anarsoul/hantek2xx2-fw/blob"


def section(text, version):
    """The lines under the heading `## version`."""
    lines = []
    found = False
    for line in text.splitlines():
        if line.startswith("## "):
            if found:
                break
            found = line[3:].strip() == version
        elif found:
            lines.append(line)
    return "\n".join(lines).strip()


def join(text):
    """Each paragraph and each item on one line: GitHub shows a line break
    in the text of a release as one, unlike in a file."""
    out = []
    code = False
    for line in text.splitlines():
        fence = line.lstrip().startswith("```")
        block = re.match(r"\s*([-*+>#|]|\d+\.\s)", line)
        if (code or fence or block or not line.strip() or not out or not out[-1].strip()
                or out[-1].startswith("#") or out[-1].lstrip().startswith("```")):
            out.append(line)
        else:
            out[-1] += " " + line.strip()
        code ^= fence
    return "\n".join(out)


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    tag = sys.argv[1]
    match = re.fullmatch(r"v(\d+\.\d+\.\d+)(-rc[1-9]\d*)?", tag)
    if not match:
        sys.exit(f"{tag}: not vX.Y.Z or vX.Y.Z-rcN")
    version = match[1]

    firmware = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["version"]
    flasher = tomllib.loads((ROOT / "flasher/Cargo.toml").read_text())
    flasher = flasher["workspace"]["package"]["version"]
    for name, found in (("Cargo.toml", firmware), ("flasher/Cargo.toml", flasher)):
        if found != version:
            sys.exit(f"{tag}: the version in {name} is {found}")

    notes = section((ROOT / "RELEASES.md").read_text(encoding="utf-8"), f"v{version}")
    if not notes:
        sys.exit(f"{tag}: RELEASES.md has no notes under '## v{version}'")
    # The links to files of the repository, as they were at the tag.
    notes = re.sub(r"\]\((?![a-z]+:|#)", f"]({FILES}/{tag}/", notes)
    print(join(notes))


main()
