# Local control protocol v1

Connect to `$XDG_RUNTIME_DIR/glyphfall.sock` with AF_UNIX and SOCK_SEQPACKET. The socket is 0600 inside the user's private runtime directory. Send one UTF-8 JSON packet, read one reply, then close. Each direction is limited to 65,536 bytes. A client can use the CLI argument grammar without running a shell.

```json
{"version":1,"args":["set","/home/example/Pictures/blue lake.png","--transition","fall","--cols","320"]}
```

Use absolute paths over IPC. The CLI resolves relative paths before sending. Acceptable operations are set, adjust, playlist, rotation, next, prev, pause, resume, toggle, status and stop. Capture and daemon are process-local. Success replies contain `ok` or a status object. A selection reply includes a monotonically increasing request ID. Success means the first frame was prepared and committed for display. The next compositor callback can occur later. Superseded and failed requests return an `error` string. The CLI exits 0 for success, 2 for invalid syntax and 1 for operational errors.

Status lists the backend, GPU, pause flag, pending path, latest request ID, playlist directory, last error and per-output records. Each record includes the source, applied ID, output size, phase, effective width, PTS, measured frame rate, total frame submissions, missed scheduling intervals and recent swap time in milliseconds. A settled still reports zero fps. PTS wraps at media loop boundaries. A single pending selection is shared across clients.

The status field `explicit_overrides: true` advertises support for `--cols auto` and `--no-spaces`. Auto computes the final width separately on each output. Omitting either setting still inherits the daemon default. Each output with an active source includes its applied `settings` in config format. A missing `cols` entry in that object means Auto. Older daemons can omit both status extensions.

The `live_settings: true` capability advertises `adjust` and `--max-cols`. For example, `{"version":1,"args":["adjust","--cols","auto","--max-cols","200"]}` updates active wallpapers without opening a file. An optional `--output NAME` scopes the operation. Each affected output keeps its media clock, selection ID and unspecified settings. Fixed `--cols N` takes precedence over the Auto cap. Live edits do not modify the playlist, stored defaults or pause state.

The `mouse_ripple: true` status capability advertises Mouse Ripple support. Mouse Ripple is a live
setting: `adjust --mouse-ripple` enables it and
`adjust --no-mouse-ripple` disables it. `--ripple-radius` and `--ripple-strength` can be included
in the same request; their values are clamped to 0.04–0.45 and 0.005–0.12 respectively. Active
outputs report these options in their serialized `settings`.

## Folder rotation

The `interval_minutes` status field indicates support for timed folder playback. Status includes `playlist_active`, `playlist_count`, `playlist_output` and `playlist_index` (zero-based index in the sorted source list). `set FILE --interval-minutes 2` selects FILE and shuffles its parent directory. `playlist DIRECTORY` starts at the first supported file and defaults to two minutes. The timer runs in the daemon. A folder with just one item stays on that item.

Send `{"version":1,"args":["rotation","--interval-minutes","5"]}` to change the interval without switching files. Choose 0 for manual playback. Pause freezes the countdown. Next, Previous and automatic changes retain the playlist output and settings. Previous follows played history, and Next follows forward history before choosing another unplayed file. Automatic failure leaves the prior image in place and tries other files before waiting for the next interval.

## Windows transport

The Windows CLI and picker use the same v1 JSON and 65,536-byte limit over a message-mode
named pipe. The endpoint includes the logon SID and session ID. Its ACL allows the current
logon, remote clients are rejected and clients check the server logon. See `control/windows.cpp`.

A successful apply and a visible desktop are separate states. Check `status --json` for
`visible`, `host_error`, `reason` and `manual_paused`. Use `retry` to request attachment after
a shell failure. A manual pause persists across automatic suspension. The daemon can start
with `--restore` to load the last applied session independently of picker browsing history.
