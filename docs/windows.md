# Windows help

See the [Windows quickstart](../README.md#windows-x64) for setup and compatibility.

![The Windows picker previewing Blue Katana, with Fall transition settings and the Apply wallpaper button](assets/windows-blue-katana.png)

### Control your wallpaper

| To do this | Use this control |
| --- | --- |
| Leave the wallpaper running | Close the picker. To reopen it, use Start or the Glyphfall icon near the clock. |
| Freeze a video or slideshow | Right-click the tray icon and select **Pause**. Select **Resume** to continue. |
| Close everything | Press the Windows key, type **Exit Glyphfall** and press Enter. |
| Start after signing in | Turn on **Start at Windows sign-in** in **Settings**. This is off by default. |
| Update | Run the new installer. It closes the previous version and keeps your settings. |
| Uninstall | Open **Settings → Apps → Installed apps** on Windows 11 or **Apps & features** on Windows 10. Select **Glyphfall → Uninstall**. Settings are kept unless you choose to remove them. |

### If the wallpaper seems stuck

- **Video paused?** Glyphfall pauses by default on battery power or when an app covers the main screen. Check **Settings → Performance** for the reason and change the rule there.
- **Nothing appears?** Right-click the tray icon and choose **Retry desktop attachment** if available. The wallpaper appears only on your main monitor.
- **Can't reach the tray?** Press **Win + R**, enter `"%LOCALAPPDATA%\Programs\Glyphfall\glyphfall-gui.exe" --shutdown` and press Enter.

If the wallpaper still fails, [report a wallpaper problem](https://github.com/tetsuyakaito/glyphwall/issues/new?template=wallpaper-problem.yml). Include your release or commit and whether **Preview** works while **Apply wallpaper** fails.

### Windows commands and files

The CLI and picker share the same v1 commands. For example, from PowerShell with a wallpaper active:

```powershell
$g = Join-Path $env:LOCALAPPDATA 'Programs\Glyphfall\glyphfall.exe'
& $g status --json
& $g adjust --fps 30
& $g pause
& $g resume
```

A successful Apply confirms that the engine prepared the source. Check `visible`, `host_error`,
`reason` and `gpu` in status. If Explorer is still initializing, use **Retry desktop attachment**
in the tray or run `& $g retry`. A failed attach leaves the ordinary desktop visible. A driver
without desktop GL 4.3 cannot render. Choose the GPU for each executable in Windows Graphics
settings and relaunch to change adapters. Keep both programs beside the packaged DLLs, Qt plugins,
`qml/`, `shaders/` and `fonts/`. Set `GLYPHFALL_ROOT` only for an alternate asset tree.
For command-line troubleshooting run `& $g daemon` in a terminal with the previous instance exited.
Set `GLYPHFALL_TRACE` to a writable CSV path before starting that daemon to record frame timings.

Under `%LOCALAPPDATA%\Glyphfall`, `config.json` contains rendering defaults, `picker.json` remembers
browsing, `playlist.json` tracks folder selection, `session.json` records successful playback state,
and `performance.json` contains power and application rules. Thumbnail caching is in memory.

**Performance** defaults to Keep running for a focused ordinary app and Pause for maximized,
fullscreen, fully covered, battery and battery saver conditions. Pause freezes video and rotation.
Stop releases the decoder and renderer and reveals the Windows background. Restoration resumes at the
last presented sample. Lock, display off and suspend enforce at least Pause. The first matching
executable rule replaces general window rules. Select a file, choose full path or filename, choose
a condition and action, then use Up to raise priority. The strongest remaining power, manual and
window action wins. Manual pause persists through automatic changes. Battery FPS limits submission
without changing media speed. Zero keeps the usual cap.
