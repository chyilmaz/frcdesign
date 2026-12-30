# Versions and releases

## Version numbers

[Semantic Versioning](https://semver.org/). Tags have the form `vMAJOR.MINOR.PATCH`.

| Stage | Example | Meaning |
|---|---|---|
| Alpha | `v0.1.0-alpha.1` | Prototype; functions can be missing |
| Beta | `v0.3.0-beta.1` | Functions complete; defects expected |
| Candidate | `v0.3.0-rc.1` | Released unchanged if no serious defect is found |
| Release | `v0.3.0` | |

- The version stays `0.x` until the application is really stable. `v1.0.0` is a separate decision.
- A published tag is never moved, deleted or used again. A bad release gets a new version.
- Names such as "final" or "new" are not used.

The application version has one source, the workspace `Cargo.toml`. Other files read it.

| Other version | Form |
|---|---|
| Project format, simulation format | Whole number |
| Asset pack | `YEAR.MINOR.PATCH` |
| Rule pack | Season with team update number |

## Build name

| Build | Shown as |
|---|---|
| Release | `v0.1.0-alpha.1` |
| Test build | `v0.1.0-alpha.1+12` |
| Local build | `v0.1.0-alpha.1 (commit abc1234)`, with `modified` if the tree is not clean |

A build that is not tagged says "unreleased" in the *About* window.

## Checklist

1. Clean working tree on `main`; version and changelog agree.
2. All tests; list of skipped tests.
3. Formatter, linter, static analysis, dependency advisories and licences.
4. Start, new project, edit, save, reopen, import, export, recovery.
5. STEP, STL and drawing output is valid.
6. Rule and simulation fixtures.
7. macOS build on a clean account.
8. Windows build and start.
9. Known defects and limits are written.
10. No credentials, vendor CAD or real team data in the package.
11. Rebuild from the tag gives the same content. Signatures and time stamps can differ.
12. Provenance checklist is closed; notices and licence texts are in the package; OCCT can be replaced.
13. Approval by a maintainer.

Then create an annotated tag and a **draft** GitHub Release with the same ID and title, installers and `SHA256SUMS`. A
person publishes the draft. A prerelease is never marked "latest".

## Updates of installed applications

An installed application reads `latest.json` of the newest release that is not a prerelease. `tools/release/publish.py` makes this file
and signs the packages in it with the private key of the updater. The key is not in the repository. **If it is lost, installed
applications refuse each new version** and every person must install by hand, so it needs a second copy.

```sh
TAURI_CLI=… UPDATER_KEY=… python3 tools/release/publish.py DIRECTORY docs/release/v0.1.0.md
```

After the release, start an installed older version: it must offer the new one, load it and start again.

The version in `tauri.conf.json`, in both `Cargo.toml` files and in `package.json` must go up, or nobody sees the update.

## Release notes

Sections: New features · Improvements · Bug fixes · Performance (measured) · Known limitations · Breaking changes ·
Migration · Supported platforms · Test status · Installation and upgrade.

An empty section is removed, except *Known limitations* and *Test status*.

## Automation

| Step | When | Tool |
|---|---|---|
| Format, lint, tests, secret scan with one local command | Phase 1 | Script |
| Check of commit titles | Phase 1 | Local Git hook |
| Release preparation: version, changelog section, checks | First alpha | Script |
| Build, checksums and draft release | After two manual releases | Script or a hosted job started by hand |

Publishing is always manual. No paid service is needed for this process. Signing accounts are decision D-08.

## Rollback and data safety

- The previous installer stays available.
- A migration makes a backup, works on a copy and replaces the project only after a successful check.
- Migrations are tested in both success and failure. Where a way back is not possible, the application says so before it
  starts.
- An older application opens a newer project read-only or refuses it with an explanation.
