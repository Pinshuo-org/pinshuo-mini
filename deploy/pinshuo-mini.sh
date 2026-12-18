#!/usr/bin/env bash
# Pinshuo mini one-command deploy script (Linux, rootless podman or docker; does not need podman.socket, podman compose or docker compose).
#
# Install everything with one command (input method frontend + Gateway + Wanxiang backend; the Wanxiang data is already in the image):
#   curl -fsSL https://github.com/Pinshuo-org/pinshuo-mini/releases/latest/download/pinshuo-mini.sh | bash -s -- install
# Or download first, verify the checksum (SHA256SUMS is in the same release), then run:
#   bash pinshuo-mini.sh install
#
# Usage: pinshuo-mini.sh <command> [options]
#
# Commands:
#   install     Check the environment → pull the images and start the Gateway and Wanxiang backend → install the input method frontend → install this script as ~/.local/bin/pinshuo-mini
#   frontend    Install only the input method frontend (option --frontend; for an existing backend, or to reinstall the frontend)
#   up          Start both containers (does nothing if they are already running)
#   down        Stop and remove both containers, keep the user dictionary (volume)
#   restart     down, then up
#   status      Status of the containers and the Gateway; exit code 0 when pinyin is available
#   logs [gateway|wanxiang] [options for the container runtime's logs, e.g. -f]
#   doctor      Check the environment, containers, Gateway and frontend one by one, and suggest fixes
#   update      Pull new images and recreate the containers (the frontend is updated with the distribution's package manager)
#   build       Build the images from source (run inside the repo; tag :local); then start them with --local
#   autostart on|off|status   Start at login (systemd user service)
#   uninstall   Stop the containers, remove autostart, delete the script and config; --purge also deletes the user dictionary volume and the images
#   version     Versions of the script and the images
#
# Options:
#   --runtime podman|docker       Container runtime to use. Default: podman if installed, otherwise docker; if both are installed and you want docker, specify it
#   --frontend fcitx5|ibus|none   Frontend to install. Default: fcitx5 if installed on this machine, otherwise IBus if installed, otherwise only the backend
#   --version X.Y.Z|latest        Image tag (see DEFAULT_VERSION; the script in a release already has the release version number)
#   --wanxiang-dir DIR            Use your own Wanxiang data (mounted read-only), overriding the one in the image. It must contain <scheme>.schema.yaml
#   --schema ID                   Scheme ID (default: wanxiang)
#   --gateway-config FILE         Use your own Gateway config (mounted read-only), overriding the example in the image
#   --local                       Use the images built on this machine (pinshuo-mini-*:local), do not pull
#   --autostart                   Also enable start at login during install
#   --purge                       During uninstall, also delete the user dictionary and the images
#   --save                        Record --runtime, --version, --wanxiang-dir, --schema, --gateway-config and --local in the config
#                                 (install and update always record them)
#   --no-wait                     After up, do not wait for the Gateway to be ready
#   --dry-run                     Only print the commands that would change the system (pull images, start containers, install packages, write files), do not run them
#   -h, --help                    Show this help
#
# Environment variables (all have defaults):
#   PINSHUO_RUNTIME (podman or docker)  PINSHUO_VERSION  PINSHUO_REGISTRY (default ghcr.io/pinshuo-org)  PINSHUO_GATEWAY_IMAGE  PINSHUO_WANXIANG_IMAGE
#   PINSHUO_RUN_DIR (socket directory, default $XDG_RUNTIME_DIR/pinshuo-mini)  PINSHUO_WAIT_SECONDS (wait for ready, default 240)
#   PINSHUO_WANXIANG_MEMORY (memory limit of the Wanxiang backend, default 2g)
#   PINSHUO_WANXIANG_DATA (used by build: bundled or none)
#
# What it does and does not do:
#   - It does not touch the input method process. After the frontend is installed, restart fcitx5 or IBus yourself and add the input method (see the hints printed at the end).
#   - It uses sudo only to install and remove distribution packages (Fedora COPR, Debian/Ubuntu APT sources); every command is printed before it runs.
#   - Containers, volumes and the socket directory have the pinshuo-mini prefix, separate from the full Pinshuo, so they can run at the same time.
#   - podman and docker each have their own containers and volumes that do not share data: before switching runtimes, run down with the old one first. The user dictionary is not moved along.
#   - docker requires the current user to use it directly (in the docker group, or with rootless docker). Do not run this script with sudo.
#   - Windows does not use this script: use the installer from the release, then start the TCP version as described in deploy/README.md.

set -euo pipefail

DEFAULT_VERSION="latest" # release-stamp: set to the release version number by release.yml when publishing

REPO_URL="https://github.com/Pinshuo-org/pinshuo-mini"
APT_URL="https://pinshuo-org.github.io/pinshuo-mini"
COPR_PROJECT="newbe36524/pinshuo-mini"

GATEWAY_CONTAINER=pinshuo-mini-gateway
BACKEND_CONTAINER=pinshuo-mini-wanxiang
# Same name as the named volume in deploy/compose.yaml (project name pinshuo-mini + volume name wanxiang-user), so the two ways do not keep two copies of the dictionary.
USER_VOLUME=pinshuo-mini_wanxiang-user
GATEWAY_IMAGE_NAME=pinshuo-mini-gateway
BACKEND_IMAGE_NAME=pinshuo-mini-backend-wanxiang
GATEWAY_SOCKET_IN_CONTAINER=/run/pinshuo/gateway.sock

