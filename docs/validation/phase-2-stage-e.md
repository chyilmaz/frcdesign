# Phase 2, stage E: solids, rebuild and geometry pipeline

- State: **complete on macOS, except the frame rate and the click time**: the screen of the test computer was locked
  (section 7)
- Last run: 2026-12-28, commit `d9f4260`
- Scope: the document core and the geometry process, without the window. Stage F connects them to the user interface.

## 1. Preflight, before any change (2026-12-28)

| Item | Found |
|---|---|
| Branch, HEAD | `feat/phase2-document-core`, `c3b1808`; clean; equal to the remote branch |
| `f7e4cec`, `c3b1808` | Both on the remote branch. `main` is `02ca487` |
| Repository | Private |
| `crates/frc-model` in a Cargo workspace | **No.** The repository has no root workspace. `frc-model`, `prototypes/occt-binding` and `prototypes/desktop` are separate, and nothing used `frc-model` |
| Document core tests | 14 of 14 passed |
| Build guard tests | 24 run: 23 passed, 1 skipped (`test_real_cadrum_build` needs the network) |
| Geometry checks | 54 of 54 passed |
| Geometry process against the design | Separate process, JSON lines and raw mesh bytes, as documented. `phase-2-foundation.md` calls for a new `build_box`; a function `cuboid` for the test shapes existed, without checks of its input |

Baseline environment: Apple M4, macOS 27.2.1, Rust 1.101.0, OCCT 8.0.2, all native commands through `tools/build/guard.py`.

### Defects found in stages C and D

The report of stages C and D said that unknown fields are kept and that an interrupted save is recovered. The 14 tests
passed, but they did not test these statements fully. Reading the source showed:

| Defect | Correction |
|---|---|
| Unknown fields of `project.json` were lost at the next save | `Document` keeps them |
| `UpdatePlate` removed the unknown fields of a plate | They stay |
| `save` could overwrite a project with a newer format | `save` refuses, as `load` does |
| A stop in the middle of a save could leave a mixture of old and new part files. The journal was only a marker | The journal has the complete new content; `load` finishes the save. A test stops the save after each step |
| `save` deleted every unknown `.json` file in `parts/` | It removes only parts that the previous `project.json` listed |
| `Cargo.lock` was ignored by Git, but builds use `--locked` | It is committed |

## 2. What was made

```
document (plate) -> key -> BoxRequest -> geometry process: OCCT solid, mesh, measures -> BoxAnswer + mesh bytes
                 -> check against the request -> geometry of the part, new revision
```

| Part | File |
|---|---|
| `build_box` and `inspect` in C++: check of the input, solid, `BRepCheck_Analyzer`, exact volume, area, bounds, faces | [`bridge.cpp`](../../prototypes/occt-binding/bridge/src/bridge.cpp) |
| Typed request and answer, version 1, and the check of an answer | [`protocol.rs`](../../prototypes/occt-binding/common/src/protocol.rs) |
| Geometry process: bad requests give an error with a code. `Host`: typed failures, limit for the size of an answer | [`process.rs`](../../prototypes/occt-binding/common/src/process.rs) |
| Keys, revisions, status, cache, last good geometry, restart | [`rebuild.rs`](../../prototypes/occt-binding/common/src/rebuild.rs) |
| Tests and the measurement program | [`plate.rs`](../../prototypes/occt-binding/bridge/tests/plate.rs), [`measure_plate.rs`](../../prototypes/occt-binding/bridge/examples/measure_plate.rs) |

Decisions in this stage:

- Millimetres. The low corner of a plate is the origin; width is along X, height along Y, thickness along Z.
- The geometry process accepts dimensions from 0.001 mm to 100,000 mm. The document accepts any size above zero. A size
  outside the limits is refused with a message and never changed to a permitted one.
- The mesh has the byte layout that the viewport already reads. The window does not ask for a plate yet; that is stage F.
- After a stop or a time limit a build is not repeated by itself (D-04).
- No new crate and no new external library. `common` now depends on `frc-model`.
- The desktop program changed in one line, for the typed failures.

## 3. Tests

All on macOS through the build guard, in `prototypes/occt-binding` if no other directory is given.

