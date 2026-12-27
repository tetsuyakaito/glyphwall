# Glyphfall Rust Windows recovery: private stage verification

For the integrated wipe shader, add this top-level field to the private
stage manifest. Use LF shader bytes exactly as recorded by Git.

```json
{"resource_overrides":{"shaders/motion/wipe.frag":"e96e37e8d7a689bdf57b2f2ebfda68d34c27fa330c736611eac4d955e1b0c768"}}
```

Without that field the original shader digest is required. All other
resources keep their pinned reference hashes.

This is a **source-only recipe and offline verifier**, not an installer or a
release candidate. It cannot install, fetch, sign, publish, copy DLLs or
promote an artifact. It never executes the PE files. The original
`tetsuyakaito/glyphwall` comparison commit is
`0f116dcf5f874911bbeea8f7b94891472deda453` (C++ CMake version 1.0.3).
That version/commit identifies the reference, **not** the recovered Rust
source, executable version, or a new release. The Rust bundle gets its own
source archive digest. A checksum records identity; it does not authenticate
the builder or establish runtime behavior.

## Assemble a stage later, in a private build directory

1. Expand the exact recovered **source** checkpoint, check its archive digest,
   and separately preserve the matching Cargo locks, toolchain/build log,
   `*.dll` inventory and the native dependency extraction log. Use one
   reviewed target/runtime mix. The cross-link logs show GNU Windows x64
   artifacts, including an `msvcrt.dll` import, while the pinned original
   packaging uses MSYS2 **UCRT64**. Passing import resolution does not prove
   C++/Rust/Qt/CRT ABI or allocator compatibility. The picker C ABI exposes
   length-tagged borrows only; the producer owns its memory.
2. Create an empty **scratch** stage, not under an installed application,
   startup folder, Windows system directory or a public sync location. For
   the `daemon` profile place the matching release build of
   `glyphfall-windows-daemon.exe` there. Do not rename the recovery binary
   to `glyphfall.exe` and assume the original launcher/installer contract
   works. Do not add test executables or import libraries. From the pinned
   reference copy exactly the `shaders/`, `fonts/`, `LICENSE` and
   `THIRD_PARTY_NOTICES.md` resources recorded in `upstream-provenance.json`.
   For the separate `unified-cli` profile use the actual recovered
   `windows-cli` build's `glyphfall.exe` (capture, daemon and control client).
   It must declare its FFmpeg, FreeType and `libpng16-16.dll` imports, include
   their root-level dependencies. The layout accepts only pinned assets, the
   unified executable and non-Qt root DLLs, not the standalone daemon, picker,
   additional QML modules, or Qt plugins. This profile is not evidence that a renamed legacy binary
   implements the CLI, that the imported binaries can load together, or that
   the Rust GUI or installer has been linked or used.
3. For `hybrid-picker`, stage the **rebuilt** original Qt picker
   `glyphfall-gui.exe` linked to the recovered `glyphfall_wire.dll`, and
   put the DLL alongside it. Use the same pinned Qt package set and QML source
   tree as the picker. Consult the existing `deploy()` in pinned
   `packaging/package.py` for the privately run `windeployqt` arguments and
   expected `qt.conf`, `platforms/qwindows.dll`, `imageformats/qsvg.dll`,
   and `qml/QtQuick/Controls/qmldir`. Use the deployment step as a guide;
   **do not run the whole packaging script** (it invokes NSIS). Keep all
   Qt QML-import and plugin-generated dependencies in the stage's manifest.
   The C caller and bridge DLL were cross-linked, but they are not a rebuilt,
   exercised Windows Qt picker. Start the recovered daemon explicitly only
   in a later approved native test; the hybrid picker can still call the old
   C++ sibling launcher, and Rust-only auto-start and installer ownership
   have not been established. There is no unified picker profile. `GF_TEST_HOME` in the current Rust bridge
   refuses unlike the upstream C++ test namespace, so do not let that
   difference cause tests to hit someone else's running daemon.
4. Resolve recursive normal **and delay** imports from the staged PEs, using
   only a reviewed, already-authorized matching dependency source. Keep a
   candidate's dependent non-system DLLs beside the executable. Do not copy
   OS DLLs. Prefer the original package lock for any byte-identical MSYS2
   dependency, record per-file hash and the exact locked package/receipt, and
   stop rather than silently substitute a differently sourced DLL. This
   verifier only supports package claims covered by that exact pin. A
   different FFmpeg, Qt, or compiler runtime needs a deliberately regenerated
   lock/source audit, not an edit to get a green result. Example measured
   FFmpeg imports are `avcodec-63.dll`, `avformat-63.dll`, `avutil-61.dll`,
   and `swscale-10.dll` with `libfreetype-6.dll`. See
   `observed-cross-links.json` for earlier, non-deployable cross-link data.
