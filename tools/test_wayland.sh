#!/bin/bash
# Checks that the program opens on a Wayland session without X11. usage: test_wayland.sh <nabla-tracker>
app=$(realpath "$1"); here=$(cd "$(dirname "$0")" && pwd); work=$(mktemp -d)
export XDG_RUNTIME_DIR="$work" NABLA_DATA="$work/user" LIBGL_ALWAYS_SOFTWARE=1
unset DISPLAY
python3 "$here/demo_game.py" "$work/sdvx"; mkdir "$NABLA_DATA"
echo "{\"game_dir\": \"$work/sdvx\"}" > "$NABLA_DATA/config.json"
weston --backend=headless-backend.so --socket=nabla --idle-time=0 >"$work/weston.log" 2>&1 & weston=$!
sleep 3
WAYLAND_DISPLAY=nabla WAYLAND_DEBUG=1 "$app" 2>"$work/app.log" & app=$!
sleep 8
ok=0
kill -0 $app && grep -q 'set_app_id("nabla-tracker")' "$work/app.log" && [ "$(grep -c 'wl_surface.*commit' "$work/app.log")" -ge 2 ] && [ -s "$NABLA_DATA/history-DEMO.jsonl" ] && ok=1
[ $ok = 1 ] && echo "OK: it draws on Wayland" || { echo FAILED; tail -20 "$work/app.log" "$work/weston.log"; }
kill $app $weston 2>/dev/null
[ $ok = 1 ]
