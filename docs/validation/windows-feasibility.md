# Windows validation: feasibility

- State: **tools installed on 2026-12-29 with the approval of the project owner. Nothing of this project was built on
  Windows yet.** Sections 1 to 7 describe the state before.
- Date: 2026-12-28
- Candidate: an existing Windows 11 virtual machine

Values are marked *read* (from the machine or a primary source) or *estimate*.

### Installed on 2026-12-29

A second virtual disk `F:` (25 GB) holds the tools. It is outside the storage pool that other machines share.

| Tool | Version |
|---|---|
| Microsoft C++ Build Tools 2022, compiler | 19.44.35230, x64 |
| Windows SDK (on `C:`) | 10.0.26100.0 |
| CMake, Ninja (part of the Build Tools) | 3.31.6, 1.12.1 |
| Rust with clippy and rustfmt | 1.101.0 |
| Node.js, Python | 26.15.1, 3.14.10 |

A C++17 program (CMake and Ninja) and a Rust program were built and started. `F:` has 21 GB free, and the shared pool is
88.6 % full. The licence case of the Build Tools (section 2) is still the decision of the project owner.

## 1. State of the machine (read)

| | |
|---|---|
| System | Windows 11 Pro x64, already running |
| Processor | 4 virtual processors on a host with 2 cores and 4 threads (Core i5-4308U) |
| Memory | 6 GB, of which about 2.3 GB in use |
| Disk C: | 62.7 GB, about 33 GB free |
| Storage of the host | Shared by several machines, 87 % used, **about 22 GB free** |
| Memory of the host | 16.7 GB, about 4 GB available |
| Snapshots | None |
| Graphics | No hardware graphics |
| Developer tools | Not examined |

**The storage of the host is the limit, not disk C:.** The virtual disk grows when files are written. If the shared storage
becomes full, all machines on that host can stop.

## 2. What is needed

| Item | Selection | Source |
|---|---|---|
| Microsoft C++ Build Tools 2022 | Workload `Microsoft.VisualStudio.Workload.VCTools` | [Component list][ids] |
| Compiler | `Microsoft.VisualStudio.Component.VC.Tools.x86.x64` | [Component list][ids] |
| Windows SDK | `Microsoft.VisualStudio.Component.Windows11SDK.26100` | [Component list][ids] |
| CMake | `Microsoft.VisualStudio.Component.VC.CMake.Project`; check that it includes Ninja | [Component list][ids] |
| Rust | `rustup`, toolchain 1.101, target `x86_64-pc-windows-msvc` | [Rust][rust] |
| OCCT 8.0.2 | Visual Studio 2019 or later, 2022 preferred; C++17; CMake 3.10 or later. No FreeType, Tcl or Tk for our modules | [OCCT][occt] |
| Tauri | C++ Build Tools and WebView2, which is part of Windows 11 | [Tauri][tauri] |
| Page and scripts | Node.js, Python 3 | |

The component names were read in a summary of the page. The installer must confirm them.

**Licence of the Build Tools.** The [terms][bt] ask for a valid licence of a Visual Studio product. The Community edition is
free for an individual, and for an organisation in defined cases, for example classroom education, open-source projects or up
to five users ([terms][community]). The project owner must decide which case applies. This is not legal advice.

## 3. Space and time

| | Space | Kind |
|---|---|---|
| Build Tools with one compiler and one SDK | 6 to 10 GB. Microsoft gives 2.3 to 60 GB [depending on the selection][req] | Estimate |
| Rust, Cargo cache, Node.js, Python | 2 to 3 GB | Estimate |
| OCCT source and build, temporary | 1 to 3 GB | Estimate |
| Build output of both prototypes and OCCT | 1 to 2 GB; 1.0 GB on macOS | Estimate from a measurement |
| **Total** | **10 to 18 GB** | Estimate |

This leaves 4 to 12 GB on the shared storage. **That is too little for a safe build.** Space must be freed or added first.

