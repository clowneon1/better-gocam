# GoPro Studio: handover

Written 2026-12-29. "GoPro Studio" (`gopro-studio`) is a working name.

## Status

- **Studio mode is built**, runs as a Windows desktop app, and has an installer. Webcam mode and Files are not started; their tabs are hidden.
- **Blocked on the real camera: it refuses to start any photo or video** (see "Open problem" below). Everything else Studio does was accepted.
- The user approved design version 2, Rust + Tauri, and Studio first. The app must be releasable on **Windows and Mac**.
- On GitHub as a **private** repository, `clowneon1/gopro-studio`. The user will make it public once happy with the result. Licence: MIT (chosen by the agent, for the user to confirm).
- The website is designed and tested (`ui/site`), but not live: see "Going public".

### Open problem: the camera refuses to record

`/gopro/camera/shutter/start` returns HTTP 500 with `{}` for photo and for video. Status shows nothing wrong: ready, not busy, not hot, card OK, 13 h free. It also failed:
with the preview on and off, at 1080p and 5.3K, after claiming external control, after re-enabling USB control, after leaving webcam mode, and after the webcam start/stop workaround from GoPro's FAQ.
The FAQ says cameras are fully functional without a battery if USB power is supplied, so the missing battery is a suspect only if the supply is weak.
Not tried, because they need a person: the camera's own shutter button, turning it off and on, another card, fitting the battery, another USB port or cable.
Check afterwards with `cargo test -p camera --test real -- --ignored --test-threads=1`.

### What has been checked

| Feature | Real camera | Simulated camera |
|---|---|---|
| Find and connect, model, battery, card, time left | Yes | Yes |
| Live picture, 1080p at 25 fps (not recording) | Yes | Yes |
| Settings and presets listed with the camera's own names | Yes | Yes |
| Change resolution to 5.3K; dim frame rates it cannot do | Yes | Yes |
| Load a preset | Yes, by direct call | Yes |
| Several settings changed quickly (clicks are queued, `ui/src/queue.ts`) | Not tried | Yes |
| Record, stop, highlight, photo, copy to the PC | **No, camera refuses** | Yes |
| Live picture while recording | **Unknown** | Assumed |
| Set the clock | Not tried, needs the user's OK | Yes |
| Unplugged, hot, no card, cut download | Not tried | Yes |

All 74 default tests passed on 2026-12-29 (20 interface unit, 38 Rust, 15 browser, 1 desktop window), and the real-camera settings test passed. The real-camera recording test has not been run since the camera began refusing.

## Code

| Folder | What it is |
|---|---|
| `crates/camera` | Camera client. Every call goes through one list of allowed paths, so firmware update and delete cannot be called |
| `crates/sim` | Simulated HERO12 built on `fixtures/hero12`. Run `sim 8080`. Faults: `/sim/fault?hot=1&no_card=1&offline=1&refuse_shutter=1&reset=1` |
| `crates/service` | The app without a window: connection, actions, copying, live picture, and the interface on 127.0.0.1 behind a random token |
| `ui` | Interface, TypeScript. `src/model.ts` has the rules, `src/main.ts` draws. Built into `ui/dist`, which the service embeds |
| `ui/site` | The website: a page with a demo that reuses the app's scene, colours and font. `npm run site` builds it into `ui/dist-site` |
| `src-tauri` | The desktop window. Opens the service's address and releases the camera on exit |

- Needs `ffmpeg` on PATH for the live picture. It is **not bundled yet**.
- The window asks for port 47612 so that the theme choice survives restarts, and uses any free port if it is taken.
- `STUDIO_CAMERA` and `STUDIO_SAVE_DIR` point the desktop app at a simulated camera and a test folder.
- By hand in a browser: `cargo run -p service -- --camera http://127.0.0.1:8080 --save DIR`, then open the printed address.

## Tests

Run in this order; the interface must be built first.

| Command | Covers |
|---|---|
| `cd ui && npm test` | Interface rules (unit) |
| `cd ui && npm run build` | Type check and build |
| `cargo test` | Camera client, service, copying, live picture, against the simulated camera |
| `cargo build --bins`, then `cd ui && npm run e2e` | The whole app in a browser, against the simulated camera, and the built website |
| `ui/node_modules/.bin/tauri build --bundles nsis`, then `cd ui && npm run desktop` | The real desktop window, Windows only. Close the app first |
| `cargo test -p camera --test real -- --ignored --test-threads=1` | **Real camera, only on request.** Restores settings; leaves one short video on the card |

