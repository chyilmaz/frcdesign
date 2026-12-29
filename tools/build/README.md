# Build safety

`guard.py` runs native builds so that they can change only approved directories. It exists because the build script of
the `cadrum` crate replaced an OCCT installation that the variable `OCCT_ROOT` named
([finding](../../docs/validation/phase-1.md#34-build-and-maintenance)).

## Use

```sh
python3 tools/build/occt.py <archive of tag V8_0_2>          # build OCCT into .build/occt-8.0.2-<system>-<machine>
python3 tools/build/guard.py run <name> -- <build command>   # any other build
python3 tools/build/guard.py clean <name>                    # delete the directory of one build
python3 tools/build/guard.py audit <Cargo.toml>              # find build scripts that delete and were not reviewed
python3 -m unittest discover -s tools/build                  # tests; FRCDESIGN_TEST_CADRUM=1 adds the real cadrum build
```

`occt.py` needs CMake and Ninja. The checksum of the archive is in the script. The installation contains the licence of OCCT
and `THIRD_PARTY.txt` with the notices of other software in the OCCT source.

The guard gives these settings to each build. On Windows the compiler gets `/d1trimfile` for the directory names.

| Setting | Reason |
|---|---|
| Oldest system macOS 13.3 (macOS) | Without it, a program needs the macOS version of the build computer |
| Neutral names for the home and the repository directory | Compilers write source paths into programs |

`notices.py` collects the licence texts of Rust and npm packages for a package script. It reports packages without a text.

## Rules

1. There is one approved directory: `.build` in the repository, or `FRCDESIGN_BUILD_ROOT`. A directory that contains the
   home, the repository or the current directory is refused. So is a directory with files that this tool did not make.
2. Paths are resolved first. Links, `..` and letter case do not help to leave the approved directory.
3. An OCCT installation that is named by a variable or with `--protect` is protected. The guard never deletes it, also if
   it is inside the approved directory. `occt.py` never replaces an installation.
4. `OCCT_ROOT` and similar variables are removed from the environment of a build.
5. Each run gets a new temporary directory. The compiler output stays in `.build/<name>/target`.
6. A build gets no network, except with `--network`. Downloads are separate steps that run no build script.
7. The directories that a build can write, and each deletion by the guard, are printed and added to `.build/guard.log`
   before the action.
8. In the repository itself, only directories named `node_modules` and `gen` can be approved, one by one with `--write`.

## Protection by system

| System | Writes outside the approved directories | Network |
|---|---|---|
| macOS | Blocked by the system (`sandbox-exec`) | Blocked by the system |
| Windows, Linux | **Not blocked.** A change in a protected directory is found after the build and is an error | Not blocked |

On Windows and Linux, damage to an installation is therefore reported and not prevented. Keep a copy, or build in a
virtual machine. A blocking method for Windows is still open. Windows can lock a file for a moment, for example
during a virus scan, so the guard tries a rename or a deletion again for a short time.

The guard protects against mistakes in build scripts. It is not a barrier against hostile code: a build can still read
files. Apple marks `sandbox-exec` as deprecated; the tests fail if it stops working.

## Build scripts that delete or replace files

| Script | What it deletes | Handling |
|---|---|---|
| `cadrum` 0.9.3 | The directory in `OCCT_ROOT`, if expected files are missing | Variable removed, writes blocked, used for comparison only |
| `scratch` 1.0.9 | `OUT_DIR`, which Cargo gives to it | Inside the approved directory |
| `anyhow`, `thiserror`, `proc-macro2`, `rustix`, `aws-lc-sys` | Their own test files in `OUT_DIR` | Inside the approved directory |
| `tauri-build` 2.8.1 (library) | Old copies of side programs and `Frameworks` beside the target directory | Inside the approved directory; not used by the prototype |
| `cmake` 0.1.58 (library) | Its build directory, if the source path changed | Inside the approved directory |
| OCCT 8.0.2 (CMake) | `FlexLexer.h` in the source, generated headers, old target files in the installation directory | New source and installation directory for each build |
| `npm ci` | `node_modules` | Approved by name; package scripts are off |
| Scripts of this repository | Nothing, except through the guard | `test_only_the_guard_deletes` |

`audit` reads the build scripts of all Rust dependencies. A script with a delete or rename call must be in
`reviewed-build-scripts.json` with its checksum, so a new version is reviewed again. The audit does not read the helper
libraries that a script calls. The two libraries in the table were read by hand.

## Tests

| Question | Test |
|---|---|
| Is a root that is too wide, foreign or inside an OCCT installation refused? | `test_wide_directories`, `test_link_to_home`, `test_foreign_directory`, `test_inside_occt` |
| Does deletion refuse links, `..`, other letter case and protected directories? | `test_refused_paths`, `test_link_below_a_deleted_directory`, `test_letter_case`, `test_occt_inside_the_build_directory` |
| Does the test operation really delete without the guard? | `test_control_without_guard` |
| Does an installation survive the variable, a direct path and a Cargo build script? | `test_variable_is_removed`, `test_direct_path`, `test_cargo_build_script` |
| Does an installation survive the real `cadrum` build? | `test_real_cadrum_build` |
| Are the directories logged? | `test_directories_are_logged` |
| Are licence texts collected, and missing ones reported? | `test_first_comments`, `test_file` |

In `test_real_cadrum_build` the blocked write stops `cadrum` while it unpacks files, before its delete call. The delete call
itself is covered by `test_direct_path` and `test_cargo_build_script`.

The last run on macOS passed all 24 tests. On Linux 19 passed and 5 were skipped, because they need macOS, a file system
that ignores letter case, or the `cadrum` download.
