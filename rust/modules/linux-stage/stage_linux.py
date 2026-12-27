#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Stage a prebuilt Glyphfall ELF and pinned resources; do not run or install it."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import sys

BASELINE = "0f116dcf5f874911bbeea8f7b94891472deda453"
# The transition fix is newer than the pinned C++ assets.
WIPE = "shaders/motion/wipe.frag"
WIPE_SHA256 = "e96e37e8d7a689bdf57b2f2ebfda68d34c27fa330c736611eac4d955e1b0c768"
ASSETS = (
    "LICENSE",
    "THIRD_PARTY_NOTICES.md",
    "fonts/LICENSE",
    "fonts/README.md",
    "fonts/mono.ttf",
    "platform/protocols/viewporter.xml",
    "platform/protocols/wlr-layer-shell-unstable-v1.xml",
    "platform/protocols/xdg-shell.xml",
    "shaders/ascii/analyze.comp",
    "shaders/ascii/premultiply.comp",
    "shaders/motion/fall.frag",
    "shaders/motion/raster.glsl",
    "shaders/motion/refine.frag",
    "shaders/motion/screen.vert",
    "shaders/motion/still.frag",
    "shaders/motion/wipe.frag",
)


def git(reference, *args):
    result = subprocess.run(
        ["git", "-C", reference, *args], capture_output=True, check=False
    )
    if result.returncode:
        raise ValueError(f"Pinned resources unavailable: {result.stderr.decode(errors='replace').strip()}")
    return result.stdout


def validate_binary(file):
    if not file.is_file() or not (file.stat().st_mode & 0o111):
        raise ValueError("Choose a regular executable built from the unified Linux CLI")
    with file.open("rb") as stream:
        head = stream.read(64)
    if (
        len(head) != 64
        or head[:7] != b"\x7fELF\x02\x01\x01"
        or int.from_bytes(head[16:18], "little") not in (2, 3)
        or int.from_bytes(head[18:20], "little") != 62
    ):
        raise ValueError("Expected a Linux x86-64 ELF executable (not a script or DLL)")


def record(file, root, epoch, mode):
    file.chmod(mode)
    os.utime(file, (epoch, epoch))
    with file.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    return {
        "path": file.relative_to(root).as_posix(),
        "mode": f"{mode:04o}",
        "bytes": file.stat().st_size,
        "sha256": digest,
    }


def stage(reference, binary, destination):
    if os.geteuid() == 0:
        raise ValueError("Run as your ordinary user; system installation is not supported")
    if not destination.name or destination.name in (".", ".."):
        raise ValueError("Choose a new staging directory under an existing parent")
    destination = destination.parent.resolve(strict=True) / destination.name
    if os.path.lexists(destination):
        raise ValueError(f"Refusing to replace existing stage: {destination}")
    reference, binary = reference.resolve(strict=True), binary.resolve(strict=True)
    validate_binary(binary)
    epoch = int(git(reference, "show", "-s", "--format=%ct", BASELINE))
    assets = {}
    for name in ASSETS:
        assets[name] = git(reference, "cat-file", "blob", f"{BASELINE}:{name}")
        if not assets[name]:
            raise ValueError(f"Pinned asset is empty: {name}")
    shader = (Path(__file__).resolve().parents[3] / WIPE).read_bytes().replace(b"\r\n", b"\n")
    if hashlib.sha256(shader).hexdigest() != WIPE_SHA256:
        raise ValueError("Unexpected wipe shader revision")
    assets[WIPE] = shader
    # Reserve atomically. No destination paths are ever reused or merged.
    destination.mkdir(mode=0o700)
    try:
        entries = []
        executable = destination / "bin" / "glyphfall"
        executable.parent.mkdir()
        shutil.copyfile(binary, executable)
        validate_binary_before_permissions = executable.stat()
        if not stat.S_ISREG(validate_binary_before_permissions.st_mode):
            raise ValueError("Binary staging did not create a regular file")
        entries.append(record(executable, destination, epoch, 0o755))
        for name, data in assets.items():
            path = destination / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
            entries.append(record(path, destination, epoch, 0o644))
        manifest = destination / "stage-manifest.json"
        manifest.write_text(
            json.dumps(
                {
                    "format_version": 1,
                    "architecture": "linux-x86_64-elf",
                    "resource_commit": BASELINE,
                    "resource_overrides": {WIPE: WIPE_SHA256},
                    "resource_source_date_epoch": epoch,
                    "files": sorted(entries, key=lambda item: item["path"]),
                },
                sort_keys=True,
                indent=2,
            ) + "\n",
            encoding="utf-8",
        )
        manifest.chmod(0o644)
        os.utime(manifest, (epoch, epoch))
        for directory, children, _ in os.walk(destination, topdown=False):
            for child in children:
                entry = Path(directory) / child
                entry.chmod(0o755)
                os.utime(entry, (epoch, epoch))
        os.utime(destination, (epoch, epoch))
    except BaseException:
        shutil.rmtree(destination)
        raise
    return destination


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--reference", required=True, type=Path, help="Local Git repository containing the pinned resource commit")
    parser.add_argument("--binary", required=True, type=Path, help="Built Linux x86-64 unified glyphfall executable")
    parser.add_argument("--dest", required=True, type=Path, help="New caller-owned staging directory (never overwrites)")
    args = parser.parse_args()
    try:
        print(stage(args.reference,args.binary,args.dest))
    except (OSError,ValueError) as error:
        print(f"stage-linux: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
