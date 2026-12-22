# Build and test

## Build and test on Windows

Use PowerShell 7, native x64 Python 3.14+ and MSYS2 UCRT64 GCC on PATH. The tested compiler is
GCC 16.2.0-7. The project-local lockfile pins Qt 6.12.1, FFmpeg 9.1, CMake 4.5.2, Ninja, NSIS 3.13
and their dependencies by archive hash. Preserve downloaded archives for future rebuilds.

```powershell
python packaging/deps.py
python -m pip install --target build-deps/python pefile==2024.8.26 Pillow==13.0.0 psutil==7.2.2
. ./packaging/env.ps1
cmake --preset windows-cli -DGLYPHFALL_DIAGNOSTICS=OFF
cmake --build --preset windows-cli
ctest --preset windows-cli
cmake --preset windows -DGLYPHFALL_DIAGNOSTICS=OFF
cmake --build --preset windows
ctest --preset windows
& $nativePython packaging/package.py
```

Run `build-windows/glyphfall-gui.exe` from the same shell. Setup is written to `build-windows/`.
The CLI build excludes Qt. On a runner without desktop GL use `ctest --preset windows -LE gpu`.
For full validation see [Windows acceptance](windows-acceptance.md).
See [shared effects and controls](architecture.md#add-a-shared-effect-or-control) for the common implementation path. Check the generated
`dependencies.json` and license files before redistribution. The packaged FFmpeg build reports
GPL-3.0-or-later. See [Windows dependency sources](../packaging/windows-sources.md). For maintainers: [Build the next Windows preview from its tag](windows-release.md).


## Offscreen captures and development

On Arch, install the [build dependencies](../README.md#build-from-source-on-arch), then add Python and Pillow for the demo and fixture checks: `sudo pacman -S --needed python python-pillow`.

```sh
./demo
./build/glyphfall capture --from demo-out/fixtures/landscape.png \
  --to demo-out/fixtures/scarlet.png --dir build/inspection --size 1920x1080 --seed 42 \
  --times 0,0.36,0.98,1.52,2.24,2.59,3.39,4.02,4.83,5.00,5.70
media/tests/run.sh demo-out/fixtures
python tests/integration/check.py build/glyphfall demo-out/fixtures build/qa
python bench/run.py build/glyphfall demo-out/fixtures build/bench
```

The demo builds if needed, creates original fixtures and writes both directions as raw PNG sequences, a 60 fps movie, a full-frame sheet and 1:1 crops to `demo-out/`. Use a fresh destination, e.g. `./demo /tmp/my-glyphfall-demo`, to keep previous captures. Without `--times`, capture uses inclusive virtual time from zero through `--seconds` (default 5.7) at the selected frame rate. Use `--old-time` to choose the outgoing video frame. Set `GLYPHFALL_REFINE_BLEND=1` for the alternate refinement comparison.

For isolated desktop testing with KWin, D-Bus and Xwayland available, run `tests/isolated.sh wayland build/glyphfall demo-out/fixtures` and the equivalent with `x11`. See [platform notes](../platform/README.md) for direct smoke tests. For timing, start the daemon with `GLYPHFALL_TRACE=/tmp/glyphfall.csv` and after stopping it run `python bench/native.py /tmp/glyphfall.csv`.

- See the [control protocol](../control/README.md), [rendering notes](architecture.md), [visual checklist](../visual/README.md), [benchmarks](benchmarks.md), and [third-party notices](../THIRD_PARTY_NOTICES.md).
