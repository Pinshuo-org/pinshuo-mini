#!/usr/bin/env bash
# Pinshuo mini smoke test: starts the Gateway and the Wanxiang backend with deploy/compose.yaml, walks one full path with pinshuo-cli,
# then stops the backend to check that the status becomes unavailable, and restarts it to check that it recovers.
#
# Usage (run from any directory):
#   deploy/smoke.sh                  Without a Wanxiang data directory, uses the backend's own test scheme backends/wanxiang/tests/data
#                                    (mini.schema.yaml, real librime engine, a dictionary of only a few characters)
#   deploy/smoke.sh <Wanxiang data dir>  Uses the real Wanxiang data (mounted read-only, and checks that pinyin candidates are not empty)
#   PINSHUO_SMOKE_TRANSPORT=tcp deploy/smoke.sh   Uses compose.tcp.yaml: the Gateway listens on 0.0.0.0 in the container, and the port is mapped only to the host's
#                                    127.0.0.1 (how the Windows frontend connects to the Gateway); the client connects to tcp:127.0.0.1:port,
#                                    and one more check is made: "the port is not exposed beyond loopback". The port is set by PINSHUO_GATEWAY_PORT (default 7001)
#
# Verification steps:
#   1. Status available    status exits 0, pinyin usable=true
#   2. Type ni, get candidates    type ni has candidates; with the test scheme the first candidate is 你
#   3. Pick and commit    pick ni --index 0 commits non-empty text; with the test scheme the committed text is 你
#   4. Unavailable after backend stops    after the backend container stops, the exit codes of status and type are both 3
#   5. Available after backend recovers    after the backend restarts, status exits 0 and type again has candidates
#
# If any step fails, the script exits with code 1, printing the output of that step and the recent backend logs.
# The test scheme only shows that the whole path works (real librime, real socket, real Gateway); the candidate quality and latency of the real Wanxiang are tracked under M7.
#
# Prerequisites: rootless podman, working podman compose (needs podman.socket, see deploy/README.md), cargo.
# It does not touch containers, image tags or sockets other than pinshuo-mini's.

set -euo pipefail

DEPLOY_DIR=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
REPO_DIR=$(cd -- "$DEPLOY_DIR/.." && pwd)
TRANSPORT=${PINSHUO_SMOKE_TRANSPORT:-unix}
case "$TRANSPORT" in
  unix) COMPOSE_FILE="$DEPLOY_DIR/compose.yaml" ;;
  tcp) COMPOSE_FILE="$DEPLOY_DIR/compose.tcp.yaml" ;;
  *) echo "PINSHUO_SMOKE_TRANSPORT must be unix or tcp, got: $TRANSPORT" >&2; exit 2 ;;
esac
GATEWAY_PORT=${PINSHUO_GATEWAY_PORT:-7001}
BACKEND_CONTAINER=pinshuo-mini-wanxiang
GATEWAY_CONTAINER=pinshuo-mini-gateway
PROJECT=pinshuo-mini
WAIT_SECONDS=${PINSHUO_SMOKE_WAIT:-180}

usage_error() {
  echo "Smoke test argument error: $*" >&2
  echo "Usage: deploy/smoke.sh [Wanxiang data dir]" >&2
  exit 2
}

die() {
  echo "$*" >&2
  exit 2
}

fail() {
  echo "Smoke test failed: $*" >&2
  echo "--- Recent backend logs ---" >&2
  podman logs --tail 20 "$BACKEND_CONTAINER" >&2 2>&1 || true
  echo "--- Recent Gateway logs ---" >&2
  podman logs --tail 20 "$GATEWAY_CONTAINER" >&2 2>&1 || true
  exit 1
}

require() {
  command -v "$1" >/dev/null 2>&1 || { echo "Missing command $1; see deploy/README.md" >&2; exit 2; }
}

require podman
require cargo

# Without a data directory, use the test scheme. The test scheme is the backend's test data; copy it out and mount the copy, so the backend does not write deployment output into the source directory.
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
  echo "Using the test scheme (not Wanxiang data): $WANXIANG_DATA"
else
  [ -d "$WANXIANG_DATA" ] || usage_error "Wanxiang data directory does not exist"
  [ -f "$WANXIANG_DATA/wanxiang.schema.yaml" ] || usage_error "No wanxiang.schema.yaml in the data directory"
  WANXIANG_DATA=$(cd -- "$WANXIANG_DATA" && pwd)
  echo "Using Wanxiang data directory (mounted read-only): $WANXIANG_DATA"
fi

# Shared socket directory: placed under XDG_RUNTIME_DIR; the path must be short (a Unix socket path is at most 107 bytes).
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

# If pinshuo-mini containers are already running, leave them alone, so they do not interfere with the set the user is using.
if podman ps --format '{{.Names}}' | grep -q '^pinshuo-mini-'; then
  die "pinshuo-mini containers are already running; stop them with the steps in deploy/README.md before running the smoke test"
fi
# Remove stopped containers and old sockets left by an earlier abnormal exit first (only pinshuo-mini's own names).
podman rm -f "$BACKEND_CONTAINER" "$GATEWAY_CONTAINER" >/dev/null 2>&1 || true
rm -f "$RUN_DIR/gateway.sock" "$RUN_DIR/wanxiang.sock"

