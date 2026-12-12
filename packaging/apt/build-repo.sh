#!/bin/bash
# 用一批 .deb 生成已签名的 APT 仓库(静态文件,放在任何 HTTP 服务上都行,例如 GitHub Pages)。
#
#   packaging/apt/build-repo.sh --debs DIR --out DIR --key KEYID [--base-url URL] [--passphrase-file FILE]
#
#   --debs DIR             放 .deb 的目录(所有历史版本都放进来:仓库每次整体重建,不保留上一次的状态)
#   --out DIR              输出目录;必须不存在或为空
#   --key KEYID            用来签名的 GPG 密钥(要已经在当前的 GNUPGHOME 里)
#   --base-url URL         仓库的网址,只用来写首页上的安装说明
#   --passphrase-file FILE 密钥有口令时的口令文件
#
# 产物:
#   pool/main/p/pinshuo-mini/*.deb
#   dists/stable/{Release,InRelease,Release.gpg}、dists/stable/main/binary-<架构>/{Packages,Packages.gz,Release}
#   pinshuo-archive-keyring.gpg(二进制公钥,放到 /usr/share/keyrings/)和 pinshuo-archive-keyring.asc
#   index.html(安装说明)
# 需要:apt-utils(apt-ftparchive)、gnupg。
set -euo pipefail

debs=""; out=""; key=""; base_url="https://example.invalid/apt"; passfile=""
while [ $# -gt 0 ]; do
    case $1 in
        --debs) debs=${2:?}; shift 2 ;;
        --out) out=${2:?}; shift 2 ;;
        --key) key=${2:?}; shift 2 ;;
        --base-url) base_url=${2:?}; shift 2 ;;
        --passphrase-file) passfile=${2:?}; shift 2 ;;
        *) echo "usage: $0 --debs DIR --out DIR --key KEYID [--base-url URL] [--passphrase-file FILE]" >&2; exit 2 ;;
    esac
done
[ -n "$debs" ] && [ -n "$out" ] && [ -n "$key" ] || { echo "usage: $0 --debs DIR --out DIR --key KEYID [--base-url URL] [--passphrase-file FILE]" >&2; exit 2; }
command -v apt-ftparchive >/dev/null || { echo "error: apt-ftparchive not found (install apt-utils)" >&2; exit 1; }
shopt -s nullglob
files=("$debs"/*.deb)
[ "${#files[@]}" -gt 0 ] || { echo "error: no .deb in $debs" >&2; exit 1; }
if [ -e "$out" ] && [ -n "$(ls -A "$out")" ]; then echo "error: $out is not empty" >&2; exit 1; fi

suite=stable
component=main
pool=pool/$component/p/pinshuo-mini
mkdir -p "$out/$pool"
cp "${files[@]}" "$out/$pool/"

gpg_sign=(gpg --batch --yes --local-user "$key")
[ -z "$passfile" ] || gpg_sign+=(--pinentry-mode loopback --passphrase-file "$passfile")

cd "$out"
archs=()
for deb in "$pool"/*.deb; do archs+=("$(dpkg-deb -f "$deb" Architecture)"); done
mapfile -t archs < <(printf '%s\n' "${archs[@]}" | sort -u)

for arch in "${archs[@]}"; do
    dir=dists/$suite/$component/binary-$arch
    mkdir -p "$dir"
    # Packages 只列这个架构的包(架构为 all 的包两边都列;目前没有)。
    apt-ftparchive --arch "$arch" packages "$pool" >"$dir/Packages"
    gzip -9kf "$dir/Packages"
    cat >"$dir/Release" <<REL
Archive: $suite
Component: $component
Origin: Pinshuo
Label: Pinshuo
Architecture: $arch
REL
done

apt-ftparchive \
    -o "APT::FTPArchive::Release::Origin=Pinshuo" \
    -o "APT::FTPArchive::Release::Label=Pinshuo" \
    -o "APT::FTPArchive::Release::Suite=$suite" \
    -o "APT::FTPArchive::Release::Codename=$suite" \
    -o "APT::FTPArchive::Release::Architectures=${archs[*]}" \
    -o "APT::FTPArchive::Release::Components=$component" \
    -o "APT::FTPArchive::Release::Description=Pinshuo packages" \
    release "dists/$suite" >"dists/$suite/Release"

"${gpg_sign[@]}" --clearsign -o "dists/$suite/InRelease" "dists/$suite/Release"
"${gpg_sign[@]}" --detach-sign -o "dists/$suite/Release.gpg" "dists/$suite/Release"
gpg --batch --yes --export "$key" >pinshuo-archive-keyring.gpg
gpg --batch --yes --armor --export "$key" >pinshuo-archive-keyring.asc

cat >index.html <<HTML
<!doctype html>
<meta charset="utf-8">
<title>Pinshuo APT repository</title>
<h1>Pinshuo APT repository</h1>
<p>Debian 13 and Ubuntu 25.04 or later (needs fcitx5 5.1.9 or newer), amd64.</p>
<pre>
curl -fsSL $base_url/pinshuo-archive-keyring.gpg | sudo tee /usr/share/keyrings/pinshuo-archive-keyring.gpg &gt;/dev/null
echo "deb [signed-by=/usr/share/keyrings/pinshuo-archive-keyring.gpg] $base_url $suite $component" | sudo tee /etc/apt/sources.list.d/pinshuo.list
sudo apt update
sudo apt install pinshuo-mini-fcitx5   # fcitx5
# or: sudo apt install pinshuo-mini-ibus   # IBus
</pre>
HTML
# 不让 GitHub Pages 用 Jekyll 处理(它会忽略下划线开头的文件)。
touch .nojekyll

echo "repository written to $out:"
find . -type f | sort
