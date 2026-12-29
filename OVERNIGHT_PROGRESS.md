# Overnight progress

Session of 2026-12-28 to 29. Branch `feat/overnight-app`, pushed to the private repository. `main` is untouched.

| Item | State |
|---|---|
| Modelling, assembly, save, undo, recovery, library, assistant, settings | Done, with tests |
| Makers, templates, robot wizard, calculators | Done. Checked with maker CAD on the Mac |
| Automatic wiring with 3D routes | Done. 4 of 61 wires of the large robot have no route and use an estimate |
| Fits, "Will it work?", collisions in motion, targets, strength | Done. Screws have no safety value, because no source was found |
| Simulation with the field of 2026 and a WPILib program | Done. A program with CTRE or REV motors connects but cannot drive the model |
| Claude and other MCP programs | Done |
| Accounts, shared projects, versions, merge, backup | Done and tested on one computer. No server is installed |
| Onshape import and export | Done. Tested with a stand-in server only |
| Package for macOS | Built and checked, in `~/Homelab/frcdesign/` on the Mac mini |
| Windows | In progress on `feat/windows` |
| "100 times faster" | Not reached. [Measurements](docs/validation/comparison.md#3-speed-and-memory): 1.8 to 24 times, by subject |

## Decisions that the owner must confirm

1. [0007](docs/decisions/0007-history-snapshots.md): history with shared copies, format 3.
2. Component numbers were read on public pages, and a few were measured in maker files. The terms of these pages were not reviewed.
3. Limits in "Will it work?", and the grade of the screws of the team.
4. Uncertain terminals in `data/library/terminals.json`, and the warning at 0.6 V loss.
5. A bridge for CTRE and REV motors.
6. Place and address of the team server.

## Continue

```sh
git switch feat/overnight-app
tools/build/sync.sh                                # copy to the Mac
tools/release/build.sh                             # on the Mac, with OCCT_SHARED
python3 tools/build/guard.py run core --network -- tools/test.sh
node --test --test-force-exit tests/ui/*.test.mjs
python3 tools/release/macos.py build && python3 tools/release/macos.py check
```
