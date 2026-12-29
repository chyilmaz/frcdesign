# FRCDesign 0.1.0 and the existing application

Date: 2026-12-29. "Existing" is "FRC Tasarım" 0.0.1, see [its record](legacy.md). Both ran on the same Mac mini M4.
No code was copied from the existing application.

## 1. Functions

| Function | FRCDesign 0.1.0 | Existing | Class |
|---|---|---|---|
| Rectangular tubes, plates, holes | Yes | Yes | Both |
| Sketches with constraints, step history, revolve, pattern, mirror, fillet | Yes | No | Only new |
| Nested assemblies | Yes | No | Only new |
| Joints and motion | Fixed, rotate, slide, with limits; a joint can follow another one with a ratio (gear, belt, cascade) | Yes | Both |
| Join holes, automatic screws | Holes, shafts and faces snap while dragging, "What fits" proposes parts, one command adds screws with nuts | The same subjects | Both |
| Library | 243 components with sources, and the maker CAD of the team in a folder on its computer | 640 with maker CAD, no licence field | Both, old has more |
| Parts from numbers | 26 makers as exact solids whose numbers can be changed later: gears, belt pulleys, sprockets, belt and chain sets, gearbox plates, gussets, boxes, text and more. A picture becomes a mesh, not a solid | The same subjects as meshes, without sprockets, chains and gearbox plates | Both, new has more |
| Calculators | 11 | 14 | Both; the other subjects are a part of the simulation, the wiring and the strength |
| Templates | 22 and a wizard for FRC and FTC with 6 example robots | 24 and a wizard | Both |
| Weight, size, motor and wiring rules | Seasons 2010 to 2026 as far as the manual gives the number | 2026 in more detail; also FTC | Both, different |
| Items in the same place | Exact solids, also in every position of the joints, with the place and the range | Yes, also in movement positions | Both |
| Reach | Height and extension over all joint positions, 7 places on the field of 2026 and own targets | Yes, with targets on the field | Both |
| "Will it work" check | About 40 checks with a reason, many with a repair button | Yes | Both |
| Mechanism simulation in time with ratios | Yes | Calculators | Both, different |
| Driving with physics | Yes, with the field of 2026, game pieces, score and match clock | Movement by hand-written rules, field and points | Both, new has more |
| Wiring | Automatic proposal, breaker channels, wire size, CAN chain, 3D routes with bundles and clips, cut list, voltage loss | The same subjects | Both; the quality of the routes was not compared side by side |
| Strength | One tube, a plate with its holes, a frame of tubes with screws, a shaft between bearings. No safety value for the screws | Yes | Both; the results were not compared side by side |
| Lightening | Several patterns of pockets with ribs, away from every edge, and a search for the lightest one | Yes | Both |
| Drill sheet | Yes, with outline, hole table and scale check | Yes | Both |
| Build guide | Pages to print in the order of the joints, with a picture of each assembly | Yes | Both |
| Parts list | CSV | CSV and documents | Both |
| Export | STEP, STL, OBJ, 3MF, DXF, SVG, PNG | STEP, STL, PNG | Both, new has more |
| Work with Claude over MCP | Yes | No | Only new |
| Undo, autosave, recovery | Yes | Yes | Both |
| Lessons and tour | A guide, a robot built item by item, exercises with broken robots, a simple window | Yes, more | Both, old has more |
| English and Turkish | Yes | Yes | Both |
| Windows | Package and installer without signature, tested on one machine | Package exists, never tested | New is tested, old is not |
| 2D drawing | Three views, hidden lines, distances of straight edges and holes | No | Only new |
| Versions, compare, merge | Yes, also in 3D | Versions and compare, no merge | Both, new has more |
| Accounts, shared projects, backup in a folder | Yes, with an own server; not installed anywhere yet | No | Only new |
| Onshape | Import and export, tested with a stand-in server only | No | Only new |
| Claude and other MCP programs | Yes | No | Only new |
| WPILib connection | A WPILib program drives the robot | No | Only new |

The functions that are missing here are in [legacy-gaps.md](legacy-gaps.md).

## 2. What was taken over

Ideas only, with an own implementation.

| Idea | Reason | Result |
|---|---|---|
| Search for items in the same place | Finds errors that a picture hides | `crates/frc-engine/src/overlap.rs`. It found an error in our own swerve template, now corrected |
| Holes that snap, and screws | The best part of the old application | `holes.rs`, `screws.rs`. Screw and nut sizes come from shop pages and ASME tables, with their source |
| Drill sheet | A team needs it in the workshop | `sheet.rs`. It warns when a hole is not in the list |
| Cascade and gear motion | Two-stage elevators | `follows` of a joint in `assembly.rs` |
| Reach | R105 and R107 also apply while a mechanism moves | `reach` in `checks.rs` |
| Assembly guide | The workshop needs an order of work | `guide.rs` |
| Lengths of wires, strength, pockets | A team buys wire and makes parts lighter | `wires.rs`, `beam.rs`, `lighten.rs`. Own formulas, tested against tables and calculations by hand |
| Templates, makers and the wizard | A beginner starts with a robot and not with an empty window | `crates/frc-engine/src/make`, own structure; a test builds each one at its default, smallest and largest numbers and searches for items in the same place |
| Source for each mass | A team can check the number | Each component has its source and state |

