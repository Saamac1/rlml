#!/bin/sh
# Builds the wasm module for Node and checks that it generates what the
# native `rlml gen --json` does (RLML-kartografi.md step 3b). Needs node,
# wasm-bindgen and the wasm32-unknown-unknown target.
set -e
HERE=$(cd "$(dirname "$0")" && pwd)
cd "$HERE/../../.."
WORK=$(mktemp -d)
cargo build -q -p rlml-web --release --target wasm32-unknown-unknown
wasm-bindgen --target nodejs --no-typescript --out-dir "$WORK/pkg" target/wasm32-unknown-unknown/release/rlml_web.wasm
cargo build -q -p rlml --release
cat > "$WORK/cases.txt" <<'CASES'
biomit EARTH 3 height
luolasto DUNGEON 7
luolasto SURFACE 7
biomit STD.ISLANDS_MAP 5 land=55%
CASES
while read -r game map seed rest; do
  [ -n "$game" ] || continue
  [ -f "$WORK/$game.bundle.json" ] || crates/rlml-web/bundle.sh "esimerkit/$game" "$WORK/$game.bundle.json" >/dev/null
  flags=""
  for w in $rest; do
    case "$w" in *=*) flags="$flags --set $w" ;; *) flags="$flags --show $w" ;; esac
  done
  # shellcheck disable=SC2086
  target/release/rlml gen "esimerkit/$game" "$map" --seed "$seed" --json $flags > "$WORK/$game-$map-$seed.native.json"
done < "$WORK/cases.txt"
node "$HERE/compare.js" "$WORK/pkg" "$WORK"
