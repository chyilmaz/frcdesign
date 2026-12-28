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
| `package.py` | Makes and tests a macOS package for local use |
| `occt-notice.txt` | Notice about OCCT in the package, with the steps to replace it |
| `results` | Reports of the last runs |

The geometry process is the program `with-bridge` of the [OCCT prototype](../occt-binding/README.md).

## Run

Requirements: Rust 1.101, Node.js, Python 3 and an OCCT installation made with [`occt.py`](../../tools/build/README.md).

```sh
OCCT_SHARED=<directory> ./run.sh           # build, through the build guard
OCCT_SHARED=<directory> ./run.sh start     # open the window
python3 measure.py 120 10                  # 10 starts, then 120 s of interaction
OCCT_SHARED=<directory> python3 package.py build
python3 package.py check [other OCCT]      # test the package; with a second OCCT, also replace the libraries
```

Drag to orbit, drag with the right button to pan, use the wheel to zoom, click to select.

`measure.py` writes `out/report.json` and `out/picture.png`.

| Exit code | Meaning |
|---|---|
| 0 | All checks passed, everything measured |
| 1 | A check failed, or there was no result |
| 2 | All checks passed, but the screen was off or locked: frame rate, click time and time to the image on the screen are missing |

macOS gives no frames to a window behind the lock screen. Keep the screen on and unlocked during the measurement.

## Package

`package.py build` writes `.build/package/FRCDesign prototype.app`. OCCT is in `Contents/Frameworks` as shared libraries.
The licence texts are in `Contents/Resources/licences`.

`package.py check` works on a copy in another directory. The programs of the copy cannot read the build directories, the
sources or the home directory. A control proves that the block works. The results are in
[phase-1.md](../../docs/validation/phase-1.md#35-package).

**The package is for local tests only.** It has no signature of a developer, and Apple did not check it.

## Limits

- The shapes come from fixtures. There is no document, no editing and no file dialog.
- The package was not started on another computer.
- Only macOS was tested.
