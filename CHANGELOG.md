# Changelog

All notable changes are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)
and versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.2.0] - 2026-12-30

### Added

- KitBot of FIRST for 2026 in the start menu and in the robot wizard: tank drive with six wheels and four CIM motors, launcher and
  intake on one motor, feeder, hopper, electronics, wires and bumpers. In the simulation it drives, takes pieces at the front, gives
  them back and shoots over its back.
- Simulation: sounds of the motors, the pieces and the match, with a button and a volume.
- Simulation: "Auto intake" takes pieces without a key, until the robot is full.
- Simulation: the wheel of the mouse and two fingers move the following camera nearer and farther.

### Changed

- The ways of the pieces are transparent and fade after a short time.
- The simulation draws as many pictures as the computer can make. An option limits them to the rate of the screen.

### Fixed

- No black picture at the start of the simulation.
- "Make lighter" no longer loses a click at the end of a calculation.
- A hole along the height of a part that is not a plate goes through the whole part.

## [0.1.0] - 2026-12-30

First public release.

### Added

- The application updates itself. It looks for a newer version on GitHub at the start, and one button in the status line loads it,
  checks its signature and starts the application again. The settings can switch the look off.
- Realistic 2026 field in the simulation: driver stations with lamp signs, towers, outposts, hubs with nets and funnels, trenches,
  bumps, guardrails and the scoring table, made from the dimensions of the public drawings.
- The simulation draws at the full rate of the screen, without a limit, and moves everything smoothly between two states.
- The automatic wiring goes square along the frame, leaves tight places upwards, keeps bundles together and finds a way for each
  wire. CAN wires are twisted pairs, and phase wires lie in a bundle of three.
- Own pictures of motors and motor controllers for each family. Far parts keep their labels and colours.
- Simple design screen: six buttons (part, plate, make lighter, wires, check, more), two columns that close one by one, and one
  tool at a time in the right column with a live result. All other tools are in "More" and in the menu of the right mouse button.
- "Make lighter" and "Plate" show pictures of the patterns, two sliders and the mass before and after.
- Simulation: balls pile up in the hopper with real contacts, and its capacity comes from its shape. Shots have spin (Magnus
  effect). The way of flight, arrows for speed and forces, a card of the shot and a map of the hits can be shown.
- The official STEP files of about 80 parts come from the sites of their makers with one button. They stay on the computer.
- Claude reads one map of all tools and keys first, makes many changes in one call, and connects with one prompt to paste. The red
  bar says when Claude works.
- Short opening animation, and a disk image that shows where to drag the application.
- Start menu with pictures of the projects, new robot, exercises, simulation, profile and settings.
- Window in the order of FRC Tasarım: red bar, one row of large tools, library with pictures, robot card and one status line.
  "Basic" shows only what is needed to draw a robot, "Full" shows all tools and numbers.
- One click on a library part puts it next to the robot.
- Sample robot for the game of 2026 in the start menu. It drives, collects, aims and shoots with its own motors.
- The simulation reads the motors of a drawing from its joints, so an opened project of FRC Tasarım drives and shoots without
  typing mechanisms. The loads are usual values, because a drawing does not say them.
- Aim works in projects without a season, and it turns to the goal also when the distance is too large for a shot.
- The automatic wiring knows a motor that is drawn in one piece with its gearbox ("NEO + MAXPlanetary").
- A STEP file of a whole robot from SolidWorks stands on its wheels, looks forward and keeps the names of its parts.
- The picture of the simulation stays smooth with large robots: fewer triangles on the field, no shadows of small items, and a
  lower resolution when the graphics card is too slow. While aiming, one step of a picture needs 0.2 ms instead of 26 ms.
- Application for macOS with one window in English and Turkish, light and dark, and a disk image.
- Package and installer for Windows 11, without a signature.
- Part design: sketches with constraints, extrude, revolve, hole, fillet, chamfer, pattern, mirror, STEP import.
- Nested assemblies, joints with limits that can follow each other, mates of faces and holes.
- Makers: parts from numbers as exact solids that can be changed later, among them gears, pulleys, sprockets, belts, chains,
  gearbox plates, gussets, boxes and text; a relief from a picture as a mesh.
- 22 templates for drive bases, intakes, elevators, arms, shooters, a turret, a conveyor, a climber and FTC, with joints,
  mechanisms and screws; a robot wizard for FRC and FTC with electronics and wires; 11 calculators.
- Bought parts are drawn with details and colours also without the files of their makers: motors, swerve modules, wheels,
  omni and mecanum wheels, gearboxes, bearings, batteries and electronics. The outer dimensions are the documented ones.
