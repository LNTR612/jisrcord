#!/bin/sh
# Builds target/libjisr-pages.so (target/jisr-pages.dll on Windows, from Git Bash) from the pinned
# Sunbird commit and jisr.patch. JISR_PAGES_WORK is for a shorter path than target/pages-source.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"; work="${JISR_PAGES_WORK:-$here/../target/pages-source}"
case "$(uname -s)" in MINGW*|MSYS*) windows=1;; *) windows=;; esac
fetch() { # folder, repository, commit
   git init -q "$1"; git -C "$1" config core.longpaths true; git -C "$1" config core.autocrlf false
   git -C "$1" fetch -q --depth 1 "$2" "$3"; git -C "$1" checkout -q FETCH_HEAD
}
if [ ! -d "$work/.git" ]; then
   fetch "$work" https://github.com/sunbird-tools/sunbird.git "$(cat "$here/SUNBIRD_COMMIT")"
   git -C "$work" apply --whitespace=nowarn "$here/jisr.patch"
fi
export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16 CARGO_PROFILE_RELEASE_OPT_LEVEL=2
if [ -z "$windows" ]; then
   (cd "$work" && cargo build --release -p phoenix-loader)
   strip -o "$here/../target/libjisr-pages.so" "$work/target/release/libphoenix.so"
   exit
fi
# sunhook-sys reaches its C code through a symbolic link, which Git on Windows leaves as a text file
hook="$work-sunhook" # not inside $work, whose Cargo workspace would claim it
if [ ! -d "$hook/.git" ]; then
   fetch "$hook" https://github.com/sunbird-tools/sunhook.git "$(sed -n 's/^source = "git+https:\/\/github.com\/sunbird-tools\/sunhook#\(.*\)"$/\1/p' "$work/Cargo.lock" | head -1)"
   link="$hook/rust/sunhook-sys/shadowhook"; to="$hook/rust/sunhook-sys/$(git -C "$hook" show HEAD:rust/sunhook-sys/shadowhook)"
   rm -rf "$link"; MSYS_NO_PATHCONV=1 cmd /c mklink /J "$(cygpath -w "$link")" "$(cygpath -w "$to")" >/dev/null
fi
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$work/target}" RUSTFLAGS="-C target-feature=+crt-static --remap-path-prefix=$(cygpath -w "$HOME")=~"
# QuickJS's checks carry the folder they were built in, with the name of whoever built them
export CFLAGS="${CFLAGS:-} -DNDEBUG"
(cd "$work" && cargo build --release -p phoenix-loader --config "patch.'https://github.com/sunbird-tools/sunhook'.sunhook-sys.path='$(cygpath -m "$hook")/rust/sunhook-sys'")
mkdir -p "$here/../target"; cp "$CARGO_TARGET_DIR/release/phoenix.dll" "$here/../target/jisr-pages.dll"
