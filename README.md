# FRCDesign

Desktop application for designing, checking, wiring and simulating FRC robots. macOS first, Windows from the same
code base.

**Version 0.1.0, the first release: [download](https://github.com/chyilmaz/frcdesign/releases/latest).** It works on macOS 13.3 or later
with Apple silicon, and on Windows 11, where it was tested on one virtual machine: [results](docs/validation/windows.md). What works, what is partial and what is missing: [comparison](docs/validation/comparison.md).

![Robot with the checks of the season](docs/images/07-robot.png)

## Install on macOS

1. Open `FRCDesign-0.1.0-macos-arm64.dmg`.
2. Drag **FRCDesign** to **Applications**.
3. Start it. The file has no Apple signature. If it came through a browser, macOS blocks the first start: open *System
   Settings → Privacy & Security* and choose *Open Anyway*.

## Install on Windows

Start `FRCDesign-0.1.0-windows-x64-setup.exe`. It needs no administrator rights. Or unpack the zip and start `frcdesign.exe`.
The files have no signature. Windows can show *Windows protected your PC*: choose *More info*, then *Run anyway*, only if the file
came from your team. A project is a directory `*.frcdesign`: right-click it and choose *Open with FRCDesign*.

## Updates

The application looks for a newer version at the start. A button in the lower right corner then loads it and starts the application
again; no new installation is necessary. Each update has a signature that the application checks. The look asks GitHub for one
file and sends nothing about you; *Settings → General* can switch it off.

## First use

No account is necessary, and the internet only for updates and for CAD files of makers. Claude Code and Claude Desktop can work in
the open window with your own Claude account: [guide](docs/guide/claude.md).

## Build and test

`OCCT_SHARED` is an OCCT 8.0.2 installation, see [tools/build](tools/build/README.md).

```sh
tools/release/build.sh                 # programs
python3 tools/release/macos.py build   # application and disk image
python3 tools/release/macos.py check   # installs a copy, inspects and starts it
python3 tools/build/guard.py run core --network -- tools/test.sh   # core tests; build first without --network
node --test tests/ui/app.test.mjs      # the window in Chrome
```

On Windows, in a command prompt of the C++ Build Tools:

```bat
python tools\release\windows.py programs   & rem programs
python tools\release\windows.py test       & rem core tests
python tools\release\windows.py window     & rem the window in Edge
python tools\release\windows.py build      & rem directory, zip and installer
python tools\release\windows.py check      & rem installs a copy, inspects and starts it
```

## Read first

| Document | Content |
|---|---|
| [MANIFEST.md](MANIFEST.md) | Product, architecture, roadmap, open decisions |
| [docs/research/legacy-audit.md](docs/research/legacy-audit.md) | What the existing application does and how well |
| [docs/research/technology-options.md](docs/research/technology-options.md) | Compared technologies with sources |
| [docs/research/asset-sources.md](docs/research/asset-sources.md) | Part libraries and their licences |
| [docs/architecture/overview.md](docs/architecture/overview.md) | Processes, modules, data flow |
| [docs/decisions/README.md](docs/decisions/README.md) | Decision records |
| [docs/backup.md](docs/backup.md) | Versions, team and backup for the user |
| [docs/onshape.md](docs/onshape.md) | Parts and robots from and to Onshape |
| [docs/server.md](docs/server.md) | Server of a team: run it, administrator, security |
| [docs/validation/v0.1.0.md](docs/validation/v0.1.0.md) | Tests and measurements of version 0.1.0 |
| [docs/validation/comparison.md](docs/validation/comparison.md) | FRCDesign and the existing application, function by function |
| [docs/validation/phase-1.md](docs/validation/phase-1.md) | Results of the FRCDesign prototype |
| [docs/validation/phase-1-benchmarks.md](docs/validation/phase-1-benchmarks.md) | Speed and memory of the window prototype |
| [docs/validation/windows-feasibility.md](docs/validation/windows-feasibility.md) | What a Windows validation needs |
| [docs/validation/windows.md](docs/validation/windows.md) | Results on Windows |
| [docs/validation/legacy.md](docs/validation/legacy.md) | Results of the existing application, kept separate |
| [docs/development/testing.md](docs/development/testing.md) | Test strategy |
| [docs/release/release-process.md](docs/release/release-process.md) | Versions and releases |
| [docs/release/provenance.md](docs/release/provenance.md) | Ownership and permissions; blocks every release |
| [tools/build/README.md](tools/build/README.md) | Safe native builds |
| [CONTRIBUTING.md](CONTRIBUTING.md) | Branches, commits, repository rules |

## Relation to the existing application

`frc-tasarim-yedek` is kept unchanged as a reference. FRCDesign takes selected logic and data from it, not the
repository history.

## Licence

[Apache License 2.0](LICENSE). Vendor CAD and third-party data are
not covered by this licence.

FRCDesign is not affiliated with or approved by *FIRST*.
