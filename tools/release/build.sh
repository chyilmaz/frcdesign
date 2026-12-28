#!/bin/bash
# Builds the programs of the application for this computer. Then: tools/release/macos.py build
# OCCT_SHARED: OCCT 8.0.2 installation with shared libraries; it is only read.
set -euo pipefail
cd "$(dirname "$0")/../.."
: "${OCCT_SHARED:?set OCCT_SHARED}"
export OCCT_SHARED
guard=(python3 tools/build/guard.py run)
# Downloads only; these commands run no build script
cargo fetch --locked
cargo fetch --locked --manifest-path app/src-tauri/Cargo.toml
[ -d app/ui/node_modules ] || "${guard[@]}" app --network --write app/ui/node_modules -- \
  npm --prefix app/ui --cache "$PWD/.build/app/npm" ci --ignore-scripts --no-audit --no-fund
"${guard[@]}" app --write app/ui/node_modules -- npm --prefix app/ui run check
"${guard[@]}" app --write app/ui/node_modules -- npm --prefix app/ui run build
"${guard[@]}" core -- cargo build --release --locked --offline -p frc-geometry-worker
"${guard[@]}" app --write app/src-tauri/gen -- cargo build --release --locked --offline --manifest-path app/src-tauri/Cargo.toml
