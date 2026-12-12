#!/bin/sh
# 把 IBus 前端装进一个目录树(rpm 的 %install、PKGBUILD 的 package()、debian/rules 共用,三个格式的布局只在这里定义一次)。
#
#   packaging/ibus/install.sh --binary FILE --destdir DIR [--prefix /usr] [--libexecdir /usr/libexec]
#
# 装三样:
#   <libexecdir>/ibus-engine-pinshuo-mini                         引擎可执行文件(ibus-daemon 按组件文件拉起)
#   <prefix>/share/ibus/component/pinshuo-mini.xml                组件文件,引擎路径换成上面的绝对路径
#   <prefix>/share/icons/hicolor/scalable/apps/ibus-pinshuo-mini.svg   图标;文件名和 fcitx5 包的图标不同,两个包可以同时装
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
