#!/bin/sh
# Copies the working tree to the build computer. Build directories on that computer stay.
set -eu
cd "$(dirname "$0")/../.."
exec rsync -a --exclude .git --exclude .build --exclude target --exclude node_modules --exclude dist --exclude gen \
    --exclude Cargo.lock "$@" ./ mac:Homelab/tmp/frcdesign/
