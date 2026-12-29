# Better GoCam

**Unlock your GoPro as a webcam.** Use a HERO9 to HERO13 Black in OBS, Zoom and other apps over USB, with color presets, grading, zoom, mirror and freeze. For Windows, free and open source.

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/demo-dark.png"><img src="docs/demo-light.png" alt="The website demo: the view from a kayak on a lake, with a row of color presets, lenses, a zoom slider and a mirror button"></picture>

*The interactive demo from the website. The scene is drawn, not camera footage. The presets are the app's own.*

## Get it

**[Download for Windows 11](https://github.com/clowneon1/better-gocam/releases/latest/download/better-gocam-setup.exe)**

This is an early version. The installer is not signed yet, so Windows warns about an unknown publisher. It asks for administrator rights, because Windows only shows a camera to other apps when it is installed for the whole computer.

## What it does

- **Presets:** twelve looks with a live thumbnail each, and your own, saved with the lens and zoom.
- **Color:** light, warmth, saturation, sharpness, color wheels, a curve, filters with a strength, and your own `.cube` files.
- **Framing:** four lenses, zoom, move, straighten, rotate and mirror.
- **Freeze:** the picture stands still while you step away. Hotkeys for this and for your presets work in every app.
- **Tray:** close the window and other apps keep the picture. A red dot on the icon says that a camera is connected. It can start with Windows.
- **Recording tab:** save the 1080p picture and sound to your computer as `.mp4`, or record up to 5.3K on the camera's card and copy the file over.
- **Light:** nothing extra runs while the colors and position are unchanged. "Use graphics card" can be switched off.

## What works today

**Early version.** We only say "real camera" when we have seen it happen on one.

| Feature | Tested on |
|---|---|
| Connects by itself over USB | Real camera |
| Live webcam picture in 1080p | Real camera |
| Shows up as a camera in OBS | Real camera |
| Lenses, filters, zoom, rotate, mirror, freeze | Real camera |
| Color sliders, grading, sharpness and `.cube` files | Simulated camera only |
| Saved presets and hotkeys | Simulated camera only |
| Record the webcam picture and sound to the computer | Real camera |
| Record on the memory card and copy the file | Simulated camera only |
| HERO9, HERO10 and HERO11 | Simulated camera only |
| HERO13 | Not tested yet |
| In Zoom, Meet and Teams | Not tested yet |
| Mac version | Not tested yet |

## Next to GoPro's own app

| | GoPro Webcam 1.2.2.867 for Windows | Better GoCam |
|---|---|---|
| Picture settings | Lens | Lens, resolution, anti-flicker, color, grading, filters, sharpness |
| Framing | No | Zoom, move, rotate, mirror, freeze |
| Presets and hotkeys | No | Yes |
| Record while it is a webcam | No | Yes, to the computer |
| Largest webcam picture | 1080p | 1080p, the camera's limit over USB |
| Cameras | HERO8 to HERO13 | HERO12, tested. HERO9, 10, 11 and 13 should work, not tested yet |
| Mac | Yes | Not yet |
| Tried in Zoom, Meet and Teams | Yes | Not yet, only OBS |
| Open source | No | Yes |

Source: [GoPro's support page](https://community.gopro.com/s/article/GoPro-Webcam?language=en_US), read on 29 December 2026.

## Build it

You need [Rust](https://rustup.rs) and [Node](https://nodejs.org) 22 or newer. The tests and the simulated camera also need [FFmpeg](https://ffmpeg.org) on your PATH; the app itself does not. On Windows, also install the Visual Studio C++ build tools.

```sh
cd ui
npm ci
npm run build
npm run tauri -- build
```

The installer ends up in `target/release/bundle`. It asks for administrator rights, because Windows only shows a camera to other apps when it is installed for the whole computer.

## Try it without a camera

A simulated HERO12 is included. After `npm run build`, start each of these in its own terminal, then open the address the second one prints:

```sh
cargo run -p sim -- 8080
cargo run -p service -- --camera http://127.0.0.1:8080 --save recordings
```

## Tests

```sh
cd ui && npm test && npm run build && cd ..   # interface rules
cargo test                                    # camera client and app service
cargo build --bins
cd ui && npx playwright install chromium-headless-shell && npm run e2e   # the whole app and the website
```

None of these need a camera. [HANDOVER.md](HANDOVER.md) covers the desktop window test, the tests for a real camera, the design and what is left to do. [AGENTS.md](AGENTS.md) has the rules for contributions: every feature needs tests.

## Careful with your camera

The app can only send commands on a fixed list. Firmware updates and deleting files aren't on it, and a test checks that. It uses GoPro's published [Open GoPro](https://gopro.github.io/OpenGoPro/) interface.

## Updates and privacy

When you open the app, it asks GitHub whether there is a newer version, at most once an hour. If there is one, an **Update** button appears. It is downloaded and installed only if you click **Update now**, and only if it matches the checksum GitHub lists. Nothing about you or your camera is sent, and the app itself contacts nothing else on the internet.

## Licence

[MIT](LICENSE). This is an independent project, not made or endorsed by GoPro. GoPro and HERO are trademarks of GoPro, Inc.