Not automated, check by hand: the installer itself, "Show in folder", and anything on a Mac.

## Going public

1. Choose the public name (see Releasing), rename the repository, and update the links in `README.md` and `ui/site/index.html`.
2. Update "What works today" in `ui/site/index.html` and the table in `README.md` to match "What has been checked".
3. Make the repository public. Everything here, this file and the full history included, becomes readable by anyone.
4. In Settings, Pages, set the source to GitHub Actions, then run the "Website" workflow. It skips itself while the repository is private.

Never commit the camera's serial number, MAC address or real address, or anyone's email. Commits use GitHub's no-reply address (set in this copy's git config).

## Releasing

- **Windows:** the installer builds. It is unsigned, so Windows will warn; a code signing certificate fixes that.
- **Mac:** the code avoids Windows-only parts and `Info.plist` has the local network permission, but **it has never been built or run on a Mac**. It needs a Mac, or `.github/workflows/build.yml` on GitHub (never run). Giving it to others needs a paid Apple Developer account for signing and notarization.
- Bundle an LGPL FFmpeg build for each system.
- **Pick another name.** GoPro is a trademark and GoPro had its own product called GoPro Studio. The name is in `src-tauri/tauri.conf.json`, `ui/index.html`, `ui/site/index.html` and `README.md`; the default save folder is set in `crates/service`.

## Design

- Current design: `design/prototype.html` (second version). View it with `python -m http.server 4173 --bind 127.0.0.1 --directory design`. The black strip at the bottom switches demo states and is not part of the app.
- The user rejected the first version (`design/prototype-v1.html`) as looking "so 2020" and asked for a modern UI with dark and light themes. Do not go back to its flat grey panels.
- Themes: follow Windows by default, with a System/Light/Dark button. All colours are CSS variables at the top of the file.
- Layout: the live picture dominates, with a soft glow taken from it behind the window. One floating dock holds mode, shape, resolution, frame rate, lens and the shutter. A side panel holds presets and other settings, and can be hidden.
- While recording, the side panel slides away and the picture grows. The dock shows the timer, Mark highlight and Stop. Other tabs are disabled.
- Lenses are chosen from pictures of each view. Frame rates explain themselves ("4x slow motion", relative to 25 fps).
- Red is only for recording. Blue marks selection and an active webcam.
- Typeface: Hanken Grotesk, bundled in the app.
- The kayak scene is a sample drawn by a shader. The app shows the camera's preview instead.
- Frame-rate limits in the prototype are illustrative. The app asks the camera.
- Mark highlight uses `/gopro/media/hilight/moment`, which the docs list for HERO12, only while recording. Not yet tried on the camera.

## Working rules

Follow `AGENTS.md`. In short: keep this handover current with every change, and write automated tests for every feature.

## Goal

The user finds GoPro's own Windows app (GoPro Webcam 1.2.2.867) old and short on features, and wants their own better one. In their words, the target is "unlocking all gopro features we normally have on recording with 4k support as well", over USB.

Camera: **HERO12 Black**, firmware H23.01.02.40.00, confirmed over USB.

## Main constraint: 4K

- The documented HERO12 webcam mode offers 720p and 1080p only. The camera firmware sets this limit, not USB speed.
- 4K therefore means recording to the SD card under the app's control, then copying the original file to the PC.
- Live 4K into Zoom or OBS is not in the documented API. The user has been told this.
- Upscaled 1080p must not be presented as 4K.

## Proposed product

**1. Studio mode (built)**
- Choose any recording setting the camera offers: resolution, frame rate, lens, Hypersmooth, bit rate, bit depth, profiles, time lapse, night modes, photo, presets, HindSight.
- Start and stop recording from the PC, with battery and storage status.
- Copy the original file to the PC after recording.
- Low-resolution live preview for framing. Whether it keeps running while recording is untested.
- Build the controls from what the camera reports it supports, not from a hardcoded list.

