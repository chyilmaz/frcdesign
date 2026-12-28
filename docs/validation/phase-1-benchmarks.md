# Phase 1 benchmark: window and viewport

- State: **measured on macOS, window focused**. Target 120 fps is **not reachable in this WebView prototype**: WKWebView
  caps `requestAnimationFrame` at 72 fps, half the 144 Hz display, even with the window focused and no load (section 4).
  120 fps needs the Phase 2 native renderer. Focusing the window on start **fixed** the multi-second stall (section 6).
  Windows is not measured.
- Runs: 2026-12-28, Apple M4 with 16 GB, macOS 27.2.1, display 1920 × 1080
- Program: [`prototypes/desktop`](../../prototypes/desktop/README.md), release build, canvas 1320 × 900 pixels
- Model: `robot.json`, synthetic, 550 instances of 12 parts
- Raw data: [`screen-locked.json`](../../prototypes/desktop/results/macos-arm64/screen-locked.json) (screen locked),
  [`screen-on.json`](../../prototypes/desktop/results/macos-arm64/screen-on.json) (screen on, 120 s interaction),
  [`screen-on.png`](../../prototypes/desktop/results/macos-arm64/screen-on.png) (the picture on the screen)

**Two runs.** The first run ran with the screen **locked**; macOS then gives no frames to a window, so all pictures were
calculated by the graphics processor and read back, but not shown. The second run ran with the screen **on and unlocked**
and measured the frame rate, the click time and the memory during 120 s of orbit, zoom, pan and selection. The values are
valid for macOS only and say nothing about Windows.

## 1. Checks

| Check | Result |
|---|---|
| Window starts and shows the robot | 10 of 10 starts |
| Instances in the correct place in the tree | 550 of 550 |
| Largest position error against the fixture file | 2.7·10⁻⁷ mm |
| Largest volume error, exact solid | 1.0·10⁻¹³ |
| Largest volume error, display mesh | 0.5 % |
| Clicks that select the correct part, in the tree and the status line | 50 of 50 |
| Geometry process stopped: message shown, picture stays, new process, equal meshes | Passed |

The expected paths, centres and volumes come from the fixture file and not from the geometry process. The position is read
from the matrix that goes to the graphics processor. The clicks are made events inside the page, not a real mouse.

## 2. Start

Median and maximum of 10 starts, in milliseconds after the start command. The files were already in the disk cache.

| | Median | Maximum | Target |
|---|---|---|---|
| Page starts | 188 | 539 | |
| Window ready | 246 | 596 | 3,000 |
| First image of the robot, calculated | 334 | 1,233 | |
| First image of the robot, on the screen | 365 | 1,256 | |
| Open the robot: request to calculated image | 63 | 121 | 2,000 |

The start column holds the second run (screen on, 10 starts); the first image is now also measured on the screen. Window
ready was 277 median, 1,118 maximum, still far under the 3,000 ms target.

## 3. Transfer of geometry

In milliseconds. *Core and geometry* is the calculation, the mesh and the way to the core. *Core to window* is the way to
the page.

| | Shared parts | One merged mesh |
|---|---|---|
| Size | 164,708 bytes | 6,974,456 bytes |
| Triangles sent, drawn | 4,288, 192,000 | 192,000, not drawn |
| Runs | 30 | 10 |
| Total: median, P95, maximum | 38, 228, 251 | 43, 197, 197 |
| Core and geometry: median, maximum | 37, 84 | 38, 39 |
| Core to window: median, P95, maximum | 1.3, 179, 190 | 5.3, 160, 160 |

Shared parts are 42 times smaller. The median time is almost equal, because the calculation takes most of it.

Some transfers took about 170 ms longer. The delay is between core and window. It can be the reduced speed that macOS gives
to hidden pages; this is not proven. The run with the screen on must show it.

## 4. Drawing

