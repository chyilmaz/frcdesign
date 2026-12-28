# Audit of the existing application

Subject: "FRC Tasarım" 0.0.1, commit `d4f3e94` (27 December 2026). Audit date: 2026-12-28.

## Method

- The newest backup in `frc-tasarim-yedek` contains a Git bundle. The audit used that bundle. Large CAD archives were not
  unpacked.
- Source files were read. A clean copy was installed on macOS (Apple M4) with `npm ci --ignore-scripts`.
- `tsc --noEmit`: no errors. `npm ci` reported 0 known vulnerabilities.
- `vitest run`: 66 files; 777 tests; 468 passed, 34 failed, 275 skipped.
- Playwright: 7 of 31 files; 13 passed, 7 failed.
- Not tested: Windows, iPad, Safari, STEP files in another CAD program, and any function that needs vendor CAD.

The shared Drive folder holds the packaged program for macOS and Windows, not the full source: tests, the desktop shell
and development files are absent. Files were still being uploaded during the audit, so its completeness was not
confirmed. The files that were compared had the same size as in the bundle.

### Test failures

All 34 failing unit tests stop because a template needs a vendor part that is not in the library
(`src/templates/kit.ts:82`). They are in `ground`, `workCheck`, `export`, `edit` and `sim`. Other tests skip themselves in
the same situation. The suite is therefore not self-contained: a fresh checkout cannot prove that the application works.

Four of the browser failures show the missing part `REV-21-3005`. Three have no proven cause: first-use dialog stays
open, one save test, one generator test.

## Structure

| Folder | Lines without tests | Content |
|---|---:|---|
| `src/ui` | 10,082 | React components, scene, styles |
| `src/model` | 3,352 | Schema, joints, assembly, mass, plate shapes, lightening |
| `scripts` | 3,087 | Import and measurement of vendor CAD |
| `e2e` | 2,532 | Browser tests |
| `src/templates` | 1,674 | Mechanism templates and wizards |
| `src/wiring` | 1,385 | Devices, terminals, routing |
| `src/geometry` | 1,375 | OCCT worker, meshes, STEP and STL |
| `src/check` | 1,263 | Season rules and buildability |
| `src/kinematics` | 1,221 | Motion, drive trains, interference |
| `src/maker` | 1,049 | Part generators |
| `src/store` | 922 | Undo, autosave, versions |
| `src/calc` | 905 | Calculators, strength |
| `src/library` | 656 | Catalogue, search, fit suggestions |
| `src/sim` | 601 | Match simulation |
| `server` | 486 | Local file server |
| Others | 1,100 | Export, lesson, units, translation, shells |

**Runtime.** Electron opens a window and starts the Vite development server with the TypeScript source
(`masaustu/main.cjs`). There is no compiled product build: `npm run build` only checks types. The package includes
`node_modules`.

**Geometry.** `replicad` with OCCT WebAssembly in a web worker. Up to 200 meshes are cached in memory. Jobs have no cancel,
time limit or progress. Simple display meshes are made without OCCT (`fastMesh.ts`). STEP export uses the OCCT assembly
document and keeps names and colours (`cad.ts:361`).

**Project.** One Zod schema (`src/model/schema.ts`, version 1). Parts have absolute positions in millimetres. Joints are
pairs of holes with a fastener. Motions rotate or slide and can be linked by gear, belt, stage or drum. Wires connect two
parts and have no pins. There are no sketches, features or nested assemblies.

**Storage.** Autosave goes to `localStorage` after 200 ms and to disk after 1 s. The server writes a temporary file, syncs
and renames it. It keeps timed and named versions, detects a conflict through a revision number, sets a damaged file aside
and moves deleted projects to a trash folder. Each save writes the complete project. Undo keeps up to 100 complete copies.

**Library.** `server/library.ts` reads the complete catalogue for each request and returns all entries with geometry data in
one response. Entries without a STEP file on disk are hidden. Meshes exist in several levels. A cached OCCT file speeds
up export. The user can add STEP files and mark holes. After each change the client loads the complete library again.

**Vendor data.** 640 entries: AndyMark 463, WestCoast Products 47, REV 46, goBILDA 38, Thrifty Bot 27, SDS 12, electronics 7.
Each has a source URL and a date, but no licence.

## Feature inventory

Evidence: **T** unit tests passed on the clean copy; **B** browser test passed; **C** code was read; **V** needs vendor CAD, could
not be tested here.

### Design

| Feature | Status | Evidence |
|---|---|---|
| Box tube and MAXTube with hole patterns | Fully implemented | T, C |
| Plate: standard, custom holes, pockets, L shape, free outline | Fully implemented | T, B |
| Bracket, gusset, shaft with threaded ends | Fully implemented | T |
| 20 generators: gear, pulley, spool, bearing block, bumper, enclosure, text, image relief and others | Fully implemented | T, B |
| Automatic lightening of plates | Fully implemented | T |
| Snap by holes, angled snap | Fully implemented | T, B |
| Bolted and pressed joints with fastener choice | Fully implemented | T |
| Groups, mirror, duplicate, copy between projects | Fully implemented | B, C |
| Replace a part with another | Partially implemented | V; tests failed without data |
| Suggestions "what fits here" | Partially implemented | V; tests skipped |
| About 20 mechanism templates | Partially implemented | V; stop with an error when a part is missing |
| FRC and FTC robot wizards | Partially implemented | V |
| Measure, section view, transparency, view cube | Fully implemented | T, C |
| Sketches, constraints, feature history | Missing | C |
| Nested assemblies | Missing | C |
| 2D drawing, DXF, CNC | Missing | C |

