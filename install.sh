#!/bin/sh
# Installs Jisr for this user. No root, and Discord's own files stay as they are.
#   ./install.sh                                  from a built checkout or an unpacked release
#   curl -fsSL .../install.sh | sh                 from the latest release on GitHub
#   ./install.sh --uninstall                      removes the program, keeps your plugins and settings
set -eu
data="${XDG_DATA_HOME:-${HOME:?}/.local/share}"; home="$data/jisr"; apps="$data/applications"; bin="${HOME:?}/.local/bin"
if [ "${1:-}" = --uninstall ]; then
   rm -f "${home:?}/bin/jisr" "${home:?}/bin/libjisr.so" "${home:?}/bin/libjisr-pages.so" "${home:?}/bin/libjisr-looks.so" "${home:?}/icon.png" "${apps:?}/jisr.desktop"
   if [ -L "$bin/jisr" ]; then rm "${bin:?}/jisr"; fi
   echo "Jisr is removed. Your plugins and settings are still in ~/.config/jisr and $home."
   exit
fi
[ "$(uname -sm)" = "Linux x86_64" ] || { echo "Jisr needs 64-bit x86 Linux." >&2; exit 1; }
# What the release is made of, by its own list
files() { sed -n 's/^ *"\([A-Za-z0-9_.-]*\)": *"[0-9a-f]\{64\}".*/\1/p' "$from/release.json"; }
here="$(cd "$(dirname "$0")" 2>/dev/null && pwd || echo /nonexistent)"
if [ -f "$here/release.json" ]; then from="$here"
elif [ -f "$here/dist/release/release.json" ]; then from="$here/dist/release"
else
   JISR_REPO=LNTR612/jisrcord
   from="$(mktemp -d)"
   curl -fsSL -o "$from/release.json" "https://github.com/$JISR_REPO/releases/latest/download/release.json"
   for f in $(files); do curl -fsSL -o "$from/$f" "https://github.com/$JISR_REPO/releases/latest/download/$f"; done
fi
for f in $(files); do
   want="$(sed -n "s/.*\"$f\": *\"\([0-9a-f]*\)\".*/\1/p" "$from/release.json")"
   [ "$want" = "$(sha256sum "$from/$f" | cut -d' ' -f1)" ] || { echo "$f does not match its checksum." >&2; exit 1; }
done
mkdir -p "$home/bin" "$home/native" "$apps" "$bin"
for f in $(files | grep '^lib' | grep -v '^libjisr'); do install -m755 "$from/$f" "$home/native/$f.new"; mv "$home/native/$f.new" "$home/native/$f"; done
for f in jisr libjisr.so libjisr-pages.so libjisr-looks.so; do install -m755 "$from/$f" "$home/bin/$f.new"; mv "$home/bin/$f.new" "$home/bin/$f"; done
install -m644 "$from/release.json" "$home/bin/release.json"
"$home/bin/jisr" unpack "$from/plugins.json"
if [ ! -e "$bin/jisr" ] || [ -L "$bin/jisr" ]; then ln -sfn "$home/bin/jisr" "$bin/jisr"; fi
cat > "$apps/jisr.desktop" <<X
[Desktop Entry]
Type=Application
Name=Jisr
Comment=Discord Phoenix with plugins
Exec="$home/bin/jisr" %U
Icon=$home/icon.png
StartupWMClass=com.discord.libdiscord
Categories=Network;InstantMessaging;
Actions=plugins;

[Desktop Action plugins]
Name=Turn all plugins off or back on
Name[ar]=طفّ كل البلوقنات أو رجّعها
Exec="$home/bin/jisr" plugins
X
echo "Jisr is installed. Quit Discord from its tray icon, then start Jisr from your app menu."
