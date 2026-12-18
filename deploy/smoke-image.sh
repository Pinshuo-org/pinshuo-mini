#!/usr/bin/env bash
# Smoke test: starts an alternative pinyin backend (Qingjian, libime) and the Gateway from the built images, then types ni with pinshuo-cli inside the Gateway container;
# the candidates must include "你". It uses only podman run, with no compose and no podman.socket; it is used before release (the images job in release.yml) and in CI.
#
# Usage:
#   deploy/smoke-image.sh <backend id> <backend image> <Gateway image>
#   e.g.: deploy/smoke-image.sh libime pinshuo-mini-backend-libime:local pinshuo-mini-gateway:local
#
# The backend id corresponds to deploy/gateway.<id>.example.toml; the default command of the backend image listens on /run/pinshuo/<id>.sock.
# The container options match deploy/compose.yaml (keep-id:uid=1000, SIGINT stop, label=disable).
set -euo pipefail

[ "$#" -eq 3 ] || { echo "Usage: $0 <backend id> <backend image> <Gateway image>" >&2; exit 2; }
id=$1 backend_image=$2 gateway_image=$3
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
config="$here/gateway.$id.example.toml"
[ -f "$config" ] || { echo "$config not found" >&2; exit 2; }

run_dir=$(mktemp -d)
chmod 700 "$run_dir"
backend="smoke-image-$id-backend"
gateway="smoke-image-$id-gateway"

cleanup() {
  status=$?
  if [ "$status" -ne 0 ]; then
    echo "---- Backend logs" >&2; podman logs "$backend" 2>&1 | tail -20 >&2 || true
    echo "---- Gateway logs" >&2; podman logs "$gateway" 2>&1 | tail -20 >&2 || true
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
grep -q '你' <<<"$out" || { echo "No \"你\" among the candidates" >&2; exit 1; }
echo "Smoke test passed: $id"
