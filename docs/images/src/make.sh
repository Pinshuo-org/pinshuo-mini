#!/usr/bin/env bash
# Usage: EPIC_SKILL=<epic-infographics skill dir> ./make.sh <name> <preset> <canvas width>
# Example: ./make.sh mini-architecture wide 1920 (wide 1920, square 1080, og 1200)
# Generates HTML in both languages, runs the preflight check, renders PNG at 2x, then converts to AVIF in the parent directory.
set -euo pipefail
cd "$(dirname "$0")"
: "${EPIC_SKILL:?Set EPIC_SKILL to the epic-infographics skill directory}"
n=$1; p=$2; w=$3
mkdir -p out
node "$n.mjs"
for l in zh en; do
  node "$EPIC_SKILL/scripts/check.mjs" "out/$n.$l.html" --preset "$p"
  node "$EPIC_SKILL/scripts/render.mjs" "out/$n.$l.html" "out/$n.$l.png" --preset "$p" --scale 2 >/dev/null
done
node convert.mjs "$n" "$w"
