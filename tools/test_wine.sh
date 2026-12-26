#!/bin/bash
# Checks the whole cycle on Linux with a stand-in for the game running in Wine: the tracker must notice it,
# wait for it to close, import the new play and note the session.
# usage: test_wine.sh <nabla-tracker>   (needs wine, x86_64-w64-mingw32-gcc, python3 and a display)
set -e
app=$(realpath "$1"); here=$(cd "$(dirname "$0")" && pwd); work=$(mktemp -d)
python3 "$here/demo_game.py" "$work/My Games/sdvx"
echo '#include <windows.h>
int main(int n, char **a) { Sleep(n > 1 ? 65000 : 8000); return 0; }' > "$work/game.c"
x86_64-w64-mingw32-gcc "$work/game.c" -o "$work/My Games/sdvx/spice64.exe"
mkdir "$work/other" && cp "$work/My Games/sdvx/spice64.exe" "$work/other/"
export NABLA_DATA="$work/user"; mkdir "$NABLA_DATA"
echo "{\"game_dir\": \"$work/My Games/sdvx\"}" > "$NABLA_DATA/config.json"
"$app" & tracker=$!
trap 'kill $tracker 2>/dev/null' EXIT
sleep 4
count() { grep -c '"mid"' "$NABLA_DATA/history-DEMO.jsonl"; }
before=$(count)
python3 "$here/demo_game.py" "$work/My Games/sdvx" play

(cd "$work/other" && wine spice64.exe)          # another game: must be ignored
sleep 10
test "$(count)" -eq "$before" || { echo "FAILED: took another game for this one"; exit 1; }

(cd / && wine "$work/My Games/sdvx/spice64.exe" long) & game=$!    # sessions under a minute are not noted
sleep 7
ps -eo pid,comm,args | grep -i spice64 | grep -v grep || true
wait $game
for _ in $(seq 25); do
    after=$(count)
    [ -s "$NABLA_DATA/sessions.jsonl" ] && [ "$after" -eq $((before + 1)) ] && { echo "OK: $before -> $after plays"; cat "$NABLA_DATA/sessions.jsonl"; exit 0; }
    sleep 1
done
echo "FAILED: $before -> $after plays"; ls -la "$NABLA_DATA"; exit 1
