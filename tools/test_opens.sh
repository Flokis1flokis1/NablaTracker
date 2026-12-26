#!/bin/sh
# Opens the program with the fake game folder and checks that it stays open and imports the scores.
# usage: [DEMO=<folder from demo_game.py>] test_opens.sh <program>
set -e
data=$(mktemp -d)
if [ -z "$DEMO" ]; then
    DEMO=$data/demo
    python3 "$(dirname "$0")/demo_game.py" "$DEMO"
fi
echo "{\"game_dir\": \"$DEMO\"}" > "$data/config.json"
NABLA_DATA=$data "$1" & app=$!
sleep 10
kill -0 $app 2>/dev/null || { echo "FAILED: $1 closed by itself"; exit 1; }
test -s "$data/history-DEMO.jsonl" || { echo "FAILED: $1 did not import the scores"; exit 1; }
kill $app
wait $app 2>/dev/null || true
echo "OK: $1 opens and imports"
