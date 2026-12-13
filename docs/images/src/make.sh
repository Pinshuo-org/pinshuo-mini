#!/usr/bin/env bash
# 用法:EPIC_SKILL=<epic-infographics 技能目录> ./make.sh <名字> <预设> <画布宽度>
# 例:./make.sh mini-architecture wide 1920(wide 1920、square 1080、og 1200)
# 生成两种语言的 HTML,预检、按 2 倍渲染成 PNG,再转成 AVIF 放进上一级目录。
set -euo pipefail
cd "$(dirname "$0")"
: "${EPIC_SKILL:?设置 EPIC_SKILL 为 epic-infographics 技能目录}"
n=$1; p=$2; w=$3
mkdir -p out
node "$n.mjs"
for l in zh en; do
  node "$EPIC_SKILL/scripts/check.mjs" "out/$n.$l.html" --preset "$p"
  node "$EPIC_SKILL/scripts/render.mjs" "out/$n.$l.html" "out/$n.$l.png" --preset "$p" --scale 2 >/dev/null
done
node convert.mjs "$n" "$w"
