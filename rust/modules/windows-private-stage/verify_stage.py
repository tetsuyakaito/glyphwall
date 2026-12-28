#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Read-only validation for an explicitly private Glyphfall Windows stage."""
import argparse
import hashlib
import json
import re
import stat
import struct
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent
PIN = "0f116dcf5f874911bbeea8f7b94891472deda453"
WIPE = "shaders/motion/wipe.frag"
WIPE_SHA256 = "e96e37e8d7a689bdf57b2f2ebfda68d34c27fa330c736611eac4d955e1b0c768"
SEGMENT = re.compile(r"[A-Za-z0-9_.@+ -]+")
SHA = re.compile(r"[0-9a-f]{64}")
RESERVED = re.compile(r"(?:con|prn|aux|nul|com[1-9]|lpt[1-9])(?:\.|$)", re.I)
PURPOSE = "private-runtime-staging"
# Explicit reviewed floor for this manifest, not a general or wildcard list.
# No DLL on this list is copied or included in a manifest's payload.
SYSTEM = frozenset("""
advapi32.dll api-ms-win-core-synch-l1-2-0.dll bcrypt.dll bcryptprimitives.dll
combase.dll comctl32.dll comdlg32.dll crypt32.dll d3d11.dll d3d12.dll dbghelp.dll
dcomp.dll dwmapi.dll dxgi.dll gdi32.dll imm32.dll iphlpapi.dll kernel32.dll
msvcrt.dll ntdll.dll ole32.dll oleaut32.dll opengl32.dll powrprof.dll psapi.dll
rpcrt4.dll secur32.dll setupapi.dll shell32.dll shlwapi.dll ucrtbase.dll user32.dll
userenv.dll uxtheme.dll version.dll winhttp.dll winmm.dll winspool.drv ws2_32.dll
wtsapi32.dll
""".split())
STANDALONE = "glyphfall-windows-daemon.exe"
UNIFIED = "glyphfall.exe"
PICKER_FILES = frozenset({
    "glyphfall-gui.exe", "glyphfall_wire.dll", "platforms/qwindows.dll",
    "imageformats/qsvg.dll", "qt.conf", "qml/QtQuick/Controls/qmldir",
})
PROFILES = {
    "daemon": {STANDALONE},
    "hybrid-picker": {STANDALONE} | PICKER_FILES,
    "unified-cli": {UNIFIED},
}
QT_CONF = b"[Paths]\nPrefix=.\nPlugins=.\nQmlImports=qml\n"
FFMPEG = {"avcodec-63.dll", "avformat-63.dll", "avutil-61.dll", "swscale-10.dll"}


def fail(message):
    raise ValueError(message)


def digest(p):
    with p.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def json_obj(p):
    def unique(pairs):
        d = {}
        for k, v in pairs:
            if k in d:
                fail(f"Duplicate JSON key {k!r}")
            d[k] = v
        return d
    return json.loads(p.read_text(encoding="utf-8"), object_pairs_hook=unique)


def safe_path(s):
    if not isinstance(s, str) or any(
        not SEGMENT.fullmatch(p) or p.endswith((" ", ".")) or RESERVED.match(p)
        for p in s.split("/")
    ):
        fail(f"Not a portable Windows relative path: {s!r}")
    return s


def module_name(s):
    s = safe_path(s).lower()
    if "/" in s or not s.endswith((".dll", ".drv")):
        fail(f"Not an import module basename: {s!r}")
    return s


def import_set(names):
    if not isinstance(names, list):
        fail("Import manifest entries must be arrays")
    return {module_name(x) for x in names}


def unsafe_fs(p):
    info = p.lstat()
    return stat.S_ISLNK(info.st_mode) or bool(
        getattr(info, "st_file_attributes", 0) & getattr(stat, "FILE_ATTRIBUTE_REPARSE_POINT", 0x400)
    )


def inventory(root):
    if unsafe_fs(root) or not root.is_dir():
        fail("Stage root must be a real directory, not a link/reparse point")
    found, spelling = {}, {}
    def walk(d):
        for p in sorted(d.iterdir(), key=lambda x: x.name):
            name = safe_path(p.relative_to(root).as_posix())
            key = name.lower()
            if key in spelling:
                fail(f"Windows case collision: {spelling[key]!r} and {name!r}")
            spelling[key] = name
            if unsafe_fs(p):
                fail(f"Link/reparse point not allowed: {name}")
            if p.is_dir():
                walk(p)
            elif p.is_file():
                found[name] = p
            else:
                fail(f"Not a regular staged file: {name}")
    walk(root)
    return found


