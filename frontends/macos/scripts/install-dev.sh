#!/usr/bin/env bash
# Developer install on this Mac: builds PinshuoMini.app for this machine's architecture, copies it to ~/Library/Input Methods, restarts the server and
# registers it. No package, no root. Undo with scripts/uninstall.sh.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
case "$(uname -m)" in
  arm64) arch=arm64 ;;
  x86_64) arch=x86_64 ;;
  *) echo "install-dev.sh: unknown machine $(uname -m)" >&2; exit 1 ;;
esac
"$here/scripts/bundle.sh" --arch "$arch" --out "$here/dist"
dest="$HOME/Library/Input Methods"
mkdir -p "$dest"
pkill -x pinshuo-mini-macos 2>/dev/null || true
rm -rf "$dest/PinshuoMini.app"
cp -R "$here/dist/PinshuoMini.app" "$dest/"
"$dest/PinshuoMini.app/Contents/MacOS/pinshuo-mini-macos" --register "$dest/PinshuoMini.app"
echo "Installed to $dest/PinshuoMini.app. Switch to Pinshuo mini Pinyin in the input menu; log: ~/Library/Logs/PinshuoMini/pinshuo-mini-macos.log"
