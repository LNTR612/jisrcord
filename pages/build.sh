#!/bin/sh
# Builds target/libjisr-pages.so from the pinned Sunbird commit and jisr.patch.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"; work="$here/../target/pages-source"
if [ ! -d "$work/.git" ]; then
   git init -q "$work"
   git -C "$work" fetch -q --depth 1 https://github.com/sunbird-tools/sunbird.git "$(cat "$here/SUNBIRD_COMMIT")"
   git -C "$work" checkout -q FETCH_HEAD
   git -C "$work" apply "$here/jisr.patch"
fi
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 CARGO_PROFILE_RELEASE_OPT_LEVEL=2
(cd "$work" && cargo build --release -p phoenix-loader)
strip -o "$here/../target/libjisr-pages.so" "$work/target/release/libphoenix.so"