| Command | Result |
|---|---|
| `cargo test --locked --offline` in `crates/frc-model` | **18 of 18** passed (14 before stage E) |
| `cargo test --release --locked --offline -p with-bridge` | **17 of 17** passed (all new): 2 directly on the C++ bridge, 15 with the real process |
| `./run.sh`, the geometry checks of phase 1 | **54 of 54** passed. After the solids were added, both STEP files were equal to those from before, except the time |
| `python3 -m unittest discover -s tools/build` | 24 run: **23 passed, 1 skipped** (`test_real_cadrum_build`, needs the network) |
| `guard.py audit` for the three Cargo projects | 0 build scripts to review |
| `generate.py --check` in `tests/fixtures/geometry` | 7 files equal |
| `package.py build`, `package.py check` in `prototypes/desktop` | Passed |
| `cargo clippy -- -D warnings`, `cargo fmt --check` for the three projects | No findings. This project has no C++ formatter |

Not built again: the comparison program with `cadrum`. It needs the network.

What the new tests prove:

| Question | Test |
|---|---|
| Is the solid valid, and are volume, area, centre, bounds and mesh those of the requested size? Is the mesh closed, with outward triangles? | `boxes_have_the_requested_size` (10 shapes with both limits), `many_sizes_pass` (4,000 sizes), `a_box_starts_at_its_position` |
| Are zero, negative, too small, too large and non-finite dimensions refused? | `a_bad_box_is_an_error_and_not_a_crash`, `the_process_refuses_bad_requests_and_survives` |
| Does the process survive lines that are not requests? | `the_process_survives_lines_that_are_not_json` |
| Does a new dimension give new geometry, and an equal one no build? | `a_dimension_change_replaces_the_geometry`, `equal_dimensions_need_no_new_build` |
| Do undo, redo and an undone delete give the correct geometry? | `undo_and_redo_restore_the_geometry` |
| Does the last good geometry stay after a failure? | `a_refused_size_…`, `a_dead_process_…`, `every_kind_of_failure_…`: no program, stop at start, stop at the request, no answer in time, no JSON, too much memory, another request, empty answer |
| Is a damaged answer refused? | `damaged_answers_are_refused`: 9 damaged meshes, 8 damaged answers |
| Can a late result replace newer geometry? | `a_late_result_does_not_replace_newer_geometry` |
| Are results repeatable, and does a plate leave the robot unchanged? | `equal_requests_give_equal_geometry`, `a_box_does_not_change_the_robot` |

### Memory safety

- The bridge was built with AddressSanitizer and UndefinedBehaviorSanitizer. 3,000 requests (2,700 solids, 300 refused) and
  the 54 geometry checks gave no report. OCCT itself was not built with the sanitizers.
- `leaks` found 0 leaks after the same 3,000 requests.

### Defects found during stage E

| Found by | Defect | Correction |
|---|---|---|
| Sanitizer | `inspect` used a reference into a deleted temporary object. All tests had passed | The object is kept |
| Damaged answers | A corner that was moved out of its plane was accepted | Each triangle must be perpendicular to its normal |
| Measurement program | 862 of 4,000 sizes with many digits were refused, because `serde_json` read a number with an error in the last bit. **The same error could change a dimension when a project was opened** | `float_roundtrip`; `many_sizes_pass`, `a_file_keeps_exact_dimensions` |

## 4. Speed of one plate

Apple M4 with 16 GB, macOS 27.2.1, release build, plate of 100 × 60 × 5 mm. Program: `measure_plate`, raw data:
[`plate.json`](../../prototypes/occt-binding/results/macos-arm64/plate.json). There is no older value to compare with. In
milliseconds.

| | Runs | Median | P95 | Maximum |
|---|---|---|---|---|
| Start of the process to its first answer; loads OCCT | 20 | 36.2 | 36.9 | 39.4 |
| First plate in a new process, request to answer | 20 | 0.95 | 0.98 | 1.08 |
| Repeated plate, request to answer | 2,000 | 0.53 | 0.54 | 0.94 |
| — solid and its validity check | 2,000 | 0.16 | 0.17 | 0.36 |
| — mesh and exact measures | 2,000 | 0.34 | 0.36 | 0.53 |
| — mesh to bytes | 2,000 | 0.0001 | 0.0002 | 0.0013 |
| — rest: JSON, pipes, change of process | 2,000 | 0.022 | 0.026 | 0.052 |
| Empty message, there and back | 2,000 | 0.009 | 0.010 | 36.2 (includes the start) |
| Write the answer as JSON | 2,000 | 0.0014 | 0.0015 | 0.006 |
| Check of the answer | 2,000 | 0.0003 | 0.0003 | 0.0015 |
| **Changed dimension in the document to checked geometry** | 20,000 | **0.53** | 0.55 | 0.79 |
| Undo with geometry from the cache | 200 | 0.0002 | 0.0004 | 0.0035 |

