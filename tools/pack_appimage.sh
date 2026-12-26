#!/bin/bash
# usage: pack_appimage.sh <executable> [folder with libraries]   -> NablaTracker-x86_64.AppImage
# Needs curl and appimagetool's own requirements (file). Libraries come from this system if no folder is given.
set -e
exe=$(realpath "$1"); libs=${2:+$(realpath "$2")}; out=$PWD
cd "$(dirname "$0")/.."
w=$(mktemp -d); trap 'rm -rf "$w"' EXIT; d=$w/AppDir
install -Dm755 "$exe" "$d/usr/bin/nabla-tracker"
install -m755 packaging/linux/AppRun "$d/AppRun"
install -m644 packaging/linux/nabla-tracker.desktop assets/icon.png "$d/"
mv "$d/icon.png" "$d/nabla-tracker.png"; ln -s nabla-tracker.png "$d/.DirIcon"
install -Dm644 LICENSE THIRD_PARTY.txt -t "$d/usr/share/doc/nabla-tracker/"
install -m644 assets/fonts/*-OFL.txt "$d/usr/share/doc/nabla-tracker/"
# One folder for each library, so that AppRun can pick just the missing ones.
for so in libX11-xcb.so.1 libXcursor.so.1 libXi.so.6 libXrender.so.1 libXfixes.so.3 libXext.so.6 libxkbcommon.so.0 libxkbcommon-x11.so.0 libxcb-xkb.so.1 libwayland-egl.so.1; do
    from=${libs:+$libs/$so}
    [ -n "$from" ] || from=$(PATH="$PATH:/sbin:/usr/sbin" ldconfig -p | awk -v s="$so" '$1 == s && /x86-64/ {print $NF; exit}')
    install -Dm644 "$from" "$d/usr/lib/$so/$so"
done
[ -z "$libs" ] || cp "$libs/copyright-libs.txt" "$d/usr/share/doc/nabla-tracker/"
fetch() { curl -fsSL --retry 3 -o "$w/$2" "https://github.com/AppImage/$1"; echo "$3  $w/$2" | sha256sum -c --quiet; }
fetch appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage tool ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
fetch type2-runtime/releases/download/20251108/runtime-x86_64 runtime 2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
chmod +x "$w/tool"
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$w/tool" --no-appstream --runtime-file "$w/runtime" "$d" "$out/NablaTracker-x86_64.AppImage"
