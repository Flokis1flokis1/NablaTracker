#!/bin/sh
# Runs inside ubuntu:20.04: copies to the given folder the libraries that go in the AppImage. Being from an
# old system, they also work on newer ones.
set -e
apt-get update -q >/dev/null
DEBIAN_FRONTEND=noninteractive apt-get install -yq --no-install-recommends libx11-xcb1 libxcursor1 libxi6 libxext6 libxkbcommon-x11-0 libwayland-egl1 >/dev/null
mkdir -p "$1"
for so in libX11-xcb.so.1 libXcursor.so.1 libXi.so.6 libXrender.so.1 libXfixes.so.3 libXext.so.6 libxkbcommon.so.0 libxkbcommon-x11.so.0 libxcb-xkb.so.1 libwayland-egl.so.1; do
    cp -L "/usr/lib/x86_64-linux-gnu/$so" "$1/"
done
for p in libx11-xcb1 libxcursor1 libxi6 libxrender1 libxfixes3 libxext6 libxkbcommon0 libxkbcommon-x11-0 libxcb-xkb1 libwayland-egl1; do
    echo "===== $p"; cat "/usr/share/doc/$p/copyright"
done > "$1/copyright-libs.txt"
