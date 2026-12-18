#!/bin/sh
# Install the IBus frontend into a directory tree (shared by the rpm %install, the PKGBUILD package(), and debian/rules; the layout of the three formats is defined only here).
#
#   packaging/ibus/install.sh --binary FILE --destdir DIR [--prefix /usr] [--libexecdir /usr/libexec]
#
# Installs three things:
#   <libexecdir>/ibus-engine-pinshuo-mini                         Engine executable (launched by ibus-daemon from the component file)
#   <prefix>/share/ibus/component/pinshuo-mini.xml                Component file, with the engine path replaced by the absolute path above
#   <prefix>/share/icons/hicolor/scalable/apps/ibus-pinshuo-mini.svg   Icon; the file name differs from the fcitx5 package's icon, so both packages can be installed together
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
binary=""
destdir=""
prefix=/usr
libexecdir=""
while [ $# -gt 0 ]; do
    case $1 in
        --binary) binary=${2:?}; shift 2 ;;
        --destdir) destdir=${2:?}; shift 2 ;;
        --prefix) prefix=${2:?}; shift 2 ;;
        --libexecdir) libexecdir=${2:?}; shift 2 ;;
        *) echo "usage: $0 --binary FILE --destdir DIR [--prefix /usr] [--libexecdir /usr/libexec]" >&2; exit 2 ;;
    esac
done
[ -n "$binary" ] && [ -n "$destdir" ] || { echo "error: --binary and --destdir are required" >&2; exit 2; }
[ -x "$binary" ] || { echo "error: $binary is not an executable file" >&2; exit 1; }
libexecdir=${libexecdir:-$prefix/libexec}

install -Dm755 "$binary" "$destdir$libexecdir/ibus-engine-pinshuo-mini"
install -Dm644 "$root/frontends/fcitx5/icons/pinshuo-mini.svg" "$destdir$prefix/share/icons/hicolor/scalable/apps/ibus-pinshuo-mini.svg"
mkdir -p "$destdir$prefix/share/ibus/component"
sed -e "s|@PINSHUO_ENGINE_EXEC@|$libexecdir/ibus-engine-pinshuo-mini|" -e "s|@PINSHUO_ICON@|ibus-pinshuo-mini|" \
    "$root/frontends/ibus/src/pinshuo-mini.xml.in" >"$destdir$prefix/share/ibus/component/pinshuo-mini.xml"
chmod 644 "$destdir$prefix/share/ibus/component/pinshuo-mini.xml"
grep -q '@PINSHUO_' "$destdir$prefix/share/ibus/component/pinshuo-mini.xml" && { echo "error: placeholder left in the component file" >&2; exit 1; }
exit 0
