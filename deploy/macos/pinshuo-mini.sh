#!/usr/bin/env bash
# Pinshuo mini on macOS: builds the two container images from this repository, runs them (Wanxiang backend + Gateway on a loopback TCP port)
# and installs the input method (PinshuoMini.app) for the current user. Run it from a clone of the repository; it is not part of the releases.
#
# Usage: deploy/macos/pinshuo-mini.sh <command> [options]
#
# Commands:
#   install     Build the images if they are missing, start the containers, build and install PinshuoMini.app
#   frontend    Build and install PinshuoMini.app only
#   build       Build the images (tag :local)
#   up          Create and start both containers (does nothing if they are already running)
#   down        Stop and remove both containers, keep the user dictionary (volume)
#   restart     down, then up
#   status      Containers, Gateway and input method; exit code 0 when pinyin is available
#   logs [gateway|wanxiang] [options for the runtime's logs, e.g. -f]
#   uninstall   Remove the containers and the input method; --purge also deletes the user dictionary and the local images
#
# Options (install and up remember --runtime, --wanxiang-dir, --schema, --port and --version):
#   --runtime docker|podman   Default: docker (Docker Desktop, OrbStack, Colima) if it answers, otherwise podman
#   --wanxiang-dir DIR        Use Wanxiang data from DIR (mounted read-only). build then leaves the data out of the image (saves about 400 MB of download)
#   --schema ID               Scheme ID (default: wanxiang)
#   --port N                  Loopback port of the Gateway (default: 7001)
#   --version X.Y.Z|local     Image tag. Default local (built by this script). A version number pulls the published images, which are built for x86_64 only
#   --purge                   With uninstall
#   --no-wait                 After up, do not wait for the Gateway to be ready
#   --dry-run                 Print the commands that would change the system, run none of them
#   -h, --help                Show this help
#
# Environment (all optional): PINSHUO_GATEWAY_IMAGE, PINSHUO_WANXIANG_IMAGE, PINSHUO_WAIT_SECONDS (default 600),
# PINSHUO_WANXIANG_MEMORY (default 2g).
#
# Notes:
#   - The Gateway protocol has no authentication. The port is published on 127.0.0.1 only; do not publish it on any other address.
#   - It installs no container runtime and no Rust toolchain.
#   - Containers and volumes start with pinshuo-mini. The containers restart with the container runtime; the runtime itself must be set to start at login.
#   - Written for the bash 3.2 that macOS ships.
set -euo pipefail

GATEWAY_CONTAINER=pinshuo-mini-gateway
BACKEND_CONTAINER=pinshuo-mini-wanxiang
# The same volume names as deploy/compose.tcp.yaml (project pinshuo-mini), so both ways use one user dictionary.
RUN_VOLUME=pinshuo-mini_run
USER_VOLUME=pinshuo-mini_wanxiang-user
REGISTRY=ghcr.io/pinshuo-org
DATA_LABEL=io.pinshuo-mini.wanxiang-data

SELF="${BASH_SOURCE[0]}"
REPO=$(cd -- "$(dirname -- "$SELF")/../.." && pwd)
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/pinshuo-mini"
SETTINGS_FILE="$CONFIG_DIR/macos.conf"
GATEWAY_CONFIG="$CONFIG_DIR/gateway.toml"
FRONTEND_FILE="$CONFIG_DIR/frontend.toml"
APP="$HOME/Library/Input Methods/PinshuoMini.app"

say() { printf '%s\n' "$*"; }
step() { printf '\n== %s\n' "$*"; }
warn() { printf 'Warning: %s\n' "$*" >&2; }
die() { printf 'Error: %s\n' "$*" >&2; exit 1; }

DRY_RUN=0
act() {
  if [ "$DRY_RUN" = 1 ]; then
    printf '[dry-run]'
    printf ' %q' "$@"
    printf '\n'
  else
    "$@"
  fi
}
act_q() {
  if [ "$DRY_RUN" = 1 ]; then act "$@"; else "$@" >/dev/null; fi
}

usage() { sed -n '2,/^set -euo/p' "$SELF" | sed '$d' | sed 's/^# \{0,1\}//'; }

# ---------- Arguments and settings ----------

CMD="" ARGS=()
OPT_RUNTIME="" OPT_WANXIANG_DIR="" OPT_SCHEMA="" OPT_PORT="" OPT_VERSION=""
PURGE=0 NO_WAIT=0

