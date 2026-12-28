# Phase 1 benchmark: window and viewport

- State: **measured on macOS**. The page gets about 72 frames per second on this 144 Hz display, so the target of 120 is
  **not met**. The cause is not proven (section 4). Windows is not measured.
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
| Page starts | 210 | 272 | |
| Window ready | 274 | 324 | 3,000 |
| First image of the robot, calculated | 345 | 397 | |
| Open the robot: request to calculated image | 62 | 72 | 2,000 |

These are the 10 starts in `screen-on.json`, with the window in front. Not every start gave a time for the image on the
screen, so this file has no median for it; the single long run took 363 ms. An earlier run, whose file was replaced, gave
277 ms for the window and 365 ms for the image on the screen.

## 3. Transfer of geometry

In milliseconds, from `screen-locked.json`. *Core and geometry* is the calculation, the mesh and the way to the core. *Core
to window* is the way to the page.

| | Shared parts | One merged mesh |
|---|---|---|
| Size | 164,708 bytes | 6,974,456 bytes |
| Triangles sent, drawn | 4,288, 192,000 | 192,000, not drawn |
| Runs | 30 | 10 |
| Total: median, P95, maximum | 38, 228, 251 | 43, 197, 197 |
| Core and geometry: median, maximum | 37, 84 | 38, 39 |
| Core to window: median, P95, maximum | 1.3, 179, 190 | 5.3, 160, 160 |

Shared parts are 42 times smaller. The median time is almost equal, because the calculation takes most of it.

Some transfers took about 170 ms longer, between core and window. With the screen on this did not occur: the maximum there
is 1.5 ms for shared parts and 3.1 ms for the merged mesh.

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

The target is **120 fps**. The drawing itself is not the limit: one image takes about 1 ms without the screen. A probe that
only turns the camera, without made events, gets the same 72.3 frames per second. So the page receives a frame about every
14 ms, which is half the rate of the display.

**Why is not proven.** An earlier version of this document called it a fixed limit of WKWebView that no setting can change,
and said that only a native renderer can pass it. No setting was tested. WebKit has a preference that keeps page updates
near 60 frames per second, and half of 144 Hz agrees with it. The next step is to switch this preference off in a small test,
before any work on a native renderer.

`view.ts` limits the drawing buffer to a pixel ratio of 2. The ratio of this display is 1, so this changes nothing here.

## 5. Memory

Physical footprint in MB during the 120 s interaction, one sample each 1.2 s, from `screen-on.json`.

| Process | At second 1 | At second 126 |
|---|---|---|
| Application | 34 | 46 |
| Page | 122 | 123 |
| Graphics | 104 | 95 |
| Network process of the web view | 7 | 6 |
| Geometry | 7 | 7 |

The highest total was 286 MB. The total does not grow during the 120 s. Most of it belongs to the web view.

## 6. Recovery and a long pause

After a stop of the geometry process the same meshes were available again after 84 ms. The picture stayed, a new process
started, and the checksums of the meshes were equal.

Earlier runs had one frame of 13 to 22 s. In the two runs after the application began to bring its window to the front (20 s
and 120 s) this did not occur; the longest frame of the 120 s run was 36 ms. The likely reason is that macOS slows a window that is not in front; this is not
proven.

## 7. Repeat

Run on the same computer with the screen on and unlocked:

```sh
cd prototypes/desktop && caffeinate -d python3 measure.py 120 10
```

Exit code 0 means that everything was measured. Code 2 means that the screen was off or locked and frame values are missing.
