# Changelog

All notable changes are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)
and versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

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
- Plates as OCCT solids, rebuilt from the document. The last good geometry stays after a failure. Not in the window yet.

### Security

- Native builds run in approved directories. A build script can no longer delete an OCCT installation on macOS; on other
  systems a change is detected after the build.