parse_args() {
  while [ "$#" -gt 0 ]; do
    # Arguments after logs go to the runtime's logs unchanged.
    if [ "$CMD" = logs ]; then ARGS=(${ARGS[@]+"${ARGS[@]}"} "$@"); break; fi
    case "$1" in
      -h|--help) usage; exit 0 ;;
      --runtime) [ "$#" -ge 2 ] || die "--runtime needs a value"; OPT_RUNTIME="$2"; shift 2 ;;
      --wanxiang-dir) [ "$#" -ge 2 ] || die "--wanxiang-dir needs a value"; OPT_WANXIANG_DIR="$2"; shift 2 ;;
      --schema) [ "$#" -ge 2 ] || die "--schema needs a value"; OPT_SCHEMA="$2"; shift 2 ;;
      --port) [ "$#" -ge 2 ] || die "--port needs a value"; OPT_PORT="$2"; shift 2 ;;
      --version) [ "$#" -ge 2 ] || die "--version needs a value"; OPT_VERSION="${2#v}"; shift 2 ;;
      --purge) PURGE=1; shift ;;
      --no-wait) NO_WAIT=1; shift ;;
      --dry-run) DRY_RUN=1; shift ;;
      -*) die "unknown option $1 (see --help)" ;;
      *) if [ -z "$CMD" ]; then CMD="$1"; else ARGS=(${ARGS[@]+"${ARGS[@]}"} "$1"); fi; shift ;;
    esac
  done
}

SAVED_RUNTIME="" SAVED_WANXIANG_DIR="" SAVED_SCHEMA="" SAVED_PORT="" SAVED_VERSION=""

load_settings() {
  [ -f "$SETTINGS_FILE" ] || return 0
  local k v
  while IFS='=' read -r k v; do
    case "$k" in
      RUNTIME|WANXIANG_DIR|SCHEMA|PORT|VERSION) printf -v "SAVED_$k" '%s' "$v" ;;
    esac
  done <"$SETTINGS_FILE"
}

save_settings() {
  if [ "$DRY_RUN" = 1 ]; then say "[dry-run] write $SETTINGS_FILE"; return 0; fi
  mkdir -p "$CONFIG_DIR"
  printf 'RUNTIME=%s\nWANXIANG_DIR=%s\nSCHEMA=%s\nPORT=%s\nVERSION=%s\n' \
    "$RT" "$WANXIANG_DIR" "$SCHEMA" "$PORT" "$VERSION" >"$SETTINGS_FILE"
}

resolve_settings() {
  RUNTIME_SETTING="${OPT_RUNTIME:-$SAVED_RUNTIME}"
  WANXIANG_DIR="${OPT_WANXIANG_DIR:-$SAVED_WANXIANG_DIR}"
  SCHEMA="${OPT_SCHEMA:-${SAVED_SCHEMA:-wanxiang}}"
  PORT="${OPT_PORT:-${SAVED_PORT:-7001}}"
  VERSION="${OPT_VERSION:-${SAVED_VERSION:-local}}"
  WAIT_SECONDS="${PINSHUO_WAIT_SECONDS:-600}"
  MEMORY="${PINSHUO_WANXIANG_MEMORY:-2g}"
  case "$RUNTIME_SETTING" in ""|docker|podman) ;; *) die "--runtime must be docker or podman, got: $RUNTIME_SETTING" ;; esac
  case "$PORT" in ''|*[!0-9]*) die "--port must be a number, got: $PORT" ;; esac
  if [ "$VERSION" = local ]; then
    GATEWAY_IMAGE="${PINSHUO_GATEWAY_IMAGE:-pinshuo-mini-gateway:local}"
    BACKEND_IMAGE="${PINSHUO_WANXIANG_IMAGE:-pinshuo-mini-backend-wanxiang:local}"
  else
    GATEWAY_IMAGE="${PINSHUO_GATEWAY_IMAGE:-$REGISTRY/pinshuo-mini-gateway:$VERSION}"
    BACKEND_IMAGE="${PINSHUO_WANXIANG_IMAGE:-$REGISTRY/pinshuo-mini-backend-wanxiang:$VERSION}"
  fi
  if [ -n "$WANXIANG_DIR" ]; then
    [ -d "$WANXIANG_DIR" ] || die "--wanxiang-dir is not a directory: $WANXIANG_DIR"
    WANXIANG_DIR=$(cd -- "$WANXIANG_DIR" && pwd)
    [ -f "$WANXIANG_DIR/$SCHEMA.schema.yaml" ] || die "$WANXIANG_DIR has no $SCHEMA.schema.yaml"
  fi
}

