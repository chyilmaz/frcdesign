# 0006: Own bridge to OCCT

- Status: **proposed**, waits for approval
- Date: 2026-12-28
- Proposal: D-12

## Context

[Record 0004](0004-geometry-process.md) puts OCCT in a separate process and leaves the binding open. Phase 1 compared
`cadrum` 0.9.3 with an own bridge made with `cxx`. The results are in
[phase-1.md](../validation/phase-1.md#3-comparison-of-the-occt-bindings).

## Options

| Option | For | Against |
|---|---|---|
| Own bridge | Names and tree in STEP; equal files for equal input; OCCT as shared libraries; only the functions that we need | We maintain C++ code and the OCCT build for each system |
| `cadrum` | No OCCT build; one small file; faster start | No names or tree in STEP; static link; one main developer; breaking changes |
| `cadrum` plus own code for assemblies | Less code for solids | Two bindings to one library; the static link stays; not tested |

## Decision

Proposed: own bridge. OCCT is linked as shared libraries.

## Consequences

- The interface stays small. New functions are added when a feature needs them, each with a generated test shape.
- The project builds OCCT for macOS and Windows. The build recipe has a fixed version and checksum.
- The Windows build is a condition: if it fails, this record is examined again before phase 2.
- C++ exceptions are turned into errors at the bridge. A crash is handled by the process boundary.
- `cadrum` stays a comparison program in `prototypes` until phase 1 ends.
