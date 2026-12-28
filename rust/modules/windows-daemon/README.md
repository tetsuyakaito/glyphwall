# Glyphfall Windows daemon subset

Source-only composition for the recovered Windows x64 primary-output engine.
It uses the post-present timing fix, private WGL drawable, native FFmpeg and
the original Windows wallpaper host port. The control endpoint is the
`win_listener::PipeListener` with same-logon access control, same-session
admission, message size bounds, a listener mutex and a first-instance check.
The default build rejects a nonempty `GF_TEST_HOME`. Private builds with
`--features windows-test-home` use the same absolute test directory for the
pipe namespace, configuration, performance profile and session state.
The tray stays disabled in that mode. An isolated daemon can still change
the live desktop when a client applies a wallpaper.

This daemon includes folder history and timed rotation. When run on its
native host it may save user-specific `playlist.json` and `session.json`.
Only explicit `daemon --restore` attempts to start the saved wallpaper;
ordinary startup loads folder metadata without applying it.

The application owns the Windows GUI thread and waits on the listener's
borrowed manual-reset request event with the existing message-pump adapter.
It ticks first, then dispatches, then accepts **at most one** ready request
per iteration so bursts cannot monopolize frame scheduling. The listener
worker only authenticates, reads, validates and queues bounded requests.
It never touches the desktop or decoder/render state.

## Build and test

```sh
cargo test --locked --manifest-path rust/modules/windows-daemon/Cargo.toml
cargo build --release --locked --manifest-path rust/modules/windows-cli/Cargo.toml --target x86_64-pc-windows-gnu
```

The portable tests exercise fake peers, a fake timer, fake host visibility and
renderer transaction state. Windows build needs x64 MinGW, the compatible
FreeType and FFmpeg import libraries, and Rust's x64 Windows GNU target. The
linked executable needs its native runtime dependencies and the pinned
assets. On a dedicated and authorized Windows test host only, start with
`glyphfall-windows-daemon.exe daemon` and use the original message-protocol
client. `GLYPHFALL_ROOT` can select the pinned asset root. This command can
bind the normal production endpoint and can operate on the real desktop;
it is not an isolated runtime probe or a substitute for the original app.
See evidence for a cross-link and imports, not a Windows execution.

## Supported control surface

| Command | Result |
| --- | --- |
| `status` | Primary output, real host visibility/errors, pending/committed wallpaper, settings and frame counters. `live_settings` is true. Playback FPS is an estimate. |
| `set` | An absolute regular drive file, original render options, optional primary output and replay flag. Canonical drive path retained; UNC and device path spellings aren't supported. |
| `playlist`, `next`, `prev` | Apply or navigate a nonrecursive supported-media folder. Pick a file with `set --interval-minutes N` to begin from that file. |
| `rotation --interval-minutes N` | Schedule a valid two-or-more-file playlist; zero disables the timer without discarding navigation history. |
| `adjust` | Overlay only the supplied render settings onto the active wallpaper. Refuses while a replacement is pending. Keeps playback time and selection ID. |
| `pause`, `resume`, `toggle` | Change manual pause; a stronger battery/saver, session lock, suspend or display-off policy may still pause or unload. |
| `retry` | Reset presentation/engine retry. |
| `stop` | Acknowledge and stop the daemon, hide the wallpaper, release resources. |

A valid `set` reply waits for media/scene preparation, not eventual visibility.
If a newer selection supersedes a pending one, the old peer receives the
pinned supersession error and its request ID. Invalid input does not replace
a valid selection. Re-selecting the same canonical path and settings without
`--replay` does not replay it. A renderer failure *after* prepare does not
retroactively erase the successful selection acknowledgement. On exit, any
in-flight peer gets an explicit stop error rather than a dangling request.

Unsupported commands/flags including native diagnostic mode are rejected.
Folder commands require an absolute drive path and commit the deck only after
the new media is prepared. The timer freezes while manually paused and skips
broken candidates without replacing the wallpaper. Launch defaults read the normal read-only LocalAppData config,
limited to 64 KiB. State files are separate and use exclusive temporary
files with private ACLs and atomic replacement. Saved settings and manual
pause restore without replaying an animation; stale history rebuilds.
No tray, OS login registration, installer integration, or changes to file
defaults are implemented.

## Optional performance trace

For a deliberately requested native diagnostic, set `GLYPHFALL_TRACE` to a
dedicated output file before starting the daemon. It truncates that file,
reports `Cannot open GLYPHFALL_TRACE` if it cannot open it, and does not
enable tracing when the variable is absent. Each rendered/presented frame
emits the primary output name, committed request ID, playback time, phase,
PTS, interval, draw/submit duration, present duration, and missed intervals.
Timing values are observations, not bit-exact performance claims. Use a new
file, not existing user data. Native Windows timing and I/O have not been
validated here. The portable mock-host byte comparison is in
`../windows-engine/tests/trace_diff.py`.

## Evidence and limits

Eighteen mock tests cover the command loop, packet validation/unsupported
options, deferred/cancelled/replayed set results, request IDs, error/readiness,
manual pause/retry, shutdown, the commit-before-render-error boundary, and
transactional live edits, playlist rotation, state restore and bad-history
fallback. Three separate temp-directory tests cover state-file behavior.
Defaults remain read-only.
Separate tests in the unchanged wire module exercise the listener policy.
Static Windows x64 link import inspection confirms the recovered named pipe,
same-session and DACL/token APIs and the WGL/FFmpeg/GDI path are linked.

No real Windows pipe client, UAC/session timing, Windows process, Explorer,
desktop display, physical monitor, installer or complete application
behavior was executed. The transport's established security settings are
retained, not independently validated by this cross-link. This is an
integration subset, not a claim of full Glyphfall parity.


## Read-only Windows power input

The daemon's hidden, non-activating watcher listens for current-session
lock/unlock, suspend/resume and display-power events. It also samples battery
and battery-saver status. Supported inputs feed the existing effective
policy; the app-local `performance.json` is optional and only read. Invalid
edits keep the last good policy; a missing file uses the original defaults.
Effective pause freezes rotation even when manual pause is off. Status shows
manual and effective pause separately, plus the reason, unload and FPS cap.

The Windows adapter samples foreground windows, process rules and desktop
coverage. On the primary Explorer desktop it ignores windows proven to be
behind the desktop. Topmost windows and explicit background rules still
apply. A live game-to-desktop transition needs separate verification.