# ---------- Checks ----------

RT=""

need_mac() {
  [ "$(uname -s)" = Darwin ] || die "this script is for macOS; on Linux use deploy/pinshuo-mini.sh"
  [ "$(id -u)" != 0 ] || die "do not run as root: the input method is installed for the current user"
}

need_runtime() {
  need_mac
  if [ -n "$RUNTIME_SETTING" ]; then RT="$RUNTIME_SETTING"
  elif command -v docker >/dev/null 2>&1 && docker info >/dev/null 2>&1; then RT=docker
  elif command -v podman >/dev/null 2>&1 && podman info >/dev/null 2>&1; then RT=podman
  else die "no container runtime answers. Start Docker Desktop, OrbStack or Colima (colima start), or run podman machine start."
  fi
  "$RT" info >/dev/null 2>&1 || die "cannot reach $RT: start it, then run this again"
}

container_running() { [ "$("$RT" inspect -f '{{.State.Running}}' "$1" 2>/dev/null || true)" = true ]; }
container_exists() { "$RT" container inspect "$1" >/dev/null 2>&1; }
volume_exists() { "$RT" volume inspect "$1" >/dev/null 2>&1; }
image_exists() { "$RT" image inspect "$1" >/dev/null 2>&1; }
have_images() { image_exists "$GATEWAY_IMAGE" && image_exists "$BACKEND_IMAGE"; }

# ---------- Images ----------

# Runs one image build. The Containerfiles need BuildKit. Without the buildx plugin on the Mac, Colima's virtual machine has one and sees
# the repository under the same path.
image_build() {
  if [ "$RT" = docker ] && ! docker buildx version >/dev/null 2>&1; then
    local context
    context=$(docker context show 2>/dev/null || true)
    case "$context" in
      colima) act colima ssh -- docker build "$@" ;;
      colima-*) act colima ssh --profile "${context#colima-}" -- docker build "$@" ;;
      *) die "docker has no buildx plugin, which the build needs: brew install docker-buildx (then follow its caveats)" ;;
    esac
  else
    act "$RT" build "$@"
  fi
}

cmd_build() {
  need_runtime
  [ "$VERSION" = local ] || die "build makes the :local images; add --version local"
  local data=bundled
  [ -z "$WANXIANG_DIR" ] || data=none
  step "Building the images for this machine (Wanxiang data: $data)"
  image_build -f "$REPO/gateway/Containerfile" -t "$GATEWAY_IMAGE" "$REPO"
  image_build -f "$REPO/backends/wanxiang/Containerfile" --build-arg "WANXIANG_DATA=$data" --label "$DATA_LABEL=$data" -t "$BACKEND_IMAGE" "$REPO"
}

ensure_images() {
  have_images && return 0
  if [ "$VERSION" = local ]; then
    cmd_build
  else
    step "Pulling the published images ($VERSION)"
    [ "$(uname -m)" = x86_64 ] || warn "the published images are x86_64 only; on this Mac they run emulated or not at all. --version local builds native ones."
    act "$RT" pull "$BACKEND_IMAGE"
    act "$RT" pull "$GATEWAY_IMAGE"
  fi
}

# ---------- Containers ----------

write_gateway_config() {
  if [ "$DRY_RUN" = 1 ]; then say "[dry-run] write $GATEWAY_CONFIG"; return 0; fi
  mkdir -p "$CONFIG_DIR"
  # The same as deploy/gateway.tcp.example.toml.
  cat >"$GATEWAY_CONFIG" <<'EOF'
# Written by deploy/macos/pinshuo-mini.sh on every up. 0.0.0.0 is inside the container; the port is published on the Mac's 127.0.0.1 only.
[gateway]
listen = "tcp:0.0.0.0:7001"
allow_non_loopback = true

[[backend]]
id = "wanxiang"
address = "unix:/run/pinshuo/wanxiang.sock"
request_timeout_ms = 500
connect_timeout_ms = 1000
health_interval_ms = 1000
retry_initial_ms = 200
retry_max_ms = 5000
EOF
}

