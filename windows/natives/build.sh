#!/bin/sh
# Builds the libraries plugins run inside Phoenix: into target/native/ on Linux, target/windows/native/ on Windows.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
case "$(uname -s)" in
   MINGW* | MSYS*) out="$here/../target/windows/native"; for_system="$(rustc -vV | sed -n 's/^host: //p')"; pre=""; end=dll; list="mono-voices/native:mono_voices voice-replay/native:voice_replay" ;;
   *) out="$here/../target/native"; for_system=x86_64-unknown-linux-gnu; pre=lib; end=so; list="mono-voices/native:mono_voices voice-replay/native:voice_replay" ;;
esac
rm -rf "$out"; mkdir -p "$out"
work="${CARGO_TARGET_DIR:-$here/../target}/natives"; unset CARGO_TARGET_DIR
# FeatherLight is a plugin of its own, in the folder next to this project
for one in $list ../../featherlight/library:featherlight; do
   dir="${one%:*}"; name="${one#*:}"
   [ -d "$here/$dir" ] || { echo "skipped $name: no source here"; continue; }
   (cd "$here/$dir" && CARGO_BUILD_TARGET="$for_system" cargo build --release --lib --target-dir "$work/$name")
   cp "$work/$name/$for_system/release/$pre$name.$end" "$out/"
done
