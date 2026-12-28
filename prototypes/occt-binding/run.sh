#!/bin/bash
# Builds the bridge and runs all checks. OCCT_SHARED: OCCT 8.0.2 installation with shared libraries; it is only read.
# WITH_CADRUM=1 also builds and compares `cadrum`. This needs the network, because its build script loads its own OCCT.
set -uo pipefail
cd "$(dirname "$0")"
: "${OCCT_SHARED:?set OCCT_SHARED}"
export OCCT_SHARED
fixtures=../../tests/fixtures/geometry
root=${FRCDESIGN_BUILD_ROOT:-../../.build}
bin=$root/occt-binding/target/release
out=${1:-out}
mkdir -p "$out"
names=(bridge) packages=(-p with-bridge) options=() offline=(--offline)
if [ -n "${WITH_CADRUM:-}" ]; then names+=(cadrum) packages+=(-p with-cadrum) options=(--network) offline=(); fi
cargo fetch --locked || exit 1 # downloads only; runs no build script
python3 ../../tools/build/guard.py run occt-binding ${options[@]+"${options[@]}"} -- \
  cargo build --release --locked ${offline[@]+"${offline[@]}"} "${packages[@]}" || exit 1
status=0
for name in "${names[@]}"; do
  echo "== $name"
  "$bin/with-$name" check $fixtures "$out" || status=1
done
for reader in "${names[@]}"; do
  for writer in "${names[@]}"; do
    [ "$reader" = "$writer" ] && continue
    echo "== $reader reads $writer"
    for file in assembly robot; do
      "$bin/with-$reader" read "$fixtures/$file.json" "$out/$file-$writer.step" || status=1
    done
  done
done
exit $status
