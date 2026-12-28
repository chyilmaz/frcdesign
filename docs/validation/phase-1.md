# Validation of FRCDesign phase 1

- State: **in progress**
- Last run: 2026-12-28, macOS 27.2.1 on Apple M4 with 16 GB

This document is only about FRCDesign. It uses no source, test or CAD file of the existing application, whose results are
in [legacy.md](legacy.md). The two are never combined into one result.

## 1. State of the acceptance items

| Item | State | Evidence |
|---|---|---|
| Named, nested assembly survives STEP import and export | **Passed** with the own bridge; **not possible** with `cadrum` 0.9.3 | 3.2 |
| Test parts pass booleans, fillet and chamfer | **Passed** with both bindings | 3.1 |
| Edge references survive a dimension change | **Passed** with both bindings for the generated variants; after a mirror only with the own bridge | 3.1 |
| Killed geometry process recovers without data loss | **Passed** in the prototype; the project there is one dimension, not a document on disk | 3.3 |
| Mesh transfer from the process | Measured to the core and to the page on macOS | 3.3, [benchmark](phase-1-benchmarks.md#3-transfer-of-geometry) |
| Tauri window with the reference robot, tree, camera and selection | **Passed** on macOS | [Benchmark](phase-1-benchmarks.md#1-checks) |
| Frame rate, reaction to input, memory during long interaction | **Measured** on macOS, window focused: steady **72 fps** (the WKWebView cap, half the 144 Hz display), click **28 ms**, peak **286 MB**. 120 fps needs the Phase 2 native renderer | [Benchmark](phase-1-benchmarks.md#4-drawing) |
| Build scripts cannot change an OCCT installation | **Passed** on macOS; other systems only detect | [Build safety](../../tools/build/README.md) |
| Windows build | **Not run**; needs approval | [Feasibility](windows-feasibility.md) |
| Package for distribution | Local package **passed** on the build computer (macOS). Developer signature, another computer and Windows: **not run** | 3.5 |

## 2. Fixtures

[`tests/fixtures/geometry`](../../tests/fixtures/geometry/README.md) is made by one script without a CAD kernel. Expected
volumes, centres and paths come from formulas, so the kernel under test does not check itself.

| Topic | Fixture |
|---|---|
| Simple solids, booleans, fillet, chamfer, expected error | `solids.json` |
| Dimension changes and topological references | `references.json` |
| Patterns, mirrored bodies and merged faces | `features.json` |
| Nested assembly, repeated instances, names of parts and instances | `assembly.json` |
| STEP import of a file that OCCT did not write | `assembly.step` |
| Scale: 550 instances of 12 parts | `robot.json` |

SHA-256 values are in `SHA256SUMS`. `generate.py --check` proves that the files are equal to the output of the script.

## 3. Comparison of the OCCT bindings

Two programs run the same checks: `cadrum` 0.9.3, and an own bridge made with `cxx`. Both use OCCT 8.0.2. Source and
instructions are in [`prototypes/occt-binding`](../../prototypes/occt-binding/README.md), full results in its `results`
directory.

| | `cadrum` | Own bridge |
|---|---|---|
| Checks passed | 45 of 54 | 54 of 54 |
| Failed | 6 | 0 |
| Not supported | 3 | 0 |

To test the checks themselves, one volume, one reference state and one instance name were changed in a copy of the
fixtures. Exactly the three affected checks failed. Five changes in a copy of `features.json` were also found: a volume, a
position, a reference state, a missing merge and a mirror that makes no error.

### 3.1 Solids and references

- All solids have the expected number of faces and edges. The relative volume error is below 2·10⁻¹³.
- A fillet that is too large is reported as an error by both.
- An edge is stored as the pair of faces that meet there. Faces keep a name through the operation history. Eight variants
  of one part give the expected answer: *kept*, *split* or *lost*. No reference moved to a wrong edge.
- 18 variants of three more parts cover patterns, a mirrored body and merged faces. All pass with the own bridge.
  `cadrum` gives no history for a mirrored copy, so all references to the copy are lost there.

These cases show what the feature model must do:

| Observation | Consequence |
|---|---|
| References to a pattern survive when each instance has its own name. They survive a different number, a left-out instance and a move | Instances need stable names, not only positions in a list |
| When two holes meet, the kernel divides the open wall of one hole at the line where the cylinder starts. Its rim then has two edges, and the reference becomes *split* | Merge faces after such operations; the reference is *kept* again |
| A merged face has the names of all its sources. The edge between them is *lost* | Correct, and the user must see it |
| After a merge, two references can find the same, longer edge. A later cut splits both, also where only one source was cut | The pair of face names is not sufficient to find one side of a merged face. The feature model needs an additional rule, for example the nearest piece, or a question to the user |

- Limits: four parts. Sketches, drafts, shells and parts with many features are not covered. The names come from the order
  and the axes of simple solids; the application needs its own rule for sketch-based features.

### 3.2 STEP

| Check | `cadrum` | Own bridge |
|---|---|---|
| Position and volume of all instances after import and export | Passed | Passed |
| Shared parts stay shared (12 shapes for 550 instances) | Passed | Passed |
| Names and tree on import | Not available | Passed |
| Names and tree on export | Lost: every instance becomes a direct child with a number | Passed, including `Şase` |
| Two exports in one process are equal, except the time in the header | **Failed** | Passed |
| Each program reads the geometry of the other one | Passed | Passed |

OCCT counts instances through the whole life of a process and writes the number to the file. The own bridge numbers them
again for each file. The same documents exported by two new processes were equal with both bindings.

### 3.3 Process and speed

One run, times in milliseconds. They show the order of size; they are not a benchmark.

| | `cadrum` | Own bridge |
|---|---|---|
| Start the process and calculate the first part | 35 | 86 |
| Calculate the part again after a dimension change | 30 | 43 |
| One small message and its answer | 0.009 | 0.009 |
| Robot: calculate 12 parts, make the mesh, send 192,000 triangles (7 MB) | 34 | 41 |
| Export the robot (550 instances) | 16 | 12 |
| Import the robot and measure all instances | 174 | 78 |
| Kill, crash or time limit, then restart and same result | Passed | Passed |

The reason for the slower start and part calculation of the own bridge was not examined. Possible reasons are the
loading of 25 shared libraries and different compiler options.

### 3.4 Build and maintenance

| | `cadrum` | Own bridge |
|---|---|---|
| Clean build of the program | 19 s, including the download of the prebuilt OCCT | 5 s, plus OCCT |
| Build of OCCT | None | 4 min 50 s once; 96 MB installed |
| Size without symbols | 21 MB, one file | 1 MB, plus 56 MB in 25 libraries |
| OCCT link | Static | Shared libraries |
| Code to maintain | 117 lines of Rust | 587 lines, of which 410 are C++ |
| Dependence | One main developer, frequent breaking changes | OCCT only |

Findings that matter for the decision:

- **Licence.** OCCT must stay replaceable. Shared libraries do this directly. A static link needs a way for the user to
  link the program again. This is a technical reading, not legal advice.
- **Build script.** If the environment variable `OCCT_ROOT` names a directory without the files that `cadrum` expects, its
  build script deletes that directory and writes its prebuilt files there. This replaced our own OCCT installation during
  the test. The prototype therefore uses `OCCT_SHARED` and clears `OCCT_ROOT`. The script also
  downloads the prebuilt OCCT without a checksum test. Since then all native builds run through the
  [build guard](../../tools/build/README.md); its tests include the real `cadrum` build with `OCCT_ROOT` set.
- **Standard output.** OCCT writes statistics to standard output during STEP export. In the geometry process this would
  damage the messages. The own bridge switches it off.

### 3.5 Package

[`package.py`](../../prototypes/desktop/README.md#package) makes a macOS application with the window, the geometry process, 25
OCCT libraries and the licence texts. It has 71 MB. The test copy is in a directory whose name has a space and a `Ş`. Its
programs cannot read the build directories.

| Check | Result |
|---|---|
| Programs load only libraries of the package and of macOS | Passed |
| All programs are marked for macOS 13.3 or older | Passed; they were not started on such a system |
| No directory of the build computer in a file | Passed |
| Control: the program from the build directory does not start in the same conditions | Passed |
| Geometry checks from the package | 54 of 54 |
| Window with the reference robot, started directly and by macOS | Passed, 550 of 550 instances |
| All 25 OCCT libraries replaced by a different build of 8.0.2, then a new local signature | 54 of 54, window passed |
| Control: without one library the geometry process does not start | Passed |

Findings:

- **Signature and replaceable libraries.** Apple needs the *hardened runtime* for programs that it checks. With it, macOS
  refuses libraries that are not signed by the same team. In a separate test with local signatures, the geometry process
  did not start with the hardened runtime. There are two ways out, and both worked: the user signs the complete
  application again, as the notice in the package says, which removes the hardened runtime; or we add the entitlement
  `com.apple.security.cs.disable-library-validation`. A test with a developer signature is open.
- **Licence texts.** The package lists 139 Rust and npm packages. All have a licence entry. For 11 packages the download
  contains no licence text: `alloc-stdlib`, `block2`, `dispatch2` and eight packages of the `objc2` family. Their texts must be
  added by hand before a release.
- OCCT contains code of others with its own notices in four source files. The notices are in the package.

## 4. Result

The own bridge passes all checks. `cadrum` cannot meet the acceptance item for names without additional C++ code for the
assembly module of OCCT (XCAF). The combination of `cadrum` and such code was not built.

The own bridge is provisionally accepted. The conditions for the final acceptance are in
[record 0006](../decisions/0006-occt-binding.md#conditions-for-final-acceptance).

## 5. Build requirements

| | Measured on macOS |
|---|---|
| Tools | Xcode command line tools, Rust 1.101, CMake 4.5, Ninja 1.13 |
| Disk space for tools, sources and OCCT | about 1.7 GB |
| Disk space for build output, geometry process | about 0.1 GB; 0.5 GB with `cadrum` |
| Disk space for build output, window | about 0.8 GB |
| Disk space for the package | 71 MB |

Windows needs the Microsoft C++ build tools and its own OCCT build. Nothing was installed or tested there. The
[feasibility report](windows-feasibility.md) lists the tools, the space and the steps.

## 6. Next

1. Run the benchmark on macOS with the screen on: frame rate, reaction to a click, memory during long interaction.
2. Choose and approve a Windows computer; build and run all checks there.
3. Start the package on another Mac. Before a release: developer signature, check by Apple, missing licence texts.
