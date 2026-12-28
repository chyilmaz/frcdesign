# Prototype: binding to OCCT

Compares two ways to use OCCT 8.0.2 from Rust. This is test code; it is not part of the application.

| Directory | Content |
|---|---|
| `common` | Checks, geometry process and its watcher, for any binding (`Kernel` trait) |
| `cadrum` | Implementation with the `cadrum` crate |
| `bridge` | Implementation with an own C++ bridge (`cxx`) |
| `results` | Results of the last run for each system |

## Run

Requirements: Rust 1.101, a C++17 compiler, and OCCT 8.0.2 as shared libraries for the bridge.
[`tools/build/occt.py`](../../tools/build/README.md) builds them from the archive of the tag `V8_0_2`.

```sh
OCCT_SHARED=<directory> ./run.sh                  # own bridge
WITH_CADRUM=1 OCCT_SHARED=<directory> ./run.sh    # both, with comparison
```

The build runs through the build guard, because the build script of `cadrum` can delete the directory in `OCCT_ROOT`. Do not
build `cadrum` without the guard.

With `WITH_CADRUM=1` the script ends with an error, because `cadrum` 0.9.3 does not pass all checks. The reasons are in
[phase-1.md](../../docs/validation/phase-1.md).

One program alone:

```sh
../../.build/occt-binding/target/release/with-bridge check ../../tests/fixtures/geometry out    # all checks
../../.build/occt-binding/target/release/with-bridge read <assembly.json> <file.step>           # compare a STEP file with a fixture
```

Plates from the document to checked geometry, only with the own bridge (`common/src/protocol.rs`, `common/src/rebuild.rs`):

```sh
run="python3 ../../tools/build/guard.py run occt-binding --"
$run cargo test --release --locked --offline -p with-bridge
$run cargo build --release --locked --offline -p with-bridge --example measure_plate
bin=../../.build/occt-binding/target/release
$bin/examples/measure_plate $bin/with-bridge ../../tests/fixtures/geometry
```