cleanup() {
  local status=$?
  compose down >/dev/null 2>&1 || true
  if [ "$USE_FIXTURE" -eq 1 ]; then
    # Do not keep the test scheme's user directory (volume), so the next smoke test starts from a clean state. Volumes for real data are kept, since they hold the user dictionary.
    podman volume rm -f "${PROJECT}_wanxiang-user" >/dev/null 2>&1 || true
  fi
  # The named volume shared by the two containers in the TCP version only holds sockets, so it is not kept.
  [ "$TRANSPORT" = tcp ] && podman volume rm -f "${PROJECT}_run" >/dev/null 2>&1 || true
  [ -n "$TMP_DIR" ] && rm -rf "$TMP_DIR"
  [ "$TMP_RUN_DIR" -eq 1 ] && rm -rf "$RUN_DIR"
  exit "$status"
}
trap cleanup EXIT

# Build pinshuo-cli (used only as the smoke test client).
echo "== Building pinshuo-cli"
(cd "$REPO_DIR" && cargo build --locked -p pinshuo-cli >&2)
CLI="$REPO_DIR/target/debug/pinshuo-cli"
[ -x "$CLI" ] || fail "$CLI not found"

# Call the CLI; the results go into CLI_OUT / CLI_CODE / CLI_ERR.
run_cli() {
  set +e
  CLI_OUT=$("$CLI" --address "$ADDRESS" "$@" 2>"$RUN_DIR/cli.err")
  CLI_CODE=$?
  set -e
  CLI_ERR=$(cat "$RUN_DIR/cli.err")
}

# Poll status until the exit code equals the expected value; return 1 on timeout.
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

echo "== Starting the Gateway and the Wanxiang backend (compose up)"
# Does not force a rebuild by default: compose builds when the image is missing. After changing code, force a rebuild with PINSHUO_SMOKE_BUILD=1.
if [ "${PINSHUO_SMOKE_BUILD:-0}" = "1" ]; then
  compose up -d --build >&2
else
  compose up -d >&2
fi

if [ "$TRANSPORT" = tcp ]; then
  echo "== 0. Port is mapped only to the host's 127.0.0.1"
  # The frontend protocol has no authentication: mapping to another address (0.0.0.0 or a LAN address) would expose the typed input.
  mapping=$(podman port "$GATEWAY_CONTAINER" 7001/tcp 2>&1) || fail "Cannot find the Gateway port mapping: $mapping"
  echo "$mapping"
  [ "$(printf '%s\n' "$mapping" | grep -c .)" -eq 1 ] && printf '%s\n' "$mapping" | grep -qx "127.0.0.1:$GATEWAY_PORT" \
    || fail "The Gateway port should be mapped only to 127.0.0.1:$GATEWAY_PORT; actual: $mapping"
fi

echo "== 1. Status is available"
wait_for_status 0 || { echo "$CLI_OUT"; echo "$CLI_ERR" >&2; fail "Status did not become available within ${WAIT_SECONDS} seconds (exit code $CLI_CODE)"; }
echo "$CLI_OUT"

echo "== 2. Type ni and get candidates"
run_cli type ni
[ "$CLI_CODE" -eq 0 ] || fail "type exit code $CLI_CODE: $CLI_ERR"
echo "$CLI_OUT"
last_line=$(printf '%s\n' "$CLI_OUT" | tail -1)
printf '%s\n' "$last_line" | grep -qE 'candidates=[^ ]' || fail "No candidates after typing ni"
if [ "$USE_FIXTURE" -eq 1 ]; then
  printf '%s\n' "$last_line" | grep -qE 'candidates=你,' || fail "With the test scheme, the first candidate for ni should be 你"
fi

echo "== 3. Pick and commit"
run_cli pick ni --index 0
[ "$CLI_CODE" -eq 0 ] || fail "pick exit code $CLI_CODE: $CLI_ERR"
echo "$CLI_OUT"
pick_line=$(printf '%s\n' "$CLI_OUT" | tail -1)
printf '%s\n' "$pick_line" | grep -qE 'outcome=committed .*commit=[^ ]' || fail "No committed text after picking"
if [ "$USE_FIXTURE" -eq 1 ]; then
  printf '%s\n' "$pick_line" | grep -qE ' commit=你 ' || fail "With the test scheme, the committed text should be 你"
fi

echo "== 4. Status is unavailable after the backend stops"
podman stop --time 15 "$BACKEND_CONTAINER" >/dev/null
wait_for_status 3 || { echo "$CLI_OUT"; echo "$CLI_ERR" >&2; fail "Status did not become unavailable within ${WAIT_SECONDS} seconds after the backend stopped (exit code $CLI_CODE)"; }
echo "$CLI_OUT"
run_cli type ni
[ "$CLI_CODE" -eq 3 ] || fail "type exit code after the backend stopped should be 3, actual $CLI_CODE: $CLI_ERR"
echo "type exit code 3 (pinyin unavailable), as expected"

echo "== 5. Status is available after the backend recovers"
podman start "$BACKEND_CONTAINER" >/dev/null
wait_for_status 0 || { echo "$CLI_OUT"; echo "$CLI_ERR" >&2; fail "Status did not become available within ${WAIT_SECONDS} seconds after the backend recovered (exit code $CLI_CODE)"; }
echo "$CLI_OUT"
run_cli type ni
[ "$CLI_CODE" -eq 0 ] || fail "type exit code after the backend recovered $CLI_CODE: $CLI_ERR"
last_line=$(printf '%s\n' "$CLI_OUT" | tail -1)
printf '%s\n' "$last_line" | grep -qE 'candidates=[^ ]' || fail "No candidates after typing ni once the backend recovered"

echo "Smoke test passed: status available → candidates on input → pick and commit → unavailable after backend stops → available after backend recovers"