5. Keep the inventory **outside** the stage. Prepare JSON as follows:

```json
{
  "schema": 1,
  "purpose": "private-runtime-staging",
  "profile": "daemon",
  "reference_commit": "0f116dcf5f874911bbeea8f7b94891472deda453",
  "source_archive_sha256": "<verified recovered source archive sha256>",
  "files": {
    "glyphfall-windows-daemon.exe": {
      "sha256": "<hash of exact future staged file>",
      "bytes": 1234,
      "owner": "glyphfall-recovery",
      "pe": {
        "kind": "exe",
        "imports": ["avcodec-63.dll", "avformat-63.dll", "avutil-61.dll", "swscale-10.dll", "libfreetype-6.dll", "kernel32.dll"],
        "delay_imports": []
      }
    },
    "avcodec-63.dll": {
      "sha256": "<fresh staged DLL hash>",
      "bytes": 1234,
      "owner": "ffmpeg",
      "archive": "mingw-w64-ucrt-x86_64-ffmpeg-9.1-3-any.pkg.tar.zst",
      "archive_sha256": "bab3d20a1fe44f160fc6bf270e393c71857f486b7b341b3398003a5c8e781df5",
      "corresponding_source_locator": "https://repo.msys2.org/mingw/sources/mingw-w64-ffmpeg-9.1-3.src.tar.zst",
      "pe": {"kind": "dll", "imports": ["kernel32.dll"], "delay_imports": []}
    }
  }
}
```

The snippet is intentionally incomplete and fake. Inventory **all** actual
files; ordinary assets need only `sha256` and `bytes`. For closed import
inspection use `python collect_pe.py <local-file>` in an environment with
the pinned existing `pefile`. Retain per-archive file-list/owner evidence and
check matching binary and source archives; a matching string in this file
is not an ownership proof.

```sh
python verify_stage.py /path/to/private-stage /path/to/manifest.json
python verify_stage.py /path/to/private-stage /path/to/manifest.json --reparse
python -m unittest -v
```

Without `--reparse` the verifier checks stage hashes, cheap PE header
sanity, architecture, profile layout and closure of the **asserted** import
graph. It labels that evidence as not re-parsed. Reparse mode independently
checks both tables with already-installed pinned `pefile`; no installation is
attempted. Neither path covers symbol/architecture compatibility beyond PE
headers, dynamic LoadLibrary/Qt imports, forwarding, search-order
behavior on the target OS, signatures, TOCTOU against a modified stage,
or loading any executable. Source collection leaves FFmpeg/Qt/GPU/Explorer
acceptance unverified; the verifier always reports `release_eligible: false`.
The included tests use synthetic PE headers and simulated import measurements
only; no real candidate tree or Windows desktop was exercised.

## Two distinct gates before any public candidate

- **Native behavior:** use the actual candidate on an approved interactive
  Windows x64 machine. Verify the matching Qt platform/plugin and QML load,
  same-session/SID named-pipe status and Apply, WGL rendering behind icons
  and Explorer lifecycle, Stop/restore, launcher/startup/single-sibling rules,
  and installer/upgrade/uninstall ownership. The original NSIS recipe assumes
  working `glyphfall-gui.exe --shutdown` and `glyphfall.exe` commands; no
  installer was built, executed, or approved here. Review
  [pinned Windows acceptance](https://github.com/tetsuyakaito/glyphwall/blob/0f116dcf5f874911bbeea8f7b94891472deda453/docs/windows-acceptance.md).
- **Source, notices and provenance:** separately account for every binary
  component, including non-PE and statically linked pieces. Preserve the
  original license/notices, and verify the exact matching corresponding
  source materials for **the actual FFmpeg configuration and linked
  libraries** (e.g. x264/x265 when actually included), with build recipes,
  patches and build configuration. The historical MSYS2 source URLs are
  pointers from the
  [pinned Windows source notice](https://github.com/tetsuyakaito/glyphwall/blob/0f116dcf5f874911bbeea8f7b94891472deda453/packaging/windows-sources.md),
  not downloaded source, availability checks, a source bundle, a
  determination of license compliance, or a substitute for reviewing
  exact Qt and other dependency obligations. The Rust project's actual
  source checkpoint, rather than a C++ historical tag, must provide its
  own corresponding-source provenance. Do not copy an old `v1.0.2` URL,
  repoint tags, or publish artifacts from this staging step.

No third-party DLLs, binaries, sources or checked-out assets beyond pinned
license/metadata are included in this archive. No download, install, native
test or publication occurred.