**2. Webcam mode**
- Live 720p/1080p with Wide, Linear, Narrow and SuperView lenses.
- Processing on the PC: smooth zoom/pan, crop, rotate, mirror, colour, LUTs, saved looks.
- Auto-connect, auto-reconnect, hotkeys, tray icon, snapshots, recording to the PC.
- Audio is not mentioned in the webcam docs, so assume a separate microphone.

**3. Later:** media browser, Wi-Fi, multiple cameras, background blur, face tracking, our own named virtual camera.

## Stack

- Rust + Tauri desktop app, with FFmpeg decoding the video.
- Virtual camera: feed the installed OBS Virtual Camera at first. OBS cannot use it at the same time. How to feed it from Rust has not been worked out.
- Write everything from scratch. Do not copy, patch or redistribute GoPro's binaries.
- Include a simulated camera (a fake HTTP server plus a test video stream) so work can continue without the hardware. Done.

## This PC

| Item | State |
|---|---|
| OS | Windows 11 Pro, build 26200 |
| Rust | cargo 1.97.1 |
| Node | 25.8.0 |
| Python | 3.11.9 |
| FFmpeg | 9.1 full build, on PATH |
| Visual Studio Build Tools 2022 | Installed with the C++ tools; Rust finds them |
| .NET | Runtimes 8 and 10 only, no SDK |
| OBS Studio | 32.2.2, OBS Virtual Camera registered |
| GoPro Webcam | 1.2.2.867 installed; quit it from the tray before testing |

## Camera API

Official docs: https://gopro.github.io/OpenGoPro/http

The page is rendered by JavaScript inside an iframe, so plain fetches return an empty shell. The content is at https://gopro.github.io/OpenGoPro/http/http.html, and the page has a button to download the OpenAPI spec.

The docs have a camera filter showing 5 of 10 cameras by default. HERO12 was not among the models labelled in the parts read. **Select HERO12 in the filter before relying on any setting value.**

### Connection

- USB networking uses NCM. No authentication is needed over USB.
- Address: `http://172.2X.1YZ.51:8080`, where XYZ are the last three digits of the serial number. Example: a serial ending 789 gives `172.27.189.51`.
- The camera can also be found through mDNS, service `_gopro-web`.
- For camera control, enable wired USB control: `/gopro/camera/control/wired_usb?p=1`.
- For webcam commands over USB, **disable** it first: `p=0`.
- The camera needs periodic keep-alive calls.
- Wait until System Busy and Encoding Active are both clear before sending commands. Settings are rejected while recording.

### Endpoints (all GET)

| Purpose | Path |
|---|---|
| Hardware info | `/gopro/camera/info` |
| API version | `/gopro/version` |
| State | `/gopro/camera/state` |
| Capabilities | `/gopro/camera/capabilities` |
| Read a setting | `/gopro/camera/setting?setting=ID` |
| Change a setting | `/gopro/camera/setting?setting=ID&option=VALUE` |
| Keep alive | `/gopro/camera/keep_alive` |
| Shutter | `/gopro/camera/shutter/start`, `/gopro/camera/shutter/stop` |
| Digital zoom | `/gopro/camera/digital_zoom?percent=0..100` |
| Presets | `/gopro/camera/presets/get`, `/load`, `/set_group` |
| Preview stream | `/gopro/camera/stream/start?port=8556`, `/gopro/camera/stream/stop` |
| Media list | `/gopro/media/list` |
| Last captured file | `/gopro/media/last_captured` |
| Download | `/videos/DCIM/{directory}/{filename}` |
| Webcam | `/gopro/webcam/start`, `/stop`, `/exit`, `/preview`, `/status`, `/version` |

The preview stream is MPEG-TS over UDP, port 8554 by default, H.264 on HERO12.

### Webcam start

Example: `/gopro/webcam/start?res=12&fov=4&port=8554&protocol=TS`

- `res`: 7 = 720p, 12 = 1080p
- `fov`: 0 = Wide, 2 = Narrow, 3 = SuperView, 4 = Linear
- `protocol`: `TS` (open `udp://@:PORT`) or `RTSP` (open `rtsp://CAMERA_IP:554/live`). Video is H.264.
- Status codes: 0 off, 1 idle, 2 high power preview, 3 low power preview, 4 unavailable
- Error codes: 0 none, 1 set preset, 2 set window size, 3 exec stream, 4 shutter, 5 com timeout, 6 invalid param, 7 unavailable, 8 exit
- Hypersmooth can only be changed while the webcam is off, so call `/gopro/webcam/exit` first.