SELF="${BASH_SOURCE[0]:-}"
CONFIG_HOME="${XDG_CONFIG_HOME:-$HOME/.config}"
CONFIG_DIR="$CONFIG_HOME/pinshuo-mini"
CONFIG_FILE="$CONFIG_DIR/config"
BIN_DIR="${PINSHUO_BIN_DIR:-$HOME/.local/bin}"
BIN="$BIN_DIR/pinshuo-mini"
UNIT_DIR="$CONFIG_HOME/systemd/user"
UNIT_FILE="$UNIT_DIR/pinshuo-mini.service"

# ---------- Output ----------

QUIET=0
say() { [ "$QUIET" = 1 ] || printf '%s\n' "$*"; }
step() { [ "$QUIET" = 1 ] || printf '\n== %s\n' "$*"; }
warn() { printf 'Warning: %s\n' "$*" >&2; }
die() { printf 'Error: %s\n' "$*" >&2; exit 1; }

DRY_RUN=0
# Every command that changes the system goes through this: with --dry-run it only prints.
act() {
  if [ "$DRY_RUN" = 1 ]; then
    printf '[dry-run]'
    printf ' %q' "$@"
    printf '\n'
  else
    "$@"
  fi
}
# Same as act, but drops stdout when running (podman run prints the container ID); with --dry-run the command is still printed.
act_q() {
  if [ "$DRY_RUN" = 1 ]; then act "$@"; else "$@" >/dev/null; fi
}
# Commands that need root: print them, then run them with sudo.
priv() {
  if [ "$DRY_RUN" = 1 ]; then
    printf '[dry-run] sudo'
    printf ' %q' "$@"
    printf '\n'
  elif [ "$(id -u)" = 0 ]; then
    # root (for example when installing the frontend in a container) does not need sudo.
    printf '+'
    printf ' %q' "$@"
    printf '\n'
    "$@"
  else
    printf '+ sudo'
    printf ' %q' "$@"
    printf '\n'
    sudo "$@"
  fi
}

# ---------- Config ----------

CFG_VERSION="" CFG_WANXIANG_DIR="" CFG_GATEWAY_CONFIG="" CFG_SCHEMA="" CFG_LOCAL="" CFG_RUNTIME=""

load_config() {
  [ -f "$CONFIG_FILE" ] || return 0
  local k v
  while IFS='=' read -r k v; do
    case "$k" in
      VERSION|WANXIANG_DIR|GATEWAY_CONFIG|SCHEMA|LOCAL|RUNTIME) printf -v "CFG_$k" '%s' "$v" ;;
    esac
  done <"$CONFIG_FILE"
}

save_config() {
  [ "$DRY_RUN" = 1 ] && { say "[dry-run] write $CONFIG_FILE"; return 0; }
  mkdir -p "$CONFIG_DIR"
  {
    echo "# Pinshuo mini deploy config, written by pinshuo-mini; only these keys are read."
    echo "VERSION=$VERSION"
    echo "WANXIANG_DIR=$WANXIANG_DIR"
    echo "GATEWAY_CONFIG=$GATEWAY_CONFIG"
    echo "SCHEMA=$SCHEMA"
    echo "LOCAL=$LOCAL"
    echo "RUNTIME=${RT:-$RUNTIME_SETTING}"
  } >"$CONFIG_FILE"
}

# Precedence: command line > environment variables > config file > defaults. The command line is applied again after parse_args.
resolve_settings() {
  RUNTIME_SETTING="${OPT_RUNTIME:-${PINSHUO_RUNTIME:-$CFG_RUNTIME}}"
  case "$RUNTIME_SETTING" in ""|podman|docker) ;; *) die "Container runtime must be podman or docker, got: $RUNTIME_SETTING" ;; esac
  VERSION="${OPT_VERSION:-${PINSHUO_VERSION:-${CFG_VERSION:-$DEFAULT_VERSION}}}"
  WANXIANG_DIR="${OPT_WANXIANG_DIR:-${PINSHUO_WANXIANG_DIR:-$CFG_WANXIANG_DIR}}"
  GATEWAY_CONFIG="${OPT_GATEWAY_CONFIG:-${PINSHUO_GATEWAY_CONFIG:-$CFG_GATEWAY_CONFIG}}"
  SCHEMA="${OPT_SCHEMA:-${PINSHUO_WANXIANG_SCHEMA:-${CFG_SCHEMA:-wanxiang}}}"
  LOCAL="${OPT_LOCAL:-${CFG_LOCAL:-0}}"
  REGISTRY="${PINSHUO_REGISTRY:-ghcr.io/pinshuo-org}"
  RUN_DIR="${PINSHUO_RUN_DIR:-${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/pinshuo-mini}"
  WAIT_SECONDS="${PINSHUO_WAIT_SECONDS:-240}"
  BACKEND_MEMORY="${PINSHUO_WANXIANG_MEMORY:-2g}"
  if [ "$LOCAL" = 1 ]; then
    GATEWAY_IMAGE="${PINSHUO_GATEWAY_IMAGE:-$GATEWAY_IMAGE_NAME:local}"
    BACKEND_IMAGE="${PINSHUO_WANXIANG_IMAGE:-$BACKEND_IMAGE_NAME:local}"
  else
    GATEWAY_IMAGE="${PINSHUO_GATEWAY_IMAGE:-$REGISTRY/$GATEWAY_IMAGE_NAME:$VERSION}"
    BACKEND_IMAGE="${PINSHUO_WANXIANG_IMAGE:-$REGISTRY/$BACKEND_IMAGE_NAME:$VERSION}"
  fi
  if [ -n "$WANXIANG_DIR" ]; then
    [ -d "$WANXIANG_DIR" ] || die "--wanxiang-dir is not a directory: $WANXIANG_DIR"
    WANXIANG_DIR=$(cd -- "$WANXIANG_DIR" && pwd)
    [ -f "$WANXIANG_DIR/$SCHEMA.schema.yaml" ] || die "$WANXIANG_DIR has no $SCHEMA.schema.yaml"
  fi
  if [ -n "$GATEWAY_CONFIG" ]; then
    [ -f "$GATEWAY_CONFIG" ] || die "--gateway-config is not a file: $GATEWAY_CONFIG"
    GATEWAY_CONFIG=$(cd -- "$(dirname -- "$GATEWAY_CONFIG")" && pwd)/$(basename -- "$GATEWAY_CONFIG")
  fi
}

