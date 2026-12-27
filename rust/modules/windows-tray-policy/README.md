# Glyphfall Windows tray policy (portable)

A standalone, dependency-free Rust crate reproducing the policy in pinned
`platform/tray.cpp`, `src/daemon.cpp`, and the picker fallback decision in
`gui/main.cpp` at `0f116dcf5f874911bbeea8f7b94891472deda453`.

- Menu snapshot: disabled label, default picker action, gray Previous/Next
  unless the playlist has at least two entries, manual Pause/Resume (distinct
  from automatic policy pause), conditional Retry, and Exit. The pause action
  comes from the snapshot, not potentially newer state.
- Labels: host error wins over the last error; only a host error offers Retry.
  Offline title uses Picker only. Both conversion inputs are at most 128 bytes.
  Native tooltip copy is capped at 127 UTF-16 units; menu and tooltip respect
  NUL-terminated host copy. The caller supplies the OS UTF-8 converter.
- Dispatch: taking the left-click/default open route should notify the existing
  picker and launch the same-installation sibling only if notification fails.
  Exit tells the picker before queueing stop. The daemon tray may wait for that
  picker; the offline picker tray must never wait on itself. Host code must do
  the wait outside the tray state lock, then enqueue and wake the daemon.
- The daemon consumes at most one FIFO action per tick and refreshes status
  every 500 ms using a new time sample after publication. The picker fallback
  only exists when the picker is minimized and the daemon is offline.

No Win32 host is included or integrated. No tray icon, Explorer restart,
ownership/session checks, Show/Exit notifications, sibling launch, waits,
WM messages, native menus/Unicode conversion, actual IPC, picker, daemon, or
desktop lifecycle was exercised. A future Windows adapter must reimplement
and natively test those mechanisms; this crate is not Windows readiness.

## Verify

```sh
cargo test --locked --offline
python3 tests/diff_pinned.py /path/to/clean/pinned-reference
```

The differential test also requires Python 3.11+, C++20, and
nlohmann-json headers. When package headers are not in system paths, pass
`--cflags="-I/sdk/include"`. Tests compile sections extracted directly from
pinned Git objects, using mock Shell, Unicode, and tick clock adapters.
The 2,048 transcript cases cover 4,096 menus and 10,240 ticks, including
snapshot changes while a menu is displayed, optional status fields, long
and malformed data handled at the converter boundary, and selection order.
Mocked conversion does not claim Windows replacement-character parity.

GPL-3.0-or-later; see LICENSE.
