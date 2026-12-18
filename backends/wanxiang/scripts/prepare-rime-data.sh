#!/usr/bin/env bash
# Prepares data for the Rime scheme samples: rime-ice and rime-frost.
#
# Usage:
#   backends/wanxiang/scripts/prepare-rime-data.sh <ice|frost|all> [target-dir]
#
# Shallow-clones the upstream repositories into $PINSHUO_DATA/<id> (default ~/.local/share/pinshuo-mini/rime-ice, rime-frost),
# and deploy/compose.yaml reads from there by default (PINSHUO_RIME_ICE_DIR and PINSHUO_RIME_FROST_DIR can override it).
# When only one scheme is given, a second argument can name the target directory. If the directory already exists as a git checkout, it is only updated with `git pull --ff-only`.
#
# This is a dedicated copy: librime writes deployment output (build/) and user dictionaries (*.userdb) into it, so do not point it at a Rime directory in use.
# License: rime-ice and rime-frost are GPL-3.0. The data stays on your machine and is not put in the image; check docs/compliance/open-source-pinyin-samples.md before redistributing.
set -euo pipefail

which=${1:?usage: prepare-rime-data.sh <ice|frost|all> [target-dir]}
dest_override=${2:-}
data_root=${PINSHUO_DATA:-${XDG_DATA_HOME:-$HOME/.local/share}/pinshuo-mini}

prepare() {
  local id=$1 url=$2 schema=$3 dest=$4
  if [ -d "$dest/.git" ]; then
    echo "updating $id: $dest" >&2
    git -C "$dest" pull --ff-only
  elif [ -e "$dest" ] && [ -n "$(ls -A "$dest" 2>/dev/null)" ]; then
    echo "$dest exists, is not an empty directory and is not a git checkout; not overwriting" >&2
    return 1
  else
    echo "cloning $id: $url -> $dest" >&2
    mkdir -p "$(dirname "$dest")"
    git clone --depth 1 "$url" "$dest"
  fi
  [ -f "$dest/$schema.schema.yaml" ] || { echo "$dest has no $schema.schema.yaml; did the upstream directory layout change?" >&2; return 1; }
  # The deployment output directory must be writable (librime generates build/ here). The upstream repository may ship an empty build/.gitkeep; keeping it is fine.
  mkdir -p "$dest/build"
  echo "$id ready: $dest (scheme $schema)" >&2
}

case "$which" in
  ice)   prepare rime-ice   https://github.com/iDvel/rime-ice.git     rime_ice   "${dest_override:-$data_root/rime-ice}" ;;
  frost) prepare rime-frost https://github.com/gaboolic/rime-frost.git rime_frost "${dest_override:-$data_root/rime-frost}" ;;
  all)
    [ -z "$dest_override" ] || { echo "all does not accept a target directory" >&2; exit 2; }
    prepare rime-ice   https://github.com/iDvel/rime-ice.git     rime_ice   "$data_root/rime-ice"
    prepare rime-frost https://github.com/gaboolic/rime-frost.git rime_frost "$data_root/rime-frost"
    ;;
  *) echo "unknown scheme $which (expected ice, frost or all)" >&2; exit 2 ;;
esac