# ---------- Environment checks ----------

need_linux() {
  [ "$(uname -s)" = Linux ] || die "This script only supports Linux. On Windows, use the installer from the release, then start the TCP version as described in deploy/README.md."
}

# Container runtime: RT is the command name (podman or docker), RT_ROOTLESS is 1 for rootless, 0 when the daemon runs as root (only docker can).
RT="" RT_ROOTLESS=1

detect_runtime() {
  case "$RUNTIME_SETTING" in
    podman|docker) RT="$RUNTIME_SETTING" ;;
    *)
      if command -v podman >/dev/null 2>&1; then RT=podman
      elif command -v docker >/dev/null 2>&1; then RT=docker
      else die "podman or docker not found. Fedora: sudo dnf install podman; Debian/Ubuntu: sudo apt install podman."
      fi
      ;;
  esac
}

runtime_install_hint() {
  case "$RT" in
    podman) echo "Fedora: sudo dnf install podman; Debian/Ubuntu: sudo apt install podman" ;;
    *) echo "For installation see https://docs.docker.com/engine/install/ ; after installing, let the current user use it, or switch to rootless docker" ;;
  esac
}

need_runtime() {
  need_linux
  [ "$(id -u)" != 0 ] || die "Do not run as root: containers use rootless podman or the current user's docker; the script calls sudo itself where the frontend needs it."
  detect_runtime
  command -v "$RT" >/dev/null 2>&1 || die "$RT not found. $(runtime_install_hint)."
  case "$RT" in
    podman)
      local major
      major=$(podman --version | sed -n 's/^podman version \([0-9]*\)\..*/\1/p')
      [ "${major:-0}" -ge 4 ] || die "podman is too old ($(podman --version)); 4.x or newer is required."
      [ "$(podman info --format '{{.Host.Security.Rootless}}' 2>/dev/null)" = true ] \
        || die "podman is not in rootless mode. Run as a normal user, and make sure this user is listed in /etc/subuid and /etc/subgid."
      RT_ROOTLESS=1
      ;;
    docker)
      if docker --version 2>/dev/null | grep -qi podman; then
        die "The docker command here is a compatibility shell for podman (podman-docker). Use --runtime podman."
      fi
      docker info >/dev/null 2>&1 \
        || die "Cannot connect to docker: the daemon is not running, or the current user has no permission (log out and back in after joining the docker group, or switch to rootless docker)."
      case "$(docker info --format '{{.SecurityOptions}}' 2>/dev/null)" in
        *rootless*) RT_ROOTLESS=1 ;;
        *) RT_ROOTLESS=0 ;;
      esac
      ;;
  esac
}

container_running() { [ "$("$RT" inspect -f '{{.State.Running}}' "$1" 2>/dev/null || true)" = true ]; }
container_exists() { "$RT" container inspect "$1" >/dev/null 2>&1; }
volume_exists() { "$RT" volume inspect "$1" >/dev/null 2>&1; }
image_exists() { "$RT" image inspect "$1" >/dev/null 2>&1; }

# ---------- Images ----------

cmd_pull() {
  [ "$LOCAL" = 1 ] && { say "Using images built on this machine, not pulling."; return 0; }
  step "Pulling images (version $VERSION)"
  local img
  for img in "$BACKEND_IMAGE" "$GATEWAY_IMAGE"; do
    act "$RT" pull "$img" || die "Failed to pull $img: no network, the version does not exist, or this package is not public yet. You can run deploy/pinshuo-mini.sh build in the repo, then add --local to use the images built on this machine."
  done
}

have_images() {
  image_exists "$BACKEND_IMAGE" && image_exists "$GATEWAY_IMAGE"
}

cmd_build() {
  need_runtime
  if [ -z "$SELF" ] || [ ! -f "$SELF" ]; then die "build must be run from deploy/pinshuo-mini.sh in the repo."; fi
  local repo
  repo=$(cd -- "$(dirname -- "$SELF")/.." && pwd)
  if [ ! -f "$repo/gateway/Containerfile" ] || [ ! -f "$repo/backends/wanxiang/Containerfile" ]; then
    die "$repo is not the root of the Pinshuo mini repo."
  fi
  local data="${PINSHUO_WANXIANG_DATA:-bundled}"
  step "Building images (Wanxiang data: $data)"
  act "$RT" build -f "$repo/backends/wanxiang/Containerfile" --build-arg "WANXIANG_DATA=$data" -t "$BACKEND_IMAGE_NAME:local" "$repo"
  act "$RT" build -f "$repo/gateway/Containerfile" -t "$GATEWAY_IMAGE_NAME:local" "$repo"
  say "Build complete. Start with the local images: pinshuo-mini.sh up --local"
}

# ---------- Containers ----------

NO_WAIT=0

