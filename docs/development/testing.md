# Test strategy

Status: rules for the code that starts in phase 1.

## Principles

1. A fresh checkout can run all required tests. No test needs vendor CAD, a network or an account.
2. Test shapes are made by us and are small.
3. A result is "passed" only when it was run on that commit. Skipped tests are listed with a reason.
4. Physical results are compared with a calculation or a published value, with a stated error.
5. A defect gets a failing test first.

## Levels

| Level | Examples | When |
|---|---|---|
| Unit | Units, commands, rules, motor curves | Each change |
| Property | Any command sequence followed by undo gives the first document; IDs stay unique after merge | Each change |
| Geometry | Volume, centre, hole axes and valid solid after each feature; STEP round trip with names and tree | Each change in geometry |
| Rules | One passing, one failing and one incomplete robot for each rule | Each change in rules |
| Format | Open a fixture of every published format; stop a migration in the middle | Before merge |
| Simulation | Fixed step and recorded input; free fall, pendulum, geared arm, drive acceleration | Before merge |
| Robot code | WPILib example connected through WebSocket | Release candidate |
| Interface | Start, new robot, edit, save, reopen, export | Before merge |
| Build safety | Build scripts cannot delete or change an OCCT installation; [tests](../../tools/build/README.md#tests) | Each change in `tools/build` or in native dependencies |
| Crash | Kill the geometry process and the application during work | Release candidate |
| Performance | Recorded scenarios on the reference computers | Release candidate, `perf` changes |
| Security | Secret scan, dependency advisories, damaged and very large input files | Release candidate |

## Platforms

| System | Role |
|---|---|
| macOS on Apple silicon | Development and release build |
| Windows 11 x64 | Build, start and essential workflow at each milestone |
| Linux x64 | Core tests without the window |

A result is valid only for the system on which it was measured. A result from macOS is never used for Windows.

Frame rates count only when the window was visible on a screen. A run without a screen reports them as not measured.

A virtual Windows machine is sufficient for build and function. It is not sufficient for graphics performance.

## Fixtures and vendor files

- Fixtures in `tests/fixtures` are made by a script in this repository. The script, its parameters and the SHA-256 values
  are committed together. See [geometry fixtures](../../tests/fixtures/geometry/README.md).
- Vendor CAD never enters this repository, its history, its releases or a public service.
- A local test that needs a vendor file reads it from the directory in the environment variable `FRCDESIGN_VENDOR_DIR`,
  which is outside every repository. Such a test is never required.
- Without the variable, the test is reported as "not run: vendor files not available" and not as passed. If the variable
  is set and a file is missing, the test fails and names the file.

## Commands

| Command | Tests |
|---|---|
| `tools/test.sh` through the [guard](../../tools/build/README.md) | Core, with the real geometry process |
| `node --test tests/ui/app.test.mjs` | The window in Chrome: mouse, keys and results in the project |
| `node --test tests/ui/mcp.test.mjs` | A real MCP client as a child process works in the open window |
| `node tests/ui/mcp_app.mjs <program> <geometry program>` | The same with the window of the real application |
| `node --test tests/ui/together.test.mjs` | Versions, merge and team: two windows and a real server on this computer; needs the release program `frc-server` |
| `node --test tests/ui/backup.test.mjs` | Backup, with a small server that answers like Google Drive |
| `node --test --test-force-exit tests/ui/sim.test.mjs` | The simulation screen: keys, a faked gamepad, all panels, a small robot program that speaks the protocol |
| `node --test tests/ui/{design,start,settings}.test.mjs` | The design screen with its columns, tools and right button; the first start; the effect of each setting |
| `node --test --test-force-exit tests/ui/{look,wires,checks,lighten,learn}.test.mjs` | The view, wiring, checks and strength, pockets, lessons |
| `node --test tests/ui/onshape.test.mjs` | Transfer with Onshape, with a small server that answers like it. Not proof for the real service |
| `node tests/wpilib/swervebot.mjs <project>` | The real WPILib example "SwerveBot" drives the model; needs WPILib. Not a pass condition |
| `node --test tests/ui/texts.test.mjs` | Turkish texts |
| `node tests/ui/measure.mjs` | Times with the large robot |
| `tools/release/macos.py check` | The package, installed from the disk image |
| `tools/release/windows.py check` | The Windows package and its installer |
| `tools/release/windows.py window [app sim ...]` | The tests of the window in Edge. `SCALE=1` draws fewer pixels on a slow computer |
| `node tests/ui/package.mjs <program directory> <empty directory> [pictures]` | The packaged Windows program from start to MCP, with crashes and a large robot |

## Validation records

| Record | Content |
|---|---|
| [phase-1.md](../validation/phase-1.md) | FRCDesign, with generated fixtures only |
| [phase-1-benchmarks.md](../validation/phase-1-benchmarks.md) | Speed and memory of the window prototype |
| [phase-2.md](../validation/phase-2.md), [stage E](../validation/phase-2-stage-e.md) | Document core, plates as solids and their rebuild |
| [v0.1.0.md](../validation/v0.1.0.md) | Application 0.1.0 |
| [windows.md](../validation/windows.md) | Application 0.1.0 on Windows |
| [comparison.md](../validation/comparison.md) | FRCDesign and the existing application |
| [legacy.md](../validation/legacy.md) | Existing application, with vendor files |

## Reference models

- `gusset`: one plate with holes and pockets
- `gearbox`: two plates, shafts, bearings, gears
- `arm`: geared joint with limits
- `robot`: complete synthetic robot of about 550 instances
- `robot-large`: 1,000 instances

The existing application has 777 unit tests. They describe expected behaviour. During porting, tests that need vendor
parts get synthetic parts instead.
