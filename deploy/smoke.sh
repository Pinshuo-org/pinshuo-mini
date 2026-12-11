#!/usr/bin/env bash
# 拼说mini 冒烟:用 deploy/compose.yaml 起 Gateway 和万象后端,用 pinshuo-cli 走完一条完整路径,
# 再停掉后端验证状态变为不可用,重新启动后验证恢复可用。
#
# 用法(在任意目录运行):
#   deploy/smoke.sh                  没有万象数据时,用后端自带的测试方案 backends/wanxiang/tests/data
#                                    (mini.schema.yaml,真 librime 引擎,只有几个字的词典)
#   deploy/smoke.sh <万象数据目录>    用真实万象数据(只读挂载,并校验拼音的候选非空)
#   PINSHUO_SMOKE_TRANSPORT=tcp deploy/smoke.sh   用 compose.tcp.yaml:Gateway 在容器里监听 0.0.0.0,端口只映射到宿主的
#                                    127.0.0.1(Windows 前端连 Gateway 的方式);客户端连 tcp:127.0.0.1:端口,
#                                    并多检查一步"端口没有暴露到回环以外"。端口用 PINSHUO_GATEWAY_PORT(默认 7001)
#
# 验证顺序:
#   1. 状态可用            status 退出码 0,拼音 usable=true
#   2. 输入 ni 得到候选     type ni 有候选;测试方案下第一个候选是 你
#   3. 选词上屏            pick ni --index 0 上屏非空文字;测试方案下上屏的是 你
#   4. 后端停止后不可用     后端容器停止后 status 与 type 的退出码都是 3
#   5. 后端恢复后可用       后端重新启动后 status 退出码 0,type 再次有候选
#
# 任何一步不通过就以退出码 1 结束,打印这一步的输出和后端最近的日志。
# 测试方案只说明整条路径通(真 librime、真 socket、真 Gateway);真实万象的选词质量和延迟归 M7。
#
# 前置条件:rootless podman、podman compose 能用(需要 podman.socket,见 deploy/README.md)、cargo。
# 不会动 pinshuo-mini 之外的容器、镜像标签和 socket。

set -euo pipefail

DEPLOY_DIR=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
REPO_DIR=$(cd -- "$DEPLOY_DIR/.." && pwd)
TRANSPORT=${PINSHUO_SMOKE_TRANSPORT:-unix}
case "$TRANSPORT" in
  unix) COMPOSE_FILE="$DEPLOY_DIR/compose.yaml" ;;
  tcp) COMPOSE_FILE="$DEPLOY_DIR/compose.tcp.yaml" ;;
  *) echo "PINSHUO_SMOKE_TRANSPORT 只能是 unix 或 tcp,收到:$TRANSPORT" >&2; exit 2 ;;
esac
GATEWAY_PORT=${PINSHUO_GATEWAY_PORT:-7001}
BACKEND_CONTAINER=pinshuo-mini-wanxiang
GATEWAY_CONTAINER=pinshuo-mini-gateway
PROJECT=pinshuo-mini
WAIT_SECONDS=${PINSHUO_SMOKE_WAIT:-180}

usage_error() {
  echo "冒烟参数错误:$*" >&2
  echo "用法:deploy/smoke.sh [万象数据目录]" >&2
  exit 2
}

die() {
  echo "$*" >&2
  exit 2
}

fail() {
  echo "冒烟失败:$*" >&2
  echo "--- 后端最近的日志 ---" >&2
  podman logs --tail 20 "$BACKEND_CONTAINER" >&2 2>&1 || true
  echo "--- Gateway 最近的日志 ---" >&2
  podman logs --tail 20 "$GATEWAY_CONTAINER" >&2 2>&1 || true
  exit 1
}

require() {
  command -v "$1" >/dev/null 2>&1 || { echo "缺少命令 $1,见 deploy/README.md" >&2; exit 2; }
}

require podman
require cargo

# 没有指定数据目录时用测试方案。测试方案是后端的测试数据,复制一份出来挂载,避免后端往源目录写部署产物。
USE_FIXTURE=0
WANXIANG_DATA=${1:-}
SCHEMA=wanxiang
TMP_DIR=""
if [ -z "$WANXIANG_DATA" ]; then
  USE_FIXTURE=1
  SCHEMA=mini
  TMP_DIR=$(mktemp -d "${XDG_RUNTIME_DIR:-${TMPDIR:-/tmp}}/pinshuo-mini-smoke.XXXXXX")
  WANXIANG_DATA="$TMP_DIR/data"
  mkdir -p "$WANXIANG_DATA"
  cp -a "$REPO_DIR/backends/wanxiang/tests/data/." "$WANXIANG_DATA/"
  echo "使用测试方案(不是万象数据):$WANXIANG_DATA"
