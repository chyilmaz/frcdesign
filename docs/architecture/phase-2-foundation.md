# Phase 2 foundation: document and command core

- State: **replaced in part.** Sections 4, 6, 7 and 8 describe format 2 and the rebuild layer of milestone 2.1. The present
  code uses [decision 0007](../decisions/0007-history-snapshots.md) and the [overview](overview.md); the rebuild layer is now
  `crates/frc-geometry` and the prototype no longer has it.
- Original state: proposal, start of phase 2. Sections 2 to 10 were corrected after stage E, so they describe the code. Approved to begin by the project owner (phase 2 kickoff, 2026-12-28).
- Builds on: [overview](overview.md), [D-04](../decisions/0004-geometry-process.md),
  [D-05](../decisions/0005-project-format.md), [D-12](../decisions/0006-occt-binding.md).
- Scope of milestone 2.1: create a `.frcdesign` project, make one parametric rectangular plate, edit it, rebuild its exact
  solid through the existing OCCT bridge, show it, save, reopen, undo and redo, and recover after an interrupted write.
  Nothing else (no holes, sketches, patterns, fillets).

This document defines the module boundaries and the lifecycle that every later CAD feature will reuse. It does not change
an accepted decision. Where it is more specific than the overview, it is a proposal under the same decisions.

## 1. What phase 1 leaves in place (do not destabilise)

| Part | Location | Phase 2 treatment |
|---|---|---|
| Geometry process + own OCCT bridge | `prototypes/occt-binding` | Reused. One new operation is added (`build_box`) and bad requests no longer stop the process; the results of existing operations do not change |
| Shared geometry checks | `prototypes/occt-binding/common` | Reused. It also has the typed messages (`protocol.rs`) and the rebuild layer (`rebuild.rs`) |
| Tauri window, viewport, mesh transfer | `prototypes/desktop` | Reused. The window gains document commands; the viewport interface is unchanged |
| Generated fixtures | `tests/fixtures/geometry` | Reused; the expected values of a plate come from its dimensions in the test |
| Build guard | `tools/build` | Reused and kept as the only way to run native builds |

The phase 1 viewport (three.js) and the geometry process stay. Milestone 2.1 adds a document core **beside** them, not a
rewrite. The renderer decision is in [renderer-evaluation.md](../research/renderer-evaluation.md): keep three.js for now.

## 2. Module boundaries

New crate `crates/frc-model`: the authoritative document core. It has **no** dependency on the window, on OCCT, on Tauri
or on the operating system beyond the file system, so it is tested from the command line. This matches the overview.

```
crates/frc-model/
  id.rs          stable random IDs (Id)
  schema.rs      format version, migration hook
  document.rs    Document: project + parts; the only authority for engineering data
  part.rs        Part definitions; milestone 2.1 has only Plate { width, height, thickness }
  command.rs     Command, ChangeSet, apply/invert; validation before apply
  history.rs     undo/redo stacks over ChangeSets; transaction boundary
  store.rs       atomic, recoverable load and save of the .frcdesign folder
  lib.rs         re-exports; Result/Error
```

The desktop core (`prototypes/desktop/src/main.rs`, later `app/src-tauri`) is the only place that connects three worlds:
`frc-model` (truth), the geometry process (exact solids and meshes), and the window (display and input). The split:

| Layer | Owns | Must not |
|---|---|---|
| `frc-model` | Parametric definitions, IDs, history, save format | Call OCCT; know three.js; keep derived geometry |
| Rebuild layer (`common::rebuild`), used by the desktop core | Process lifecycle, rebuild, checks of the answer, cache | Hold engineering truth; compute geometry itself |
| Geometry process | Exact B-Rep, mesh, measurement | Keep project state |
| Web view | Draw meshes, collect input | Compute mass, legality or geometry |

Milestone 2.1 does **not** split `frc-model` into more crates. A crate is split only when it has a second user (overview,
lean-code rule).

## 3. Document ownership and lifecycle

- A `Document` is created empty or loaded from a `.frcdesign` folder. The Rust core owns it for the whole session.
- Only a `Command` changes a `Document`. The web view never mutates it; it sends a command and receives the new state.
- The document is self-contained: parametric definitions are the authority; no mesh, no B-Rep and no cache is stored in
  it. Derived geometry lives in the rebuild layer (section 7).

## 4. Serialisation and schema versioning

Format follows [D-05](../decisions/0005-project-format.md): a folder of small JSON files with stable IDs.

```
robot.frcdesign/
  project.json        { format: 2, units, parts: [<id>...] }
  parts/<id>.json     { id, kind: "plate", name, plate: { width_mm, height_mm, thickness_mm } }
  .local/journal      complete content of a save that is not finished; never shared
```

- `format` is an integer. Milestone 2.1 writes and reads `format: 2`. The number lives in `schema.rs`.
- **Unknown newer format:** `load` and `save` refuse a project whose `format` is greater than the application's. This
  prevents an older application from overwriting a newer project (kickoff requirement). There is no read-only view yet.
- **Unknown fields:** every struct keeps a `extra: Map<String, Value>` captured with `#[serde(flatten)]`, written back
  unchanged. Unknown user data is never silently dropped (kickoff requirement).
- **Deterministic bytes:** fields are written in a fixed order with a fixed number format, so a save with no change gives
  the same bytes (D-05). Numbers are read with `float_roundtrip`, so a dimension keeps every bit.

## 5. Stable entity IDs

- `Id` is a random 128-bit value, rendered as 26-character Crockford base32. It never changes once assigned; names can
  change freely.
- IDs are generated in the Rust core, never in the web view. A create command returns the new ID.
- References between files use IDs, never array positions or names. Repeated edits never renumber an ID.