stop_and_remove() {
  local c
  for c in "$GATEWAY_CONTAINER" "$BACKEND_CONTAINER"; do
    if container_exists "$c"; then
      act "$RT" stop -t 10 "$c" >/dev/null 2>&1 || true
      act_q "$RT" rm -f "$c"
    fi
  done
}

cmd_down() {
  need_runtime
  step "Stopping containers"
  stop_and_remove
  say "Stopped. The user dictionary is kept in volume $USER_VOLUME."
}

gateway_status() {
  "$RT" exec "$GATEWAY_CONTAINER" pinshuo-cli --address "unix:$GATEWAY_SOCKET_IN_CONTAINER" status 2>&1
}

wait_ready() {
  [ "$DRY_RUN" = 1 ] && return 0
  [ "$NO_WAIT" = 1 ] && return 0
  say "Waiting for the Gateway to be ready (the first run deploys the Wanxiang scheme, which can take a minute or two; waiting up to ${WAIT_SECONDS} seconds)..."
  local waited=0
  while [ "$waited" -lt "$WAIT_SECONDS" ]; do
    for c in "$BACKEND_CONTAINER" "$GATEWAY_CONTAINER"; do
      if ! container_running "$c"; then
        warn "Container $c is not running. Recent logs:"
        "$RT" logs --tail 20 "$c" >&2 2>&1 || true
        return 1
      fi
    done
    if gateway_status >/dev/null; then
      say "Pinyin is available (took ${waited} seconds)."
      return 0
    fi
    sleep 2
    waited=$((waited + 2))
  done
  warn "Waited ${WAIT_SECONDS} seconds, pinyin is still not available. See the logs: pinshuo-mini logs wanxiang"
  # On timeout, print the recent backend logs directly: the reason the backend failed (for example, the user data directory is not writable) is only written to its stderr.
  warn "Recent backend logs:"
  "$RT" logs --tail 40 "$BACKEND_CONTAINER" >&2 2>&1 || true
  gateway_status >&2 || true
  return 1
}

cmd_up() {
  need_runtime
  step "Starting the Gateway and the Wanxiang backend"
  if container_running "$GATEWAY_CONTAINER" && container_running "$BACKEND_CONTAINER"; then
    say "Both containers are already running."
    return 0
  fi
  if ! have_images; then
    if [ "$LOCAL" = 1 ]; then
      die "No $GATEWAY_IMAGE_NAME:local and $BACKEND_IMAGE_NAME:local on this machine. First run: pinshuo-mini.sh build"
    fi
    cmd_pull
  fi
  stop_and_remove
  act mkdir -p -m 0700 "$RUN_DIR"
  if ! volume_exists "$USER_VOLUME"; then
    act_q "$RT" volume create "$USER_VOLUME"
    # Docker daemon running as root: the container runs as your uid, and a new volume is owned by uid 1000 (from the image) by default; change it if your uid is not 1000.
    if [ "$RT" = docker ] && [ "$RT_ROOTLESS" = 0 ] && [ "$(id -u)" != 1000 ]; then
      act docker run --rm --user 0:0 --entrypoint chown -v "$USER_VOLUME:/v" "$BACKEND_IMAGE" "$(id -u):$(id -g)" /v
    fi
  fi

  # The two runtimes differ here:
  # - podman (rootless) uses keep-id to map your user to uid 1000 in the container, so the owner of the socket and the volume matches.
  # - docker has no keep-id: when the daemon runs as root, the container runs directly as your uid:gid; in rootless docker the container's root is you, so 0:0 is used.
  local common=(--detach --restart on-failure --security-opt label=disable --stop-signal SIGINT -v "$RUN_DIR:/run/pinshuo")
  case "$RT" in
    podman) common+=(--userns 'keep-id:uid=1000,gid=1000' --log-driver k8s-file --log-opt max-size=10mb) ;;
    docker)
      common+=(--log-driver json-file --log-opt max-size=10m --log-opt max-file=1)
      if [ "$RT_ROOTLESS" = 1 ]; then common+=(--user 0:0); else common+=(--user "$(id -u):$(id -g)"); fi
      ;;
  esac
  # Remove the socket left by the last run before starting: a crash or kill does not remove it, and leaving it makes the next start fail.
  # The entrypoint is always /bin/sh -c (docker's --entrypoint takes a single string, not a JSON array); the arguments follow the image name.
  local backend_script='rm -f /run/pinshuo/wanxiang.sock && exec /usr/local/bin/pinshuo-backend-wanxiang "$@"'
  local gateway_script='rm -f /run/pinshuo/gateway.sock && exec /usr/local/bin/pinshuo-gateway "$@"'

  local backend=("${common[@]}" --name "$BACKEND_CONTAINER" --init --memory "$BACKEND_MEMORY" --memory-swap "$BACKEND_MEMORY"
    -v "$USER_VOLUME:/var/lib/pinshuo/wanxiang" --entrypoint /bin/sh)
  # Without a mounted directory, the Wanxiang data in the image is used; mounting one overrides it.
  [ -n "$WANXIANG_DIR" ] && backend+=(-v "$WANXIANG_DIR:/var/lib/pinshuo/wanxiang-data:ro")
  backend+=("$BACKEND_IMAGE" -c "$backend_script" pinshuo-backend-wanxiang
    --listen unix:/run/pinshuo/wanxiang.sock --engine-id wanxiang --schema "$SCHEMA"
    --user-data-dir /var/lib/pinshuo/wanxiang --shared-data-dir /var/lib/pinshuo/wanxiang-data)

  local gateway=("${common[@]}" --name "$GATEWAY_CONTAINER" --memory 256m --memory-swap 256m --entrypoint /bin/sh)
  [ -n "$GATEWAY_CONFIG" ] && gateway+=(-v "$GATEWAY_CONFIG:/etc/pinshuo/gateway.toml:ro")
  gateway+=("$GATEWAY_IMAGE" -c "$gateway_script" pinshuo-gateway --config /etc/pinshuo/gateway.toml)

  act_q "$RT" run "${backend[@]}"
  act_q "$RT" run "${gateway[@]}"
  [ "$DRY_RUN" = 1 ] || say "Containers started."
  wait_ready
}