| | |
|---|---|
| Memory | 2 to 4 GB for a build with 2 jobs (estimate). Microsoft asks for at least 4 GB in the machine and recommends 16 GB |
| Processor | The OCCT build used 38 processor minutes on an Apple M4. Expect several hours with 2 jobs on this host (estimate) |

## 4. Effect on other work

- The host also runs network and backup services. A build with all 4 processors would slow them down. Use 2 jobs, low
  priority, and not during the nightly backup.
- The storage pool can fill up. Check the free space before and after each step and stop below 8 GB.
- Without a snapshot there is no quick way back. A snapshot also needs space in the same pool.
- The machine has no hardware graphics. It can show that the window starts and works. **It cannot give valid frame rates.**

## 5. Changes in our code that are expected

| Place | Change |
|---|---|
| `bridge/build.rs` | The `-rpath` option does not exist in the Microsoft linker. The OCCT DLLs must be found through `PATH` or beside the program |
| `desktop/tauri.conf.json` | An `.ico` file for the Windows program |
| `run.sh` | A version without Bash, or direct commands as below |
| `measure.py` | Reading processes and memory uses macOS commands |
| `tools/build/guard.py` | On Windows it detects changes and does not block them. Research a blocking method |

These are expectations from reading the code. Only a build can confirm them.

## 6. Steps, after approval

Each step stops at the first error. The commands were **not run**.

1. Agree on the licence case, the storage and a time window. Make a backup.
2. Install the tools:

   ```powershell
   .\vs_BuildTools.exe --passive --wait --norestart `
     --add Microsoft.VisualStudio.Workload.VCTools `
     --add Microsoft.VisualStudio.Component.VC.Tools.x86.x64 `
     --add Microsoft.VisualStudio.Component.Windows11SDK.26100 `
     --add Microsoft.VisualStudio.Component.VC.CMake.Project
   rustup toolchain install 1.101 --profile minimal
   ```

3. In a developer command prompt, test the guard and build OCCT:

   ```powershell
   python -m unittest discover -s tools/build
   $env:CMAKE_BUILD_PARALLEL_LEVEL = 2     # occt.py must pass the job limit to Ninja; to be added
   python tools/build/occt.py <archive>
   ```

4. Build the bridge and run all geometry checks:

   ```powershell
   $env:OCCT_SHARED = "<directory>"
   $env:PATH += ";$env:OCCT_SHARED\bin"
   python tools/build/guard.py run occt-binding -- cargo build --release --locked --offline -j 2 `
     --manifest-path prototypes/occt-binding/Cargo.toml -p with-bridge
   .build\occt-binding\target\release\with-bridge.exe check tests/fixtures/geometry out
   ```

5. Build the window, start it, and test selection and recovery.
6. Record the results in [phase-1.md](phase-1.md). If the build fails, D-12 is reopened and the failure is examined first.

## 7. Recommendation

The machine is suitable for function tests, but **not in its present state**: the shared storage is too small and the host is
slow.

| Option | For | Against |
|---|---|---|
| **A. A physical Windows 11 computer of the team** (recommended) | Faster; real graphics; can become the performance reference | One must be chosen; same tools and licence question |
| B. The virtual machine, after more storage is available | Already there | Slow; no graphics results; risk for other services |
| C. A hosted Windows runner within the free quota | No local installation | Runs outside our computers; quota and terms must be checked first; no graphics results |

[ids]: https://learn.microsoft.com/en-us/visualstudio/install/workload-component-id-vs-build-tools
[req]: https://learn.microsoft.com/en-us/visualstudio/releases/2022/system-requirements
[rust]: https://rust-lang.github.io/rustup/installation/windows-msvc.html
[occt]: https://occt3d.com/dev/doc/overview/html/build_upgrade__building_occt.html
[tauri]: https://v2.tauri.app/start/prerequisites/
[bt]: https://visualstudio.microsoft.com/license-terms/vs2022-ga-diagnosticbuildtools/
[community]: https://visualstudio.microsoft.com/license-terms/vs2022-ga-community/