# The input method connects to tcp:127.0.0.1:7001 unless frontend.toml says otherwise.
write_frontend_config() {
  local line="gateway = \"tcp:127.0.0.1:$PORT\""
  if [ "$PORT" = 7001 ] && [ ! -f "$FRONTEND_FILE" ]; then return 0; fi
  if [ -f "$FRONTEND_FILE" ] && [ "$(cat "$FRONTEND_FILE")" = "$line" ]; then return 0; fi
  if [ "$DRY_RUN" = 1 ]; then say "[dry-run] write $FRONTEND_FILE: $line"; return 0; fi
  mkdir -p "$CONFIG_DIR"
  printf '%s\n' "$line" >"$FRONTEND_FILE"
  # The input method reads the address when it starts; macOS starts it again on the next use.
  pkill -x pinshuo-mini-macos 2>/dev/null || true
}

stop_and_remove() {
  local c
  for c in "$GATEWAY_CONTAINER" "$BACKEND_CONTAINER"; do
    if container_exists "$c"; then
      act_q "$RT" stop -t 10 "$c"
      act_q "$RT" rm -f "$c"
    fi
  done
}

gateway_status() {
  "$RT" exec "$GATEWAY_CONTAINER" pinshuo-cli --address tcp:127.0.0.1:7001 status 2>&1
}

wait_ready() {
  if [ "$DRY_RUN" = 1 ] || [ "$NO_WAIT" = 1 ]; then return 0; fi
  say "Waiting for pinyin (the first start compiles the dictionaries; up to $WAIT_SECONDS seconds)..."
  local waited=0 c
  while [ "$waited" -lt "$WAIT_SECONDS" ]; do
    for c in "$BACKEND_CONTAINER" "$GATEWAY_CONTAINER"; do
      if ! container_running "$c"; then
        "$RT" logs --tail 20 "$c" >&2 || true
        die "container $c is not running"
      fi
    done
    if gateway_status >/dev/null; then
      say "Pinyin is available (took $waited seconds)."
      return 0
    fi
    sleep 2
    waited=$((waited + 2))
  done
  "$RT" logs --tail 40 "$BACKEND_CONTAINER" >&2 || true
  die "pinyin is still not available after $WAIT_SECONDS seconds; see: deploy/macos/pinshuo-mini.sh logs wanxiang"
}

cmd_up() {
  need_runtime
  step "Starting the Wanxiang backend and the Gateway"
  if container_running "$GATEWAY_CONTAINER" && container_running "$BACKEND_CONTAINER"; then
    say "Both containers are already running (restart applies new settings)."
    return 0
  fi
  ensure_images
  if [ -z "$WANXIANG_DIR" ] && [ "$("$RT" image inspect -f "{{index .Config.Labels \"$DATA_LABEL\"}}" "$BACKEND_IMAGE" 2>/dev/null || true)" = none ]; then
    die "$BACKEND_IMAGE was built without Wanxiang data: add --wanxiang-dir DIR, or run build again without it"
  fi
  stop_and_remove
  if nc -z 127.0.0.1 "$PORT" >/dev/null 2>&1; then die "port $PORT on 127.0.0.1 is already in use: choose another with --port"; fi
  write_gateway_config
  volume_exists "$RUN_VOLUME" || act_q "$RT" volume create "$RUN_VOLUME"
  volume_exists "$USER_VOLUME" || act_q "$RT" volume create "$USER_VOLUME"

  local common=(--detach --restart unless-stopped --stop-signal SIGINT -v "$RUN_VOLUME:/run/pinshuo")
  case "$RT" in
    podman) common=("${common[@]}" --security-opt label=disable --log-driver k8s-file --log-opt max-size=10mb) ;;
    docker) common=("${common[@]}" --log-opt max-size=10m --log-opt max-file=2) ;;
  esac
  # A socket left by a crash or kill makes the next start fail, so it is removed first.
  local backend_script='rm -f /run/pinshuo/wanxiang.sock && exec /usr/local/bin/pinshuo-backend-wanxiang "$@"'

  local backend=("${common[@]}" --name "$BACKEND_CONTAINER" --init --memory "$MEMORY" --memory-swap "$MEMORY"
    -v "$USER_VOLUME:/var/lib/pinshuo/wanxiang" --entrypoint /bin/sh)
  [ -z "$WANXIANG_DIR" ] || backend=("${backend[@]}" -v "$WANXIANG_DIR:/var/lib/pinshuo/wanxiang-data:ro")
  backend=("${backend[@]}" "$BACKEND_IMAGE" -c "$backend_script" pinshuo-backend-wanxiang
    --listen unix:/run/pinshuo/wanxiang.sock --engine-id wanxiang --schema "$SCHEMA"
    --user-data-dir /var/lib/pinshuo/wanxiang --shared-data-dir /var/lib/pinshuo/wanxiang-data)

  # Published on the loopback address only: the protocol has no authentication.
  local gateway=("${common[@]}" --name "$GATEWAY_CONTAINER" --memory 256m --memory-swap 256m
    -p "127.0.0.1:$PORT:7001" -v "$GATEWAY_CONFIG:/etc/pinshuo/gateway.toml:ro" "$GATEWAY_IMAGE" --config /etc/pinshuo/gateway.toml)

  act_q "$RT" run "${backend[@]}"
  act_q "$RT" run "${gateway[@]}"
  write_frontend_config
  save_settings
  wait_ready
}

