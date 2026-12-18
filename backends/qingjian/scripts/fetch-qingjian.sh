#!/usr/bin/env bash
# Checks the Qingjian source out into backends/qingjian-src, pinned to QINGJIAN_REF (ignored, not committed).
# The Containerfile does the same thing in its build stage; run this first when you want to run cargo check directly on the host.
# The environment variable QINGJIAN_GIT_URL can point to a mirror or a local clone (default GitHub).
set -euo pipefail
url=${QINGJIAN_GIT_URL:-https://github.com/qingjian-team/qingjian.git}
here=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
ref=$(tr -d '[:space:]' < "$here/QINGJIAN_REF")
dest="$here/../qingjian-src"
# If it is already checked out at this commit, it does not touch the network (useful when the source was fetched locally first and then COPY'd into the build context).
if [ -d "$dest/.git" ] && [ "$(git -C "$dest" rev-parse HEAD 2>/dev/null)" = "$ref" ]; then
  echo "Qingjian $ref is already at $dest" >&2
  exit 0
fi
mkdir -p "$dest"
[ -d "$dest/.git" ] || {
  git -C "$dest" init -q
  git -C "$dest" remote add origin "$url"
}
git -C "$dest" remote set-url origin "$url"
git -C "$dest" fetch --depth 1 origin "$ref"
git -C "$dest" checkout -q FETCH_HEAD
echo "Qingjian $ref -> $dest" >&2
