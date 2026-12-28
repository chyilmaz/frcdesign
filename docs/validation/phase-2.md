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
| On-screen frame rate (WKWebView cap) | 72 fps steady; 1 % low 60.3 |
| Click reaction | 28 ms median |
| Window ready | 277 ms median |
| First robot image on screen | 365 ms median |
| Peak memory, 120 s interaction | 286 MB |
| Reference scene | 550 instances of 12 parts, 10/10 correct |

## 2. Milestone 2.1 progress

| Stage | Item | State |
|---|---|---|
| A | Repository audit + `phase-2-foundation.md` | Done |
| B | `renderer-evaluation.md` (keep three.js, measure wgpu before any migration) | Done |
| C | `crates/frc-model` document core: IDs, schema, document, plate, store | Done, tested |
| D | Command, change-set, undo/redo | Done, tested |
| E | Parametric plate geometry through the OCCT bridge; viewport rebuild | **Not started** |
| F | Desktop UI: new/open/save, part tree, create/edit plate, undo/redo | **Not started** |
| — | New-workflow benchmarks (startup, load/save, rebuild, undo latency, memory) | **Not started** |

## 3. `crates/frc-model` tests

Run on macOS with `cargo test` (Rust 1.101). **14 of 14 passed**, 0 failed. No vendor files, network or account.

| Test | Proves |
|---|---|
| `id::round_trips_through_text`, `ids_do_not_collide`, `rejects_bad_text` | 26-char IDs are stable, unique and validated |
| `schema::current_format_needs_no_migration` | The migration hook exists; format 2 is a no-op |
| `part::rejects_bad_dimensions`, `keeps_unknown_fields` | Dimensions validated; unknown file fields kept and written back |
| `create_update_rename_delete` | The four commands apply |
| `invalid_command_leaves_document_unchanged` | Transaction boundary: a failed command changes nothing and is not recorded |
| `undo_redo_restores_exact_state_and_keeps_ids` | Undo/redo restore the exact document; a created part keeps its ID |
| `repeated_undo_redo_is_stable` | 20 undo/redo cycles return the exact document |
| `save_and_reopen_preserve_the_document` | A saved `.frcdesign` folder reopens equal |
| `a_save_without_a_change_gives_the_same_bytes` | Deterministic bytes (D-05) |
| `a_newer_format_is_refused` | An older application cannot overwrite a newer project |
| `an_interrupted_save_is_recovered` | A journal marker is reported and cleared; the document stays consistent |

`cargo clippy` is clean and `cargo fmt --check` passes.

## 4. Not yet proven

- No geometry is built from a plate definition yet (stage E): the OCCT `build_box` operation and the viewport rebuild are
  not implemented, so "OCCT generates its exact geometry" and "the viewport displays it" are open.
- No desktop UI integration yet (stage F).
- No phase-2 performance numbers yet; the 550-part robot has not been re-run against the new workflow.
- Milestone 2.1 definition of done is **not** met; items 3, 4, 5 and 10 (geometry, viewport, rebuild, robot still works)
  remain open.