else
  [ -d "$WANXIANG_DATA" ] || usage_error "万象数据目录不存在"
  [ -f "$WANXIANG_DATA/wanxiang.schema.yaml" ] || usage_error "数据目录里没有 wanxiang.schema.yaml"
  WANXIANG_DATA=$(cd -- "$WANXIANG_DATA" && pwd)
  echo "使用万象数据目录(只读挂载):$WANXIANG_DATA"
fi

# 共享 socket 目录:放在 XDG_RUNTIME_DIR 下,路径要短(unix socket 路径不超过 107 字节)。
RUN_DIR=${PINSHUO_RUN_DIR:-}
if [ -z "$RUN_DIR" ]; then
  RUN_DIR=$(mktemp -d "${XDG_RUNTIME_DIR:-${TMPDIR:-/tmp}}/pinshuo-mini-run.XXXXXX")
  TMP_RUN_DIR=1
else
  mkdir -p "$RUN_DIR"
  TMP_RUN_DIR=0
fi
if [ "$TRANSPORT" = tcp ]; then
  ADDRESS="tcp:127.0.0.1:$GATEWAY_PORT"
else
  ADDRESS="unix:$RUN_DIR/gateway.sock"
fi

export PINSHUO_RUN_DIR=$RUN_DIR
export PINSHUO_WANXIANG_DIR=$WANXIANG_DATA
export PINSHUO_WANXIANG_SCHEMA=$SCHEMA
export PINSHUO_GATEWAY_PORT=$GATEWAY_PORT
if [ "$TRANSPORT" = tcp ]; then
  export PINSHUO_GATEWAY_CONFIG="$DEPLOY_DIR/gateway.tcp.example.toml"
else
  export PINSHUO_GATEWAY_CONFIG="$DEPLOY_DIR/gateway.example.toml"
fi

compose() {
  podman compose -f "$COMPOSE_FILE" "$@"
}

# 已经有 pinshuo-mini 的容器在运行时不动它,避免和用户正在用的一套互相干扰。
if podman ps --format '{{.Names}}' | grep -q '^pinshuo-mini-'; then
  die "已有 pinshuo-mini 容器在运行,先用 deploy/README.md 里的停止步骤关掉再冒烟"
fi
# 上一次异常退出留下的已停止容器和旧 socket 先清掉(只清 pinshuo-mini 自己的名字)。
podman rm -f "$BACKEND_CONTAINER" "$GATEWAY_CONTAINER" >/dev/null 2>&1 || true
rm -f "$RUN_DIR/gateway.sock" "$RUN_DIR/wanxiang.sock"

cleanup() {
  local status=$?
  compose down >/dev/null 2>&1 || true
  if [ "$USE_FIXTURE" -eq 1 ]; then
    # 测试方案的用户目录(卷)不留着,下次冒烟从干净状态开始。真实数据的卷保留,它记着用户词库。
    podman volume rm -f "${PROJECT}_wanxiang-user" >/dev/null 2>&1 || true
  fi
  # TCP 版的两个容器共享的具名卷,里面只有 socket,不留着。
  [ "$TRANSPORT" = tcp ] && podman volume rm -f "${PROJECT}_run" >/dev/null 2>&1 || true
  [ -n "$TMP_DIR" ] && rm -rf "$TMP_DIR"
  [ "$TMP_RUN_DIR" -eq 1 ] && rm -rf "$RUN_DIR"
  exit "$status"
}
trap cleanup EXIT

# 构建 pinshuo-cli(只用它作为冒烟的客户端)。
echo "== 构建 pinshuo-cli"
(cd "$REPO_DIR" && cargo build --locked -p pinshuo-cli >&2)
CLI="$REPO_DIR/target/debug/pinshuo-cli"
[ -x "$CLI" ] || fail "找不到 $CLI"

# 调用 CLI,结果放在 CLI_OUT / CLI_CODE / CLI_ERR 里。
run_cli() {
  set +e
  CLI_OUT=$("$CLI" --address "$ADDRESS" "$@" 2>"$RUN_DIR/cli.err")
  CLI_CODE=$?
  set -e
  CLI_ERR=$(cat "$RUN_DIR/cli.err")
}

