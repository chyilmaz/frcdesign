# FRCDesign

Desktop application for designing, checking, wiring and simulating FRC robots. macOS first, Windows from the same
code base.

**Status: phase 1, foundation prototype.** There is no application to install yet. The repository contains the audit of
the existing application, the technology research, the architecture and a prototype of the geometry process.

## Read first

| Document | Content |
|---|---|
| [MANIFEST.md](MANIFEST.md) | Product, architecture, roadmap, open decisions |
| [docs/research/legacy-audit.md](docs/research/legacy-audit.md) | What the existing application does and how well |
| [docs/research/technology-options.md](docs/research/technology-options.md) | Compared technologies with sources |
| [docs/research/asset-sources.md](docs/research/asset-sources.md) | Part libraries and their licences |
| [docs/architecture/overview.md](docs/architecture/overview.md) | Processes, modules, data flow |
| [docs/decisions/README.md](docs/decisions/README.md) | Decision records |
| [docs/validation/phase-1.md](docs/validation/phase-1.md) | Results of the FRCDesign prototype |
| [docs/validation/legacy.md](docs/validation/legacy.md) | Results of the existing application, kept separate |
| [docs/development/testing.md](docs/development/testing.md) | Test strategy |
| [docs/release/release-process.md](docs/release/release-process.md) | Versions and releases |
| [CONTRIBUTING.md](CONTRIBUTING.md) | Branches, commits, repository rules |

## Relation to the existing application

`frc-tasarim-yedek` is kept unchanged as a reference. FRCDesign takes selected logic and data from it, not the
repository history.

## Licence

[Apache License 2.0](LICENSE). The repository is private until the first public release. Vendor CAD and third-party data are
not covered by this licence.

FRCDesign is not affiliated with or approved by *FIRST*.
