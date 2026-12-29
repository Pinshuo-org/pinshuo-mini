#!/usr/bin/env bash
# Removes PinshuoMini.app: disables its input sources for this user, stops the server and deletes the bundle from ~/Library/Input Methods.
# Containers and settings are kept; deploy/macos/pinshuo-mini.sh has its own uninstall.
set -euo pipefail
app="$HOME/Library/Input Methods/PinshuoMini.app"
if [ -x "$app/Contents/MacOS/pinshuo-mini-macos" ]; then
  "$app/Contents/MacOS/pinshuo-mini-macos" --disable || true
fi
pkill -x pinshuo-mini-macos 2>/dev/null || true
rm -rf "$app"
