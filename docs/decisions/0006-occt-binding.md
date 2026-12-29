# 0006: Own bridge to OCCT

- Status: **provisionally accepted** — custom C++ OCCT bridge. It works on one Windows machine; conditions 7 and 8 are open.
- Date: proposed 2026-12-28, provisionally accepted 2026-12-28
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

Own bridge. OCCT is linked as shared libraries.

This is a provisional choice of architecture and not a final validation on all systems. Reasons, measured on macOS:

- 36 of 36 geometry checks passed.
- STEP keeps the names of parts and the nested tree.
- Repeated exports are equal, except the time in the header.
- The import of 550 parts took 78 ms, against 174 ms with `cadrum` (one run).
- The bridge gives everything that phase 1 needs, without an extension of `cadrum`.

## Conditions for final acceptance

| # | Condition | State on 2026-12-29 |
|---|---|---|
| 1 | Bridge builds with OCCT on Windows | Passed on one Windows 11 machine ([results](../validation/windows.md)) |
| 2 | Geometry tests pass on Windows | Passed on the same machine |
| 3 | Tauri integration | Works on macOS; works on Windows; frame rate on the screen not measured |
| 4 | Messages between the core and the geometry process | Passed on macOS and Windows |
| 5 | Recovery after a crash of the geometry process | Passed on macOS and Windows |
| 6 | Named, nested assembly survives STEP import and export | Passed on macOS and Windows |
| 7 | Package that can be installed and distributed | Local macOS package passed on the build computer, also with replaced OCCT libraries ([results](../validation/phase-1.md#35-package)). The Windows package and installer passed on the build machine. **Open:** signatures, another computer |
| 8 | Review of the OCCT licence and distribution | Notices and replaceable libraries are in the macOS package; the review is **open** ([checklist](../release/provenance.md#4-third-party-software)) |

**If the Windows build fails, this decision is reopened.** The failure is examined first. Only then is an alternative
chosen. `cadrum` is not an automatic replacement.

## Consequences

- The interface stays small. New functions are added when a feature needs them, each with a generated test shape.
- We maintain 587 lines: 410 of C++, 153 of Rust and 24 of build script. Changes need a person who knows C++ and OCCT.
- We build OCCT for each system and processor type. One build took about 5 minutes on an Apple M4 and gives 96 MB. The
  build recipe [`occt.py`](../../tools/build/occt.py) has a fixed version and checksum.
- Each new version of OCCT needs a new build and all geometry checks on each system, because OCCT can change results and
  C++ interfaces.
- Native builds run through the [build guard](../../tools/build/README.md).
- C++ exceptions are turned into errors at the bridge. A crash is handled by the process boundary.
- `cadrum` stays a comparison program in `prototypes` until phase 1 ends.

## History

| Date | Event |
|---|---|
| 2026-12-28 | Proposed after the comparison on macOS |
| 2026-12-28 | Provisionally accepted by the project owner, with the eight conditions above |
| 2026-12-28 | 18 checks for patterns, mirror and merged faces added: the bridge passes 54 of 54, `cadrum` 45 of 54 |
| 2026-12-28 | Local macOS package made and tested; conditions 7 and 8 updated, both stay open |
