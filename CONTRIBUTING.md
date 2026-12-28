# Contributing

## Branches

`main` always builds. Substantial work happens on a short branch and is merged through a pull request: squashed if it is one
change, rebased if its commits are separate, complete changes.

| Prefix | Use |
|---|---|
| `feat/` | New function |
| `fix/` | Defect |
| `perf/` | Measured speed or memory work |
| `research/` | Time-limited experiment; the result is a document, the code can be thrown away |

## Commits

[Conventional Commits](https://www.conventionalcommits.org/), in English: `type(scope): short description`.

Types: `feat`, `fix`, `perf`, `refactor`, `docs`, `test`, `build`, `ci`, `chore`, `research`.

```
feat(assembly): add revolute joint limits
fix(step): keep part names on export
research(kernel): compare OCCT bindings on the reference robot
```

- One logical change in each commit. It builds and its tests pass.
- Do not write messages such as "update" or "fixes".
- A breaking change has `!` after the scope and a `BREAKING CHANGE:` paragraph.

## What does not go into Git

- Vendor CAD, exported STEP, STL and mesh files, except small test shapes made by us
- Build output, caches, logs, simulation recordings
- API keys, tokens, signing keys, local configuration, real team projects

If a secret was committed, revoke it first. Then clean the history.

## Before a pull request

1. Run the local checks.
2. Add or change tests for the behaviour.
3. Update the documents that the change affects, and `CHANGELOG.md` for a visible change.
4. For a `perf` change, write the numbers before and after, with computer and model.
5. For an architectural choice, add a record to `docs/decisions`.

A skipped or failing test is named in the pull request. It is not hidden.

## Dependencies

A new dependency needs a reason, a compatible licence and a look at its maintenance. GPL and AGPL code is not linked
into the application. Data and CAD need a recorded source and licence.

Run native builds only through the [build guard](tools/build/README.md). After a change of Rust dependencies, run its
`audit`. A new build script that deletes files is read before it is added to the reviewed list.

## Existing application

Code that is ported from `frc-tasarim-yedek` keeps its tests. The commit message names the source file. The old
repository is never changed.

Do not port code before its authors have given the permission in the
[provenance checklist](docs/release/provenance.md#3-permission-for-transferred-code).
