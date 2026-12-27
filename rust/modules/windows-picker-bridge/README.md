# Private Windows Qt picker bridge composition

This source-only CMake entry point builds the original pinned Qt picker with
the recovered Rust **Windows pipe** bridge instead of its original Windows
bridge source. It requires the exact clean reference checkout
`0f116dcf5f874911bbeea8f7b94891472deda453`, a compatible Windows Qt/MinGW/FFmpeg
SDK for the pinned GUI, and the actual `glyphfall_wire.dll` and corresponding
MinGW import archive built from the same recovery checkpoint's `control-wire`
crate. Only the ordinary bridge translation unit and link dependency are
changed. Original C++ preview, QML, icons, other GUI, startup lock, sibling
checks and installation lifecycle code remain. This is not a fully Rust picker.

From an approved build environment, use a new private build directory:

```sh
cmake -S /recovery/modules/windows-picker-bridge -B /private/hybrid-picker-build \
  -DGLYPHFALL_REFERENCE=/path/to/clean/pinned/reference \
  -DGLYPHFALL_RUST_WIRE_DLL=/private/wire/glyphfall_wire.dll \
  -DGLYPHFALL_RUST_WIRE_IMPLIB=/private/wire/libglyphfall_wire.dll.a
cmake --build /private/hybrid-picker-build --target glyphfall-hybrid-picker
```

Use the coherent Windows toolchain and dependency paths from the pinned
build documentation. The build does not start the application, stage SDK
DLLs, copy a Rust daemon, invoke NSIS, sign or publish. The pinned CMake GUI
still depends on building a **C++** `glyphfall.exe`. Do not copy that executable
or point a staging check at the build tree and claim an all-Rust CLI pairing.
Prove picker and Rust CLI provenance separately. The picker still expects a
same-directory `glyphfall.exe` when launching and applies the pinned ownership
checks for shutdown; behind-icons, native pipe, startup and installer behavior
require approved native testing. `GF_TEST_HOME` remains fail-closed in the
Rust wire library, so pinned native GUI tests are not enabled by this recipe.

The Linux fixture tests this module's actual CMake source and link substitution
against an ELF-only simulated Rust DLL and a real Qt Core/Concurrent event
loop. It cannot verify Windows import libraries or Qt/CRT compatibility.

To rerun the Linux evidence, set `QT_DEV` to the Qt 6 include parent (with
`QtCore/` and `QtConcurrent/`), `NLOHMANN_INCLUDE` to its header parent,
`QT_CORE` and `QT_CONCURRENT` to absolute shared-library paths. Set `CMAKE`
if it is not on PATH, then run `tests/run.sh /path/to/clean/pinned/reference`.
The test never opens IPC, accesses desktop state, runs packaging, or executes
a Windows binary.