### Setting IDs from the docs

| ID | Setting | ID | Setting |
|---|---|---|---|
| 2 | Video resolution | 156 | Video duration |
| 3 | Frames per second | 167 | HindSight |
| 5 | Video timelapse rate | 168 | Scheduled capture |
| 32 | Nightlapse rate | 175 | Control mode |
| 43 | Webcam digital lens | 180 | System video mode |
| 59 | Auto power down | 182 | Video bit rate |
| 108 | Video aspect ratio | 183 | Bit depth |
| 121 | Video lens | 184 | Profiles |
| 122 | Photo lens | 186 | Video easy mode |
| 134 | Anti-flicker | 189 | Max Lens Mod |
| 135 | Hypersmooth | 234 | Frame rate |

Some of these may not apply to HERO12. Option values were not collected, apart from Hypersmooth 0 = off, 1 = low, 4 = auto boost, which the docs label for other models.

Update: the HERO12 option values are now in `fixtures/hero12/settings.json`, copied from the spec's HERO12 entries (`openapi.json` next to `http.html`; look at `x-option-metadata`). Setting 176 (Easy Mode Speed) was left out because of its length.

### Findings from the real camera

- `/gopro/camera/capabilities` returns 404 on this firmware. Valid combinations come from trying a setting (verified):
  - An option number that does not exist (the app uses 250) changes nothing and returns 403, error 4, with `supported_options`: every option there is.
  - An existing option that does not fit now returns 403, error 3, with `available_options`: what works right now. If the camera accepts the trial, the app puts the old value back.
  - Lists arrive mostly in reverse order, and 4K, 2.7K and 1080 repeat once per shape.
- Webcam API version 4. Webcam status was 1 (idle) right after connecting.
- Status 1 = 0 and 70 = 0: no battery fitted, running on USB power. The app must not show this as "0%".
- Status 60 = 500: the camera asks to be polled no more than every 500 ms.
- Status 35 is remaining video time in seconds, 54 is free space in KB, 6 is overheating, 8 busy, 10 encoding, 82 ready.
- The camera clock read 2016-01-01. Offer to set it; do not change it without asking.
- Anti-flicker is 50 Hz, so expect 25/50/100/200 fps rather than 30/60/120/240.
- Settings were compared after the tests on 2026-12-29 and all match the original. USB control was released (p=0). Status 94 and 98 (preset bookkeeping) differ.
- Original key settings, to restore after testing: 2=9, 3=9, 108=1, 121=0, 134=3, 135=1, 182=1, 183=2, 184=0, active preset 8. All of them are in `fixtures/hero12/state.json`.
- `fixtures/hero12/` holds the real responses for tests. The serial number and MAC address in `info.json` are placeholders.

## Safety rules promised to the user

1. **Never include or call the firmware update endpoints** (`/gp/gpSoftUpdate`, `/gp/gpUpdate`).
2. No delete feature in version 1. If one is added later, ask for confirmation every time.
3. First contact with the camera is read-only: model, firmware, battery, webcam status.
4. Record the current settings before testing, and restore them afterwards.
5. If Windows blocks the video, add a narrow rule for that connection only. Do not turn the firewall off.
6. Watch for heat in long sessions, and stop on a temperature warning.

## Next steps

1. Solve the open problem above with the user, then run the real camera tests and tick off the table.
2. Check on the camera: live picture while recording in 4K and 5.3K, copying a large file, highlights.
3. Bundle FFmpeg. Choose a public name.
4. Go public when the user says so (see "Going public").
5. Build Webcam mode, then Files.

## Open questions, to be answered on the real camera

- Why does it refuse to record?
- Does the preview keep running while recording in 4K?
- Does digital zoom work while the webcam is live?
- What is the webcam delay over TS compared with RTSP?
- Does it accept any webcam resolution above 1080p? This is not expected.

## Prompt to paste into Antigravity

> Read AGENTS.md and HANDOVER.md in this folder first. AGENTS.md has the working rules: keep the handover current and write automated tests for every feature. HANDOVER.md covers the goal, the state of the app, how to test it and the safety rules, which you must follow. Run the default tests, then start at "Next steps". Treat anything marked untested or unknown as unknown until it is checked on the camera.