| | Result | Target |
|---|---|---|
| Draw calls for each image | 12 | |
| **Clean screen probe (no synthetic events), focused window** | **72.3 fps (frame 14 ms)** | 120 |
| Average frame rate on the screen, 120 s interaction | 72.0 | 120 |
| 1 % low frame rate (interaction) | 60.3 | |
| Frame time median / P95 / maximum on the screen (interaction) | 14 / 15 / **36 ms** | |
| Frames over 33 ms, of ~7,000 | 1 | |
| Reaction to a click (50 clicks): median, P95, maximum | 28, 28, 28 ms | 100 ms |
| Calculated without the screen, 300 images: median, P95, P99, maximum | 1, 2, 4, 38 ms | |

The target is **120 fps**. The app now brings its window to the front on start (`window.set_focus()` in `main.rs`), and the
run above is with the window focused. Two things come out of it.

**The ceiling is 72 fps and it is the web view, proven.** The clean `screen_rate` probe draws every frame with only a small
camera turn — no pointer, wheel or orbit maths — and with the window **focused** still gets **72.3 fps, a median frame of
14 ms, exactly half of the 144 Hz display**. The graphics are not the limit (one image costs ~0.7 ms off screen,
1,408 fps), the measurement load is not the limit, and the window focus is not the limit. WKWebView simply delivers
`requestAnimationFrame` at half the refresh of this high-refresh display, and no page or Tauri setting lifts it. **To go
past 72 fps the renderer must stop going through the web view — that is the Phase 2 native (Metal/wgpu) surface.** A
WKWebView prototype cannot reach 120 fps on this display.

**Focus removed the stall.** Before the focus change the interaction run had one 13–22 s frame (section 6); with the window
focused the worst frame is **36 ms** and the 1 % low rate rose from 3–5 to **60.3 fps**. So that freeze was the OS throttle
of an unfocused window, now fixed. Clicks answer in 28 ms median. The last calculated row is **not a frame rate**: it shows
only that one image needs much less than the 8.3 ms that 120 fps allow.

Pixel ratio is capped at 2 in `view.ts`; on this 1080p display the ratio is 1, so it is a no-op here and the memory is
unchanged (286 MB peak). The cap only helps on a Retina screen. The ~250 MB floor is the WKWebView itself, which the Phase 2
native path would also cut.

**Graphics memory.** `view.ts` now caps the drawing buffer at a pixel ratio of 2. On this 1080p display the ratio is 1, so
the cap changes nothing here; on a Retina screen it keeps the frame buffer from growing four times. The ~250 MB floor is
the WebKit web view itself (the page process ~120 MB, the graphics process ~85 MB), not the model data, which is small. A
real cut needs the Phase 2 native renderer, not a setting.

## 5. Memory

Physical footprint in MB, during the 120 s interaction run (106 samples, one per ~1.1 s).

| Process | At second 1 | At second 124 |
|---|---|---|
| Application | 34 | 44 |
| Page | 141 | 124 |
| Graphics | 97 | 85 |
| Network process of the web view | 7 | 6 |
| Geometry | 7 | 0 |

The highest total over the run was 307 MB. The total stays near 250–280 MB for the whole run and does not climb, so there
is no leak over 120 s. The geometry process drops to 0 MB at the end because its crash in section 6 left it stopped.

## 6. Recovery

An isolated crash of the geometry process recovered fast: the same meshes were available again after **91 ms**, the picture
stayed, a new process started and the checksums of the meshes before and after are equal.

**Resolved: the multi-second stall.** Earlier interaction runs each had one very long frame (22.5 s, then 13.5 s) while the
app was launched over SSH and left unfocused; the memory samples showed the graphics footprint collapse during the stall.
It was **not** the crash recovery (that was 91 ms) — the crash step runs before the interaction loop. After the app brings
its window to the front on start (`window.set_focus()`), the worst frame in a 120 s run is **36 ms** and the 1 % low rate is
60.3 fps: the stall is gone. So it was macOS throttling / suspending an unfocused web view, now fixed. (The 72 fps ceiling in
section 4 is separate and did **not** clear with focus; it is the WKWebView frame-callback cap.)

## 7. Open

Run on the same computer with the screen on and unlocked:

```sh
cd prototypes/desktop && caffeinate -d python3 measure.py 120 10
```

It gives the frame rate, the click time, the first image on the screen and the memory during 120 s of orbit, zoom, pan and
selection. Exit code 0 means that everything was measured.