Code can be ported only after the [permission](../release/provenance.md#3-permission-for-transferred-code) of its authors.

## 3. Speed and memory

The **same robot** in both: the largest one of the existing application, 551 parts with maker CAD (1,987 items here). Mac mini M4,
packaged applications, 2026-12-29. The existing application ran one day earlier.

| Value | FRCDesign | Existing | |
|---|---:|---:|---:|
| Start, empty | 0.36 to 0.47 s | 2.70 to 3.24 s | 7 times |
| Start with this robot on the picture | 0.77 to 0.84 s | Not measured; it must start empty first | |
| First start after an installation, with this robot | 3.2 s, and up to 2 GB of memory | Not measured | |
| Memory, empty | about 170 MB | 1,364 MB | 8 times |
| Memory with this robot | 868 to 929 MB | 1,588 MB | 1.8 times |
| Export STEP | 1.3 to 2.6 s | 31.3 s | 12 to 24 times |
| Space on the disk | 88 MB and the files of makers | 6.9 GB with the files of makers | |
| Click to selection | 32 ms, Chrome | 44 ms, packaged | |
| Frame rate on a screen | Not measured, the screen of the computer was locked | 95.9 on a display with 144 Hz | |

The same two project files in both, on the same day, one after the other. Median of 3 to 5 runs. Checks, wiring and "What fits" are not
the same calculation in both, so read these rows as "the same button".

| Value | 236 parts: FRCDesign | Existing | 549 parts: FRCDesign | Existing |
|---|---:|---:|---:|---:|
| Start of the package with the robot | Not measured | Not measured | 0.78 s | 5.1 s |
| Robot complete in the window | 0.30 s | 1.64 s | 0.37 s | 2.13 s |
| Pictures each second without a limit, 1072 × 850, Chrome | 412 | 211 | 397 | 111 |
| All checks after a change | 0.20 s | 0.62 s | 0.42 s | 1.37 s |
| Items in the same place, first time | 3.4 s | 0.05 s | 5.0 s | 0.17 s |
| The same after a change | 0.40 s | 0.05 s | 0.46 s | 0.17 s |
| Automatic wiring | 0.06 s, 29 wires, 12 without a route | 0.07 s, 54 wires | 0.10 s, 38 wires, 24 without a route | 0.21 s, 101 wires |
| What fits on one tube | 7.6 s | 10.7 s | 7.7 s | 7.9 s |
| Change the length of a tube | 0.34 s | 0.23 s | 0.03 s | 0.30 s |
| Undo | 0.026 s | 0.052 s | 0.033 s | 0.105 s |
| STEP file | 1.2 s, 397 MB | 18.1 s, 202 MB | 1.4 s, 481 MB | 31.4 s, 223 MB |
| STL file | 2.4 s, 506 MB | 38.4 s, 330 MB | 3.8 s, 1.3 GB | 91.0 s, 713 MB |

Results for the robot with 236 parts: mass 47.51 and 47.56 kg, without battery 41.66 and 41.71 kg, perimeter 2,738 and 2,739 mm,
greatest height 740 and 740 mm, greatest extension 301 and 302 mm.

Own parts are made once and stay on the disk (`*.made` in the assets). Before that, each start with this robot needed 1.7 s and
1 GB more. Nothing here is 100 times faster as a whole; the wish for it is not reached.

With the efficiency cores only (`taskpolicy -b`), which is about a slow notebook, the same robot opens in 0.15 s, the checks take
0.5 to 0.7 s, the search for items in the same place 18 to 21 s (5.3 s with all cores) and the STEP file 7.8 to 9.5 s. A limit of
memory was set to 512 MB too, but macOS did not enforce it, so this case is not proven.

Components without a file of the maker are drawn with details since 2026-12-29. For the robot of the templates (569 items) the
first search for items in the same place takes 2.3 s instead of 1.8 s, and the later ones 2 ms. Components with more than three
solids are compared by their meshes there, so less than 20 mm³ in them is not reported. After this search and all exports the core
and the geometry processes keep 2.1 GB instead of 0.9 GB, and a mesh file is larger (STL 81 MB instead of 32 MB).

## 4. Order for the next functions

1. A bridge, so that a program with motors of CTR Electronics or REV can drive the simulated robot. The program of the team needs it.
2. Closed chains and solving by dragging.
3. More lessons.
4. A comparison of wire routes and strength with the existing application, robot by robot.