### Motion, checks and calculation

| Feature | Status | Evidence |
|---|---|---|
| Rotating and sliding joints with limits, poses, linked motion | Fully implemented | T |
| Interference during motion | Partially implemented | V; tests skipped |
| Drive train motion, swerve | Partially implemented | T in part, V |
| Mass and centre of gravity with source of each weight | Fully implemented | T |
| FRC 2026 and FTC 2026-2027 rules | Partially implemented | T; no object IDs in results |
| FRC 2027 rules | Missing | Empty file, manual limits can be entered |
| Buildability warnings with editable limits | Fully implemented | T |
| Joint and structure check | Partially implemented | V; 48 tests skipped |
| Ratio, speed, arm, intake, shot and current calculators | Fully implemented | T |
| Plate and beam strength | Fully implemented | T; static loads only |
| Inertia for dynamics, motor and battery dynamics | Missing | C |

### Wiring

| Feature | Status | Evidence |
|---|---|---|
| Devices and terminals for known parts | Partially implemented | C; written in code |
| Automatic power, CAN and signal wiring | Partially implemented | C, V |
| Routes along the frame, bundles, clips, grommets, joint crossings | Partially implemented | C, V |
| Gauge and breaker selection, length list | Fully implemented | C |
| Ports and pins, CAN IDs, schematic | Missing | C |

### Simulation and learning

| Feature | Status | Evidence |
|---|---|---|
| REBUILT match simulation | Prototype | C; 6 tests failed without data |
| AprilTag positions from WPILib | Fully implemented | T |
| Robot code connection, playback, physics | Missing | C |
| Guided first robot in seven chapters, three-minute tour | Partially implemented | V |
| Exercises, checked challenges, beginner mode | Missing | C |

### Files, application and team

| Feature | Status | Evidence |
|---|---|---|
| Autosave, recovery, versions, restore, conflict copy | Fully implemented | T, B |
| Compare two versions | Partially implemented | C; short list of differences |
| Project file export and import | Fully implemented | B |
| STEP, STL, PNG export | Fully implemented | T for basic parts, B |
| Parts list, drill sheet, build guide | Partially implemented | V; tests skipped |
| Import of STEP into the library | Partially implemented | C |
| 21 commands with editable shortcuts | Fully implemented | C |
| Three quality levels, light effects | Partially implemented | C |
| Units millimetre, inch, gram, kilogram, pound | Partially implemented | T; choice is not saved |
| Settings window, dark theme, workspaces | Missing | C |
| English interface | Partially implemented | T; Turkish text is replaced after display |
| Notes and tasks on parts | Fully implemented | C |
| Accounts, roles, branches, merge, cloud backup | Missing | C |
| Update, signing, structured log | Missing | C |
| Windows package | Partially implemented | Never run on Windows |
| iPad shell | Prototype | Simulator only, according to its documents |
| AI assistant | Missing | Removed on 23 December 2026 |

No feature was found that is only a user interface without a function behind it.

## Technical debt

| Finding | Effect |
|---|---|
| The product runs a development server | Slow start, large package, larger attack surface |
| Tests depend on private vendor files | A new contributor cannot verify a change |
| The complete library is sent at once | Cost grows with each part |
| Complete project is written on each save and copied for undo | Cost grows with project size |
| Geometry jobs cannot be cancelled | A long export blocks other geometry work |
| WebAssembly memory limit | The project documents describe failures after several exports |
| Terminals and devices are code | A new component needs a programmer |
| Rule results without object IDs | The interface cannot show the part |
| Templates depend on exact vendor parts | They fail instead of using a placeholder |
| Translation after rendering | Fragile, and every text exists as Turkish source |
| Large files, for example `Scene.tsx` with 62 KB | Changes are risky |
| One schema version without a migration path | The next format change is a risk |
| Log is deleted at each start | No diagnosis after a crash |

## Good practice to keep

- Unknown weights stay unknown, and each weight has a source.
- Saving is careful: atomic replace, damaged file set aside, restore point before restore.
- The local server accepts only local host names and origins.
- Vendor CAD is excluded from Git on purpose.
- Error boundaries keep one broken panel from closing the application.
- Real robot research in `bilgi/` is useful input for templates and lessons.

## Claims that were not checked

These come from the project's own documents: 60 frames per second with 551 parts; project opening in 0.2 to 1.3 s; robot
STEP of 202 MB in 16 to 25 s; STL of 330 MB; motion frame time reduced from 14.7 to 4.3 ms.
