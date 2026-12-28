# Technology options

Review date: 2026-12-28. "Read" means that the primary source was opened. Points that were not confirmed say so.
Our own measurements are in [phase-1.md](../validation/phase-1.md) and [phase-1-benchmarks.md](../validation/phase-1-benchmarks.md).

## CAD kernel

| Option | Licence | State | For | Against |
|---|---|---|---|---|
| Open CASCADE (OCCT) 8.0.2 | LGPL-2.1 with exception | Active, release 22 Nov 2026 | Booleans, fillets, STEP with names, drawings; used by the existing application | C++; large; needs a binding |
| `cadrum` 0.9.3 (OCCT) | MIT | Active, almost one developer (608 commits against 1 and 1) | Prebuilt for macOS and Windows; operation history; mass properties | No XCAF; writes a fixed product name in STEP; frequent breaking changes |
| `opencascade-rs` 0.3.0 (OCCT) | LGPL-2.1 | "Major work in progress" in its README | Reference for our own bridge | CMake build; no XCAF export found |
| Own `cxx` bridge to OCCT | ours | Prototype, [measured on macOS](../validation/phase-1.md) | Exactly the needed functions | We maintain C++ and the builds |
| OCCT WebAssembly (`replicad`) | MIT and LGPL | Active | Works today | Memory limit; no isolation; slower start |
| `truck` | Apache-2.0 | Last crate release 20 Sep 2024 | Pure Rust | No fillet found in its README |
| `fornjot` | open source | Closed | | Not usable |
| FreeCAD as a service | LGPL-2.1 | Active | Many functions | Very large runtime; its own document model |
| Zoo modeling engine | MIT client | Active | Modern text-based CAD | View is a video stream from a hosted engine; not offline |
| `manifold` | Apache-2.0 | Active | Fast mesh booleans | No exact solids; useful only for display or collision shapes |

**Recommendation.** OCCT in its own process. Phase 1 compares two bindings: `cadrum` with a small addition for named
assemblies, and an own `cxx` bridge. The measure is one real robot: named nested import and export, fillet and boolean
success, memory, time, and the build on Windows.

**Result.** The own bridge is provisionally accepted ([record 0006](../decisions/0006-occt-binding.md)). The build on Windows
is open.

## Sketch solver

| Option | Licence | Note |
|---|---|---|
| `ezpz` 0.2.29 | MIT | Rust; coincident, distance, angle, tangent, equal, symmetric and others. Its README reports 2.9 ms for 2,000 variables |
| SolveSpace | GPL-3.0 | Mature, but the licence would decide ours |
| FreeCAD planegcs | LGPL | Mature C++; no Rust package found |

**Recommendation.** `ezpz`, behind one function: constraints in, positions and remaining freedom out.

## Application shell and viewport

| Option | For | Against |
|---|---|---|
| Tauri 2 (2.13.1), React, three.js | Small package, Rust core, existing UI knowledge and code | Two different web views; mesh transfer must be binary |
| Electron, React, three.js | Same browser on all systems | Large package; second runtime beside Rust |
| `wgpu` with egui, iced or Slint | Best graphics control, one language | Text, tables, accessibility and complex panels are new work |
| Bevy | Good for simulation views | Not a desktop UI toolkit |
| Qt | Mature for CAD | C++ or bindings; licence conditions |

Tauri 3 is an alpha version and is not used. Tauri documentation recommends `ipc::Response` for large binary data. Safari 26
adds WebGPU, but its availability in the embedded web view was **not confirmed**. The base is therefore WebGL 2.

**Recommendation.** Tauri 2. The viewport is one module with a small interface, so that a native renderer can replace it
if phase 1 shows that the frame rate is not sufficient.

## Physics

| Option | Licence | Note |
|---|---|---|
| Rapier 0.36.1 | Apache-2.0 | Rust; multibody joints; URDF; optional deterministic mode |
| Jolt 5.7.0 | MIT | Strong engine; the Rust bindings that were found stay at 5.0.0 |
| MuJoCo 4.2.0 | Apache-2.0 | Very good for joints; C library; own model format |
| PhysX | BSD-3 | Large C++ dependency |
| Bullet | zlib | Last release in 2022 |

**Recommendation.** Rapier. Mechanism results are checked against hand calculations before the application shows them.

## FRC tools