cmd_restart() {
  need_runtime
  # Make sure the images are available before stopping the containers: do not stop running containers if the pull fails.
  if ! have_images; then
    [ "$LOCAL" = 1 ] && die "No $GATEWAY_IMAGE_NAME:local and $BACKEND_IMAGE_NAME:local on this machine. First run: pinshuo-mini.sh build"
    cmd_pull
  fi
  cmd_down
  cmd_up
}

cmd_status() {
  need_runtime
  local c ok=1
  for c in "$BACKEND_CONTAINER" "$GATEWAY_CONTAINER"; do
    if container_running "$c"; then
      printf '%-26s running  %s\n' "$c" "$("$RT" inspect -f '{{.Config.Image}}' "$c")"
    elif container_exists "$c"; then
      printf '%-26s stopped (%s)\n' "$c" "$("$RT" inspect -f '{{.State.Status}}' "$c")"
      ok=0
    else
      printf '%-26s not found\n' "$c"
      ok=0
    fi
  done
  printf 'socket directory           %s\n' "$RUN_DIR"
  if container_running "$GATEWAY_CONTAINER"; then
    local out rc=0
    out=$(gateway_status) || rc=$?
    printf '%s\n' "$out"
    [ "$rc" = 0 ] || return "$rc"
  fi
  [ "$ok" = 1 ] || return 1
}

cmd_logs() {
  need_runtime
  local which="${1:-}"
  case "$which" in
    gateway) shift; "$RT" logs "$@" "$GATEWAY_CONTAINER" ;;
    wanxiang|backend) shift; "$RT" logs "$@" "$BACKEND_CONTAINER" ;;
    *) "$RT" logs "$@" "$GATEWAY_CONTAINER"; echo "---- wanxiang ----"; "$RT" logs "$@" "$BACKEND_CONTAINER" ;;
  esac
}

cmd_update() {
  need_runtime
  [ "$LOCAL" = 1 ] && die "Images built on this machine are updated with build, not update."
  cmd_pull
  step "Recreating containers with the new images"
  stop_and_remove
  cmd_up
  save_config
  say "The frontend is not updated here: on Fedora use sudo dnf upgrade 'pinshuo-mini-*', on Debian/Ubuntu use sudo apt install --only-upgrade 'pinshuo-mini-*'."
}

# ---------- Frontend ----------

OPT_FRONTEND=""

# shellcheck disable=SC1090
os_field() { ( . "${PINSHUO_OS_RELEASE:-/etc/os-release}" 2>/dev/null && eval "printf '%s' \"\${$1:-}\"" ); }

# Prints fedora, debian, arch or unsupported.
os_family() {
  local id like
  id=$(os_field ID); like=$(os_field ID_LIKE)
  case " $id $like " in
    *" fedora "*) [ "$id" = fedora ] && { echo fedora; return; } ;;
  esac
  case " $id $like " in
    *" debian "*|*" ubuntu "*) echo debian; return ;;
  esac
  case " $id $like " in
    *" arch "*) echo arch; return ;;
  esac
  echo unsupported
}

choose_frontend() {
  case "$OPT_FRONTEND" in
    fcitx5|ibus|none) echo "$OPT_FRONTEND"; return ;;
    "") ;;
    *) die "--frontend must be fcitx5, ibus or none, got: $OPT_FRONTEND" ;;
  esac
  local hint="${GTK_IM_MODULE:-}${QT_IM_MODULE:-}${XMODIFIERS:-}"
  if command -v fcitx5 >/dev/null 2>&1 && ! { [[ "$hint" == *ibus* ]] && command -v ibus-daemon >/dev/null 2>&1; }; then
    echo fcitx5
  elif command -v ibus-daemon >/dev/null 2>&1; then
    echo ibus
  else
    echo none
  fi
}

