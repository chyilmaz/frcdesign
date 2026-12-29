# FRCDesign Manifest

This document defines what FRCDesign is, what it takes from the existing application, how it is built and in which
order. It is the first document to read and the first one to update when a decision changes.

- Status: **0.1.0, not released**. Exact state: [comparison](docs/validation/comparison.md) and [progress](OVERNIGHT_PROGRESS.md).
- Last review: 2026-12-29
- Next milestone: `v0.1.0-alpha.1` (foundation prototype, see [roadmap](#7-roadmap))

Every important statement carries one of these labels:

| Label | Meaning |
|---|---|
| **Verified fact** | Read in source code, measured, or read in a primary source on the review date |
| **Existing implementation** | Behaviour of the existing application |
| **Proposed architecture** | Design proposal, not built |
| **Recommended decision** | Our choice, waiting for approval |
| **Unresolved question** | Needs more information |
| **User approval required** | Must not start before an explicit yes |

Contents: [1 Existing application](#1-existing-application) · [2 Product](#2-product) ·
[3 Architecture](#3-technical-architecture) · [4 Performance](#4-performance) · [5 FRC systems](#5-frc-systems) ·
[6 Development workflow](#6-development-workflow) · [7 Roadmap](#7-roadmap) · [8 Decisions](#8-decision-tracking)

---

## 1. Existing application

"FRC Tasarım" is a TypeScript application for assembling FRC and FTC robots from vendor parts and simple parametric
parts. The full audit with evidence is in [docs/research/legacy-audit.md](docs/research/legacy-audit.md). The old
repository, `frc-tasarim-yedek`, is a read-only reference and does not change.

### 1.1 Facts

| Topic | Verified fact |
|---|---|
| Size | 374 files, 38,074 lines, 103 commits between 22 and 27 December 2026 |
| Stack | TypeScript 5.8, React 19, three.js, Vite 7, Electron shell, local Node server |
| CAD kernel | Open CASCADE (OCCT) as WebAssembly through `replicad`, in a web worker |
| Project file | One JSON document, schema version 1, validated with Zod, up to 40 MB |
| Library | 640 catalogue entries; vendor STEP files are kept outside Git; no licence field |
| Rules | `frc-2026`, `ftc-2026-2027`; `frc-2027` is empty until kickoff on 9 January 2027 |
| Tests on a clean checkout | 777 unit tests: 468 passed, 34 failed, 275 skipped |
| Browser tests | 7 of 31 files were run: 13 tests passed, 7 failed |

**Unresolved validation item V-01.** The direct cause of the 34 failed and 275 skipped unit tests and of the 7 failed
browser tests is a missing vendor file. Whether they pass with the files is **not known**. Classification, evidence and the
way to finish are in [docs/validation/legacy.md](docs/validation/legacy.md).

### 1.2 Feature status

| Area | Status | Notes |
|---|---|---|
| Assembly by hole snapping, joints, groups | Fully implemented | Best part of the application |
| Parametric plates, tubes, shafts, 20 part generators | Fully implemented | No sketches and no feature history |
| Vendor part library | Partially implemented | Sends every record in one response; no versions, no licences |
| Mechanism motion (rotate, slide, gear, belt, cascade) | Fully implemented | Prescribed motion, not dynamics |
| Season rules and buildability checks | Partially implemented | Results do not carry the affected object IDs |
| Wiring: automatic routes, gauge, breaker, length list | Partially implemented | No ports or pins; terminals are in code |
| Match simulation | Prototype | Hand-written motion for one game; no physics, no robot code |
| Calculators and plate strength | Fully implemented | Static load cases only |
| Export: STEP, STL, PNG, parts list, build guide | Fully implemented | Heavy parts can become simple boxes in STEP |
| 2D drawings, DXF, CNC output | Missing | |
| Sketches, constraints, nested assemblies | Missing | |
| Local versions, recovery, compare | Fully implemented | No branches, no merge |
| Accounts, teams, cloud | Missing | |
| Education | Partially implemented | One guided build and one tour |
| Settings window, theme, workspaces | Missing | Settings are separate `localStorage` keys |
| Windows desktop package | Partially implemented | Never tested on Windows |
| Signed installer, automatic update | Missing | |
| AI assistant | Missing | Added and removed on 23 December 2026 |

"Fully implemented" means that the code path is complete and its available tests pass. It does not mean that the
result was checked on a real robot.

### 1.3 Keep, rewrite, drop

**Recommended decision.**

| Keep (port with its tests) | Rewrite | Drop |
|---|---|---|
| Hole detection and snapping logic | Project format and undo | Vite development server as the product runtime |
| Joint, gear and belt motion model | Geometry service, moved out of the web view | Whole-project snapshots for undo |
| Season rule data and check logic | Library loading and packaging | Translation by rewriting the page after render |
| Frame graph routing and cable bundling | Wiring data model (ports and pins) | Hand-written match simulation |
| ReCalc data and formulas (MIT) | Simulation | Electron shell |
| Plate strength and lightening | Settings, commands, workspaces | iOS shell, until there is a need |
| Part generators and mechanism templates | Export, on the native kernel | |
| Safe save and recovery behaviour | | |
| Lesson content and interaction ideas | | |

Legacy projects stay useful: an importer for schema version 1 is part of phase 3.

---

## 2. Product

### 2.1 Vision

FRCDesign lets a team design an FRC robot, check that it is legal and buildable, wire it, drive it in simulation and
learn from it, in one application that works without an internet connection.

**What makes it different.** General CAD tools do not know FRC. FRC tools each do one thing: a library, a calculator,
a simulator or a log viewer. FRCDesign connects them through one robot model. A gear ratio is entered once and is then
used by the motion, the current budget, the rules and the simulation.

**What it is not.** It does not try to equal every function of SolidWorks or Onshape. Surfacing, moulds, PMI,
manufacturing simulation and certified structural analysis are out of scope.

### 2.2 Users

| User | Main need |
|---|---|
| New student | Build a working robot without knowing CAD; clear explanations |
| Design student | Real parts, sketches, mechanisms, drawings, quick changes |
| Electrical student | Wiring list, legal gauge and breaker, cable lengths, routes |
| Programmer | Robot model for simulation before the robot exists |
| Mentor | Review, compare versions, approve, teach |

### 2.3 Capabilities

| Area | First stable release | Later |
|---|---|---|
| Part modelling | Sketch with constraints, extrude, cut, hole, fillet, chamfer, pattern, mirror; edit any step | Sweep, loft, sheet metal |
| Assembly | Nested assemblies, instances, FRC joints, limits, gear and belt links, interference | Large assembly configurations |
| FRC tools | Part generators, mechanism templates, ratio tools, bumper, weight and centre of gravity | Match-specific tools each season |
| Output | STEP, STL, DXF, parts list, 2D drawing with dimensions | CNC tool paths |
| Rules | Versioned season packs with source, affected parts and fix | Team rule packs |
| Electrical | Components, ports, wires, checks, 3D routes, lengths, wiring diagram | Harness manufacturing sheets |
| Simulation | Mechanism physics, field driving, robot code connection, AdvantageScope export | Game-specific scoring |
| Teams | Local versions, branches, compare, merge, reviews, shared project | Live co-editing |
| Education | Beginner mode, lessons, example robots, checked exercises | Team-made lessons |
| AI | Claude and other MCP programs work in the open window; changes at once or after approval, with undo | No model in the application |

### 2.4 Product principles

1. The robot model is correct before it is pretty. Low quality settings change the picture, never the engineering result.
2. Unknown is not zero. A missing weight or rule is shown as unknown.
3. Local first. Every design function works offline. Accounts are optional.
4. No lost work. Every change can be undone, and every save can be recovered.
5. One place for each value, command and setting.
6. Reuse before writing. New code needs a reason that a maintained library cannot satisfy.

### 2.5 User experience

**Proposed architecture.** One window: command bar at the top, model tree and library on the left, viewport in the
centre, inspector on the right, problems and jobs at the bottom. Workspaces (CAD, Assembly, Electrical, Simulation,
Learn, Review) change the visible tools, not the project.

- All commands are in one registry. Menus, shortcuts, the command palette and MCP use the same registry.
- All settings are in one searchable window with *Application*, *Project* and *Team* levels. Each setting shows its
  level and can be reset. Printing tools such as Bambu Studio are the model for basic and advanced modes.
- Themes: light, dark, system. Units: millimetre and inch, mixed input such as `1/4in + 3mm`.
- Long work runs as a job with progress and cancel. The viewport stays usable.
- English is the source language. Turkish ships from the first release.

---

## 3. Technical architecture

Details: [docs/architecture/overview.md](docs/architecture/overview.md). Research behind the choices:
[docs/research/technology-options.md](docs/research/technology-options.md).

### 3.1 Summary

**Proposed architecture.**

```
┌───────────────────────────── FRCDesign (Tauri 2) ─────────────────────────────┐
│  Web view: React + TypeScript + three.js (WebGL 2)                            │
│     draws meshes, collects input; holds no engineering truth                  │
│                │ commands and events            ▲ binary meshes               │
│  Rust core:  document · commands · undo · rules · wiring · assets · jobs      │
└────────┬──────────────────────────┬───────────────────────────┬───────────────┘
         │ local pipe               │ WebSocket 3300, NT4        │ HTTPS (optional)
  Geometry process            Robot code (WPILib,          Asset packs, updates,
  Rust + Open CASCADE         run by the user)             backup, AI provider
```

| Part | Recommended decision | Main reason | Main alternative |
|---|---|---|---|
| Core language | Rust | One portable core for macOS and Windows | TypeScript only |
| Shell | Tauri 2 | Small, uses the system web view | Electron, native Rust UI |
| UI and viewport | React, TypeScript, three.js | Working code and knowledge exist | `wgpu` with a Rust UI toolkit |
| CAD kernel | Open CASCADE 8 in its own process | Only open kernel with the needed fillets, booleans and STEP | `truck`, FreeCAD |
| Sketch solver | `ezpz` (MIT) | Rust, permissive licence, needed constraints | SolveSpace solver (GPL-3.0) |
| Physics | Rapier (Apache-2.0) | Rust, multibody joints, URDF import | Jolt through C++ |
| Robot code | WPILib HAL WebSocket and NT4 | Official interface for external simulators | Synthesis as an external program |
| Project | Folder of small JSON files, stable IDs | Can be compared, merged and backed up | One file, database |

### 3.2 Representations

The same part has several representations. They are never mixed.

| Representation | Owner | Used for | Authority |
|---|---|---|---|
| Parametric definition | Project files | Editing, history | Yes |
| Exact solid (B-Rep) | Geometry process, cached | Mass, STEP, drawings, measurement | Derived |
| Imported vendor solid | Asset cache | Display, holes, STEP | Vendor file |
| Assembly structure | Project files | Instances, joints, motion | Yes |
| Display mesh, several levels | Cache | Viewport only | Derived |
| Collision shapes | Cache or asset pack | Physics and fast interference search | Derived |
| Electrical graph | Project files | Rules, routes, lengths | Yes |
| Simulation state | Memory and log file | Playback | Temporary |

Everything marked *derived* can be deleted and built again.

### 3.3 Geometry process

- Runs OCCT in a separate process. A kernel crash or an endless operation does not close the application.
- The interface is narrow: build a part from its definition, import, export, mesh, measure, section, interfere.
- Jobs have an ID, progress, cancel and a time limit. Results are cached by the hash of their input.
- Edges and faces are referenced through the operation that made them. If a reference cannot be found after a change,
  the feature shows an error. The application does not silently choose another edge.
- **Verified fact:** the `cadrum` crate links OCCT 8.0.2 for macOS and Windows and gives operation history. It has one
  main developer, does not use the OCCT assembly document (XCAF) and does not write part names to STEP. FRCDesign needs
  named, nested assemblies.
- **Verified fact:** on macOS a small `cxx` bridge that we own keeps names and tree in STEP and passes all 54 prototype
  checks; `cadrum` passes 45 ([phase-1.md](docs/validation/phase-1.md)). Our bridge also passes on Windows ([windows.md](docs/validation/windows.md)).
- **Verified fact:** a local macOS package starts without the build directories, and its OCCT libraries can be replaced. The
  user must then sign the application again on their computer. A developer signature is not tested.
- **Provisional decision:** our own bridge, with OCCT as shared libraries (D-12). It becomes final after the
  [eight conditions](docs/decisions/0006-occt-binding.md#conditions-for-final-acceptance), which include Windows.
- Native builds change only approved directories ([build safety](tools/build/README.md)).

### 3.4 Project format

**Proposed architecture.**

```
robot.frcdesign/
  project.json          format version, units, season, main assembly
  parts/<id>.json       sketch and feature list
  assemblies/<id>.json  instances, joints, poses
  electrical/<id>.json  devices, connections, routing choices
  simulation/<id>.json  mechanisms, field, robot code settings
  notes/<id>.json
  assets.lock.json      pack name, version and SHA-256 of every used asset
  .local/               cache, journal, recovery; never shared
```

- IDs are stable and random. Names can change.
- An edit is a command that produces a change set. Undo, autosave, history, review and AI preview use the same change set.
- Autosave writes a journal first and then replaces only changed files.
- Vendor geometry is a reference, not a copy. A shared project opens on another computer with a clearly marked
  placeholder until the asset is available.
- For sharing by e-mail, the folder can be packed into one file.
- A newer format is never opened for writing by an older application. A migration first makes a backup.

### 3.5 Versions of different things

| Version | Example | Changes when |
|---|---|---|
| Application | `0.3.0-beta.1` | A release is made |
| Project format | `2` | The file structure changes |
| Project history | version "Week 2 drivetrain" | A team saves a named version |
| Part revision | `ARM-012 rev C` | A part is released for manufacturing |
| Asset pack | `rev-motion 2027.1.0` | Library content changes |
| Rule pack | `frc-2027 + TU03` | FIRST publishes a team update |
| Simulation format | `1` | The simulation configuration changes |

The *About* window and every log file show the application version, commit, project format, asset pack and rule pack
versions.

### 3.6 Collaboration

**State.** Versions, compare, merge by item and an own [server](docs/server.md) exist. Branches, reviews and comments do not.
The roles are read, edit and manage.

**Proposed architecture.** History follows the Onshape idea: immutable named versions, branches, compare, merge and
restore. A merge compares objects by ID and field. When both sides changed the same field, the user decides. After each
merge the application rebuilds the geometry and runs the checks again.

| Object | Purpose |
|---|---|
| User, Team, Membership, Role | Who can do what: owner, admin, mentor, designer, student, viewer |
| Project, Component, Assembly | Design content |
| Change set, Version, Branch, Release | History |
| Comment, Review | Discussion attached to objects by ID |
| Asset reference | Points to a pack; large files are not duplicated |

Local versions and branches need no server. Sharing has two options, a private Git host or an own service; this is
decision D-09. Roles can only be enforced by a server, so with a Git host only read and write rights are real.

### 3.7 Backup and cloud

- Local: autosave journal, recovery after a crash, timed snapshots, export of a complete backup.
- Google Drive (optional): OAuth in the system browser with the `drive.file` scope. **Verified fact:** this scope gives
  access only to files that the application creates or that the user selects.
- Tokens are stored in the operating system key store. Passwords are never stored.
- The cloud copy is never the only copy. A restore creates a new project folder and does not replace an existing one.

### 3.8 Updates

- The application checks at start without blocking, and shows the version and the changes. The user starts the update.
- Channels: `stable` and `beta`.
- **Verified fact:** the Tauri updater requires a signature and this cannot be disabled. If the private key is lost,
  installed copies cannot be updated. The key needs an offline backup before the first public build.
- The previous installer stays available. A downgrade never opens a project with a newer format for writing.

### 3.9 AI

- Off by default. Every design function works without it.
- One small adapter interface; first an API key provider, later OpenAI-compatible and local providers.
- MCP programs use the same commands as the user, with undo and, if the person wants it, a proposal. The application has no model of its own.
- **Verified fact:** Anthropic does not permit third-party applications to offer Claude.ai login or to use subscription
  credentials for their users. OpenAI offers ChatGPT plan usage to open-source applications. A subscription must
  therefore not be presented as API access. The OpenAI option depends on decision D-03.

### 3.10 Security and privacy

- Imported CAD, project and asset files are untrusted input. They are parsed in the geometry process or by strict
  schemas with size limits.
- The web view has no general file or shell access; it uses only named commands.
- No telemetry. Diagnostics leave the computer only when the user exports them.
- Logs contain no tokens and no file contents.

### 3.11 Lean code rules

- Start with few crates. Split a crate when it has a second user, or when it isolates C++.
- No plugin system, no message bus and no abstraction for one implementation. The exceptions are the geometry boundary
  and the AI adapter, because their alternatives are real.
- Target: about half of the avoidable code of the existing application. This is measured by the removed duplicate paths
  listed in 1.3, not by a line limit.

---

## 4. Performance

Numbers in this chapter are **targets**. They become commitments only after phase 1 measures them.

### 4.1 Targets

Reference: Mac mini M4, and one ordinary school laptop with Windows 11 that is still to be chosen. Reference model: one
complete robot of about 550 parts.

| Measure | Target |
|---|---|
| Start to usable window | under 3 s |
| Open the reference robot | under 2 s to first image |
| Viewport, Balanced quality | 60 frames per second on the Mac, 30 on the laptop |
| Reaction to input | under 100 ms, also while a job runs |
| Rebuild after one dimension change, simple part | under 200 ms |
| Rule check of the complete robot | under 500 ms |
| STEP export of the complete robot | faster than the existing application |
| Installer without asset packs | under 150 MB |

**Existing implementation** (from its own documents, not measured again): 60 frames per second with 551 parts, STEP export of
202 MB in 16 to 25 s, and out-of-memory failures of the WebAssembly kernel after several exports. The native geometry
process removes the WebAssembly memory limit. No general speed factor is claimed.

### 4.2 Quality profiles

| | Low | Balanced | High | Ultra |
|---|---|---|---|---|
| Mesh level | Coarse | By screen size | By screen size, finer | Finest |
| Edges, shadows, ambient occlusion | Off | Edges | Edges, shadows | All |
| Render scale | 0.75 | 1 | 1 | Up to 2 |
| Small part hiding while moving | Strong | Normal | Weak | Off |

*Custom* opens every value. The application proposes a profile after a short measurement. The profile changes only
display meshes. Mass, interference, rules and export always use the exact solid, and the status bar shows when a shown
value is an estimate.

### 4.3 Methods

Instancing for repeated parts, several mesh levels, hidden object removal, loading by need, binary mesh transfer,
background jobs, caching by input hash, simplified collision shapes. If WebGL is not available, the application says so
and offers the Low profile with software rendering.

### 4.4 Rules for optimisation

1. Measure first with a recorded scenario.
2. Change one thing.
3. Record before and after in the change log with hardware and model.
4. A result that changes engineering values is a defect, not an optimisation.

---

## 5. FRC systems

### 5.1 Season rules

**Proposed architecture.** Rules are data with a small engine. Packs are layered: general electrical practice, FRC,
season, manufacturer limit, team preference.

Each rule has an ID, source document and version, page or section link, inputs, severity, message, and a suggested fix.
Each result lists the affected object IDs, so that the interface can navigate to them.

| Result | Meaning |
|---|---|
| Pass | The rule was checked with complete data |
| Violation, Warning | The rule failed; reason and fix are shown |
| Unknown | Data is missing, for example a weight |
| Needs human judgement | The rule cannot be decided by software |

**Verified facts for 2027** (preview posts by FIRST; the manual is published on 9 January 2027):

- The limit is 18 motors in total.
- Relays are removed; new power devices are allowed, for example the Thrifty Power Hub.
- Some rules use a "spirit of the rule" text. These need the *needs human judgement* result.

A check by FRCDesign is a help. It does not replace the inspection. The interface must say this.

### 5.2 Electrical

- Components have ports, and ports have pins with type, voltage, current and connector.
- A connection is between two ports. A wire is the physical result with gauge, colour, length and route. The existing
  application has only the wire between two parts.
- First checks: missing or wrong connection, polarity, one circuit per breaker (R610), gauge for the breaker (R622),
  main power path (R609), dedicated circuits, CAN order, termination and duplicate IDs, connector mismatch, voltage drop,
  current budget. Rule numbers are from the 2026 manual and must be checked again for 2027.
- A rule without a published source is marked as an engineering assumption and can be changed.
- Routing: shortest path on a graph of frame members and user guides, bundles for common paths, clearance to moving
  parts, minimum bend radius, slack at joints. The user can lock a route. This extends the method that works today.
- Output: wiring list, cut list with lengths, circuit table, diagram.

### 5.3 Simulation

Two different things are kept separate:

| | Mechanism simulation | Robot code simulation |
|---|---|---|
| Question | Does the mechanism move, collide, tip, or lack power? | Does our program do the right thing? |
| Input | CAD model, joints, motors, masses | The team's WPILib program |
| Runs | Inside FRCDesign | In WPILib simulation on the user's computer |
| Connection | None | HAL WebSocket on port 3300 |

**CAD to simulation:** exact masses from the solids → joints become physics joints → collision shapes from the asset
pack or convex parts → motors with gear ratio, current limit and battery voltage drop → check of missing data → run →
record → playback.

- Field: own simple shapes from the numbers of the manual and the field drawings, in `data/fields`. FIRST publishes the
  official field as STEP files without a licence text, so these are not used.
- **Verified fact:** in WPILib 2027 the field origin is in the centre of the field and +X points to the blue alliance.
  The season pack stores the coordinate convention.
- Export to AdvantageScope (`model.glb` and `config.json`) comes early, because it is small and useful to teams.
- Autodesk Synthesis is Apache-2.0 and uses the same WPILib interface. We study it and may read its field format. We do
  not embed it.

### 5.4 Component library

Details and licence table: [docs/research/asset-sources.md](docs/research/asset-sources.md).

**Verified fact:** the terms of WestCoast Products and AndyMark forbid copying site content without permission. The terms
of Onshape forbid automated access. For REV, Thrifty Bot, SDS and goBILDA no usable text was found; this is not a
permission.

**Recommended decision:**

1. The application ships with a light catalogue: name, part number, maker, our own measurements, hole and axis data,
   and a link to the source page.
2. Vendor CAD is not in Git, not in the installer and not in public packs without written permission.
3. The user downloads the CAD from the maker and drops it into the application. The application recognises it by part
   number and hash, and connects it to the catalogue data.
4. Until then, a simplified shape made by us with correct mounting holes is used.
5. Generic parts (tube, plate, shaft, screw, gear, pulley) are parametric and need no vendor file.

Pack properties: version, SHA-256 for each file, licence and source for each entry, resumable download, updates that
load only changed files, offline use, size display and removal of unused files. A project pins the versions it uses.

---

## 6. Development workflow

Rules for contributors are in [CONTRIBUTING.md](CONTRIBUTING.md). Test strategy:
[docs/development/testing.md](docs/development/testing.md). Releases:
[docs/release/release-process.md](docs/release/release-process.md).

- `main` always builds. Work happens on short branches: `feat/`, `fix/`, `perf/`, `research/`.
- Commits use Conventional Commits, one logical change each, in English.
- Versions use Semantic Versioning and stay `0.x` until the application is really stable.
- A decision of architecture gets a record in [docs/decisions](docs/decisions/README.md).
- Checks run locally with one command. Hosted CI for a private repository has limited free minutes, so it is started by
  hand and only for release candidates.
- Windows is built and started at every milestone from phase 1. It is not left for the end.

### 6.1 Two separate validations

| | Existing application | FRCDesign phase 1 |
|---|---|---|
| Question | Which behaviour is proven and can be ported? | Can the proposed architecture do the work? |
| Input | Old source and vendor CAD | Shapes that this repository generates |
| Vendor files | Required | Never required |
| Record | [legacy.md](docs/validation/legacy.md) | [phase-1.md](docs/validation/phase-1.md) |
| Status | **Unresolved** (V-01), waits for the vendor files | **In progress**: geometry and window work on macOS; frame rate on the screen not measured; Windows not run |
| Blocks | Porting of the affected behaviour | Phase 2 |

The two results are reported separately and never combined into one pass or fail.

---

## 7. Roadmap

Each phase ends with a usable, tagged build and a review. The next phase starts after approval. Complexity is relative:
S, M, L, XL. There are no calendar dates, because the available team time is an open question (D-11).

**The 2027 season starts on 9 January 2027. FRCDesign will not be ready for it.** The team should use the existing
application or its usual CAD this season.

### State of the phases on 2026-12-29

The owner did not accept a phase yet, and nothing was used for a real robot.

| Phase | Built | Open |
|---|---|---|
| 1 Foundation | macOS complete | Frame rate on a screen; Windows: see [progress](OVERNIGHT_PROGRESS.md) |
| 2 Parts | Sketch, steps, undo, recovery, settings | 100 forced stops were not run |
| 3 Robot assembly | Assemblies, joints, library, makers, templates, wizard, parts list, import of old projects | Closed chains |
| 4 Rules and electrical | Seasons, checks, automatic wires in 3D, drawing | 2027 manual; tolerances and sections in the drawing |
| 5 Simulation | Physics, field of 2026, game pieces, WPILib program, recording | Motors of CTR Electronics and REV from the program; comparison with a real robot |
| 6 Teams and backup | Accounts, roles, versions, merge, server, backup folder | Server not installed; Google not tested with a real account; signed updates |
| 7 Learning and MCP | Simple window, guide, robot item by item, exercises, MCP | Test with students |
| 8 Stabilisation | Not started | All |

### Phase 0: Discovery (complete)

| | |
|---|---|
| Scope | Audit, research, this manifest, decisions |
| Deliverables | This repository without application code |
| Acceptance | Decisions D-01 to D-05 are approved |
| Risks | Scope too large |
| Complexity | S |

### Phase 1: Foundation prototype, `0.1.0-alpha`

| | |
|---|---|
| Scope | Tauri window, geometry process, mesh transfer, viewport with the reference robot, STEP import and export |
| Depends on | D-01, D-02, D-03, D-04 |
| Deliverables | Measured comparison of the two OCCT options; performance report; builds for macOS and Windows |
| Acceptance | A named, nested assembly survives STEP import and export; the test parts pass booleans and fillets, and edge references survive a dimension change; a killed geometry process recovers without data loss; targets in 4.1 are measured |
| Tests | Generated geometry fixtures with known volume; round trip; crash test. No vendor files and no legacy tests |
| Risks | OCCT build on Windows; mesh transfer speed; web view differences |
| Complexity | L |
| Stop rule | If neither OCCT option meets the acceptance, the kernel decision opens again before phase 2 |

### Phase 2: Parts, `0.2.0`

| | |
|---|---|
| Scope | Project format, commands, undo, autosave, recovery; sketch with constraints; extrude, cut, hole, fillet, chamfer, pattern, mirror; settings window |
| Depends on | Phase 1, D-05 |
| Deliverables | A student can design a gusset and a gearbox plate and export STEP, STL and DXF |
| Acceptance | Every step can be edited later; a lost reference shows an error; no data loss in 100 forced stops |
| Tests | Property tests for undo; golden geometry; format round trip |
| Risks | Stable edge references; sketch usability |
| Complexity | XL |

### Phase 3: Robot assembly, `0.3.0`

| | |
|---|---|
| Scope | Nested assemblies, instances, joints, motion, interference; catalogue and asset import; generators and templates; parts list; mass and centre of gravity; import of legacy projects |
| Depends on | Phase 2, D-06 |
| Deliverables | Replacement for the design functions of the existing application |
| Acceptance | The reference robot is imported and rebuilt with equal hole positions and mass; missing assets show placeholders |
| Tests | Ported legacy tests with synthetic parts; scale test with 1,000 parts |
| Risks | Amount of ported behaviour; asset licences |
| Complexity | XL |

### Phase 4: Rules and electrical, `0.4.0`

| | |
|---|---|
| Scope | Rule engine and season pack; ports, connections, checks, routes, wiring list, diagram; drawing with dimensions |
| Depends on | Phase 3, published 2027 manual |
| Acceptance | Every result shows source and affected parts; a set of wrong example robots gives the expected results |
| Tests | One passing and one failing fixture for each rule |
| Risks | Rule text changes during the season |
| Complexity | L |

### Phase 5: Simulation, `0.5.0`

| | |
|---|---|
| Scope | Mechanism physics, motors, battery, field driving, WPILib connection, playback, AdvantageScope export |
| Depends on | Phase 3, D-07 |
| Acceptance | Arm and drivetrain results agree with hand calculations within a stated error; a WPILib example program drives the robot |
| Tests | Fixed time step, recorded scenarios, comparison with WPILib models |
| Risks | Contact stability; false trust in results |
| Complexity | XL |

### Phase 6: Teams and backup, `0.6.0`

| | |
|---|---|
| Scope | Versions, branches, compare, merge, reviews, sharing, Drive backup, signed updates |
| Depends on | Phase 2, D-08, D-09 |
| Acceptance | Two people change one robot and merge without loss; a restore test succeeds |
| Risks | Running cost and care of a server; privacy of young users |
| Complexity | L, or XL with an own service |

### Phase 7: Learning and MCP, `0.7.0`

| | |
|---|---|
| Scope | Beginner mode, lessons with checked steps, example robots, optional AI adapter |
| Depends on | Phases 3 to 5, D-10 |
| Acceptance | Students outside the team complete the first lesson without help |
| Risks | Content work is larger than code work |
| Complexity | M |

### Phase 8: Stabilisation, `0.9.0` to `1.0.0`

| | |
|---|---|
| Scope | Defects, accessibility, signed installers, documentation, one season of real use |
| Acceptance | One full season without lost projects; no open critical defect; migrations tested from every published format |
| Complexity | L |

---

## 8. Decision tracking

Records: [docs/decisions](docs/decisions/README.md).

### 8.1 Decisions

D-01 to D-05 are **accepted**. D-12 is **provisionally accepted**. All other decisions are **open** and marked **User
approval required**. They are taken in this order.

| ID | Question | Recommended decision |
|---|---|---|
| D-01 | How deep must the CAD part be in the first stable release? | **Accepted:** assembly first, with real sketches and features for custom parts ([record](docs/decisions/0001-cad-depth.md)) |
| D-02 | How do we build it? | **Accepted:** new Rust core and Tauri shell; keep React and three.js; port proven logic ([record](docs/decisions/0002-application-foundation.md)) |
| D-03 | Licence and visibility | **Accepted:** Apache-2.0; private until the first public release ([record](docs/decisions/0003-licence.md)) |
| D-04 | CAD kernel | **Accepted:** Open CASCADE in a separate process, binding chosen by the phase 1 comparison ([record](docs/decisions/0004-geometry-process.md)) |
| D-05 | Project format | **Accepted:** folder of small JSON files with stable IDs ([record](docs/decisions/0005-project-format.md)) |
| D-06 | Vendor CAD | Not redistributed; users add files; ask makers for permission |
| D-07 | Simulation | Rapier inside, WPILib program connected through the official interface |
| D-08 | Signing accounts | Buy the Apple account only before the first external test |
| D-09 | Team sharing | Decided: own small server with accounts, no live editing by several people. Open: where it runs |
| D-10 | AI providers | API key first, off by default |
| D-11 | Team and time | Not known; decides the size of every phase |
| D-12 | OCCT binding | **Provisionally accepted:** custom C++ OCCT bridge with shared libraries; Windows validation open ([record](docs/decisions/0006-occt-binding.md)) |

### 8.2 Risks

| Risk | Effect | Answer |
|---|---|---|
| Scope is equal to several products | Nothing is finished | D-01, phases with stop rules |
| Stable references to edges and faces | Broken models after changes | History from the kernel, visible errors, phase 1 test |
| Own OCCT bridge needs C++ care and a Windows build | Blocked work | Narrow boundary; the same checks on each system; Windows build before phase 2; D-12 reopens if it fails |
| A build script deletes or changes files outside its directory | Loss of tools or data | [Build guard](tools/build/README.md) with tests; on Windows it only detects |
| Vendor CAD without permission | Removal requests, loss of trust | D-06 |
| OCCT licence (LGPL-2.1 with exception) | Conditions for closed distribution | Separate process with a replaceable library; notices; legal check before release |
| Web view differences between systems | Defects on one platform only | WebGL 2 as the base; Windows build at every milestone |
| Wrong check result | Failed inspection or unsafe wiring | Sources, unknown state, fixtures for each rule |
| Existing code has no licence file, and its authors are not identified | Unclear right to reuse; **blocks every release** | Reported agreement (D-03) needs a document from each author; [checklist](docs/release/provenance.md) |
| Signing key loss | No more updates | Offline copy, two holders |
| Paid costs | Blocked release | Apple account (99 USD a year) and Windows signing are separate decisions |

### 8.3 Unresolved questions

- Do WKWebView and WebView2 reach the frame rate targets with the reference robot? The first
  [benchmark](docs/validation/phase-1-benchmarks.md) ran with a locked screen and cannot answer this.
- Who are the authors behind `kuzeytoprak` and `tkuzey`, and who owns the copyright of the existing application?
- On which Windows computer is phase 1 validated? See the [feasibility report](docs/validation/windows-feasibility.md).
- What are the licence terms of the FIRST field CAD and of FRCDesignLib?
- Which makers give written permission for CAD distribution?
- Which Windows computer is the performance reference?
- V-01: Do the 309 failed or skipped unit tests and the 7 failed browser tests of the existing application pass when the
  vendor files are present?
