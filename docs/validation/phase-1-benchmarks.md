# Phase 1 benchmark: window and viewport

- State: **incomplete**. The frame rate on the screen and the memory during long interaction are not measured.
- Run: 2026-12-28, Apple M4 with 16 GB, macOS 27.2.1, display 1920 × 1080
- Program: [`prototypes/desktop`](../../prototypes/desktop/README.md), release build, canvas 1320 × 900 pixels
- Model: `robot.json`, synthetic, 550 instances of 12 parts
- Raw data: [`screen-locked.json`](../../prototypes/desktop/results/macos-arm64/screen-locked.json)

**Condition of this run.** The screen of the computer was locked. macOS then gives no frames to a window. All pictures were
calculated by the graphics processor and read back, but not shown. The values are valid for macOS only and say nothing
about Windows.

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
| First image of the robot, calculated | 315 | 692 | |
| First image of the robot, on the screen | **Not measured** | | |
| Open the robot: request to calculated image | 60 | 86 | 2,000 |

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
| Average frame rate on the screen | **Not measured** | 60 |
| 1 % low frame rate | **Not measured** | |
| Frame time P95 on the screen | **Not measured** | |
| Reaction to a click | **Not measured** | 100 ms |
| Calculated without the screen, 300 images: median, P95, P99, maximum | 1, 2, 4, 38 ms | |

The last row is **not a frame rate**. It shows only that one image needs much less than the 16.7 ms that 60 frames per
second allow. The clock of the page has a resolution of 1 ms.

## 5. Memory

Physical footprint in MB, during a run of 7 s with the checks above.

| Process | After start | At the end |
|---|---|---|
| Application | 31 | 46 |
| Page | 100 | 122 |
| Graphics | 95 | 88 |
| Network process of the web view | 7 | 6 |
| Geometry | 7 | 8 |

The highest total was 269 MB. Memory during **long interaction is not measured**.

## 6. Recovery

After a crash of the geometry process, the same meshes were available again after 94 ms (one run). The checksums of the
meshes before and after are equal.

## 7. Open

Run on the same computer with the screen on and unlocked:

```sh
cd prototypes/desktop && caffeinate -d python3 measure.py 120 10
```

It gives the frame rate, the click time, the first image on the screen and the memory during 120 s of orbit, zoom, pan and
selection. Exit code 0 means that everything was measured.
