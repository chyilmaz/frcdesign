# Prototype: window and viewport

A Tauri window shows the synthetic reference robot. The shapes come from the separate geometry process. This is test code;
it is not part of the application.

```
geometry process ──JSON line + binary mesh──▶ core (Rust, Tauri) ──one binary answer──▶ window (React, three.js)
```

| File | Content |
|---|---|
| `src/main.rs` | Core: owns the geometry process, starts it again after a failure, passes meshes on |
| `ui/src/model.ts` | Reads the binary answer; builds the tree and the world transforms |
| `ui/src/view.ts` | Viewport: one instanced mesh for each part, camera, selection |
| `ui/src/App.tsx` | Window: tree, viewport, status line |
| `ui/src/measure.ts` | Checks and measurements inside the window |
| `measure.py` | Starts the program many times, samples memory, writes the report |
| `results` | Reports of the last runs |

The geometry process is the program `with-bridge` of the [OCCT prototype](../occt-binding/README.md).

## Run

Requirements: Rust 1.101, Node.js, Python 3 and an OCCT installation made with [`occt.py`](../../tools/build/README.md).

```sh
OCCT_SHARED=<directory> ./run.sh           # build, through the build guard
OCCT_SHARED=<directory> ./run.sh start     # open the window
python3 measure.py 120 10                  # 10 starts, then 120 s of interaction
```

Drag to orbit, drag with the right button to pan, use the wheel to zoom, click to select.

`measure.py` writes `out/report.json` and `out/picture.png`.

| Exit code | Meaning |
|---|---|
| 0 | All checks passed, everything measured |
| 1 | A check failed, or there was no result |
| 2 | All checks passed, but the screen was off or locked: frame rate, click time and time to the image on the screen are missing |

macOS gives no frames to a window behind the lock screen. Keep the screen on and unlocked during the measurement.

## Limits

- The shapes come from fixtures. There is no document, no editing and no file dialog.
- The library paths of the geometry process are those of the build computer. The prototype cannot be distributed.
- Only macOS was tested.
