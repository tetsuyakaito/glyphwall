# Glyphfall

[![Build and tests](https://github.com/tetsuyakaito/glyphwall/actions/workflows/build.yml/badge.svg?branch=main&event=push)](https://github.com/tetsuyakaito/glyphwall/actions/workflows/build.yml?query=branch%3Amain+event%3Apush)

Turn photos and looping videos into colored ASCII wallpapers with smooth, customizable transitions.

**[Download the Windows 11 x64 preview](https://github.com/tetsuyakaito/glyphwall/releases/download/v1.0.2/Glyphfall-1.0.2-x64-Setup.exe)** (v1.0.2 · unsigned · primary monitor only) · [Windows quickstart](#windows-x64) · [Linux quickstart](#linux-quickstart) · [Picker guide](#shared-picker-workflow)

[![The Glyphfall picker closes to reveal a blue katana. Falling characters switch to a samurai sword with drifting petals, then back to the blue katana.](docs/assets/windows-swords.webp)](https://github.com/tetsuyakaito/glyphwall/releases/download/v1.0.2/Glyphfall-1.0.2-Windows-Swords.mp4)

[Download the 21-second Windows demo in 1080p](https://github.com/tetsuyakaito/glyphwall/releases/download/v1.0.2/Glyphfall-1.0.2-Windows-Swords.mp4) · [Release notes and checksum](https://github.com/tetsuyakaito/glyphwall/releases/tag/v1.0.2)

### Why the Windows presenter is different

Windows and Linux share the same C++ renderer, but on the tested AMD Windows driver, clicking the desktop could trigger fullscreen graphics mode even when the wallpaper was correctly behind the icons. Glyphfall now renders offscreen and copies the finished frame through a reusable pixel buffer into the desktop layer. That adds one readback per drawn frame, but a settled photo does no continuous copying. [Architecture and trade-offs](docs/architecture.md#shared-engine-and-native-boundaries) · [Desktop click test](tests/desktop-click.py)

[![Magnified crop of individual letters and punctuation forming part of a red fish](docs/assets/fall-glyph-detail.png)](docs/assets/fall-coarse.png)

*Detail from the bundled red-fish fixture, enlarged 2× without smoothing.*

## Windows x64

Glyphfall runs behind the icons on your main monitor. This preview was tested on Windows 11 x64 (build 26300.10075). Windows 10 22H2 x64 still needs testing. Your graphics driver must support desktop OpenGL 4.3.

1. Run the [installer linked above](#glyphfall), then open **Glyphfall** from Start.
2. Choose a photo or video with **Open File**, then click **Apply wallpaper**.
3. Click **Stop wallpaper** to restore your ordinary background.

> The installer is unsigned. Windows may show an unknown publisher warning. Check that you downloaded it from the official release and only continue if you trust the file.

## Linux quickstart

Build from source on Arch Linux. The Wayland session needs `zwlr_layer_shell_v1` (tested with Niri) and a working EGL driver with desktop OpenGL 4.3. For X11 and other compositors, see [Linux desktop support](docs/linux.md#linux-desktop-support).

### Build from source on Arch

Install any missing dependencies. The second command is only for the GUI. The CLI does not require Qt.

```sh
sudo pacman -S --needed base-devel cmake ninja pkgconf wayland libglvnd libepoxy freetype2 ffmpeg libpng nlohmann-json libx11 libxext libxfixes libxrandr
sudo pacman -S --needed qt6-base qt6-declarative qt6-svg qt6-wayland ttf-dejavu
```

### Launch the picker

```sh
git clone https://github.com/tetsuyakaito/glyphwall.git
cd glyphwall
cmake -S . -B build-gui -G Ninja -DCMAKE_BUILD_TYPE=Release -DGLYPHFALL_BUILD_GUI=ON
cmake --build build-gui -j6
./build-gui/glyphfall-gui examples/media/scarlet.png
```

Click **Apply wallpaper** to use the bundled demo image. Closing the picker leaves the wallpaper running. To stop it, run `./build-gui/glyphfall stop` from the repository root.

### Try your first switch on Linux

For the CLI-only build, run `cmake --preset release && cmake --build --preset release` from the repository root. In your graphical session, start `./build/glyphfall daemon` in one terminal. In another terminal at the repository root:

```sh
./build/glyphfall set examples/media/scarlet.png
# When you're ready to restore the desktop:
./build/glyphfall stop
```

## Shared picker workflow

- **Open File → Apply wallpaper.** Use **Preview** if you want to see the transition first.
- **Browse Folder → Shuffle.** Choose **Use this folder**, then apply a thumbnail. With at least two supported files, the default shuffle switches wallpapers every two minutes. Set **Shuffle** to **Off** for manual switching.
- **Settings → Save defaults.** Customize the transition, character detail, colors, and FPS. Changes apply live to the active wallpaper; save them for future starts.

## Guides and troubleshooting

- [Picker guide](docs/picker.md): shortcuts, playlists, and settings.
- [Linux guide](docs/linux.md): CLI flags, configuration, and compositor troubleshooting.
- [Windows help](docs/windows.md): tray controls, performance rules, and recovery.
- [Build and test](docs/development.md): MSYS2 packaging, offscreen captures, and debugging.
- [Architecture](docs/architecture.md) · [Benchmarks](docs/benchmarks.md) · [Report a wallpaper problem](https://github.com/tetsuyakaito/glyphwall/issues/new?template=wallpaper-problem.yml).

## License

Glyphfall code is licensed under [GPL-3.0-or-later](LICENSE). See [third-party notices](THIRD_PARTY_NOTICES.md) and [Windows dependency sources](packaging/windows-sources.md). The two wallpapers shown in the demo belong to their respective creators. Bring your own images and videos to use with Glyphfall.