install_frontend() {
  local fe family arch
  fe=$(choose_frontend)
  if [ "$fe" = none ]; then
    if [ "$OPT_FRONTEND" = none ]; then
      say "--frontend none given, not installing a frontend."
    else
      say "No frontend selected (neither fcitx5 nor IBus was found on this machine). Only the backend was installed."
      say "To install a frontend: first install fcitx5 (or IBus), then run pinshuo-mini install --frontend fcitx5."
    fi
    return 0
  fi
  family=$(os_family)
  arch=$(uname -m)
  step "Installing frontend pinshuo-mini-$fe ($family)"
  case "$arch" in x86_64|amd64) ;; *) warn "Frontend packages are only built for x86_64. This is $arch; skipping the frontend."; return 0 ;; esac
  case "$family" in
    fedora)
      priv dnf -y copr enable "$COPR_PROJECT"
      priv dnf -y install "pinshuo-mini-$fe"
      ;;
    debian)
      command -v curl >/dev/null 2>&1 || die "curl is needed to fetch the APT source signing key: sudo apt install curl ca-certificates"
      local tmp
      tmp=$(mktemp -d)
      if [ "$DRY_RUN" = 1 ]; then
        say "[dry-run] curl -fsSL $APT_URL/pinshuo-archive-keyring.gpg"
      else
        curl -fsSL "$APT_URL/pinshuo-archive-keyring.gpg" -o "$tmp/keyring.gpg"
      fi
      printf 'deb [signed-by=/usr/share/keyrings/pinshuo-archive-keyring.gpg] %s stable main\n' "$APT_URL" >"$tmp/pinshuo.list"
      priv install -m 0644 "$tmp/keyring.gpg" /usr/share/keyrings/pinshuo-archive-keyring.gpg
      priv install -m 0644 "$tmp/pinshuo.list" /etc/apt/sources.list.d/pinshuo.list
      priv apt-get update
      priv apt-get install -y "pinshuo-mini-$fe"
      rm -rf "$tmp"
      ;;
    arch)
      warn "The Arch/Manjaro package (AUR pinshuo-mini-$fe) is not published yet; skipping the frontend. The backend is installed. To get the frontend, build it from source; see frontends/$fe/README.md."
      return 0
      ;;
    *)
      warn "Unrecognized distribution ($(os_field ID)); skipping the frontend. The backend is installed. Supported: Fedora 44+, Debian 13+, Ubuntu 25.04+."
      return 0
      ;;
  esac
  FRONTEND_INSTALLED=$fe
}

FRONTEND_INSTALLED=""

frontend_next_steps() {
  case "$1" in
    fcitx5) cat <<'EOF'
Next steps (frontend):
  1. Have fcitx5 reload the plugin: logging out and back in is the safest (on KDE Wayland do not kill fcitx5, input will be lost; on other desktops you can use fcitx5 -r)
  2. In the fcitx5 configuration, add "Pinshuo mini" to the input method list, switch to it, and type nihao in any text box; 你好 should appear
  3. No candidates: run pinshuo-mini doctor; to start the backend automatically after a reboot: pinshuo-mini autostart on
EOF
      ;;
    ibus) cat <<'EOF'
Next steps (frontend):
  1. Run ibus restart
  2. In the system input method settings, add "Pinshuo mini", switch to it, and type nihao in any text box; 你好 should appear
  3. No candidates: run pinshuo-mini doctor; to start the backend automatically after a reboot: pinshuo-mini autostart on
EOF
      ;;
  esac
}

# ---------- Script itself, autostart ----------

install_self() {
  step "Installing the pinshuo-mini command"
  if [ "$DRY_RUN" = 1 ]; then say "[dry-run] install the script to $BIN"; return 0; fi
  mkdir -p "$BIN_DIR"
  if [ -n "$SELF" ] && [ -f "$SELF" ]; then
    [ "$(readlink -f "$SELF")" = "$(readlink -f "$BIN" 2>/dev/null || true)" ] || install -m 0755 "$SELF" "$BIN"
  else
    # Run via curl | bash there is no script file, so fetch a copy from the release (same version).
    local url="$REPO_URL/releases/latest/download/pinshuo-mini.sh"
    [ "$DEFAULT_VERSION" = latest ] || url="$REPO_URL/releases/download/v$DEFAULT_VERSION/pinshuo-mini.sh"
    if curl -fsSL "$url" -o "$BIN.tmp"; then
      chmod 0755 "$BIN.tmp" && mv -f "$BIN.tmp" "$BIN"
    else
      rm -f "$BIN.tmp"
      warn "Could not download the script ($url); the pinshuo-mini command was not installed. Download it again and run bash pinshuo-mini.sh install."
      return 0
    fi
  fi
  say "Installed to $BIN"
  case ":$PATH:" in *":$BIN_DIR:"*) ;; *) say "Note: $BIN_DIR is not in PATH. Use the full path when needed, or add it to PATH." ;; esac
}

installed_command() {
  if [ -x "$BIN" ]; then echo "$BIN"
  elif [ -n "$SELF" ] && [ -f "$SELF" ]; then readlink -f "$SELF"
  else return 1
  fi
}

systemd_user_ok() { command -v systemctl >/dev/null 2>&1 && systemctl --user show-environment >/dev/null 2>&1; }

cmd_autostart() {
  local action="${1:-status}"
  need_linux
  case "$action" in
    on)
      local cmd
      cmd=$(installed_command) || die "No installed pinshuo-mini command found. Run install first."
      systemd_user_ok || die "This machine has no usable systemd user session; autostart cannot be enabled."
      if [ "$DRY_RUN" = 1 ]; then say "[dry-run] write $UNIT_FILE and systemctl --user enable"; return 0; fi
      mkdir -p "$UNIT_DIR"
      cat >"$UNIT_FILE" <<EOF
[Unit]
Description=Pinshuo mini: Gateway and Wanxiang backend (podman or docker containers)
Documentation=$REPO_URL

[Service]
Type=oneshot
RemainAfterExit=yes
ExecStart=$cmd up --quiet
ExecStop=$cmd down --quiet
TimeoutStartSec=600

[Install]
WantedBy=default.target
EOF
      systemctl --user daemon-reload
      systemctl --user enable pinshuo-mini.service
      say "Autostart enabled: starts at login. To turn it off, use pinshuo-mini autostart off."
      ;;
    off)
      if [ -f "$UNIT_FILE" ]; then
        if [ "$DRY_RUN" = 1 ]; then say "[dry-run] systemctl --user disable pinshuo-mini.service and delete $UNIT_FILE"; return 0; fi
        systemctl --user disable pinshuo-mini.service >/dev/null 2>&1 || true
        rm -f "$UNIT_FILE"
        systemctl --user daemon-reload 2>/dev/null || true
      fi
      say "Autostart disabled."
      ;;
    status)
      if [ -f "$UNIT_FILE" ]; then
        say "Autostart: configured ($UNIT_FILE), $(systemctl --user is-enabled pinshuo-mini.service 2>/dev/null || echo not enabled)"
      else
        say "Autostart: not enabled (pinshuo-mini autostart on)"
      fi
      ;;
    *) die "autostart takes on, off or status" ;;
  esac
}

