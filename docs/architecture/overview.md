# Architecture overview

Status: proposal. Depends on the decisions in [MANIFEST.md](../../MANIFEST.md#8-decision-tracking). The path from the
geometry process to the viewport was built as a [prototype](../../prototypes/desktop/README.md) on macOS.

## Processes

| Process | Language | Life | If it fails |
|---|---|---|---|
| Application core and window | Rust, TypeScript | Whole session | Recovery from the journal at next start |
| Geometry | Rust with OCCT | Started when needed, restarted when it stops | The running job fails; the project is not affected |
| Robot program | Java, C++ or Python by the user | Only during robot code simulation | Simulation pauses with a message |

Physics runs in a thread of the core, with a fixed time step.

## Geometry on its way to the viewport

```
geometry process ── standard output ──▶ core ── binary answer ──▶ page ── buffers ──▶ graphics processor
  C++ bridge, OCCT      JSON line, then mesh bytes      JSON header, then mesh bytes     one draw call for each part
```

- The OCCT bridge is our own (D-12, provisional). OCCT is a set of shared libraries that a user can replace.
- One request and one answer at a time, as JSON lines. A mesh follows its answer as binary data and never as JSON.
- Each part is sent once. The answer has the tree and the transform of each instance; the page draws copies. For the
  reference robot this is 165 kB and not 7 MB.
- The page calculates only world transforms for the display. Volumes and names come from the geometry process.
- The core starts the process, sets a time limit and starts it again after a failure. The page keeps the last picture and
  shows the error.

## Repository layout

Folders are created when they get content.

```
crates/
  frc-model/       document, commands, change sets, units, migrations
  frc-geometry/    geometry process, OCCT boundary
  frc-checks/      rule engine, wiring graph, routes
  frc-sim/         physics, motors, battery, WPILib connection
app/
  src-tauri/       window, commands, jobs, update, storage of secrets
  ui/              React, viewport
data/              rule packs, own part data, lessons
tests/fixtures/    small models and projects made by us
```

`frc-model` has no dependency on the window, on OCCT or on the operating system. It can be tested and used from the
command line.

## One change, step by step

1. The user changes a dimension. The interface sends a command to the core.
2. The core checks it and creates a change set. The change set goes into the journal and the undo list.
3. The core finds the parts that depend on the change and asks the geometry process to rebuild them.
4. The interface shows the old mesh as outdated and stays usable.
5. The geometry process returns the exact result to the cache and meshes to the viewport as binary data.
6. The checks that use this part run again. The problems panel changes.

If a newer change arrives, the older job is cancelled.

## Rules for the boundaries

- The interface never calculates mass, legality or length. It shows values from the core.
- The core never reads OCCT types. It uses IDs, numbers and hashes.
- All lengths are millimetres, angles are radians and masses are kilograms inside the core. Conversion happens in the
  interface and in import or export.
- Geometry comparison uses one documented tolerance for each operation.
- Files are written as temporary file, sync, rename.

## Assembly

- A part or assembly is defined once and placed many times. An instance has an ID, a reference and a transform.
- Joints connect *mate points*: a hole, an axis or a face centre with a direction. Types: fixed, revolute, slider,
  cylindrical, planar, and links for gear, belt, chain, rack and cascade.
- A rigid group is solved as one body. Screws belong to a joint and are not solved.
- Most FRC mechanisms are open chains and have a direct solution. Closed chains such as a four-bar use a numeric solver
  and report when no solution exists.

The existing method, holes that snap to holes, stays the main way to assemble. It creates a joint automatically.

## Recovery

| Failure | Behaviour |
|---|---|
| Application stops | Journal is applied at next start; the user sees what was recovered |
| Damaged file | File is kept aside; last good version is offered |
| Disk full | Save fails with a visible message; the document stays in memory |
| Missing asset | Placeholder with correct name; project stays editable |
| Newer format | Read-only with an explanation |
| Failed migration | Backup is restored; original files are not changed |

## Logs

Structured lines with time, level, module, job ID and duration. Files are rotated, not deleted at start. A diagnostic
export contains versions, hardware, logs and settings without secrets, and the user sees the content first.
