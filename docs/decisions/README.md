# Decisions

One file for each accepted architectural decision: `NNNN-short-title.md`. A decision is not edited after acceptance; a
new record replaces it. A provisional decision gets updates of its conditions until its final acceptance; its *History*
lists them.

Format: *Status, Date, Context, Options, Decision, Consequences*.

## Accepted

| ID | Decision | Record |
|---|---|---|
| D-01 | Assembly first, with real part design for custom parts | [0001](0001-cad-depth.md) |
| D-02 | Rust core, Tauri 2 shell, React and three.js interface | [0002](0002-application-foundation.md) |
| D-03 | Apache-2.0, private until the first public release | [0003](0003-licence.md) |
| D-04 | OCCT in a separate process | [0004](0004-geometry-process.md) |
| D-05 | Project as a folder of small JSON files | [0005](0005-project-format.md) |

## Provisionally accepted

| ID | Decision | Record |
|---|---|---|
| D-12 | Custom C++ OCCT bridge with shared libraries; works on one Windows machine, signatures open | [0006](0006-occt-binding.md) |
| D-13 | History with shared copies, and project format 3 | [0007](0007-history-snapshots.md) |

## Open

The table shows the open proposals in the order in which they block work.

| ID | Proposal | Options | Main trade-off | Needed for |
|---|---|---|---|---|
| D-06 | No vendor CAD in packs | Local import · written permission · private team pack | Safe, but the first use needs more steps | Phase 3 |
| D-07 | Rapier and WPILib connection | This proposal · export to Synthesis only · own physics | Own view and results need validation work | Phase 5 |
| D-08 | Apple account before the first external test | Early · this proposal · never | Unsigned builds show warnings | External test |
| D-09 | Private Git host for sharing | Git host · own service · Drive only | No real role control with a Git host | Phase 6 |
| D-10 | API key adapter, off by default | API key · external command line tool · none | The user pays for the API | Phase 7 |
| D-11 | Team and available time | | Decides the size of the phases | Phase 1 plan |
