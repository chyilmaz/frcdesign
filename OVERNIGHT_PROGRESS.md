# Overnight progress

Session of 2026-12-28 to 29. Branch `feat/overnight-app`, pushed to the private repository. `main` is untouched.

| Item | State |
|---|---|
| P0: application, modelling, assembly, save, undo, recovery, library, assistant, simulation, tests | Done, with tests |
| P1: robot with more than 550 items, measurements, export validation, memory, package check | Done on macOS. Frame rate on a screen not measured |
| P1: Windows | Type check only; three crates pass. Program not built, waits for the owner |
| P2: old application installed, tested, measured, compared | Done: [comparison](docs/validation/comparison.md) |
| P2: controlled integration | Search for overlaps, holes that snap, screws with nuts, drill sheet, joints that follow, reach, strength, pockets, wire lengths, assembly guide, 2D drawing, guide for beginners. Own code, no copied code |
| P3: assistant with specialists and changeable provider | Done; only a local model was tried live |
| P3: memory with source, library with sources, seasons 2010 to 2027, wiring list, drill sheet | First versions |
| P3: offline | The application needs no connection. Synchronisation and teams: not implemented |

## Last state

123 core tests, 23 window tests and the text test pass; 54 checks of the prototype pass. The package was built from
commit `57eee67`, checked, and copied to the Mac mini. A review found 22 defects; all are corrected.

## Where things are

| Thing | Place |
|---|---|
| Application and disk image | Mac mini, `~/Homelab/frcdesign/` |
| Tests and measurements | [docs/validation/v0.1.0.md](docs/validation/v0.1.0.md) |
| Old application, installed separately | Mac mini, `~/Homelab/tools/frc-tasarim-legacy/` (18 GB, has maker CAD, not in any repository) |
| Build copy | Mac mini, `~/Homelab/tmp/frcdesign/`; `tools/build/sync.sh` fills it |

## Decisions that the owner must confirm

1. [0007](docs/decisions/0007-history-snapshots.md): history with shared copies, format 3.
2. Component numbers were read on public pages. The terms of these pages were not reviewed.

## Continue

```sh
git switch feat/overnight-app
tools/build/sync.sh                                # copy to the Mac
tools/release/build.sh                             # on the Mac, with OCCT_SHARED
python3 tools/build/guard.py run core --network -- tools/test.sh
node --test --test-force-exit tests/ui/app.test.mjs
python3 tools/release/macos.py build && python3 tools/release/macos.py check
```
