#!/usr/bin/env bash
# 冒烟:用已构建的镜像起一个备选拼音后端(青简、libime)加 Gateway,在 Gateway 容器里用 pinshuo-cli 输入 ni,
# 候选里要有"你"。只用 podman run,不需要 compose 和 podman.socket,发布前(release.yml 的 images 任务)和 CI 都用它。
#
# 用法:
#   deploy/smoke-image.sh <后端 id> <后端镜像> <Gateway 镜像>
#   例:deploy/smoke-image.sh libime pinshuo-mini-backend-libime:local pinshuo-mini-gateway:local
#
# 后端 id 对应 deploy/gateway.<id>.example.toml;后端镜像的默认命令监听 /run/pinshuo/<id>.sock。
# 容器参数和 deploy/compose.yaml 一致(keep-id:uid=1000、SIGINT 停止、label=disable)。
set -euo pipefail

[ "$#" -eq 3 ] || { echo "用法: $0 <后端 id> <后端镜像> <Gateway 镜像>" >&2; exit 2; }
id=$1 backend_image=$2 gateway_image=$3
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
config="$here/gateway.$id.example.toml"
[ -f "$config" ] || { echo "没有 $config" >&2; exit 2; }

run_dir=$(mktemp -d)
chmod 700 "$run_dir"
backend="smoke-image-$id-backend"
gateway="smoke-image-$id-gateway"

cleanup() {
  status=$?
  if [ "$status" -ne 0 ]; then
    echo "---- 后端日志" >&2; podman logs "$backend" 2>&1 | tail -20 >&2 || true
    echo "---- Gateway 日志" >&2; podman logs "$gateway" 2>&1 | tail -20 >&2 || true
  fi
  podman rm -f "$backend" "$gateway" >/dev/null 2>&1 || true
  rm -rf "$run_dir"
  exit "$status"
}
trap cleanup EXIT

common=(--detach --security-opt label=disable --userns 'keep-id:uid=1000,gid=1000' --stop-signal SIGINT -v "$run_dir:/run/pinshuo")
podman run "${common[@]}" --name "$backend" --init "$backend_image" >/dev/null
podman run "${common[@]}" --name "$gateway" -v "$config:/etc/pinshuo/gateway.toml:ro" \
  --entrypoint '["/bin/sh","-c","rm -f /run/pinshuo/gateway.sock && exec /usr/local/bin/pinshuo-gateway \"$@\"","pinshuo-gateway"]' \
  "$gateway_image" --config /etc/pinshuo/gateway.toml >/dev/null

cli=(podman exec "$gateway" pinshuo-cli --address unix:/run/pinshuo/gateway.sock)
for _ in $(seq 1 60); do
  "${cli[@]}" status >/dev/null 2>&1 && break
  sleep 2
done
"${cli[@]}" status
out=$("${cli[@]}" type ni)
echo "$out"
grep -q '你' <<<"$out" || { echo "候选里没有\"你\"" >&2; exit 1; }
echo "冒烟通过: $id"
