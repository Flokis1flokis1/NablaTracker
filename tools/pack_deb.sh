#!/bin/bash
# usage: pack_deb.sh <executable>   -> nabla-tracker_<version>_amd64.deb   (needs dpkg-deb)
set -e
exe=$(realpath "$1"); out=$PWD
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
d=$(mktemp -d); trap 'rm -rf "$d"' EXIT; chmod 755 "$d"
install -Dm755 "$exe" "$d/usr/bin/nabla-tracker"
install -Dm644 packaging/linux/nabla-tracker.desktop "$d/usr/share/applications/nabla-tracker.desktop"
install -Dm644 assets/icon.png "$d/usr/share/icons/hicolor/256x256/apps/nabla-tracker.png"
install -Dm644 README.md "$d/usr/share/doc/nabla-tracker/README.md"
cat LICENSE THIRD_PARTY.txt assets/fonts/*-OFL.txt > "$d/usr/share/doc/nabla-tracker/copyright"
chmod 644 "$d/usr/share/doc/nabla-tracker/copyright"
mkdir "$d/DEBIAN"
cat > "$d/DEBIAN/control" <<EOF
Package: nabla-tracker
Version: $version
Architecture: amd64
Maintainer: Flokis1flokis1 <212293142+Flokis1flokis1@users.noreply.github.com>
Installed-Size: $(du -sk "$d/usr" | cut -f1)
Section: games
Priority: optional
Homepage: $(sed -n 's/^repository = "\(.*\)"/\1/p' Cargo.toml)
Depends: libc6 (>= 2.17), libgcc-s1, libgl1, libegl1, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxkbcommon0, libxkbcommon-x11-0, libwayland-egl1, fontconfig, xdg-utils
Recommends: libgl1-mesa-dri, xdg-desktop-portal | zenity, fonts-noto-cjk
Description: Song database and score tracker for SOUND VOLTEX NABLA
 Shows songs, scores and how you are improving by day, week and month, using
 your own copy of the game, and updates by itself when the game closes.
EOF
dpkg-deb --root-owner-group -Zxz --build "$d" "$out/nabla-tracker_${version}_amd64.deb"
