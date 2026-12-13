#!/bin/bash
# 给 build-ppa-source.sh 生成的源码包签名,并用 dput 传到 Launchpad PPA。
#
#   packaging/deb/upload-ppa.sh --ppa ppa:账号/名字 --key KEYID --dir DIR [--passphrase-file FILE] [--dry-run]
#
#   --ppa      目标 PPA,例如 ppa:pinshuo/pinshuo-mini。
#   --key      签名用的 GPG 密钥(要已经在当前的 GNUPGHOME 里)。这把密钥的指纹要先登记到 Launchpad 账号上,
#              而且账号要有这个 PPA 的上传权限;否则 Launchpad 会拒收或悄悄丢弃。
#   --dir      build-ppa-source.sh 的输出目录;每个 *_source.changes 各上传一次。
#   --passphrase-file  密钥有口令时的口令文件。
#   --dry-run  只签名并让 dput 模拟(--simulate),不真的上传。
# 需要:devscripts(debsign)、dput、gnupg。
#
# 上传之后 Launchpad 会发邮件(给密钥的邮箱)说收下或拒收;构建结果在 PPA 页面上。Launchpad 不收同名同版本的第二次上传:
# 要重传,用 build-ppa-source.sh 的 --revision 加一,并用 --orig 带上第一次的 orig。
set -euo pipefail

ppa=""; key=""; dir=""; passfile=""; dry=0
while [ $# -gt 0 ]; do
    case $1 in
        --ppa) ppa=${2:?}; shift 2 ;;
        --key) key=${2:?}; shift 2 ;;
        --dir) dir=${2:?}; shift 2 ;;
        --passphrase-file) passfile=${2:?}; shift 2 ;;
        --dry-run) dry=1; shift ;;
        *) sed -n 2,8p "$0" >&2; exit 2 ;;
    esac
done
[[ "$ppa" =~ ^ppa:[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$ ]] || { echo "error: --ppa must look like ppa:owner/name, got '$ppa'" >&2; exit 2; }
[ -n "$key" ] && [ -d "$dir" ] || { echo "error: --key and --dir are required" >&2; exit 2; }
for tool in debsign dput gpg; do
    command -v "$tool" >/dev/null || { echo "error: $tool is required (apt install devscripts dput gnupg)" >&2; exit 1; }
done

shopt -s nullglob
changes=("$dir"/pinshuo-mini_*_source.changes)
[ "${#changes[@]}" -gt 0 ] || { echo "error: no *_source.changes in $dir" >&2; exit 1; }

gpg_cmd=(gpg --batch --pinentry-mode loopback)
[ -z "$passfile" ] || gpg_cmd+=(--passphrase-file "$passfile")

for c in "${changes[@]}"; do
    echo "signing $(basename "$c")"
    # -S:只签源码包;--no-conf:不读用户的 devscripts 配置,结果不随机器变。
    debsign --no-conf -S -k"$key" -p"${gpg_cmd[*]}" "$c"
    if [ "$dry" = 1 ]; then
        dput --simulate "$ppa" "$c"
    else
        dput "$ppa" "$c"
    fi
done
