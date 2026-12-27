# Linux native test handoff — 2026-12-28
This is an integrated Windows/Linux Rust development snapshot, not a release or installation. Base Windows integration commit: 05f4a1f2ad3d5e17b7d01b59406a5f36ba9cede8; prior published Rust reference: dd22f727d85a764e119d87206323329364af7ce1. All 26 pending source, workflow and test changes were captured. Existing C++ main and Rust branch are unaffected.

## Native test instructions
Read rust/README.md, rust/check-linux.sh, rust/check-desktop.py, and .github/workflows/rust.yml. Run in a fresh separate checkout on Arch Linux; do not install over the existing wallpaper engine or modify actual desktop settings.

With dependencies already installed:
    bash rust/check-linux.sh
    bash rust/check-linux.sh --desktop

The script uses a private XDG configuration/state/cache/runtime under build-rust-linux, real Linux sequence-packet IPC tests, HD 210-frame media worker, EGL software pbuffer and virtual X11/Sway/Niri. The --desktop run requires Xvfb, xauth, Sway, Niri and libxkbcommon-x11. It repeats the base suite, so use just --desktop when all dependencies are ready. Do not install dependencies without user approval. CI is a draft; this branch does not match the push triggers.

Additional visual regression:
    export GLYPHFALL_ROOT="$PWD"
    python visual/fixtures.py build-rust-linux/media
    python tests/integration/check.py build-rust-linux/target/release/glyphfall build-rust-linux/media build-rust-linux/frames

## Evidence and remaining gates
The previous Windows integration handoff reported successful Windows local runs (128 Rust test executions and 21 stage-verifier tests, including HD worker and WGL readback) and Linux-target cargo checks from Windows. Those are historical results, not proof that this exact uncommitted snapshot has passed on Linux. Native Linux validation is explicitly pending. Do not claim Linux runtime or pixel parity based on cross-compilation.
- Check exact pixel/frame timing and loop/transition consistency against the pinned C++ oracle when available.
- Check real Linux transport broken-peer/oversize behavior, native X11 and Wayland/Niri virtual desktop routes, then separately authorized physical desktop integration and preview/apply tests.
- Preserve shared core, GUI behavior, settings, and existing rendered appearance; don't rewrite functioning code.
- Report commands, PASS/FAIL, tested commit, artefacts and blockers. No automatic installation, merging or release publication.