## 6. Command, change-set and transaction model

- A `Command` is a user-intended change: `CreatePlate`, `UpdatePlate`, `DeletePart`, `RenamePart`. Each one validates
  against the current document **before** any mutation.
- Applying a command produces a `ChangeSet`: a list of reversible edits (`Insert`, `Remove`, `Replace { id, before,
  after }`). The change set is the single unit used by undo, autosave, history and (phase 7) AI preview.
- **Atomicity / transaction boundary:** a command computes its whole change set first, validates every edit, and only then
  applies them. A validation error returns `Err` and leaves the document byte-for-byte unchanged. There is no partial
  apply.
- `apply(changeset)` and `invert(changeset)` are pure functions of the document. Undo applies the inverse; redo re-applies
  the forward change set.

## 7. Undo/redo and geometry rebuild lifecycle

- `History` holds an undo stack and a redo stack of `ChangeSet`s. A new command clears the redo stack.
- Undo restores the exact prior document state (proven by a round-trip test: state → command → undo → equal bytes).
- **Rebuild lifecycle** (desktop core, not `frc-model`):
  1. A command, an undo or a redo changes the document. `Rebuilder::plan` compares it with the known geometry.
  2. The key of a part is the exact bits of its dimensions. It has no name, ID or unknown field, because they do not change
     the shape. A known key needs no build. Parts with equal keys need one build.
  3. `Engine::build` asks the geometry process and can wait, so it runs on another thread than the window.
  4. The answer is checked against the request: valid solid, volume, bounds, and a finite mesh with correct indices, sides
     and volume. Only then `Rebuilder::finish` replaces the geometry of the parts that still want this key. The revision of
     the part grows by one.
  5. **On failure the previous valid geometry is kept** with the status `Failed` (kickoff requirement). The document is
     unchanged. The build is not repeated by itself (D-04), only after a new change or `retry`.
  6. A late result for older dimensions goes to the cache and does not replace newer geometry.
- A definition that returns to a previous value uses the cache (the last 256 results). Nothing is invalidated by time. Derived data can always be deleted and rebuilt.

## 8. Frontend / backend communication

- The web view calls named Tauri commands only (no file or shell access). New commands for milestone 2.1:
  `new_project`, `open_project(path)`, `save_project`, `document()` (tree + part list for display),
  `run(command_json)` (dispatch a document command; returns the new document view and the IDs to rebuild),
  `undo()`, `redo()`, and the existing `job`/geometry path for meshes.
- Geometry still travels as the existing binary answer (JSON header + mesh bytes); the document view travels as JSON.
- The web view holds no engineering truth. After any command it re-reads `document()` and requests meshes for changed IDs.

## 9. Error handling and crash recovery

- Every fallible path returns `Result<T, Error>` with a typed `Error`; no `unwrap` on user input or I/O.
- **Atomic save:** each file is written to a temporary name, flushed, then renamed over the target.
- **Journal:** a save first writes its complete content to `.local/journal`. This is the commit point. If the application
  stops earlier, the project has the old state. If it stops later, the next open finishes the save from the journal and
  reports it. A mixture of old and new parts is not possible.
- The undo history is in memory only. It is empty after a project is opened.
- A crash of the geometry process does not touch the document; the core restarts the process (phase 1 behaviour) and marks
  the running rebuild as failed.

## 10. Migration and backward compatibility

- `schema.rs` has a `migrate(format, value) -> value` chain, one step per format bump. Milestone 2.1 ships `format: 2`
  with no older format to migrate yet; the hook and its test exist so phase 3 can add step 2→3 safely.
- **Not implemented, because there is no older format yet:** a migration **makes a backup first** (`robot.frcdesign.bak-<format>-<date>`), then writes the new files. The original is
  never edited in place.
- A newer format is refused (section 4).

## 11. Test strategy

All tests use generated data; none need vendor files, a network or an account (testing.md).

| Test | Proves |
|---|---|
| `id` uniqueness and stability | IDs do not collide and survive save/reopen |
| schema round-trip, unknown field kept | No silent data loss; deterministic bytes |
| newer format is refused by load and save | An older app cannot overwrite a newer project |
| create / update / delete command | Each command applies and validates |
| invalid command leaves document unchanged | Transaction boundary, no partial apply |
| failed transaction | Validation error returns the document byte-for-byte |
| undo / redo / repeated undo-redo | Exact prior state; stable IDs survive |
| save / reopen after changes | The reopened document equals the saved one |
| interrupted write recovery | The journal restores a consistent document |
| plate geometry (stage E) | Volume = w·h·t within tolerance; rebuild after a change; failure keeps the old solid |

Geometry and document results are recorded in [phase-2.md](../validation/phase-2.md) (new), kept separate from phase 1 and
from the legacy results.

## 12. Smallest safe implementation sequence

1. **C1** `crates/frc-model`: `Id`, `schema`, `Document`, `Part::Plate`, serialisation, validation + tests. (document core)
2. **C2** `store`: atomic save/load, journal, newer-format guard + tests. (data safety)
3. **D1** `command` + `history`: the four commands, change sets, undo/redo, transaction tests. (command core)
4. **E1** geometry: a `build_box` op in the bridge + a plate check in `common`; desktop core rebuild + cache; keep-old-on-
   failure + tests. (first parametric feature)
5. **F1** desktop UI: new/open/save, part tree, create plate, edit dimensions, undo/redo, reopen. (usable workflow)
6. **Bench** record startup, load/save, plate create, rebuild, viewport update, undo latency, memory, with the plate and
   the 550-part robot, in `phase-2.md`.

Each step is one coherent, tested commit. No step ports legacy code. No step touches Windows, the Proxmox host or shared
storage. Native builds and tests run on macOS through the build guard.
