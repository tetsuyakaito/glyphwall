# Glyphfall Windows tray host (not wired)

Standalone Win32 adapter for the portable `windows-tray-policy` crate:
pinned source `0f116dcf5f874911bbeea8f7b94891472deda453`,
`platform/tray.cpp`, `control/windows.cpp`, and `gui/main.cpp`.

- Dedicated window/message pump, left click and context popup using the Rust
  menu snapshot, with disabled labels, keyboard default, and frozen manual
  pause action. Notification or bounded picker wait comes before enqueue;
  wake posts only after the queue lock is released.
- The current logon SID and interactive-session identity determine the
  per-session tray ownership mutex and picker message-window name. Before
  show or exit, the adapter verifies PID, logon/session, and the Windows
  file ID of the expected same-installation picker. Failed show starts only
  the sibling picker executable. Exit never launches it or waits in offline
  mode. A native daemon-mode exit uses the original 10-second maximum wait.
- Ownership and Shell-notification retries use 1000 / 2000 ms, respectively;
  Explorer restart changes the next icon publication back to ADD. Icon
  cleanup and shutdown belong to the worker. No UI is constructed when the
  process has the private `GF_TEST_HOME` marker.

## Verification boundary

`cargo test --offline --locked` runs canonical side-effect ordering and icon
ownership/retry/restart mocks on a non-Windows host. The isolated
`check_pe` example takes native function addresses for linking and does not
call them. On an authorized private MinGW SDK, verify the actual ABI imports:

```sh
cargo build --release --offline --locked --target x86_64-pc-windows-gnu --example check_pe
x86_64-w64-mingw32-objdump -p target/x86_64-pc-windows-gnu/release/examples/check_pe.exe
```

PE32+ x64 cross-linked using official Rust 1.88.0 x86_64-pc-windows-gnu
and checksum-verified Debian MinGW 14.2 / binutils 2.44. This standalone GNU
probe imported msvcrt, not an installer/UCRT compatibility result. It was
not executed on any host. No source package includes an exe or DLL.

No changes wire this adapter into the production Rust daemon or original Qt
picker. Integration still needs daemon tray startup (except diagnostic mode),
single-action command delivery before periodic status, the picker fallback
when minimized/offline, and real Windows tests for authentication, icon
ownership, menu scheduling/dismissal, Explorer restart, and close/shutdown.
The adapter is not a published feature or runtime acceptance result.

GPL-3.0-or-later; see LICENSE.