cmd_down() {
  need_runtime
  step "Stopping the containers"
  stop_and_remove
  say "The user dictionary is kept in volume $USER_VOLUME."
}

cmd_status() {
  need_runtime
  local c ok=0
  for c in "$BACKEND_CONTAINER" "$GATEWAY_CONTAINER"; do
    if container_running "$c"; then
      printf '%-24s running  %s\n' "$c" "$("$RT" inspect -f '{{.Config.Image}}' "$c")"
    else
      printf '%-24s not running\n' "$c"
      ok=1
    fi
  done
  printf '%-24s tcp:127.0.0.1:%s\n' "Gateway address" "$PORT"
  if [ -d "$APP" ]; then printf '%-24s %s\n' "Input method" "$APP"; else printf '%-24s not installed\n' "Input method"; fi
  if container_running "$GATEWAY_CONTAINER"; then gateway_status || ok=1; fi
  return "$ok"
}

cmd_logs() {
  need_runtime
  case "${1:-}" in
    gateway) shift; "$RT" logs "$@" "$GATEWAY_CONTAINER" ;;
    wanxiang|backend) shift; "$RT" logs "$@" "$BACKEND_CONTAINER" ;;
    *) "$RT" logs "$@" "$GATEWAY_CONTAINER"; say "---- wanxiang ----"; "$RT" logs "$@" "$BACKEND_CONTAINER" ;;
  esac
}

# ---------- Input method ----------

need_cargo() {
  command -v cargo >/dev/null 2>&1 || die "cargo is not in PATH; install Rust with rustup (https://rustup.rs), then run this again"
}

cmd_frontend() {
  need_mac
  need_cargo
  step "Building and installing PinshuoMini.app"
  act "$REPO/frontends/macos/scripts/install-dev.sh"
  say "Next: add \"Pinshuo mini Pinyin\" in System Settings → Keyboard → Input Sources (under Chinese, Simplified) if it is not in the input menu,"
  say "switch to it and type nihao in TextEdit. If it is not listed yet, log out and back in."
}

cmd_uninstall() {
  need_runtime
  step "Uninstalling"
  stop_and_remove
  if volume_exists "$RUN_VOLUME"; then act_q "$RT" volume rm -f "$RUN_VOLUME"; fi
  act "$REPO/frontends/macos/scripts/uninstall.sh"
  act rm -f "$SETTINGS_FILE" "$GATEWAY_CONFIG" "$FRONTEND_FILE"
  if [ "$PURGE" = 1 ]; then
    if volume_exists "$USER_VOLUME"; then act_q "$RT" volume rm -f "$USER_VOLUME"; fi
    if image_exists "$GATEWAY_IMAGE"; then act_q "$RT" rmi "$GATEWAY_IMAGE"; fi
    if image_exists "$BACKEND_IMAGE"; then act_q "$RT" rmi "$BACKEND_IMAGE"; fi
    say "Deleted the user dictionary and the images."
  else
    say "Kept the user dictionary volume $USER_VOLUME and the images (uninstall --purge deletes them)."
  fi
}

main() {
  parse_args "$@"
  [ -n "$CMD" ] || { usage; exit 2; }
  load_settings
  resolve_settings
  case "$CMD" in
    install) need_runtime; need_cargo; cmd_up; cmd_frontend ;;
    frontend) cmd_frontend ;;
    build) cmd_build ;;
    up) cmd_up ;;
    down) cmd_down ;;
    restart) need_runtime; ensure_images; cmd_down; cmd_up ;;
    status) cmd_status ;;
    logs) cmd_logs ${ARGS[@]+"${ARGS[@]}"} ;;
    uninstall) cmd_uninstall ;;
    help) usage ;;
    *) die "unknown command $CMD (see --help)" ;;
  esac
}

main "$@"
