# 0005: Project format

- Status: accepted
- Date: 2026-12-28
- Proposal: D-05

## Context

The project format decides how saving, undo, comparison, merge and backup work. It is difficult to change after users
have projects.

## Options

| Option | For | Against |
|---|---|---|
| Folder of small JSON files | Parts can be compared and merged one by one; works with Git | Users see a folder on Windows; single files can be deleted by mistake |
| One file | Easy to move and send | Must be unpacked to compare or merge |
| SQLite database | Fast search and partial saves in large projects | No readable comparison; merge is completely own work |

## Decision

A project is a folder with the extension `.frcdesign`. It contains small JSON files with stable IDs, as described in
section 3.4 of the [manifest](../../MANIFEST.md).

## Consequences

- Files are written in a fixed order and number format, so that a save without a change gives the same bytes.
- The application checks the project when it opens. It reports missing or damaged files and does not replace them
  silently.
- A command packs the project into one file for sending, and unpacks it into a new folder.
- Vendor CAD is not copied into the project. The project keeps the pack name, version and SHA-256.
- Every file has a format version. A migration makes a backup first.
- Caches and search indexes are in `.local/` and can be deleted without loss of data.
