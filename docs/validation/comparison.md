# FRCDesign 0.1.0 and the existing application

Date: 2026-12-28. "Existing" is "FRC Tasarım" 0.0.1, see [its record](legacy.md). Both ran on the same Mac mini M4.
No code was copied from the existing application.

## 1. Functions

| Function | FRCDesign 0.1.0 | Existing | Class |
|---|---|---|---|
| Rectangular tubes, plates, holes | Yes | Yes | Both |
| Sketches with constraints, step history, revolve, pattern, mirror, fillet | Yes | No | Only new |
| Nested assemblies | Yes | No | Only new |
| Joints and motion | Fixed, rotate, slide, with limits | Also gear, belt, cascade | New: partial |
| Join by snapping holes, automatic screws, fit suggestions | Face on face only | Yes | New: partial |
| Library | 125 components, simple shapes, sources, no maker CAD | 640 with maker CAD, no licence field | New: partial |
| Templates | 4 | 24 and a wizard | New: partial |
| Weight, size, motor and wiring rules | Seasons 2010 to 2026 as far as the manual gives the number | 2026 in more detail; also FTC | Both, different |
| Items in the same place | Exact solids | Yes, also in movement positions | Both |
| Reach and working check | No | Yes | Only old |
| Mechanism simulation in time with ratios | Yes | Calculators | Both, different |
| Driving with physics | Yes, without field objects | Movement by hand-written rules, field and points | Both, different |
| Wiring | List, breaker, wire size, CAN | Also 3D routes, lengths, clips | New: partial |
| Strength, lightening | No | Yes | Only old |
| Drill sheet, build guide | No | Yes | Only old |
| Parts list | CSV | CSV and documents | Both |
| Export | STEP, STL, OBJ, 3MF, DXF, SVG | STEP, STL, PNG | Both, new has more |
| Assistant | Yes | No | Only new |
| Undo, autosave, recovery | Yes | Yes | Both |
| Lessons and tour | No | Yes | Only old |
| English and Turkish | Yes | Yes | Both |
| Windows | Not built | Package exists, never tested | Not testable here |
| 2D drawings with dimensions, team work, WPILib connection | No | No | Not implemented |

## 2. What was taken over

Ideas only, with an own implementation.

| Idea | Reason | Result |
|---|---|---|
| Search for items in the same place | Finds errors that a picture hides | `crates/frc-engine/src/overlap.rs`. It found an error in our own swerve template, now corrected |
| Templates | A beginner starts with a robot and not with an empty window | `crates/frc-engine/src/templates.rs`, four templates |
| Source for each mass | A team can check the number | Each component has its source and state |

Code can be ported only after the [permission](../release/provenance.md#3-permission-for-transferred-code) of its authors.

## 3. Speed and memory

The robots are **different**: the existing one has 549 parts with maker CAD and 5.73 million triangles, ours has 569 items
with simple shapes and 258,152 triangles. So these numbers show what a user gets today. They do not prove a faster engine.

| Value | FRCDesign | Existing |
|---|---:|---:|
| Start of the packaged application | 0.39 s | 3.24 s |
| Memory, empty | 128 MB | 1,364 MB |
| Memory with the robot | 399 MB | 1,588 MB |
| Space on the disk | 88 MB | 6.9 GB with the library of maker CAD |
| Export STEP | 0.94 s, 27 MB | 31.3 s, 223 MB |
| Invalid solids in STEP | 0 of 569 | 10 of 2,469, in another robot with 99 parts |
| Click to selection | 33 ms, Chrome | 44 ms, packaged |
| Frame rate on a screen | Not measured | 95.9 on a display with 144 Hz |

## 4. Order for the next functions

1. Join by holes, with screws. This is the best part of the existing application and the largest gap.
2. More components and more exact own shapes.
3. Drill sheet and 2D drawing, because a team needs them in the workshop.
4. Reach check in the positions of the joints.
5. Wire lengths, strength, lessons.
