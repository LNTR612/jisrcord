#!/bin/sh
# Builds the libraries plugins run inside Phoenix into target/native/.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"; out="$here/../target/native"; mkdir -p "$out"
light=../featherlight; [ -d "$here/$light" ] || light=../../featherlight
# FeatherLight is a plugin of its own, in the folder next to this project
for one in mono-voices/native:mono_voices $light/library:featherlight voice-replay/native:voice_replay; do
   dir="${one%:*}"; name="${one#*:}"
   # FeatherLight's folder can be missing
   [ -d "$here/$dir" ] || { echo "skipped $name: no source here"; continue; }
   (cd "$here/$dir" && CARGO_BUILD_TARGET=x86_64-unknown-linux-gnu cargo build --release --lib --target-dir "$here/../target/natives/$name")
   cp "$here/../target/natives/$name/x86_64-unknown-linux-gnu/release/lib$name.so" "$out/"
done
