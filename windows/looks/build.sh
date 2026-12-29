#!/bin/sh
# Builds target/libjisr-looks.so from the pinned Equicord-2 commit's own patches and looks/src.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"; work="$here/../target/equicord2-source"
if [ ! -d "$work/crates" ]; then
   if [ -n "${EQUICORD2:-}" ]; then cp -r "$EQUICORD2" "$work"; else
      git init -q "$work"
      git -C "$work" fetch -q --depth 1 https://github.com/Equicord/Equicord-2.git "$(cat "$here/EQUICORD2_COMMIT")"
      git -C "$work" checkout -q FETCH_HEAD
   fi
fi
(cd "$here" && cargo build --release --target-dir "$here/../target/looks")
cp "$here/../target/looks/release/liblooks.so" "$here/../target/libjisr-looks.so"
