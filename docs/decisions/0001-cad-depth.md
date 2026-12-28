# 0001: CAD depth of the first stable release

- Status: accepted
- Date: 2026-12-28
- Proposal: D-01

## Context

The depth of the CAD functions decides the size of the project more than any other choice. It also decides the project
format and the test of the CAD kernel.

## Options

| Option | For | Against |
|---|---|---|
| Assembly tool only | Fastest | Custom parts need another CAD program |
| Assembly first, with real part design | Covers most custom FRC parts | Later than an assembly tool |
| Full general CAD | Most complete | Simulation and electrical work is delayed for a long time |

## Decision

Assembly first, with real part design for custom parts:

- Sketch with constraints, extrude, cut, hole, fillet, chamfer, pattern and mirror
- Every step can be edited later
- Nested assemblies and FRC joints

Loft, sweep, sheet metal and complex surfaces are not part of the first stable release.

## Consequences

- The project format needs a feature list and stable references to edges and faces.
- The kernel comparison in phase 1 tests fillets, booleans and references, not only import and export.
- Parts with complex surfaces come from another CAD program as STEP.
