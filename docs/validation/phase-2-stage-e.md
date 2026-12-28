# Phase 2, stage E: solids, rebuild and geometry pipeline

- State: **in progress**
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
