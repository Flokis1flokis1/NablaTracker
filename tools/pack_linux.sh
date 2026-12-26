#!/bin/bash
# usage: pack_linux.sh <executable> <package name>   -> <package name>.tar.gz
set -e
cd "$(dirname "$0")/.."
mkdir -p "$2"
cp "$1" "$2/nabla-tracker"
cp packaging/linux/install.sh packaging/linux/nabla-tracker.desktop README.md "$2/"
cp assets/icon.png "$2/nabla-tracker.png"
cp LICENSE THIRD_PARTY.txt assets/fonts/*-OFL.txt "$2/"
chmod 755 "$2/nabla-tracker" "$2/install.sh"
tar --owner=0 --group=0 -czf "$2.tar.gz" "$2"