# ---------- install / uninstall / doctor / version ----------

OPT_AUTOSTART=0
OPT_PURGE=0
OPT_SAVE=0

cmd_install() {
  need_runtime
  [ "$DRY_RUN" = 1 ] && say "(--dry-run: the commands below are only printed, not run)"
  step "Environment"
  say "$RT: $("$RT" --version)$([ "$RT_ROOTLESS" = 1 ] && echo ',rootless');image version: $([ "$LOCAL" = 1 ] && echo 'built locally' || echo "$VERSION")"
  install_self
  cmd_up
  save_config
  install_frontend
  [ "$OPT_AUTOSTART" = 1 ] && cmd_autostart on
  step "Done"
  [ "$DRY_RUN" = 1 ] || say "Gateway and Wanxiang backend: $(container_running "$GATEWAY_CONTAINER" && echo running || echo not running)"
  [ -n "$FRONTEND_INSTALLED" ] && frontend_next_steps "$FRONTEND_INSTALLED"
  say "Common commands: pinshuo-mini status | doctor | logs wanxiang -f | down | update | autostart on"
  say "To use your own Wanxiang data: pinshuo-mini restart --wanxiang-dir <dir> (add --save to remember it; up, update and autostart will then use it)"
}

cmd_uninstall() {
  need_runtime
  step "Uninstalling"
  stop_and_remove
  cmd_autostart off
  act rm -f "$BIN"
  act rm -rf "$CONFIG_DIR"
  if [ "$OPT_PURGE" = 1 ]; then
    volume_exists "$USER_VOLUME" && act_q "$RT" volume rm -f "$USER_VOLUME"
    act "$RT" rmi -f "$GATEWAY_IMAGE" "$BACKEND_IMAGE" >/dev/null 2>&1 || true
    say "Deleted the user dictionary volume and the images."
  else
    say "Kept the user dictionary volume $USER_VOLUME and the images. To delete them too: pinshuo-mini uninstall --purge"
  fi
  case "$(os_family)" in
    fedora) say "To uninstall the frontend yourself: sudo dnf remove 'pinshuo-mini-*'" ;;
    debian) say "To uninstall the frontend yourself: sudo apt remove 'pinshuo-mini-*'" ;;
  esac
}

cmd_frontend() {
  need_linux
  [ "$DRY_RUN" = 1 ] && say "(--dry-run: the commands below are only printed, not run)"
  install_frontend
  [ -z "$FRONTEND_INSTALLED" ] || frontend_next_steps "$FRONTEND_INSTALLED"
  return 0
}

cmd_version() {
  say "Default script version: $DEFAULT_VERSION"
  say "Backend image: $BACKEND_IMAGE"
  say "Gateway image: $GATEWAY_IMAGE"
}

DOCTOR_FAIL=0
check() { # check <name> <command...>: passes if the command succeeds
  local name="$1"; shift
  if "$@" >/dev/null 2>&1; then printf '  [pass] %s\n' "$name"; else printf '  [fail] %s\n' "$name"; DOCTOR_FAIL=1; return 1; fi
}
hint() { printf '         → %s\n' "$*"; }

cmd_doctor() {
  need_linux
  echo "Environment"
  # If neither is installed, detect_runtime would exit; doctor should report the problem instead.
  if [ -n "$RUNTIME_SETTING" ] || command -v podman >/dev/null 2>&1 || command -v docker >/dev/null 2>&1; then detect_runtime; else RT=podman; fi
  check "container runtime installed ($RT)" command -v "$RT" || hint "$(runtime_install_hint); to use the other runtime, add --runtime podman or --runtime docker"
  if command -v "$RT" >/dev/null 2>&1; then
    case "$RT" in
      podman)
        check "podman is rootless" test "$(podman info --format '{{.Host.Security.Rootless}}' 2>/dev/null)" = true \
          || hint "Run as a normal user, and make sure this user is listed in /etc/subuid and /etc/subgid"
        ;;
      docker)
        check "can connect to the docker daemon" docker info || hint "The daemon is not running, or the current user has no permission (log out and back in after joining the docker group, or switch to rootless docker)"
        ;;
    esac
  fi
  check "not the root user" test "$(id -u)" != 0 || hint "Run as a normal user"
  check "socket directory exists ($RUN_DIR)" test -d "$RUN_DIR" || hint "pinshuo-mini up creates it; it disappears after a reboot and up has to be run again (autostart on does this automatically)"

  echo "Containers"
  local c
  for c in "$BACKEND_CONTAINER" "$GATEWAY_CONTAINER"; do
    check "$c is running" container_running "$c" || hint "pinshuo-mini up; if it is already up, check the logs: pinshuo-mini logs"
  done
  check "gateway.sock exists" test -S "$RUN_DIR/gateway.sock" || hint "The Gateway did not start, or the socket directory is not the default one (PINSHUO_RUN_DIR)"
  if container_running "$GATEWAY_CONTAINER"; then
    check "pinyin is available (pinshuo-cli status)" gateway_status || {
      hint "If it has just started, the first run deploys the Wanxiang scheme; wait a minute or two and try again"
      hint "Still failing: pinshuo-mini logs wanxiang"
    }
  fi

  echo "Frontend"
  local found=0
  if command -v rpm >/dev/null 2>&1 && rpm -q pinshuo-mini-fcitx5 >/dev/null 2>&1; then found=1; echo "  [pass] pinshuo-mini-fcitx5 installed (rpm)"; fi
  if command -v rpm >/dev/null 2>&1 && rpm -q pinshuo-mini-ibus >/dev/null 2>&1; then found=1; echo "  [pass] pinshuo-mini-ibus installed (rpm)"; fi
  if command -v dpkg >/dev/null 2>&1 && dpkg -s pinshuo-mini-fcitx5 >/dev/null 2>&1; then found=1; echo "  [pass] pinshuo-mini-fcitx5 installed (deb)"; fi
  if command -v dpkg >/dev/null 2>&1 && dpkg -s pinshuo-mini-ibus >/dev/null 2>&1; then found=1; echo "  [pass] pinshuo-mini-ibus installed (deb)"; fi
  if [ "$found" = 0 ]; then
    echo "  [fail] no frontend package found"
    hint "pinshuo-mini install --frontend fcitx5 (or ibus)"
    DOCTOR_FAIL=1
  fi

  echo "Other"
  cmd_autostart status | sed 's/^/  /'
  if [ "$DOCTOR_FAIL" = 0 ]; then echo "All good."; else echo "There are problems; follow the hints above."; fi
  return "$DOCTOR_FAIL"
}

