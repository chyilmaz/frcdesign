# Windows: build and test of 0.1.0

- Date: 2026-12-29. Branch `feat/windows`.
- Computer: a virtual machine with Windows 11 x64, 4 processors, 6 GB of memory. Builds and tests ran at low priority with 2 jobs.
- The [feasibility report](windows-feasibility.md) says that the machine has no graphics. This is wrong: it uses an Intel Iris 5100
  through Direct3D 11. It is still no reference for speed.

## Result

The application, its installer and all core tests work on this machine. The programs have **no signature**.

| Subject | Result |
|---|---|
| OCCT 8.0.2 as shared libraries | Built with `tools/build/occt.py`; 25 of its 26 DLLs go into the package |
| Core tests, with the real geometry process | 297 of 297 passed, one test at a time. With several tests in parallel, the largest gear needed more than its limit of 60 s |
| Window tests in Edge | 111 of 112 passed, see below |
| `tools/release/windows.py check` | All points passed, as the signed-in user without administrator rights |
| `tests/ui/package.mjs` with the packaged program | All points passed |

## Package

`tools/release/windows.py build` makes a portable directory, the same as a zip, and an NSIS installer for one user.

- It has the program, the geometry process, the OCCT DLLs, the Microsoft runtime DLLs, notices and licence texts.
- The check installs it in a directory with a Turkish name, starts it, opens `tests/fixtures/robot.frcdesign` and removes it again.
- A `.frcdesign` project is a directory. Windows cannot give a double click to a kind of directory, so the installer adds
  *Open with FRCDesign* to the context menu.

## Packaged program

| Test | Result |
|---|---|
| User data and project in directories with spaces and `ğ ü ş ı ö ç İ` | Works |
| Export to STEP, STL, 3MF and CSV; the STEP file is read again | Works |
| Second window at the same time, next start | Works |
| All geometry processes killed | New ones answer after 0.1 s |
| Program killed | No process stays; the next start offers the work that was not saved |
| MCP through pipes: list, overview, picture, change with undo, 50 calls | Works; about 6 ms for each call |
| MCP while the application is closed | Clear text, the process ends with its client |

### Times and memory

Two runs of the same tests, and the machine was not equally busy. An empty project showed its first picture after 6.9, 2.9 and 3.5 s in
one run, and after 12.9, 9.4 and 11.2 s in the other. The large robot has 569 items and about 230,000 triangles.

| Large robot | Start to complete picture | Memory of all its processes |
|---|---|---|
| First time | 24 to 33 s | 472 MB |
| Second time, with finished parts from the disk | 5 to 6 s | 415 MB |
| Second time, software graphics | 8 s | 284 MB |
| First time, one processor | 33 to 37 s | 479 MB |
| First time, two processors, low priority, software graphics | 25 to 28 s | 356 MB |

STEP export of it: 6 to 8 s, 36.8 MB. STL export: 12 s, 81.4 MB. Memory is private memory, of which WebView2 uses most.

## Window tests

Run with `SCALE=1`, which draws one pixel for each point. With the usual two, the simulation reached about 7 pictures in a second.
It then runs in slow motion, and tests that use a clock fail.

The test *snapping stays fast on a robot with more than 550 parts* failed in each run, always at a limit of time: "What fits" for all
parts took 19 s (limit 10 s), one movement took 8.1 ms (limit 8 ms), or the robot was not open after 15 s. On the Mac mini M4 it passes.
In one earlier run the soft movement of the camera had too few pictures. The limits were not changed. If a usual team computer
is also too slow must be measured there.

## Defects that were found and corrected

| Defect on Windows | Correction |
|---|---|
| A geometry process kept the connection of an MCP client open, so the client waited without end | The server ends the connection itself |
| If the application ended during a call, Claude was told "did not answer" | It is told that FRCDesign is not open |
| Only the user who built OCCT could load its DLLs | `occt.py` gives them the rights of their directory |
| Programs contained directory names of the build computer | `/d1trimfile` and path names of Rust in the guard |

Other corrections are in tests: a locked file, places of the macOS folder of Google Drive, and clicks on something that moved.

## Not tested

- Another Windows computer, Windows 10, ARM, and a user account whose own name has Turkish letters
- Smart App Control and SmartScreen with a downloaded file
- Mouse and keyboard in the packaged window; the same page was tested with them in Edge
- The dialogs of Windows to open and save. A person can enter a `.frcdesign` directory there by mistake
- Frame rates on a usual team computer
- `claude mcp add` in PowerShell, and Claude with a real account
- That idle geometry processes end: in the test only one was left before the wait
- The folder of Google Drive on its own drive letter; the test chooses the folder directly

## Second run: the simple design screen (30 December 2026)

Same machine, branch `fix/package-window`.

- The package with the new window passes all 14 points of `tools/release/windows.py check`.
- All 136 window tests ran. In the last run of each test one failed: *snapping stays fast on a robot with more than 550 parts*, at its limit of time
  (see above). On the Mac mini M4 all 136 pass.
- The graphics of the machine stop for up to one second when the program lowers its resolution (seen in the measurement of pictures
  per second). After that it draws 50 pictures per second.
- Two runs stopped for minutes at the start of a browser. The next run of the same tests went through.
- Corrected: two quick changes of the settings lost the first one; each change of a setting made the picture slow for some seconds;
  pictures for files had no dark corners on a slow computer; `windows.py build` could pack a program with an old window.
- The core tests did not run again on Windows. On macOS all 299 pass.

## Third run: release 0.1.0 (30 December 2026)

- All 299 core tests pass.
- All 136 window tests passed, but not in one run. The complete run was made without `SCALE=1`, and *the camera moves softly* had too
  few pictures (135 of 136). With `SCALE=1` all 8 tests of that file pass.
- The package passes all points of `tools/release/windows.py check`.
- Update of an installed application: a test version 0.0.9 found the published 0.1.0, loaded it, replaced itself without
  administrator rights and started again.
