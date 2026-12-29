#!/bin/sh
# Builds what changes Discord itself, from the pinned Equicord-2 commit's own patches and looks/src:
# target/libjisr-looks.so, or target/windows/native/jisr-looks.dll on Windows, from Git Bash.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"; work="$here/../target/equicord2-source"
if [ ! -d "$work/crates" ]; then
   if [ -n "${EQUICORD2:-}" ]; then cp -r "$EQUICORD2" "$work"; else
      git init -q "$work"; git -C "$work" config core.longpaths true
      git -C "$work" fetch -q --depth 1 https://github.com/Equicord/Equicord-2.git "$(tr -d '\r' < "$here/EQUICORD2_COMMIT")"
      git -C "$work" checkout -q FETCH_HEAD
   fi
fi
case "$(uname -s)" in MINGW* | MSYS*) export RUSTFLAGS="-C target-feature=+crt-static --remap-path-prefix=$(cygpath -w "$HOME")=~"; made=looks.dll; to="$here/../target/windows/native/jisr-looks.dll" ;; *) made=liblooks.so; to="$here/../target/libjisr-looks.so" ;; esac
out="${LOOKS_TARGET:-$here/../target/looks}"
(cd "$here" && cargo build --release --target-dir "$out")
mkdir -p "$(dirname "$to")"; cp "$out/release/$made" "$to"
