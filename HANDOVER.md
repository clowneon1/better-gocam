# Better GoCam: handover

Written 2026-12-29. Better GoCam (repository `better-gocam`) was called GoPro Studio before. The local folder is still `gopro-studio`.

## Direction (2026-12-29)

One app with two tabs at the top: **Webcam**, the main one, and **Recording**. The user first dropped recording, then asked to keep it in its own tab, with two places to record to:

- **This computer:** saves the live 1080p webcam picture and sound. No memory card and no camera shutter involved.
- **Memory card:** every camera setting, up to 5.3K, with optional automatic transfer to the PC. (The user wrote "ssd"; taken to mean the camera's SD card.)

- The user renamed the repository to **better-gocam** (2026-12-29). The app is renamed too.
- **Low load is a main rule:** the user streams and plays games at the same time and does not want much GPU work. No AI upscaling, background blur or face tracking. **On everything GoPro Webcam also does, the load must be equal or lower. New features may cost more.** GoPro Webcam has not been measured yet; do that with the same camera, in OBS, beside the same game, counting helper processes. Targets: under 3% GPU and under 3% CPU at 1080p. Replace the MJPEG preview, use the hardware video decoder, and stop the preview when the window is hidden.

### Live video, measured on the real camera

The camera has two live channels, both H.264 in MPEG-TS over UDP:

| | Webcam channel (`/gopro/webcam/start`, USB control off) | Preview channel (`/gopro/camera/stream/start`, USB control on) |
|---|---|---|
| Size | 1920x1080 (720 also listed) | 1920x1080; **1920x1680 in 8:7**; 1920x1440 in 4:3; 1080x1920 in 9:16 |
| Frame rate | 25 at 50 Hz | 25 at 50 Hz, 29.97 at 60 Hz, also when the camera is set to 50 or 60 fps |
| Data rate | about 6.5 Mbit/s | about 3.3 Mbit/s |
| Sound | **Yes**, AAC stereo 48 kHz, about -31 dB in a quiet room | Track present but silent (-91 dB) |
| Lenses | Wide, Narrow, SuperView, Linear | Wide, SuperView, HyperView, Linear, horizon lock |
| Color | Not tested | Log clearly changes the picture; HDR little visible difference |

- **No live 4K.** `webcam/start` with res 1, 100, 18 or 4 returns 400, error 6, and `supported_settings` lists only 720 and 1080. Setting the camera to 4K or 5.3K does not enlarge the preview.
- HyperView is refused at 1080p25 but works at 5.3K25. Horizon leveling (8) was refused at 1080p25 and 5.3K25; horizon lock (10) works.
- `digital_zoom` works on the preview.
- Setting 43 (webcam lens) cannot be set directly (500); it follows `fov` in `webcam/start`.
- The user's USB link reports 426 Mbit/s (USB 2 class) and moved 200 to 280 Mbit/s in a 6 MB test. Live video needs under 7, so the cable is not the limit.

### Clarity, compared on the real camera

One scene in dim indoor light, single frames, judged by eye:

- **The webcam channel is clearly sharper than the preview channel** (thin lines and fur on a small poster survive only there). Make it the default.
- **Tighter lenses and camera zoom showed no extra detail** on small text on a nearby monitor: Wide, Linear, Narrow, zoom 50 and 100 were equally unreadable once enlarged. Do not advertise them as sharper. The monitor was close and at an angle, so focus may have been the limit; not settled for a person at normal distance.
- `digital_zoom` returns 500 on the webcam channel (tried with USB control off), and zoom set beforehand does not carry over. Zoom there has to be done on the PC.
- 8:7 adds height, not clarity. The user does not care about a wider or taller canvas.

- **The webcam channel ignores Log.** Setting 184=2 was accepted, but brightness and saturation did not change (mean Y 82.8 against 83.1). Log only works on the softer preview channel.
- Anti-flicker 60 Hz makes the webcam channel run at 29.97 fps instead of 25.

### Webcam scope agreed in discussion (2026-12-29), built

For a mounted camera, on the webcam channel: zoom and position, rotate, mirror, the four webcam lenses, color correction, color grading, filters (`.cube` LUTs), sharpening, anti-flicker, saved looks with hotkeys, tray icon, start with Windows, automatic reconnect. Dropped from the webcam: stabilization, horizon lock, HyperView, vertical and 8:7, "be right back", AI features. Microphone: not a main feature, maybe later. Build all color controls into one lookup table so the load stays the same however many are used. Proposed: Windows' own video decoder instead of FFmpeg, and a window that exists only while open. 

### Plan and design

Design: `design/webcam.html`, clickable, with working picture controls on a drawn sample scene. The black strip is not part of the app. The user liked the earlier design (`design/prototype.html`) and asked for its style to be kept, so do not turn this into a sidebar editor:

- Large picture with a glow around it. A floating dock below with three groups (Frame, Color, Grading), each showing its values in large type. The former record button is now Freeze.
- Clicking a value opens a low, wide pop-up. Keep pop-ups low so the face stays visible while adjusting it.
- A side panel with looks as live thumbnails, settings and hotkeys. It can be hidden.
- "Fix automatically" and "Click something white" use fixed values, and "Add a filter file" does nothing in the prototype.

1. **Done:** two tabs, webcam channel (lens, 1080p or 720p, light flicker), recording to this computer, simulated webcam, new name.
2. **Works in OBS with the real camera** (2026-12-29), through our own Windows 11 virtual camera. See "The camera for other apps". Still to do: Zoom, unplugging while OBS is open, and the load comparison with GoPro Webcam.
3. **Built (2026-12-29):** lens, light flicker, tray icon, automatic reconnect, remembered choices, zoom, position, rotate, mirror, freeze, presets with hotkeys, start with Windows. See "Position and freeze" and "Hotkeys and start with Windows". The load beside a game is measured, see "Measured load".
4. **Built (2026-12-29):** color, grading wheels and curve, filters, `.cube` files, sharpening, compare, automatic fix, white picker. See "Colors".
5. **Done (2026-12-29):** installer, website with the kayak demo, README, comparison, About page, updater, public repository. Public releases v0.1.0 and v0.1.1 on 2026-12-30. Still open: Mac.

Targets (results in "Measured load"): installer under 10 MB, memory under 60 MB with the window closed, under 3% CPU and GPU. Every step needs unit and automated tests, including a load test.

### Cloud builds

**Windows** is `build.yml`, on every push. **The Mac** has its own workflow, `mac.yml`, started by hand only (Actions, "Build Mac", "Run workflow"), on the user's word (2026-12-30): GitHub often has no free Mac and then cancels the job, which made every build look failed. Run it when working on Mac support. Of the Mac jobs on 2026-12-29 that got a computer, the first passed and two failed in the browser tests, the last because the website's theme test ran out of time. The fix for that (less motion in the demo) has not run on a Mac.

In the cloud (`CI` set) the browser tests run two at a time and wait longer.

## Status

**In short.** Done: everything in "Plan and design", tested on the simulated camera; the code and website are public. v0.1.1 is public. Left: the remaining checks on the real camera, and a first real update.

- **Installed on this PC:** a build from 2026-12-29 21:54, before v0.1.0. It says 0.1.0, so it should offer v0.1.1. The user wants to try that update; result not known yet. Ignore `GoPro Studio_0.1.0_x64-setup.exe` beside it; it is an old build.
- Both tabs are built and pass on the simulated camera. The camera for other apps is installed on this PC and works in OBS 32 with the real HERO12.
- **The webcam runs on the real camera in real use.** On 2026-12-30 the installed app had run for over 4 hours while the user streamed from OBS, with the camera on Narrow, zoom 1.1 and the Natural filter, and the camera did not report overheating. This was read from the processes, the settings, the camera's status and OBS's log; asked about freezes, delay and wrong colors on the stream, the user said it **looks good** (2026-12-30).
- Recording to the memory card is **blocked on the real camera** (see "Open problem"). Recording to this computer should not be affected, because it never uses the shutter.
- The live picture stays H.264. The window decodes it with WebCodecs, and `crates/service/src/mp4.rs` repacks a recording as `.mp4`. The camera stops about two seconds after the last viewer (window, recording or other app) leaves. Not confirmed: that a minimized desktop window counts as hidden.
- The user approved the look of `design/webcam.html`, Rust + Tauri, and releases for **Windows and Mac**.
- **Public since 2026-12-29**, on the user's word: https://github.com/clowneon1/better-gocam. Licence: MIT. The user was asked to confirm MIT, then said to make it public without naming the licence.
- The website is live: https://better-gocam.codepenguin.in (since 2026-12-30). GitHub Pages hosts it, `pages.yml` publishes it on every push that changes `ui`, and Cloudflare only holds the address (CNAME `better-gocam` to `clowneon1.github.io`, DNS only; the domain is set in the repository's Pages settings). The old address https://clowneon1.github.io/better-gocam/ leads there, and the app's About page still uses it.

How the tabs work (`crates/service/src/engine.rs`):

- `Mode` is `webcam`, `record` (memory card) or `computer`. The first and last share the webcam channel, so switching between them does not restart the picture.
- The webcam needs USB control off, camera settings need it on. Changing light flicker leaves webcam mode for a moment, sets it, and returns.
- Tabs are locked while recording. If the camera is already recording when the app connects, the app opens on Recording and does not interrupt it.
- Recording here (`saver.rs`) writes the stream untouched to `GoCam DATE TIME.ts`, then repacks it as `.mp4` with our own code (`mp4.rs`), so users need no FFmpeg. Picture and sound are not changed. After lost packets the picture stands still until the next key picture and sound stays in step. If the stream is something `mp4.rs` does not know, FFmpeg is tried if it is installed; otherwise the `.ts` stays. The `.ts` also survives a crash. A 6 second recording from the real camera decodes without errors (2026-12-30). Unplugging the camera or closing the app saves what was recorded.

### Known problems

- Recording to the memory card fails on the real camera; see the next section.
- The installer is unsigned, so Windows warns.
- An app that opens the camera while the picture is frozen gets one current picture first.
- On this PC the window decodes the real stream in software, because the graphics card refuses it there. The picture for other apps does use the card.
- Our load is measured (see "Measured load"), but never compared with GoPro Webcam, so "equal or lower" is still a goal, not a result.
- Never tried: a real update, the installer's request to a running copy to close, uninstalling, Zoom, Meet and Teams, hotkeys inside a full-screen game, start with Windows.

### Fixed on 2026-12-30, found on the real camera

Zoom, mirror or rotate **without** any color change gave other apps a harsh picture with crushed blacks, when the graphics card was used. The 2-step table that changes nothing was read as if it had 33 steps (`paint.rs`). The app's own window was right. The build installed on this PC still has it; the user did not see it, because the Natural filter uses the full table.

### Measured load

Real HERO12, Narrow at 1080p, zoom and filter on, window closed, while streaming from OBS with Valorant open. One minute on 2026-12-30, RTX 3070, 16 logical processors. Percentages are of the whole PC:

| | CPU | GPU 3D | GPU video decoder | Private memory |
|---|---|---|---|---|
| better-gocam.exe (no helper processes) | 0.27% | 0.96% | 3.11% | 14 MB |
| Windows' camera service (FrameServer) | 0.13% | none seen | none seen | 11 MB |

CPU and memory targets are met. GPU 3D is under 3%; the separate decoder unit is just over. Not measured: with the window open, and GoPro Webcam under the same conditions.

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
| Webcam tab: lens, quality, light flicker | Yes: all four lenses, 720p, 60 and 50 Hz | Yes |
| Record the webcam picture and sound to the PC | Yes: 6 s, `.mp4` with sound, decodes without errors | Yes |
| Colors, grading, filters, sharpening, in the window and for other apps | Filters only: Natural in OBS (user says it looks good), Grayscale measured | Yes |
| Remembered choices, Linear at start, graphics card switch, tray | Not tried | Yes |
| Zoom, position, rotate, mirror, freeze | Yes for other apps: zoom 1.1 in OBS, mirror, half turn and freeze measured | Yes |
| Own presets, hotkeys | Not tried | Yes |
| About and updates, up to starting the installer | Needs no camera | Yes, with a local server in place of GitHub |
| Record to the card, stop, highlight, photo, copy to the PC | **No, camera refuses** | Yes |
| Live picture while recording | **Unknown** | Assumed |
| Set the clock | Not tried, needs the user's OK | Yes |
| Unplugged, hot, no card, cut download | Not tried | Yes |

All default tests passed on 2026-12-30 on Windows: 56 interface unit, 127 Rust, 51 browser (app and website), the desktop window test (tray, remembered choices, real hotkey presses, closing for an update) and 3 installer tests. The simulated picture is full range BT.709 like the real one. The installer is about 3.4 MB. The real-camera tests have not been run with this version. `VirtualCamera::start` and `src-tauri/camera.nsh` have no automated run, because they need administrator rights: check them by hand by installing.

### Colors

- `crates/look` turns the whole look (light, warmth, tint, saturation, wheels, curve, filter) into **one 33x33x33 color table**. More changes do not mean more work. Sharpening is separate.
- Other apps: `crates/vcam/src/paint.rs` applies the table in two small Direct3D 11 passes right after decoding. `crates/look/src/nv12.rs` does the same on the processor. A test compares the two. With nothing changed, neither runs.
- The window: `ui/src/paint.ts` (WebGL2) uses the same table, from `/api/look`. Only the Webcam tab shows the colors. Recordings keep the camera's own colors, and the panel says so.
- Slider markup holds no values (`ui/src/color.ts`), so the camera's status every second cannot interrupt a drag.
- **Presets** (`PRESETS` in `ui/src/look.ts`) are at the top of the side panel, each with a live thumbnail. One click sets contrast, saturation, grading and filter; exposure, white balance and sharpness stay, because they fit the room. The user did not find the filters inside Color, so keep presets visible. 
- **Your presets** (user's request): "Save current as preset" stores every color choice, the lens and the position under a name, up to 50, in `settings.json`. The same name replaces it. Deleting asks first. Using one with another lens restarts the picture (about 3 s).
- Filters are our own: Natural, Soft portrait, Clean daylight, Golden hour, Soft film, Warm film, Teal and orange, Crisp, Cool night, Grayscale, Black and white. The user asked for natural presets from the web; no pack was found whose licence clearly allows shipping it in an MIT app, so none was copied. Users can add `.cube` files (1D or 3D).
- If this computer falls behind, some pictures are skipped so the delay cannot grow, but at least every fifth is shown (`pace` in `output.rs`). A first version skipped all of them and froze.
- Added filters are deleted with the x on their picture, after asking. Presets that used one go on without a filter.

### Position and freeze

- `crates/look/src/view.rs` turns zoom (1 to 4), position, straighten (15 degrees either way), quarter turns and mirror into six numbers (`Place`) that say where each shown point comes from. The picture always fills the frame. Left and right are as seen on the screen, also when mirrored.
- The graphics card uses them in the same two passes as the colors, so there is no extra pass. The processor version is `move_nv12`, and a test compares the two. The window uses the same numbers (`ui/src/paint.ts`). Both glide to a new zoom (`glide`, once in Rust and once in `ui/src/view.ts`; keep them alike).
- In the window: scroll on the picture to zoom, drag to move. Recordings are not zoomed or turned, just as they keep the camera's colors.
- **Freeze** keeps the last picture in other apps, even with the camera unplugged. It is not remembered. Known gap: an app that opens the camera while the picture is already frozen first gets one current picture, then stands still.

### Hotkeys and start with Windows

- Both are checkboxes under Settings, shown only by the desktop app (`Config.desktop`). Hotkeys are **off at first**, because they take keys from other apps: Ctrl+Alt+1 to 9 for the user's presets in order, Ctrl+Alt+F to freeze. Keys another app already uses are named under the checkbox.
- `follow` in `src-tauri/src/main.rs` applies them. Tests (`STUDIO_CAMERA`) use Ctrl+Alt+Shift and never touch the computer's start.
- Start with Windows runs the app with `--hidden`: only the tray icon. The state is read from Windows, not from `settings.json`. The uninstaller removes it.

### About and updates

Taken over from the user's agentpaw (`desktop-pet`), at their request, so that people who have the app get fixes.

- The round "i" at the top right opens About. When there is a newer version it turns into a blue **Update** button. It also works without a camera.
- `crates/service/src/update.rs` asks GitHub for the newest **published** release when the window opens, at most once an hour. Nothing is installed until the user clicks "Update now". A window left in the tray does not ask.
- Only `better-gocam_<version>_x64-setup.exe` from this repository's release is accepted, and its size and SHA-256 must match what GitHub lists. The checked file is kept open so that nothing can replace it before Windows starts it with administrator rights.
- Unlike agentpaw, the installer needs administrator rights, so Windows asks. "No" changes nothing and is said in About. Otherwise the app closes itself, releases the camera, and the installer opens the new version (`/P /R /UPDATE`).
- Not while recording or copying. Copies that were not installed, and Macs, are told about a new version and sent to the release page.
- The window can only open the fixed pages in `page()`, never another address.
- Tests use a local server in place of GitHub (`ui/tests/github.ts`, `service --updates URL`, `STUDIO_UPDATES`). They do everything except start the installer. The real GitHub was asked and an installer downloaded from it on 2026-12-29 (`cargo test -p service --lib -- --ignored` repeats the check). **A real update from one published version to the next has never been tried.**
- `camera.nsh` also asks a running copy to close before installing over it.

### Make a release

The updater only sees published releases, so nothing reaches users before step 4.

1. Set the new version under `[workspace.package]` in `Cargo.toml`. It is the only place (`tauri.conf.json` has none on purpose). Run a build so that `Cargo.lock` follows, then commit and push.
2. `git tag v0.2.0 && git push origin v0.2.0`. `.github/workflows/release.yml` tests, builds and makes a **draft** release. Used for v0.1.0 and v0.1.1. It does not run the browser and desktop tests: wait for the Build run of the same commit too.
3. In the draft, write one line per change (kept as `docs/release-VERSION.md`) (`- **Bold start.** Rest.`) above any heading. The app shows those lines as "What's new".
4. Install the draft's file and try it, then publish the draft. `better-gocam-setup.exe` in it is the same file under a name for lasting links.

### Settings that are remembered

- `%APPDATA%\Better GoCam\settings.json`: lens, quality, colors, position, own presets, hotkeys on or off, automatic transfer, graphics card. Added filters are in `filters` beside it. The webcam starts with **Linear** (the user's choice), whatever the camera had. Light flicker is remembered by the camera itself. Theme and "record to" are kept by the window. The side panel is open at every start (user's request), also after it was hidden. The app always opens on the Webcam tab.
- "Use graphics card" (user's request, as in GoPro Webcam) shows the card's name. Off moves the decoding and the colors for other apps to the processor, and the window's decoding too. The window still draws colors with WebGL. GoPro's app lets people choose between several cards; ours uses Windows' first one.
- 30 fps at 50 Hz is not possible: the camera ties 50 Hz to 25 fps and 60 Hz to 29.97 (user asked, 2026-12-29).

### Tray

Closing the window removes it from memory; the app stays in the tray and other apps keep the camera. A click on the icon or starting the app again brings the window back. The menu has Open and Quit. `better-gocam.exe --quit` closes a running copy properly; the uninstaller uses it.

### The camera for other apps (`crates/vcam`)

- `vcam.dll` is loaded by Windows' camera service (FrameServer). The app registers it with `MFCreateVirtualCamera`, lifetime System, so it **stays in Windows when the app closes** (plain grey). With lifetime Session, OBS froze when the app closed and did not recover on reopening. The uninstaller runs `better-gocam.exe --remove-camera`. The installer puts the file in Program Files and under HKLM (`src-tauri/camera.nsh`), so it is per machine.
- **Windows 10:** `MFCreateVirtualCamera` does not exist there, so other apps cannot see the camera. The installer says so before its first page and offers Cancel (`WarnOldWindows` in `camera.nsh`, below build 22000). Silent installs and updates from the app skip it. A DirectShow filter would add Windows 10; decided against for now (2026-12-30). Nothing has been tried on a real Windows 10 PC; the tests make this computer count as too old.
- **No restart:** when Windows still holds the old `vcam.dll` during an update, it is renamed and deleted at the next restart, whenever that is. The installer's last page used to ask for a restart because of this; it no longer does. v0.1.0 has neither this nor the Windows 10 warning.
- The service side creates shared memory (`Global\\BetterGoCam`) while an app has the camera open. That tells `crates/service/src/output.rs` to decode (graphics card first, processor as fallback) and write NV12 pictures. Nobody looking means no decoding.
- GoPro sends full range color. It is converted to the 16 to 235 range webcam apps expect.
- Offered sizes: 1080p and 720p, NV12, 30 fps. Measured: 0.5 ms to put and 0.9 ms to take a 1080p picture; 4 ms to enlarge 720p.
- Real camera stream, measured 2026-12-29: H.264 High, 1080p25, full range BT.709, a key picture every 13, first packet after 2.75 s, no PES length. `crates/service/src/ts.rs` reads it.
- **Checked on the real camera, 2026-12-29:** opened through DirectShow it gives exactly 25.0 new pictures a second at 1080p, range 16 to 235. OBS shows it within half a second, right way up. A lens change holds the picture about 2.7 s, the time the camera needs.
- On this PC (RTX 3070) the window's WebCodecs decoder fails on the real stream with the graphics card ("Decoding error") and works in software. `ui/src/video.ts` moves to software by itself. The simulated stream does not show this. Why the card refuses it is not known; the app's own decoder for OBS does use the card.
- `STUDIO_CAMERA` (tests) never registers a camera in Windows. `service --output NAME` uses only the shared memory.

## Code

| Folder | What it is |
|---|---|
| `crates/camera` | Camera client. Every call goes through one list of allowed paths, so firmware update and delete cannot be called |
| `crates/look` | Colors and position: the look, filters, `.cube` files, the table made from them, zoom and rotation |
| `crates/vcam` | The camera for other apps, the decoder, and the graphics card work (Windows) |
| `crates/sim` | Simulated HERO12 built on `fixtures/hero12`. Run `sim 8080`. Faults: `/sim/fault?hot=1&no_card=1&offline=1&refuse_shutter=1&refuse_webcam=1&reset=1` |
| `crates/service` | The app without a window: connection, actions, copying, live picture, and the interface on 127.0.0.1 behind a random token |
| `ui` | Interface, TypeScript. `src/model.ts` has the rules, `src/main.ts` draws. Built into `ui/dist`, which the service embeds |
| `ui/site` | The website: a page with a demo that uses the app's own drawing code and preset tables (`public/looks.bin`) on the kayak scene from `src/lens.ts`. A drawn person at a desk was tried and the user preferred the kayak. After changing a preset or filter, run `LOOKS=1 npx playwright test color -g website` in `ui`; a test fails until you do. `npm run site` builds it into `ui/dist-site` |
| `src-tauri` | The desktop window. Opens the service's address and releases the camera on exit |

- The simulated camera and the tests need `ffmpeg` and `ffprobe` on PATH. The app does not, and nothing is bundled.
- The window asks for port 47612 so that the theme choice survives restarts, and uses any free port if it is taken.
- `STUDIO_CAMERA`, `STUDIO_SAVE_DIR`, `STUDIO_DATA_DIR`, `STUDIO_PORT` and `STUDIO_PREVIEW_PORT` point the desktop app at a simulated camera, test folders and other ports. `STUDIO_UPDATES` is a test server for updates; with `STUDIO_CAMERA` alone it never asks GitHub. With `STUDIO_CAMERA` it also runs under another name, so it can run beside the user's copy.
- By hand in a browser: `cargo run -p service -- --camera http://127.0.0.1:8080 --save DIR`, then open the printed address. Add `--record` to start on the Recording tab.

## Tests

Run in this order; the interface must be built first. Do not let cargo build while the browser tests run: they use `target/debug/sim.exe`, and Windows then refuses to replace it.

| Command | Covers |
|---|---|
| `cd ui && npm test` | Interface rules (unit) |
| `cd ui && npm run build` | Type check and build |
| `cargo test` | Camera client, service, copying, live picture, against the simulated camera |
| `cargo build --bins`, then `cd ui && npm run e2e` | The whole app in a browser, against the simulated camera, and the built website |
| `ui/node_modules/.bin/tauri build --bundles nsis`, then `cd ui && npm run desktop` | The real desktop window and tray, and the installer's Windows 10 warning and last page (`installer.spec.ts`: a small installer built around `camera.nsh`, it installs nothing), Windows only. If a copy runs from `target/release`, rename its file before building |
| `cargo test -p service --test real -- --ignored --nocapture` | **Real camera, only on request, app closed.** The whole app as another app sees it: lenses, sizes, flicker, colors, mirror, turn, freeze, recording here. About 75 s, restores settings. "No picture" on the first run means Windows' firewall did not know the test program yet: allow it and run again |
| `cargo test -p camera --test real -- --ignored --test-threads=1` | **Real camera, only on request.** Restores settings; `records_and_stops` leaves one short video on the card (skipped on 2026-12-30, the other two were run) |

Not automated, check by hand: start with Windows (switch it on, sign in again, only the tray icon appears), hotkeys inside a full-screen game, clicking the tray icon and its menu, the installer itself (its warning and last page are automated), the warning on a real Windows 10 PC, a real update (also answering No to Windows' question), the links in About, "Show in folder", and anything on a Mac.

## Public repository and website

The headline is "Unlock your GoPro as a webcam", after the user's own suggestion. The website and README say "Simulated camera only" for everything not yet seen on a real camera. After the user has tried it, update the table in both, matched to "What has been checked", and retake `docs/demo-*.png` if the page changed.

Everything here, this file and the full history included, can be read by anyone. Never commit the camera's serial number, MAC address or real address, or anyone's email. Commits use GitHub's no-reply address (set in this copy's git config).

## Releasing

- **Windows:** the installer builds. It is unsigned, so Windows will warn; a code signing certificate fixes that.
- **Mac:** the first cloud run built and tested it on a Mac, installer included. Nobody has used it on one, and there is no camera for other apps there. Giving it to others needs a paid Apple Developer account for signing and notarization.
- The name is in `src-tauri/tauri.conf.json`, `ui/index.html`, `ui/site/index.html` and `README.md`; the default save folder is set in `crates/service`.

## Design

- Webcam design: `design/webcam.html` (see the plan above). Recording tab: `design/prototype.html` (second version). View it with `python -m http.server 4173 --bind 127.0.0.1 --directory design`. The black strip at the bottom switches demo states and is not part of the app.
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

**1. Recording to the memory card (built)**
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

- Rust + Tauri desktop app. Windows' own decoder and WebCodecs decode the video.
- Virtual camera: our own, `crates/vcam` (Windows 11 only). OBS Virtual Camera is not used.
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

1. Go through "Checks left on the real camera" below with the user, when they are not streaming.
2. Measure GoPro Webcam (installed on this PC) the same way as in "Measured load", with the same camera, OBS and game, counting its helper processes.
   Do not build, test or touch the camera while the user is streaming or playing.
3. Solve the open problem above with the user, then check memory card recording. This need not hold up the first release.
4. The user updates the copy on this PC to v0.1.1 from inside the app (also replaces the build with the crushed blacks). Check: the app closes, comes back as 0.1.1 without asking for a restart, and OBS still shows the camera.

### Checks left on the real camera

By hand, with OBS open. Tick off here and update "What has been checked".

- [ ] Other presets, a grading wheel, sharpening and an added `.cube` file: the window and OBS look the same
- [ ] Quarter turn and straighten, in OBS
- [ ] Freeze with the camera unplugged
- [ ] Hotkeys in Valorant: Ctrl+Alt+F freezes, Ctrl+Alt+1 loads the first own preset (save one first)
- [ ] Close the app with OBS open, then open it again: the picture comes back
- [ ] Unplug the camera with OBS open, then plug it in: the picture comes back
- [ ] OBS and Zoom use the camera at the same time
- [ ] Record a longer clip to this computer: sound stays in step
- [ ] Start with Windows: after signing in again, only the tray icon appears
- [ ] Load with the app's window open
- [ ] Last: uninstalling removes the camera from Windows; then install again

## Other camera models

The app never checks the model. Read from GoPro's `openapi.json` on 2026-12-29 (`x-supported-cameras`, plus the tables in `webcam/start`); nothing here was tried on a camera other than the HERO12:

- **HERO13:** every command the app uses is documented. Should work as it is, at least the webcam.
- **HERO9, 10, 11 and 11 Mini, as a webcam:** code written 2026-12-29, simulated only (`Faults.older`). `Client::for_model` leaves out `port` and `protocol`, listens on 8554, and does without info, clock and USB control. The camera is then called "GoPro". Memory card (written 2026-12-29, simulated only): the newest file is found by its number in the media list (`newest`), because `last_captured` is missing. The HERO9 has no documented shutter: the app says to use its button, and copies the file afterwards. Settings these models lack do not appear. `Faults.mini` is the 11 Mini.
- **HERO8:** left out on the user's word (2026-12-29), because it is not in GoPro's public API. GoPro Webcam does support it, so keep saying that in the comparison.
- **MAX 2, LIT HERO, Mission 1:** the webcam commands do not list them.
- The spec's labels are incomplete: the webcam commands are labelled HERO13 only, yet work on the HERO12.

## Where the release stands

**v0.1.1 is public since 2026-12-30** (tag at commit 149e97b): https://github.com/clowneon1/better-gocam/releases/tag/v0.1.1. It adds the Windows 10 warning and drops the restart question. The public download matches the checked draft (SHA-256), and the updater's own code found and downloaded it from GitHub. **This installer has not been installed on a PC yet.** The Build run of the tag failed only because the new installer tests looked for `makensis` in the wrong folder; fixed in later commits that change tests only, which pass in the cloud. One installer test run failed once on this PC before the tests were made steadier; the cause was not found and it has not come back.

**v0.1.0 is public since 2026-12-30** (commit 5d25aa5): https://github.com/clowneon1/better-gocam/releases/tag/v0.1.0. README and website always link to the newest release. Its checksum was compared after downloading, and the same commit passed all default tests here and in the cloud. **This exact installer has not been installed on a PC yet**; an earlier build with the same installer script was. The outdated draft is kept as "Old 0.1.0 draft, do not publish"; ask the user before deleting it.

- **Tray:** a red dot and "camera connected" while a camera is connected (`red_dot`, `show_connection`). Seen by the user in the real tray; they found it too big, so it is smaller now and in the top right corner, as they asked. Three new logos were offered and the user kept the old one.
- **Cloud, Windows:** everything passes, the desktop window test included (run 52564880159, commit db74761). That test needed its port 9433 set in the registry by `build.yml`: the window's browser part ignored `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` there, probably because the cloud computer runs as administrator.
- **Tests:** on 2026-12-29 the full default suite passed on this PC, including the smaller dot and the side panel: 127 Rust, 56 interface, 50 browser and the desktop window. The color wheel test failed now and then (3 of 12) because it measured the popup while it was sliding in; it now waits for that to end (40 of 40). The mirror and freeze test failed now and then because something in the test picture crosses the spots it reads; it now takes the middle of five pictures.

## Open questions, to be answered on the real camera

- Why does it refuse to record?
- Does the preview keep running while recording in 4K?
- Does digital zoom work while the webcam is live?
- What is the webcam delay over TS compared with RTSP?
- Does it accept any webcam resolution above 1080p? This is not expected.

## Prompt to paste into Antigravity

> Read AGENTS.md and HANDOVER.md in this folder first. AGENTS.md has the working rules: keep the handover current and write automated tests for every feature. HANDOVER.md covers the goal, the state of the app, how to test it and the safety rules, which you must follow. Run the default tests, then start at "Next steps". Treat anything marked untested or unknown as unknown until it is checked on the camera.