| Tool | Licence | What it does | Use for FRCDesign |
|---|---|---|---|
| Autodesk Synthesis 7.2.1 | Apache-2.0 | Web simulator; robots come from a Fusion exporter | Reference; optional target |
| WPILib simulation | BSD | HAL WebSocket for external simulators, port 3300, path `/wpilibws` | **Main robot code interface** |
| AdvantageScope 27 beta | BSD-3 | Log viewer; custom robots from `model.glb` and `config.json` | Export target; no own log viewer |
| maple-sim | BSD-3 | 2D drive simulation for Java | Reference |
| ReCalc | MIT | Calculators and part data | Data, already used |
| FRCDesignApp | MIT | Part insertion inside Onshape | Ideas for library use |
| MKCad, FRCDesignLib | Licence not found | Onshape part libraries | Links only |
| TKO Circuit Simulator | AGPL-3.0 | Wiring practice; last release 2021 | Ideas only, no code |

WPILib 2027 is a beta. Vendor libraries can lack simulation support, so a real team program may need simulation classes.

## Electrical and cable routes

WireViz draws harness diagrams, but it is GPL-3.0; it stays an external option. Published work on cable routing uses graph
search with bundling and clearance (search level only, papers were not studied). The existing application already
uses this approach. A simple graph method is enough for the first versions.

## Collaboration

| Option | For | Against |
|---|---|---|
| Change sets with branch and merge | Matches CAD review work; readable history | No live co-editing |
| CRDT (`loro`, `automerge`, both MIT) | Live and offline editing | A valid merge of data can still be an invalid robot; harder to review |

**Recommendation.** Change sets first. Stable IDs keep a later CRDT possible.

## AI providers

Anthropic asks products to use API keys and does not allow third-party applications to offer Claude.ai login. OpenAI
offers use of ChatGPT plans to open-source applications; other applications have a limited trial. Terms change, so they
are checked again before phase 7.

## Release tools

`git-cliff` can draft a changelog and `cargo-dist` can build packages. Tauri has its own bundler. A small script is
enough at the start; a release tool is added when the manual process has worked twice.

## What we take from CAD programs

These points are product knowledge, not measured facts.

| Program | Idea to use | Idea to avoid |
|---|---|---|
| Onshape | Immutable versions, branches, compare; one joint instead of three mates | Need for an online connection |
| Fusion | Joints with motion limits; timeline | Mixed local and cloud state |
| SolidWorks | Clear feature tree and mate errors | Very many settings |
| FreeCAD | Open data | Different rules in each workbench |
| Bambu Studio | Search in settings, basic and advanced mode, changed values are marked, value can be reset | Hidden dependencies between profiles |

## Sources

- OCCT: <https://github.com/Open-Cascade-SAS/OCCT/releases>, [licence exception](https://raw.githubusercontent.com/Open-Cascade-SAS/OCCT/V8_0_2/OCCT_LGPL_EXCEPTION.txt)
- Bindings: <https://github.com/lzpel/cadrum>, <https://github.com/bschwind/opencascade-rs>
- Rust kernels: <https://github.com/ricosjp/truck>, <https://github.com/hannobraun/fornjot>
- Solvers: <https://github.com/KittyCAD/ezpz>, <https://github.com/solvespace/solvespace>
- Zoo: <https://github.com/KittyCAD/modeling-app>
- Tauri: [IPC](https://v2.tauri.app/develop/calling-rust/), [updater](https://v2.tauri.app/plugin/updater/), [macOS signing](https://v2.tauri.app/distribute/sign/macos/), [Windows signing](https://v2.tauri.app/distribute/sign/windows/)
- WebGPU: <https://webkit.org/blog/17333/webkit-features-in-safari-26-0/>
- Physics: <https://github.com/dimforge/rapier>, <https://github.com/jrouwe/JoltPhysics>
- Synthesis: <https://github.com/Autodesk/synthesis>, [code simulation](https://github.com/Autodesk/synthesis/blob/prod/docs/CODE_SIMULATION.md)
- WPILib: [HAL WebSocket](https://github.com/wpilibsuite/allwpilib/blob/main/simulation/halsim_ws_core/doc/hardware_ws_api.md), [2027 changes](https://docs.wpilib.org/en/latest/docs/yearly-overview/yearly-changelog.html)
- AdvantageScope: <https://docs.advantagescope.org/more-features/custom-assets/>
- FRC tools: <https://github.com/tervay/recalc>, <https://github.com/frcdesign/FRCDesignApp>, <https://github.com/MittyRobotics/tko-electronics-sim>
- AI: <https://code.claude.com/docs/en/legal-and-compliance>, <https://developers.openai.com/siwc>
