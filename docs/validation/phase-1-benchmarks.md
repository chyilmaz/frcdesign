# Phase 1 benchmark: window and viewport

- State: **measured on macOS**. One open point: a geometry-process crash during interaction froze the viewport for about
  20 s (section 6). Windows is not measured.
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
| Average frame rate on the screen, 120 s | 58.5 | 60 |
| 1 % low frame rate | 3 | |
| Frame time P95 on the screen | 15 ms | |
| Frame time median / P99 / maximum on the screen | 14 / 15 / 22,567 ms | |
| Frames over 33 ms, of 7,015 | 2 | |
| Reaction to a click (50 clicks): median, P95, maximum | 27, 28, 29 ms | 100 ms |
| Calculated without the screen, 300 images: median, P95, P99, maximum | 1, 2, 4, 38 ms | |

Steady interaction holds about 60 frames per second: the median frame is 14 ms (71 fps) and the P95 is 15 ms (67 fps).
Only **two** of 7,015 frames pass 33 ms, and one of them lasts 22.5 s. That one long frame is the geometry-process crash in
section 6; it alone pulls the 1 % low rate down to 3 and sets the maximum. Clicks answer in 27 ms median, well under the
100 ms target. The last calculated row is **not a frame rate**: it shows only that one image needs much less than the
16.7 ms that 60 frames per second allow.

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

**Open point.** When the geometry process crashed **during the 120 s interaction run**, the viewport froze for about
**20 s**, not 91 ms. The memory samples show the graphics footprint collapse from ~85 MB to ~18 MB between second 46 and
second 66, and the page footprint hold flat over the same window; this is the single 22.5 s frame in section 4. So the
isolated recovery measures only when the meshes return, not when the window draws again under a live interaction load. The
cause is not proven. Phase 2 must make a crash under interaction recover as fast as the isolated test.

## 7. Open

Run on the same computer with the screen on and unlocked:

```sh
cd prototypes/desktop && caffeinate -d python3 measure.py 120 10
```

It gives the frame rate, the click time, the first image on the screen and the memory during 120 s of orbit, zoom, pan and
selection. Exit code 0 means that everything was measured.
