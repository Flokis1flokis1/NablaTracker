#!/bin/sh
# Installs Nabla Tracker for the current user (no root needed). "install.sh --uninstall" removes it.
set -e
here=$(cd "$(dirname "$0")" && pwd)
prefix=${PREFIX:-$HOME/.local}
bin=$prefix/bin/nabla-tracker
entry=$prefix/share/applications/nabla-tracker.desktop
icon=$prefix/share/icons/hicolor/256x256/apps/nabla-tracker.png

if [ "$1" = "--uninstall" ]; then
    rm -f "$bin" "$entry" "$icon"
    echo "Removed. Your history is still in ${XDG_DATA_HOME:-$HOME/.local/share}/nabla-tracker"
    exit 0
fi

mkdir -p "$(dirname "$bin")" "$(dirname "$entry")" "$(dirname "$icon")"
cp "$here/nabla-tracker" "$bin.new"
chmod 755 "$bin.new"
mv -f "$bin.new" "$bin"
cp "$here/nabla-tracker.png" "$icon"
# The menu may not have ~/.local/bin in its PATH, so the entry uses the full path.
sed "s|^Exec=.*|Exec=\"$bin\"|" "$here/nabla-tracker.desktop" > "$entry"
echo "Installed: $bin"
echo "Open Nabla Tracker from the applications menu, or run that file."