- An answer has 709 bytes of JSON and 720 bytes of mesh. The separate process costs about 0.02 ms for each plate.
- The files of OCCT were already in the disk cache. A start after a restart of the computer was not measured.
- The way from the core to the page and the image are not measured for a plate; the window does not show plates yet.

## 5. Memory and processor

20,000 changes of one plate, one after the other, physical footprint:

| | After 1 | After 4,000 | After 20,000 | Highest |
|---|---|---|---|---|
| Geometry process | 3.9 MB | 4.5 MB | 4.5 MB | 4.5 MB |
| Core (the measurement program) | 3.2 MB | 5.3 MB | 12.1 MB | 12.1 MB |

The geometry process does not grow after the first samples. The core grows by about 0.45 kB for each change. The undo
history has no limit and keeps each change. That is the likely reason; the parts of the growth were not measured. The
geometry process used 10.4 s of processor time in 10.7 s.

## 6. Robot with 550 parts

The established scene `robot.json` in the real window. `c3b1808` and the new version were built in the same way and measured
alternately, two times each, with 10 starts. The screen was **locked**, as in the first run of phase 1.

| Check | Result |
|---|---|
| Instances at the correct place in the tree | 550 of 550, in 20 of 20 starts and after the crash test |
| Clicks that select the correct part in the tree and the status line | 50 of 50, in both runs |
| Stopped geometry process: message, picture stays, new process, equal meshes | Passed in both runs |
| SHA-256 of all meshes | `738f9791…`, equal to phase 1 |

Medians in milliseconds, run 1 / run 2:

| | Phase 1, screen on | Phase 1, screen locked | `c3b1808`, today | Stage E, today |
|---|---|---|---|---|
| Window ready | 277 | 246 | 248 / 247 | 248 / 247 |
| First image, calculated | 345 | 315 | 315 / 314 | 315 / 315 |
| First image on the screen | 365 | not measured | not measured | **not measured** |
| Request to calculated image | 63 | 60 | 59 / 59 | 59 / 59 |
| Transfer of shared parts | 38 | 38 | 38 / 37 | 38 / 38 |
| Transfer of one merged mesh | 41 | 43 | 43 / 44 | 43 / 46 |
| Frame rate | about 72 | not measured | not measured | **not measured** |
| Reaction to a click | 28 | not measured | not measured | **not measured** |
| Highest memory, MB | 286 | 269 | 255 / 254 | 275 / 263 |

- Compare only the last two columns: same day, same conditions. The times show no clear difference.
- The highest memory comes from 6 or 7 samples, one each second. It depends on the moment of the sample: only some runs
  caught the merged mesh. A direct test with 40 merged meshes gave 27.1 MB for the geometry process in both versions. The
  highest memory of the complete window is therefore not proven equal.
- The first column has values of two runs of phase 1; see [the benchmark](phase-1-benchmarks.md).

Raw data of the last run:
[`screen-locked-stage-e.json`](../../prototypes/desktop/results/macos-arm64/screen-locked-stage-e.json).

## 7. Open

| Item | State |
|---|---|
| Frame rate, click time, first image on the screen and memory in 120 s of interaction | **Blocked**: the screen was locked. Repeat `measure.py 120 10` with the screen on. The drawing code was not changed |
| Window with plates | Stage F |
| Windows | Not run; needs approval |
| Cancel of a running build | Only by the time limit, which stops the process |
| Undo history | No limit and not saved |
| Start of the geometry process | It needs the test file `robot.json`, also when only plates are built |
| Several failing parts | Each one can wait for its own time limit |

## 8. Definition of done

| Requirement | State |
|---|---|
| Preflight audit; branch and remote verified | Done |
| `crates/frc-model` integration verified | Done: there is no Cargo workspace; `common` now uses the crate by path |
| Real OCCT `build_box`; validity verified | Done |
| Geometry process integration; typed protocol | Done |
| Parametric rebuild; cache and revisions | Done, tested without the window |
| Failed rebuild keeps the last good geometry | Done |
| Undo and redo keep the geometry correct | Done |
| Correctness tests; invalid dimensions refused | Done |
| Robot regression | Function done. Frame rate and click time **blocked** |
| Document core tests; build safety tests | Done; one guard test skipped, as before |
| Performance recorded | Done, except the values that need the screen |
| Documentation; commits pushed; remote verified | Done |

## 9. Commits

| Commit | Content |
|---|---|
| `1bb3723` | Save as one transaction, unknown fields, preflight record |
| `9b7f43e` | Solids, protocol, rebuild |
| `602425a` | Tests, measurement program |
| `d9f4260` | Exact numbers in JSON |

The commits of this document follow these. After each push the remote branch had the same commit as the local one.
