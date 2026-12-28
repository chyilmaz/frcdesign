#!/bin/bash
# Builds both programs, runs all checks and lets each program read the STEP files of the other one.
# OCCT_SHARED: OCCT 8.0.2 installation with shared libraries, used only by the own bridge.
# Do not set OCCT_ROOT: the build script of cadrum replaces the directory that it names.
set -uo pipefail
cd "$(dirname "$0")"
: "${OCCT_SHARED:?set OCCT_SHARED}"
fixtures=../../tests/fixtures/geometry
out=${1:-out}
mkdir -p "$out"
unset OCCT_ROOT
cargo build --release --locked || exit 1
status=0
for name in cadrum bridge; do
  echo "== $name"
  target/release/with-$name check $fixtures "$out" || status=1
done
for pair in cadrum:bridge bridge:cadrum; do
  reader=${pair%:*} writer=${pair#*:}
  echo "== $reader reads $writer"
  for file in assembly robot; do
    target/release/with-$reader read $fixtures/$file.json "$out/$file-$writer.step" || status=1
  done
done
exit $status
