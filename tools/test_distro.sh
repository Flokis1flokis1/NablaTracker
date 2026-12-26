#!/bin/sh
# Runs inside a clean container of each distribution: installs only the documented packages (plus a virtual
# display), installs the tracker, opens it and saves a picture of every screen.
set -e
has() { command -v "$1" >/dev/null; }
# First only a display and a graphics driver: the AppImage must open with just that.
if has apt-get; then
    export DEBIAN_FRONTEND=noninteractive
    apt-get update -q >/dev/null
    apt-get install -yq --no-install-recommends xvfb xauth libgl1 libegl1 libgl1-mesa-dri >/dev/null
elif has dnf; then
    dnf install -yq xorg-x11-server-Xvfb mesa-libGL mesa-libEGL mesa-dri-drivers >/dev/null
elif has pacman; then
    pacman -Syu --noconfirm --quiet xorg-server-xvfb mesa libglvnd libx11 >/dev/null
elif has zypper; then
    zypper -q -n install xorg-x11-server-Xvfb Mesa-dri Mesa-libGL1 Mesa-libEGL1 libX11-6 tar gzip >/dev/null
elif has apk; then
    apk add -q xvfb mesa-gl mesa-egl mesa-dri-gallium libx11
fi
Xvfb :9 -screen 0 1200x1400x24 >/dev/null 2>&1 &
sleep 2
export DISPLAY=:9 LIBGL_ALWAYS_SOFTWARE=1 DEMO="$PWD/demo"
musl=; [ -e /etc/alpine-release ] && musl=-musl
if [ -z "$musl" ]; then
    cp NablaTracker-x86_64.AppImage /tmp/ && chmod +x /tmp/NablaTracker-x86_64.AppImage
    APPIMAGE_EXTRACT_AND_RUN=1 tools/test_opens.sh /tmp/NablaTracker-x86_64.AppImage
fi

# Then the documented packages and the installed program.
if has apt-get; then
    apt-get install -yq --no-install-recommends ./nabla-tracker_*_amd64.deb >/dev/null
    tools/test_opens.sh nabla-tracker
    test -s /usr/share/applications/nabla-tracker.desktop
    apt-get remove -yq nabla-tracker >/dev/null
    if [ -e /usr/bin/nabla-tracker ]; then echo "FAILED: the .deb was not removed"; exit 1; fi
    echo "OK: the .deb installs, runs and is removed"
elif has dnf; then
    dnf install -yq libX11-xcb libXcursor libXi libxkbcommon libxkbcommon-x11 fontconfig dejavu-sans-fonts >/dev/null
elif has pacman; then
    pacman -S --noconfirm --quiet libxcursor libxi libxkbcommon libxkbcommon-x11 fontconfig ttf-dejavu >/dev/null
elif has zypper; then
    zypper -q -n install libX11-xcb1 libXcursor1 libXi6 libxkbcommon0 libxkbcommon-x11-0 fontconfig dejavu-fonts >/dev/null
elif has apk; then
    apk add -q bash libxcb libxcursor libxi libxkbcommon libxkbcommon-x11 libgcc fontconfig font-dejavu
fi
tar xzf "nabla-tracker-linux-x86_64$musl.tar.gz"
"nabla-tracker-linux-x86_64$musl/install.sh"
tools/test_opens.sh "$HOME/.local/bin/nabla-tracker"
if [ -z "$musl" ]; then
    export NABLA_DATA=/tmp/user
    mkdir -p "$NABLA_DATA" screens
    echo "{\"game_dir\": \"$DEMO\"}" > "$NABLA_DATA/config.json"
    chmod 755 nabla-shots
    NABLA_SHOTS="$PWD/screens" timeout 100 ./nabla-shots
    n=$(ls screens | wc -l); echo "$n screens"; test "$n" -ge 17
fi
"nabla-tracker-linux-x86_64$musl/install.sh" --uninstall
