# 0004: Geometry kernel in a separate process

- Status: accepted
- Date: 2026-12-28
- Proposal: D-04

## Context

Open CASCADE (OCCT) calculates solids, fillets, booleans and STEP files. Some of these operations can crash or run for a
very long time. An error in the kernel must not close the application or damage the open project.

## Options

| Option | For | Against |
|---|---|---|
| Separate process | A crash stays in the process; a long operation can be stopped | Extra message layer; second program to package |
| Linked in the core | Simple packaging; fastest data transfer | A crash closes the application |
| WebAssembly in the interface | Easy packaging; used by the existing application | Memory limit; may be slow for large assemblies |

## Decision

OCCT runs in a separate geometry process. The Rust core starts it, watches it and restarts it.

## Consequences

- The project state stays in the core. The geometry process keeps only data that can be calculated again.
- After a crash, the core restarts the process and reports the last operation as failed. It does not repeat that
  operation automatically.
- Each request has an identifier, a time limit and a cancel function.
- The binding to OCCT is not decided here. Phase 1 compares `cadrum` with an own bridge.
- Phase 1 measures the message delay, the transfer of large meshes and the recovery after a forced crash.
- The process is built, signed and packaged for macOS and Windows.
- OCCT stays a replaceable library, as its LGPL licence requires.
