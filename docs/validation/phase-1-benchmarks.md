# Phase 1 benchmark: window and viewport

- State: **measured on macOS**. Target 120 fps is **not reached**: the web view delivers frames at 72 fps, half the 144 Hz
  display, most likely because the SSH-launched window is not focused (section 4). A focused foreground run is the next
  step; if it still caps at 72 fps, 120 fps needs the Phase 2 native renderer. Windows is not measured.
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
| **Clean screen probe (no synthetic events), true screen rate** | **72.2 fps (frame 14 ms)** | 120 |
| Average frame rate on the screen, 120 s interaction | 63.9 | 120 |
| 1 % low frame rate (interaction) | 5.2 | |
| Frame time median / P95 / maximum on the screen (interaction) | 14 / 15 / 13,531 ms | |
| Frames over 33 ms, of ~7,000 | 1 | |
| Reaction to a click (50 clicks): median, P95, maximum | 28, 28, 28 ms | 100 ms |
| Calculated without the screen, 300 images: median, P95, P99, maximum | 1, 2, 4, 38 ms | |

The target is **120 fps**. Measured, the build does **not** reach it, and the clean probe shows why. The `screen_rate`
probe draws every frame with only a small camera turn — no pointer, wheel or orbit maths — and still gets **72.2 fps, a
median frame of 14 ms, exactly half of the 144 Hz display**. So the ceiling is not the graphics (one image costs ~0.7 ms
off screen, 1,408 fps) and not the measurement load: it is the web view. WKWebView delivers `requestAnimationFrame` at
half the refresh here, most likely because the window is **not the focused, foreground app** — the benchmark launches it
over SSH with no person in front of it, and WebKit then throttles the frame callback (and, at times, suspends it; see the
stall in section 6). 

**Two conclusions.** (1) To learn the true ceiling of this WebView path, the app must run as the focused foreground window
(a person brings it to front during a run); until then 72 fps is a floor set by the OS throttle, not the engine. (2) If a
focused window still caps at 72 fps, **120 fps needs the Phase 2 native renderer**, because a WKWebView cannot be driven
above the compositor rate it chooses. Clicks answer in 28 ms median, well under the 100 ms target. The last calculated row
is **not a frame rate**: it shows only that one image needs much less than the 8.3 ms that 120 fps allow.

Pixel ratio is capped at 2 in `view.ts`; on this 1080p display the ratio is 1, so it is a no-op here and the memory is
unchanged (293 MB peak). The cap only helps on a Retina screen.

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

**Open point: a multi-second stall that recurs.** Each 120 s interaction run has one very long frame: **22.5 s** in the
first build, **13.5 s** in the rebuild. The memory samples show the graphics footprint collapse (e.g. ~85 MB to ~18 MB)
during the stall, with the page footprint flat. The crash step runs **before** the interaction loop, so this is **not** the
crash recovery (that was 91 ms). The duration changes from run to run, which fits an operating-system throttle rather than a
fixed bug: the app is launched over SSH with no person in front of it, so WebKit throttles the frame callback and macOS can
suspend the web view (App Nap), even though `caffeinate -d` keeps the display awake and `document.hidden` stays false. The
same throttle explains the 72 fps ceiling in section 4. **Not proven.** The test that settles it is a focused foreground
run; if the stall and the 72 fps cap both clear with the window in front, they were the OS throttle, not the engine.

## 7. Open

Run on the same computer with the screen on and unlocked:

```sh
cd prototypes/desktop && caffeinate -d python3 measure.py 120 10
```

It gives the frame rate, the click time, the first image on the screen and the memory during 120 s of orbit, zoom, pan and
selection. Exit code 0 means that everything was measured.