def pe_header(path):
    with path.open("rb") as f:
        header = f.read(64)
        if len(header) != 64 or header[:2] != b"MZ":
            fail(f"Missing MZ header: {path.name}")
        offset, = struct.unpack_from("<I", header, 60)
        if offset < 64 or offset > 16 * 1024 * 1024:
            fail(f"Unexpected PE header offset: {path.name}")
        f.seek(offset)
        data = f.read(26)
        if len(data) != 26 or data[:4] != b"PE\0\0":
            fail(f"Missing PE signature: {path.name}")
        machine, sections, _, _, _, optional_size, chars, magic = struct.unpack("<HHIIIHHH", data[4:])
        if machine != 0x8664 or magic != 0x20B or not sections or optional_size < 112 or not chars & 0x0002:
            fail(f"Expected an executable AMD64 PE32+ image: {path.name}")
        return "dll" if chars & 0x2000 else "exe"


def inspect_imports(path):
    try:
        import pefile   # Installed separately by the existing approved build workflow
    except ImportError:
        fail("--reparse requires the already-staged pefile from the pinned tooling environment")
    image = pefile.PE(str(path), fast_load=True)
    try:
        image.parse_data_directories(directories=[1, 13])
        return tuple({module_name(e.dll.decode("ascii")) for e in getattr(image, field, [])}
                     for field in ("DIRECTORY_ENTRY_IMPORT", "DIRECTORY_ENTRY_DELAY_IMPORT"))
    finally:
        image.close()


def checked_assets():
    references = json_obj(ROOT / "upstream-provenance.json")
    path = ROOT / "upstream-ucrt64.json"
    if references["reference_commit"] != PIN or digest(path) != references["imported_references"]["packaging/ucrt64.json"]:
        fail("Pinned upstream resources have changed")
    return references, json_obj(path)


