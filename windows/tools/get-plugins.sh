#!/bin/sh
# Builds the plugins that are made from other projects' source into dist/.
set -eu
cd "$(dirname "$0")/.."
get() { [ -d "../$1" ] || git clone --depth 1 "https://github.com/Equicord/$1" "../$1"; }
get Equicord
node tools/port.mjs --equicord ../Equicord --out dist/equicord
get Equicord-2
node tools/port2.mjs --equicord2 ../Equicord-2
