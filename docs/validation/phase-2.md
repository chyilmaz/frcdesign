# Validation of FRCDesign phase 2

- State: **in progress**, milestone 2.1 (document and command core).
- This document is only about phase 2. Phase 1 results are in [phase-1.md](phase-1.md); the existing application is in
  [legacy.md](legacy.md). The three are never combined into one result.

## 1. Baseline carried from phase 1

Measured on macOS 27.2.1, Apple M4, external 144 Hz display, window focused (the phase 1 benchmark, commit `02ca487`).
These are the numbers milestone 2.1 must not regress.

| Measure | Baseline |
|---|---|
| Geometry checks, own OCCT bridge | 54 / 54 pass |
| On-screen frame rate | about 72 fps; 1 % low 60.3 |
| Click reaction | 28 ms median |
| Window ready | 277 ms median |
| First robot image on screen | 365 ms median |
| Peak memory, 120 s interaction | 286 MB |
| Reference scene | 550 instances of 12 parts, 10/10 correct |

The window ready and first image values are from an earlier run with the screen on, the others from the run in
[`screen-on.json`](../../prototypes/desktop/results/macos-arm64/screen-on.json). See [the benchmark](phase-1-benchmarks.md).

## 2. Milestone 2.1 progress

| Stage | Item | State |
|---|---|---|
| A | Repository audit + `phase-2-foundation.md` | Done |
| B | `renderer-evaluation.md` | Done; the cause of 72 fps is open |
| C | `crates/frc-model` document core: IDs, schema, document, plate, store | Done; defects corrected in stage E |
| D | Command, change-set, undo/redo | Done; one defect corrected in stage E |
| E | Plate as an OCCT solid, rebuild, last good geometry | Done on macOS without the window; frame rate and click time **blocked** by a locked screen. [Report](phase-2-stage-e.md) |
| F | Desktop UI: new/open/save, part tree, create/edit plate, undo/redo, plate in the viewport | **Not started** |

## 3. `crates/frc-model` tests

Run with `cargo test` through the build guard on macOS, Rust 1.101: **18 of 18 passed**. No vendor files, network or account.

| Test | Proves |
|---|---|
| `id::*` (3) | 26-character IDs are stable, unique and validated |
| `schema::current_format_needs_no_migration` | The migration hook exists; there is no older format yet |
| `part::rejects_bad_dimensions`, `part::keeps_unknown_fields` | Dimensions are validated; a part keeps unknown fields |
| `store::a_save_that_stops_anywhere_gives_the_old_or_the_new_state` | A save that stops after any step gives the old or the new project, never a mixture |
| `create_update_rename_delete`, `invalid_command_leaves_document_unchanged` | Commands apply completely or not at all |
| `undo_redo_restores_exact_state_and_keeps_ids`, `repeated_undo_redo_is_stable` | Exact states and stable IDs |
| `save_and_reopen_preserve_the_document`, `a_file_keeps_exact_dimensions` | A project opens equal, with every bit of a dimension |
| `a_save_without_a_change_gives_the_same_bytes` | Equal bytes (D-05) |
| `a_newer_format_is_refused`, `a_newer_project_is_not_overwritten` | An older application cannot open or overwrite a newer project |
| `unknown_fields_survive_an_edit_and_a_save` | Unknown fields of the project, a part and a plate stay |
| `a_save_removes_deleted_parts_and_no_other_files` | A save does not delete foreign files |

An earlier version of this record had 14 tests and said that unknown fields and interrupted saves were covered. They were
not; the [stage E report](phase-2-stage-e.md#defects-found-in-stages-c-and-d) lists the defects.

## 4. Not yet proven

- The window does not show or edit plates (stage F), so milestone 2.1 is **not** complete.
- Undo history is not saved with a project. A backup before a migration is not implemented, because no migration exists.
- Frame rate and click time after stage E are not measured.