- Screws with nuts for all holes that meet.
- "What fits": parts of the library and the project for a hole pattern, a bore or a shaft, with a preview and one click to add them.
- A dragged part snaps to holes, shafts and faces.
- "Will it work?": 40 checks for things that teams forget, with a reason, a repair button and numbers that a team can change.
- Collisions in motion: every position of the joints, the place and the range of each collision; "Why does it not move?"; joints for shafts in bearings.
- Places on the field of 2026 and own targets: which positions of the joints reach them, or how much is missing.
- Strength of a plate with its holes as a colour picture, of a frame of tubes with its screws, and of a shaft between bearings.
- Drill sheet and assembly guide with pictures to print, and a picture of the robot as PNG.
- Drawing to print with three views, hidden lines and distances; a guide for the first robot.
- Triangular pockets that make a plate or a tube lighter.
- Strength of tubes and shafts, and the voltage loss of wires.
- Automatic wiring: devices, breaker channels, wire sizes and the CAN chain as one proposal; routes in 3D along the parts and over
  joints, with bundles, clips and rings in holes; lengths, cut list, copper mass and checks from these routes.
- Library of 243 components with sources, and seasons from 2010 to 2027.
- Checks for weight, size, motors, wiring and CAN, the reach of all joints, and a search for items in the same place.
- Simulation of mechanisms with ratios.
- Simulation screen: the drawn robot on the field of 2026 or a practice field, with motors, current limits, battery, tipping,
  504 game pieces, intake, shooter, climber, another robot, match clock and score. Keyboard, gamepad and screen controls with
  own bindings, four cameras, slow motion, points for an autonomous way, graphs, a recording, and files as CSV and WPILOG.
- A WPILib program can drive the simulated robot through the WebSockets extension of its simulation.
- Connection for Claude and other MCP programs, with changes at once or as a proposal ([guide](docs/guide/claude.md)).
- Transfer of parts and robots from and to Onshape with the API key of the person ([docs/onshape.md](docs/onshape.md)); not yet
  tested with a real account. A STEP assembly keeps its tree, names, colours and places.
- Export to STEP, STL, OBJ, 3MF, DXF, SVG and CSV.
- Versions of a project with notes, a comparison in words and in 3D, and a merge of two versions.
- Server for a team (`frc-server`) with accounts, invitations, roles and the history of shared projects; work without a
  connection is sent later.
- Backup into a folder, with a direct way to Google Drive that is not yet tested with Google.
- Finished shapes stay on the disk: a robot with 1,987 items opens in 0.8 s. Idle geometry processes give their memory back.
- Autosave and recovery after a crash. Project format 3; format 2 is converted after a backup.

- Project manifest, audit of the existing application, technology and asset source research.
- Apache-2.0 licence.
- Architecture proposal, decision records, test strategy and release process.
- Separate validation records for the existing application and for phase 1.
- Generated geometry fixtures with expected values and checksums, also for patterns, a mirrored body and merged faces.
- Prototype of the geometry process with two OCCT bindings.
- Prototype window for macOS that shows the synthetic reference robot, with tree, camera, selection and a benchmark.
- Local macOS package of the prototype with licence texts and replaceable OCCT libraries.
- Provisional decision for an own OCCT bridge.
- Provenance checklist and Windows feasibility report.
- Document core with parametric plates, commands, undo and a project folder that survives an interrupted save.
- Plates as OCCT solids, rebuilt from the document. The last good geometry stays after a failure.

### Changed

- Settings are in five groups, and values that nobody needs are gone.
- Edges of small parts fade with the distance, so a robot is clear from far away.
- The intake of the sample robot and of the templates runs with a ratio that takes balls in at once.

### Removed

- The assistant in the window with local and cloud models. Claude works over MCP instead.

### Fixed

- One row at the top instead of two. Save, settings and the search of commands are in the menu of the project.
- New icon, and a calmer window of the disk image with the badge of the team.
- “What fits” on all parts of a robot with 550 parts is about ten times faster (Mac mini M4: 4.2 s before, 0.4 s now).
- Two quick changes of the settings on a slow computer: the second one took the first one back.
- Keys of the simulation stayed pressed after a change of the window or a new start.
- The background moved while a person made a choice in the wizards.
- The Turkish button to go back in the wizards had the word for "behind".

### Security

- Native builds run in approved directories. A build script can no longer delete an OCCT installation on macOS; on other
  systems a change is detected after the build.
