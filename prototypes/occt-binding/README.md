# Prototype: binding to OCCT

Compares two ways to use OCCT 8.0.2 from Rust. This is test code; it is not part of the application.

| Directory | Content |
|---|---|
| `common` | Checks, geometry process and its watcher, for any binding (`Kernel` trait) |
| `cadrum` | Implementation with the `cadrum` crate |
| `bridge` | Implementation with an own C++ bridge (`cxx`) |
| `results` | Results of the last run for each system |

## Run

Requirements: Rust 1.101, a C++17 compiler, and OCCT 8.0.2 as shared libraries for the bridge. OCCT is built from the tag
`V8_0_2` (archive SHA-256 `4b3ecaa559cd4f772a8a763668ca692bf79a36b05c41e8871139eb8d4625de9c`):

```sh
cmake -G Ninja -S <source> -B <build> \
  -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=<directory> \
  -DBUILD_LIBRARY_TYPE=Shared -DINSTALL_DIR_LAYOUT=Unix \
  -DBUILD_MODULE_FoundationClasses=OFF -DBUILD_MODULE_ModelingData=OFF -DBUILD_MODULE_ModelingAlgorithms=OFF \
  -DBUILD_MODULE_ApplicationFramework=OFF -DBUILD_MODULE_DataExchange=OFF -DBUILD_MODULE_Visualization=OFF \
  -DBUILD_MODULE_Draw=OFF -DBUILD_MODULE_DETools=OFF \
  -DBUILD_ADDITIONAL_TOOLKITS="TKDESTEP;TKFillet;TKBO;TKMesh;TKPrim;TKShHealing;TKOffset" \
  -DUSE_FREETYPE=OFF -DUSE_TK=OFF -DUSE_TCL=OFF -DUSE_OPENGL=OFF -DUSE_GLES2=OFF -DUSE_XLIB=OFF \
  -DBUILD_DOC_Overview=OFF -DBUILD_SAMPLES_QT=OFF -DBUILD_GTEST=OFF
ninja -C <build> install
```

```sh
OCCT_SHARED=<directory> ./run.sh
```

Warning: do not set `OCCT_ROOT` for a build of `cadrum`. Its build script can replace the directory that it names.

`run.sh` ends with an error as long as one binding does not pass all checks. For `cadrum` 0.9.3 this is expected; the
reasons are in [phase-1.md](../../docs/validation/phase-1.md).

One program alone:

```sh
target/release/with-bridge check ../../tests/fixtures/geometry out    # all checks
target/release/with-bridge read <assembly.json> <file.step>           # compare a STEP file with a fixture
```
