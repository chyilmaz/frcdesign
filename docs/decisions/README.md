# Decisions

One file for each accepted architectural decision: `NNNN-short-title.md`. A decision is not edited after acceptance; a
new record replaces it.

Format: *Status, Date, Context, Options, Decision, Consequences*.

There is no accepted decision yet. The table shows the open proposals in the order in which they block work.

| ID | Proposal | Options | Main trade-off | Needed for |
|---|---|---|---|---|
| D-01 | Assembly first, with sketches and features for custom parts | Assembly tool only · this proposal · full general CAD | More capability costs the simulation and electrical work | Phase 1 |
| D-02 | New Rust core, Tauri shell, keep React and three.js | Continue the existing application · this proposal · fully native Rust | Reuse of knowledge against graphics control | Phase 1 |
| D-03 | Private now, open source at first public release | Closed · permissive (MIT, Apache-2.0) · copyleft (GPL) | Help from others against control. All authors must agree | Reuse of existing code |
| D-04 | OCCT in a separate process | Separate process · linked in the core · WebAssembly | Isolation costs message work | Phase 1 |
| D-05 | Project as a folder of small files | Folder · single file · SQLite | Easy to merge, but users see a folder on Windows | Phase 2 |
| D-06 | No vendor CAD in packs | Local import · written permission · private team pack | Safe, but the first use needs more steps | Phase 3 |
| D-07 | Rapier and WPILib connection | This proposal · export to Synthesis only · own physics | Own view and results need validation work | Phase 5 |
| D-08 | Apple account before the first external test | Early · this proposal · never | Unsigned builds show warnings | External test |
| D-09 | Private Git host for sharing | Git host · own service · Drive only | No real role control with a Git host | Phase 6 |
| D-10 | API key adapter, off by default | API key · external command line tool · none | The user pays for the API | Phase 7 |
| D-11 | Team and available time | | Decides the size of the phases | Phase 1 plan |
