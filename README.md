# GoPro Studio

Run a GoPro HERO12 Black from your computer over USB: live picture, every recording setting, presets, and the original file copied to your computer after recording.

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/demo-dark.png"><img src="docs/demo-light.png" alt="The website demo: a sample kayak scene with resolution, frame rate, lens and record controls"></picture>

*The interactive demo from the website. The scene is drawn, not camera footage.*

**Early version.** Recording has so far worked only on the simulated camera, not on a real one.

| Feature | Tested on |
|---|---|
| Connect by itself over USB | Real camera |
| Live picture, 1080p at 25 fps | Real camera |
| Settings and presets, with choices that don't fit dimmed | Real camera |
| Record video, take photos, mark highlights | Simulated camera only |
| Copy the original file to your computer | Simulated camera only |
| Mac version | Not tested yet |
| Webcam for Zoom, Meet and OBS | Planned |
| Browse files on the camera | Planned |

## About 4K

The live picture a HERO12 sends over USB stops at 1080p. For 4K and 5.3K, the camera records to its own memory card and the app copies the original file over the cable.

## Build it

You need [Rust](https://rustup.rs), [Node](https://nodejs.org) 22 or newer, and [FFmpeg](https://ffmpeg.org) on your PATH. On Windows, also install the Visual Studio C++ build tools.

```sh
cd ui
npm ci
npm run build
npm run tauri -- build
```

The installer ends up in `target/release/bundle`.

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

## Licence

[MIT](LICENSE). This is an independent project, not made or endorsed by GoPro. GoPro and HERO are trademarks of GoPro, Inc.
