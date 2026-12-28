#!/bin/bash
# Builds the geometry process, the page and the application. Then: measure.py, or start the application with `run.sh start`.
# OCCT_SHARED: OCCT 8.0.2 installation with shared libraries; it is only read.
set -euo pipefail
cd "$(dirname "$0")"
: "${OCCT_SHARED:?set OCCT_SHARED}"
export OCCT_SHARED
unset FRCDESIGN_BUILD_ROOT # tauri.conf.json and vite.config.mjs have the default directory
root=$(cd ../.. && pwd)/.build
guard=(python3 ../../tools/build/guard.py run)
if [ "${1:-}" = start ]; then
  FRC_GEOMETRY=$root/occt-binding/target/release/with-bridge FRC_FIXTURES=../../tests/fixtures/geometry \
    exec "$root/desktop/target/release/desktop"
fi
# Downloads only; these commands run no build script
(cd ../occt-binding && cargo fetch --locked)
cargo fetch --locked
"${guard[@]}" occt-binding -- cargo build --release --locked --offline --manifest-path ../occt-binding/Cargo.toml -p with-bridge
"${guard[@]}" desktop --network --write ui/node_modules -- npm --prefix ui --cache "$root/desktop/npm" ci --ignore-scripts --no-audit --no-fund
"${guard[@]}" desktop --write ui/node_modules -- npm --prefix ui run check
"${guard[@]}" desktop --write ui/node_modules -- npm --prefix ui run build
"${guard[@]}" desktop --write gen -- cargo build --release --locked --offline
