#!/bin/sh
# Builds everything for Windows into target/windows. Run it from Git Bash, with Rust and GCC installed.
# pages/build.sh comes first: it is slow, and rarely changes.
set -eu
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
# Programs carry the paths they were built from, and those have the name of whoever built them
export RUSTFLAGS="-C target-feature=+crt-static --remap-path-prefix=$(cygpath -w "$HOME")=~"
# So do the checks inside QuickJS's C code
export CFLAGS="${CFLAGS:-} -DNDEBUG"
mkdir -p target/windows
gcc -std=gnu11 -O2 -Wall -Wextra -shared -static -s -o target/jisr.dll native/windows.c native/language.c native/stereo/engine.c -lcrypt32 -lwinhttp
cargo build --release
cp "$CARGO_TARGET_DIR/release/jisr.exe" target/jisr.dll target/jisr-pages.dll target/windows/
(cd installer && cargo build --release)
cp "$CARGO_TARGET_DIR/release/jisr-installer.exe" target/windows/
natives/build.sh
looks/build.sh