def verify(stage, manifest_path, *, reparse=False):
    ref, lock = checked_assets()
    manifest = json_obj(manifest_path)
    if type(manifest.get("schema")) is not int or manifest["schema"] != 1 or manifest.get("purpose") != PURPOSE:
        fail("Expected schema 1 marked private-runtime-staging; not a release tool")
    profile = manifest.get("profile")
    if profile not in PROFILES or manifest.get("reference_commit") != PIN:
        fail("Invalid profile or C++ reference commit")
    # Keep legacy manifests tied to their original, immutable resource set.
    overrides = manifest.get("resource_overrides", {})
    if overrides not in ({}, {WIPE: WIPE_SHA256}):
        fail("Unrecognized resource override")
    pinned = ref["stage_reference_assets"] | overrides
    source = manifest.get("source_archive_sha256")
    if not isinstance(source, str) or not SHA.fullmatch(source):
        fail("Record a separate recovered Rust source archive SHA-256")
    entries = manifest["files"]
    if not isinstance(entries, dict):
        fail("Expected a file inventory")
    for name in entries:
        safe_path(name)
    actual = inventory(stage)
    missing = (PROFILES[profile] | pinned.keys() | entries.keys()) - actual.keys()
    extra = actual.keys() - entries.keys()
    if missing or extra:
        fail(f"Stage inventory differs; missing={sorted(missing)} extra={sorted(extra)}")
    if profile == "unified-cli":
        # This is a private CLI-only layout, not a hybrid GUI stage. Checking
        # only the known picker filenames would miss additional Qt/QML plugins.
        allowed = {UNIFIED} | pinned.keys()
        for name in sorted(actual.keys() - allowed):
            module = name.lower()
            owner = entries[name].get("owner")
            if ("/" in name or not module.endswith(".dll")
                    or module == "glyphfall_wire.dll" or module.startswith("qt6")
                    or (isinstance(owner, str) and owner.casefold().startswith("qt6-"))):
                fail(f"Unexpected payload in unified CLI stage: {name}; "
                     "only pinned assets and non-Qt root DLLs are allowed")
    if profile == "hybrid-picker" and actual["qt.conf"].read_bytes().replace(b"\r\n", b"\n") != QT_CONF:
        fail("qt.conf does not match the pinned private layout")

    by_basename, edges, imported_packages = {}, {}, {}
    for name, p in actual.items():
        record = entries[name]
        hash_ = digest(p)
        if hash_ != record["sha256"] or p.stat().st_size != record["bytes"]:
            fail(f"File SHA-256 or size mismatch: {name}")
        if name in pinned and pinned[name] != hash_:
            fail(f"Pinned resource differs: {name}")

        leaf = p.name.lower()
        if leaf in SYSTEM:
            fail(f"A Windows OS DLL must not be staged: {name}")
        if leaf.endswith((".a", ".lib", ".pdb", ".ilk", ".sys", ".ocx", ".drv", ".com", ".msi", ".msix", ".bat", ".cmd", ".ps1")):
            fail(f"Not a private runtime payload file: {name}")
        if not leaf.endswith((".exe", ".dll")):
            continue
        if leaf.endswith(".exe") and name not in PROFILES[profile]:
            fail(f"Unexpected executable in recovery stage: {name}")
        if leaf in by_basename:
            fail(f"Ambiguous PE module basename: {name}")
        by_basename[leaf] = name

        info = record["pe"]
        kind = pe_header(p)
        if info["kind"] != kind or p.suffix.lower() != "." + kind:
            fail(f"PE classification differs from manifest: {name}")
        regular, delay = import_set(info["imports"]), import_set(info["delay_imports"])
        if reparse and (regular, delay) != inspect_imports(p):
            fail(f"PE import evidence differs from parsed tables: {name}")
        edges[name] = regular | delay

        if name in {STANDALONE, UNIFIED, "glyphfall-gui.exe", "glyphfall_wire.dll"}:
            if record.get("owner") != "glyphfall-recovery":
                fail(f"Missing first-party provenance: {name}")
        else:
            package = record.get("owner")
            archive = record.get("archive")
            source_url = ref["package_source_locators_from_pinned_notice"].get(package)
            if (not source_url or not isinstance(archive, str) or
                not re.match(r"mingw-w64-ucrt-x86_64-" + re.escape(package) + r"-[0-9]", archive) or
                archive not in lock or record.get("archive_sha256") != lock[archive] or
                record.get("corresponding_source_locator") != source_url):
                fail(f"No matching package lock/source locator for {name}")
            owner = {"binary_package": archive, "archive_sha256": lock[archive], "locator": source_url}
            if imported_packages.setdefault(package, owner) != owner:
                fail(f"Inconsistent package provenance for {package}")

    primary = UNIFIED if profile == "unified-cli" else STANDALONE
    needed = FFMPEG | {"libfreetype-6.dll"}
    if profile == "unified-cli":
        # The real combined capture/daemon/client cross-link imports libpng;
        # renaming the standalone daemon is not a substitute for that binary.
        needed.add("libpng16-16.dll")
    absent_primary = needed - edges[primary]
    if absent_primary:
        fail(f"{primary} lacks expected primary import evidence: {sorted(absent_primary)}")
    if profile == "hybrid-picker" and "glyphfall_wire.dll" not in edges["glyphfall-gui.exe"]:
        fail("Hybrid picker does not import the recovered request bridge")

    absent = sorted((owner, dependency) for owner, deps in edges.items() for dependency in deps
                    if dependency not in SYSTEM and (dependency not in by_basename
                        or "/" in by_basename[dependency]))
    if absent:
        fail(f"Unresolved static or delay imports at application root: {absent}")
    return {
        "reference_commit": PIN, "profile": profile, "rust_source_archive_sha256_recorded": source,
        "resource_overrides": overrides,
        "files_verified": len(actual), "pe_headers_verified": len(edges),
        "import_evidence": "parsed_against_candidate" if reparse else "asserted_manifest_not_reparsed",
        "known_ffmpeg_dlls": sorted(FFMPEG & by_basename.keys()),
        "third_party_package_claims": imported_packages,
        "native_runtime": "unverified",
        "corresponding_source": "locators recorded only; files and obligations not verified",
        "release_eligible": False,
    }


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("stage", type=Path)
    p.add_argument("manifest", type=Path, help="Keep evidence outside the stage")
    p.add_argument("--reparse", action="store_true", help="Recheck PE imports and delay imports via approved pefile")
    a = p.parse_args()
    try:
        print(json.dumps(verify(a.stage, a.manifest, reparse=a.reparse), sort_keys=True, indent=2))
    except Exception as e:
        print(f"Stage rejected: {e}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