# 轮询 status 直到退出码等于期望值,超时返回 1。
wait_for_status() {
  local want=$1
  local deadline=$((SECONDS + WAIT_SECONDS))
  while true; do
    run_cli status
    if [ "$CLI_CODE" -eq "$want" ]; then
      return 0
    fi
    if [ "$SECONDS" -ge "$deadline" ]; then
      return 1
    fi
    sleep 1
  done
}

echo "== 启动 Gateway 和万象后端(compose up)"
# 默认不强制重建:镜像不存在时 compose 会构建。改了代码后用 PINSHUO_SMOKE_BUILD=1 强制重建。
if [ "${PINSHUO_SMOKE_BUILD:-0}" = "1" ]; then
  compose up -d --build >&2
else
  compose up -d >&2
fi

if [ "$TRANSPORT" = tcp ]; then
  echo "== 0. 端口只映射到宿主的 127.0.0.1"
  # 前端协议没有鉴权:映射到别的地址(0.0.0.0 或局域网地址)就等于把输入内容暴露出去。
  mapping=$(podman port "$GATEWAY_CONTAINER" 7001/tcp 2>&1) || fail "查不到 Gateway 的端口映射:$mapping"
  echo "$mapping"
  [ "$(printf '%s\n' "$mapping" | grep -c .)" -eq 1 ] && printf '%s\n' "$mapping" | grep -qx "127.0.0.1:$GATEWAY_PORT" \
    || fail "Gateway 的端口应只映射到 127.0.0.1:$GATEWAY_PORT,实际:$mapping"
fi

echo "== 1. 状态可用"
wait_for_status 0 || { echo "$CLI_OUT"; echo "$CLI_ERR" >&2; fail "状态没有在 ${WAIT_SECONDS} 秒内变为可用(退出码 $CLI_CODE)"; }
echo "$CLI_OUT"

echo "== 2. 输入 ni 得到候选"
run_cli type ni
[ "$CLI_CODE" -eq 0 ] || fail "type 退出码 $CLI_CODE:$CLI_ERR"
echo "$CLI_OUT"
last_line=$(printf '%s\n' "$CLI_OUT" | tail -1)
printf '%s\n' "$last_line" | grep -qE 'candidates=[^ ]' || fail "输入 ni 后没有候选"
if [ "$USE_FIXTURE" -eq 1 ]; then
  printf '%s\n' "$last_line" | grep -qE 'candidates=你,' || fail "测试方案下 ni 的第一个候选应为 你"
fi

echo "== 3. 选词上屏"
run_cli pick ni --index 0
[ "$CLI_CODE" -eq 0 ] || fail "pick 退出码 $CLI_CODE:$CLI_ERR"
echo "$CLI_OUT"
pick_line=$(printf '%s\n' "$CLI_OUT" | tail -1)
printf '%s\n' "$pick_line" | grep -qE 'outcome=committed .*commit=[^ ]' || fail "选词后没有上屏文字"
if [ "$USE_FIXTURE" -eq 1 ]; then
  printf '%s\n' "$pick_line" | grep -qE ' commit=你 ' || fail "测试方案下上屏应为 你"
fi

echo "== 4. 停止后端后状态不可用"
podman stop --time 15 "$BACKEND_CONTAINER" >/dev/null
wait_for_status 3 || { echo "$CLI_OUT"; echo "$CLI_ERR" >&2; fail "后端停止后状态没有在 ${WAIT_SECONDS} 秒内变为不可用(退出码 $CLI_CODE)"; }
echo "$CLI_OUT"
run_cli type ni
[ "$CLI_CODE" -eq 3 ] || fail "后端停止后 type 的退出码应为 3,实际 $CLI_CODE:$CLI_ERR"
echo "type 退出码 3(拼音不可用),符合预期"

echo "== 5. 后端恢复后状态可用"
podman start "$BACKEND_CONTAINER" >/dev/null
wait_for_status 0 || { echo "$CLI_OUT"; echo "$CLI_ERR" >&2; fail "后端恢复后状态没有在 ${WAIT_SECONDS} 秒内变为可用(退出码 $CLI_CODE)"; }
echo "$CLI_OUT"
run_cli type ni
[ "$CLI_CODE" -eq 0 ] || fail "后端恢复后 type 退出码 $CLI_CODE:$CLI_ERR"
last_line=$(printf '%s\n' "$CLI_OUT" | tail -1)
printf '%s\n' "$last_line" | grep -qE 'candidates=[^ ]' || fail "后端恢复后输入 ni 没有候选"

echo "冒烟通过:状态可用 → 输入出候选 → 选词上屏 → 后端停止后不可用 → 后端恢复后可用"
