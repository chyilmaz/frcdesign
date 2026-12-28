#!/bin/sh
# All tests of the application. Run it through the guard, see tools/build/README.md. The tests of the model providers open
# a server on this computer, so the guard needs --network for this step; build first without it.
set -e
cargo build -p frc-geometry-worker
FRC_GEOMETRY=${CARGO_TARGET_DIR:-target}/debug/frc-geometry
export FRC_GEOMETRY
exec cargo test --workspace "$@"