# ---------- Arguments ----------

OPT_RUNTIME="" OPT_VERSION="" OPT_WANXIANG_DIR="" OPT_GATEWAY_CONFIG="" OPT_SCHEMA="" OPT_LOCAL=""
CMD="" ARGS=()

usage() {
  if [ -n "$SELF" ] && [ -f "$SELF" ]; then
    sed -n '2,/^set -euo/p' "$SELF" | sed '$d' | sed 's/^# \{0,1\}//'
  else
    echo "Usage: pinshuo-mini.sh <install|frontend|up|down|restart|status|logs|doctor|update|build|autostart|uninstall|version> [options]"
    echo "Full documentation: $REPO_URL/blob/main/deploy/README.md"
  fi
}

parse_args() {
  while [ "$#" -gt 0 ]; do
    # Arguments after logs are passed unchanged to the container runtime's logs (e.g. -f, --tail 50).
    if [ "$CMD" = logs ]; then ARGS+=("$@"); break; fi
    case "$1" in
      -h|--help) usage; exit 0 ;;
      --runtime) [ "$#" -ge 2 ] || die "--runtime needs an argument"; OPT_RUNTIME="$2"; shift 2 ;;
      --runtime=*) OPT_RUNTIME="${1#*=}"; shift ;;
      --frontend) [ "$#" -ge 2 ] || die "--frontend needs an argument"; OPT_FRONTEND="$2"; shift 2 ;;
      --frontend=*) OPT_FRONTEND="${1#*=}"; shift ;;
      --version) [ "$#" -ge 2 ] || die "--version needs an argument"; OPT_VERSION="${2#v}"; shift 2 ;;
      --version=*) OPT_VERSION="${1#*=}"; OPT_VERSION="${OPT_VERSION#v}"; shift ;;
      --wanxiang-dir) [ "$#" -ge 2 ] || die "--wanxiang-dir needs an argument"; OPT_WANXIANG_DIR="$2"; shift 2 ;;
      --wanxiang-dir=*) OPT_WANXIANG_DIR="${1#*=}"; shift ;;
      --schema) [ "$#" -ge 2 ] || die "--schema needs an argument"; OPT_SCHEMA="$2"; shift 2 ;;
      --schema=*) OPT_SCHEMA="${1#*=}"; shift ;;
      --gateway-config) [ "$#" -ge 2 ] || die "--gateway-config needs an argument"; OPT_GATEWAY_CONFIG="$2"; shift 2 ;;
      --gateway-config=*) OPT_GATEWAY_CONFIG="${1#*=}"; shift ;;
      --local) OPT_LOCAL=1; shift ;;
      --autostart) OPT_AUTOSTART=1; shift ;;
      --purge) OPT_PURGE=1; shift ;;
      --save) OPT_SAVE=1; shift ;;
      --no-wait) NO_WAIT=1; shift ;;
      --quiet) QUIET=1; shift ;;
      --dry-run) DRY_RUN=1; shift ;;
      --) shift; ARGS+=("$@"); break ;;
      -*) die "Unknown option: $1 (see --help for usage)" ;;
      *) if [ -z "$CMD" ]; then CMD="$1"; else ARGS+=("$1"); fi; shift ;;
    esac
  done
}

main() {
  parse_args "$@"
  [ -n "$CMD" ] || { usage; exit 2; }
  load_config
  resolve_settings
  case "$CMD" in
    install) cmd_install ;;
    frontend) cmd_frontend ;;
    up) cmd_up ;;
    down) cmd_down ;;
    restart) cmd_restart ;;
    status) cmd_status ;;
    logs) cmd_logs "${ARGS[@]+"${ARGS[@]}"}" ;;
    doctor) cmd_doctor ;;
    update) cmd_update ;;
    build) cmd_build ;;
    autostart) cmd_autostart "${ARGS[0]:-status}" ;;
    uninstall) cmd_uninstall ;;
    version) cmd_version ;;
    help) usage ;;
    *) die "Unknown command: $CMD (see --help for usage)" ;;
  esac
  case "$CMD" in up|restart) [ "$OPT_SAVE" = 1 ] && save_config ;; esac
  return 0
}

main "$@"
