#!/usr/bin/env bash
# 拼说mini 一键部署脚本(Linux,rootless podman 或 docker;不需要 podman.socket、podman compose 和 docker compose)。
#
# 一条命令装好(输入法前端 + Gateway + 万象后端,万象数据已在镜像里):
#   curl -fsSL https://github.com/Pinshuo-org/pinshuo-mini/releases/latest/download/pinshuo-mini.sh | bash -s -- install
# 或者先下载、核对校验和(SHA256SUMS 在同一个发布里)、再运行:
#   bash pinshuo-mini.sh install
#
# 用法: pinshuo-mini.sh <命令> [选项]
#
# 命令:
#   install     检查环境 → 拉镜像并启动 Gateway 和万象后端 → 装输入法前端 → 把本脚本装到 ~/.local/bin/pinshuo-mini
#   frontend    只装输入法前端(选项 --frontend;用于已有后端,或重装前端)
#   up          启动两个容器(已在运行就什么也不做)
#   down        停止并删除两个容器,保留用户词库(卷)
#   restart     down 再 up
#   status      容器和 Gateway 的状态;拼音可用时退出码 0
#   logs [gateway|wanxiang] [容器运行时 logs 的选项,例如 -f]
#   doctor      逐项检查环境、容器、Gateway、前端,并给出处理办法
#   update      拉新镜像并重建容器(前端用发行版的包管理器更新)
#   build       从源码构建镜像(要在仓库里运行,标签 :local);之后用 --local 启动
#   autostart on|off|status   登录后自动启动(systemd 用户服务)
#   uninstall   停容器、去掉自启动、删脚本和配置;--purge 还会删用户词库卷和镜像
#   version     脚本和镜像的版本
#
# 选项:
#   --runtime podman|docker       用哪个容器运行时。默认:有 podman 就用它,没有再用 docker;两个都装了想用 docker 就指定
#   --frontend fcitx5|ibus|none   装哪个前端。默认:本机有 fcitx5 就用它,否则有 IBus 就用 IBus,都没有就只装后端
#   --version X.Y.Z|latest        镜像标签(默认见 DEFAULT_VERSION;发布里的脚本已经写成发布的版本号)
#   --wanxiang-dir DIR            用自己的万象数据(只读挂载),盖住镜像里的。里面要有 <方案>.schema.yaml
#   --schema ID                   方案标识(默认 wanxiang)
#   --gateway-config FILE         用自己的 Gateway 配置(只读挂载),盖住镜像里的示例
#   --local                       用本机构建的镜像(pinshuo-mini-*:local),不拉取
#   --autostart                   install 时同时开启登录后自动启动
#   --purge                       uninstall 时同时删用户词库和镜像
#   --save                        把 --runtime、--version、--wanxiang-dir、--schema、--gateway-config、--local 记进配置
#                                 (install 和 update 总会记)
#   --no-wait                     up 之后不等 Gateway 就绪
#   --dry-run                     只打印会执行的改动命令(拉镜像、起容器、装包、写文件),不执行
#   -h, --help                    显示本说明
#
# 环境变量(都有默认值):
#   PINSHUO_RUNTIME(podman 或 docker)  PINSHUO_VERSION  PINSHUO_REGISTRY(默认 ghcr.io/pinshuo-org)  PINSHUO_GATEWAY_IMAGE  PINSHUO_WANXIANG_IMAGE
#   PINSHUO_RUN_DIR(socket 目录,默认 $XDG_RUNTIME_DIR/pinshuo-mini)  PINSHUO_WAIT_SECONDS(等就绪,默认 240)
#   PINSHUO_WANXIANG_MEMORY(万象后端的内存上限,默认 2g)
#   PINSHUO_WANXIANG_DATA(build 时用,bundled 或 none)
#
# 它做什么、不做什么:
#   - 不碰输入法进程。装好前端后,要你自己重启 fcitx5 或 IBus 并添加输入法(见最后打印的提示)。
#   - 只用 sudo 装/卸发行版的包(Fedora 的 COPR、Debian/Ubuntu 的 APT 源),每条命令执行前都会打印。
#   - 容器、卷、socket 目录都带 pinshuo-mini 前缀,和完整版拼说分开,可以同时运行。
#   - podman 和 docker 各有自己的容器和卷,互不相通:换运行时之前先用旧的 down,用户词库不会跟着搬过去。
#   - docker 要求当前用户能直接用(在 docker 组里,或用 rootless docker),不要 sudo 运行本脚本。
#   - Windows 不用这个脚本:用发布里的安装包,再按 deploy/README.md 起 TCP 版。

set -euo pipefail

DEFAULT_VERSION="latest" # release-stamp: 发布时由 release.yml 改成发布的版本号

REPO_URL="https://github.com/Pinshuo-org/pinshuo-mini"
APT_URL="https://pinshuo-org.github.io/pinshuo-mini"
COPR_PROJECT="newbe36524/pinshuo-mini"

GATEWAY_CONTAINER=pinshuo-mini-gateway
BACKEND_CONTAINER=pinshuo-mini-wanxiang
# 和 deploy/compose.yaml 的具名卷(项目名 pinshuo-mini + 卷名 wanxiang-user)同名,两种方式不会各存一份词库。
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

# ---------- 输出 ----------

QUIET=0
say() { [ "$QUIET" = 1 ] || printf '%s\n' "$*"; }
step() { [ "$QUIET" = 1 ] || printf '\n== %s\n' "$*"; }
warn() { printf '警告: %s\n' "$*" >&2; }
die() { printf '错误: %s\n' "$*" >&2; exit 1; }

DRY_RUN=0
# 所有会改动系统的命令都经过它:--dry-run 时只打印。
act() {
  if [ "$DRY_RUN" = 1 ]; then
    printf '[dry-run]'
    printf ' %q' "$@"
    printf '\n'
  else
    "$@"
  fi
}
# 同 act,但执行时丢掉标准输出(podman run 会打印容器 ID);--dry-run 时照常打印命令。
act_q() {
  if [ "$DRY_RUN" = 1 ]; then act "$@"; else "$@" >/dev/null; fi
}
# 要 root 的命令:打印出来再用 sudo 执行。
priv() {
  if [ "$DRY_RUN" = 1 ]; then
    printf '[dry-run] sudo'
    printf ' %q' "$@"
    printf '\n'
  elif [ "$(id -u)" = 0 ]; then
    # root(例如在容器里装前端)不需要 sudo。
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

# ---------- 配置 ----------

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
  [ "$DRY_RUN" = 1 ] && { say "[dry-run] 写 $CONFIG_FILE"; return 0; }
  mkdir -p "$CONFIG_DIR"
  {
    echo "# 拼说mini 部署配置,由 pinshuo-mini 写入;只认这几个键。"
    echo "VERSION=$VERSION"
    echo "WANXIANG_DIR=$WANXIANG_DIR"
    echo "GATEWAY_CONFIG=$GATEWAY_CONFIG"
    echo "SCHEMA=$SCHEMA"
    echo "LOCAL=$LOCAL"
    echo "RUNTIME=${RT:-$RUNTIME_SETTING}"
  } >"$CONFIG_FILE"
}

# 优先级:命令行 > 环境变量 > 配置文件 > 默认值。命令行在 parse_args 之后再覆盖。
resolve_settings() {
  RUNTIME_SETTING="${OPT_RUNTIME:-${PINSHUO_RUNTIME:-$CFG_RUNTIME}}"
  case "$RUNTIME_SETTING" in ""|podman|docker) ;; *) die "容器运行时只能是 podman 或 docker,收到: $RUNTIME_SETTING" ;; esac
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
    [ -d "$WANXIANG_DIR" ] || die "--wanxiang-dir 不是目录: $WANXIANG_DIR"
    WANXIANG_DIR=$(cd -- "$WANXIANG_DIR" && pwd)
    [ -f "$WANXIANG_DIR/$SCHEMA.schema.yaml" ] || die "$WANXIANG_DIR 里没有 $SCHEMA.schema.yaml"
  fi
  if [ -n "$GATEWAY_CONFIG" ]; then
    [ -f "$GATEWAY_CONFIG" ] || die "--gateway-config 不是文件: $GATEWAY_CONFIG"
    GATEWAY_CONFIG=$(cd -- "$(dirname -- "$GATEWAY_CONFIG")" && pwd)/$(basename -- "$GATEWAY_CONFIG")
  fi
}

# ---------- 环境检查 ----------

need_linux() {
  [ "$(uname -s)" = Linux ] || die "这个脚本只支持 Linux。Windows 请用发布里的安装包,再按 deploy/README.md 起 TCP 版。"
}

# 容器运行时:RT 是命令名(podman 或 docker),RT_ROOTLESS 是 1 表示 rootless,0 表示守护进程以 root 运行(只有 docker 会)。
RT="" RT_ROOTLESS=1

detect_runtime() {
  case "$RUNTIME_SETTING" in
    podman|docker) RT="$RUNTIME_SETTING" ;;
    *)
      if command -v podman >/dev/null 2>&1; then RT=podman
      elif command -v docker >/dev/null 2>&1; then RT=docker
      else die "没有找到 podman 或 docker。Fedora: sudo dnf install podman;Debian/Ubuntu: sudo apt install podman。"
      fi
      ;;
  esac
}

runtime_install_hint() {
  case "$RT" in
    podman) echo "Fedora: sudo dnf install podman;Debian/Ubuntu: sudo apt install podman" ;;
    *) echo "安装方法见 https://docs.docker.com/engine/install/ ;装好后要让当前用户能用,或改用 rootless docker" ;;
  esac
}

need_runtime() {
  need_linux
  [ "$(id -u)" != 0 ] || die "不要用 root 运行:容器用 rootless podman 或当前用户的 docker,前端需要 sudo 的地方脚本会自己调用。"
  detect_runtime
  command -v "$RT" >/dev/null 2>&1 || die "没有找到 $RT。$(runtime_install_hint)。"
  case "$RT" in
    podman)
      local major
      major=$(podman --version | sed -n 's/^podman version \([0-9]*\)\..*/\1/p')
      [ "${major:-0}" -ge 4 ] || die "podman 版本太旧($(podman --version)),需要 4.x 以上。"
      [ "$(podman info --format '{{.Host.Security.Rootless}}' 2>/dev/null)" = true ] \
        || die "podman 不是 rootless 模式。请用普通用户运行,并确认 /etc/subuid、/etc/subgid 里有这个用户。"
      RT_ROOTLESS=1
      ;;
    docker)
      if docker --version 2>/dev/null | grep -qi podman; then
        die "这里的 docker 命令是 podman 的兼容外壳(podman-docker)。用 --runtime podman。"
      fi
      docker info >/dev/null 2>&1 \
        || die "连不上 docker:守护进程没有运行,或当前用户没有权限(加入 docker 组后重新登录,或改用 rootless docker)。"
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

# ---------- 镜像 ----------

cmd_pull() {
  [ "$LOCAL" = 1 ] && { say "用本机构建的镜像,不拉取。"; return 0; }
  step "拉取镜像(版本 $VERSION)"
  local img
  for img in "$BACKEND_IMAGE" "$GATEWAY_IMAGE"; do
    act "$RT" pull "$img" || die "拉取 $img 失败:没有网络、版本不存在,或这个包还没有公开。可以在仓库里 deploy/pinshuo-mini.sh build,再加 --local 使用本机镜像。"
  done
}

have_images() {
  image_exists "$BACKEND_IMAGE" && image_exists "$GATEWAY_IMAGE"
}

cmd_build() {
  need_runtime
  if [ -z "$SELF" ] || [ ! -f "$SELF" ]; then die "build 要从仓库里的 deploy/pinshuo-mini.sh 运行。"; fi
  local repo
  repo=$(cd -- "$(dirname -- "$SELF")/.." && pwd)
  if [ ! -f "$repo/gateway/Containerfile" ] || [ ! -f "$repo/backends/wanxiang/Containerfile" ]; then
    die "$repo 不是拼说mini 的仓库根。"
  fi
  local data="${PINSHUO_WANXIANG_DATA:-bundled}"
  step "构建镜像(万象数据: $data)"
  act "$RT" build -f "$repo/backends/wanxiang/Containerfile" --build-arg "WANXIANG_DATA=$data" -t "$BACKEND_IMAGE_NAME:local" "$repo"
  act "$RT" build -f "$repo/gateway/Containerfile" -t "$GATEWAY_IMAGE_NAME:local" "$repo"
  say "构建完成。用本机镜像启动: pinshuo-mini.sh up --local"
}

# ---------- 容器 ----------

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
  step "停止容器"
  stop_and_remove
  say "已停止。用户词库保留在卷 $USER_VOLUME 里。"
}

gateway_status() {
  "$RT" exec "$GATEWAY_CONTAINER" pinshuo-cli --address "unix:$GATEWAY_SOCKET_IN_CONTAINER" status 2>&1
}

wait_ready() {
  [ "$DRY_RUN" = 1 ] && return 0
  [ "$NO_WAIT" = 1 ] && return 0
  say "等 Gateway 就绪(第一次要部署万象方案,可能要一两分钟;最多等 ${WAIT_SECONDS} 秒)..."
  local waited=0
  while [ "$waited" -lt "$WAIT_SECONDS" ]; do
    for c in "$BACKEND_CONTAINER" "$GATEWAY_CONTAINER"; do
      if ! container_running "$c"; then
        warn "容器 $c 没有在运行。最近的日志:"
        "$RT" logs --tail 20 "$c" >&2 2>&1 || true
        return 1
      fi
    done
    if gateway_status >/dev/null; then
      say "拼音已就绪(用了 ${waited} 秒)。"
      return 0
    fi
    sleep 2
    waited=$((waited + 2))
  done
  warn "等了 ${WAIT_SECONDS} 秒,拼音还没有就绪。看日志: pinshuo-mini logs wanxiang"
  # 超时时把后端最近的日志直接打出来:后端失败的原因(例如用户数据目录不可写)只写在它的 stderr 里。
  warn "后端最近的日志:"
  "$RT" logs --tail 40 "$BACKEND_CONTAINER" >&2 2>&1 || true
  gateway_status >&2 || true
  return 1
}

cmd_up() {
  need_runtime
  step "启动 Gateway 和万象后端"
  if container_running "$GATEWAY_CONTAINER" && container_running "$BACKEND_CONTAINER"; then
    say "两个容器已经在运行。"
    return 0
  fi
  if ! have_images; then
    if [ "$LOCAL" = 1 ]; then
      die "本机没有 $GATEWAY_IMAGE_NAME:local 和 $BACKEND_IMAGE_NAME:local。先运行: pinshuo-mini.sh build"
    fi
    cmd_pull
  fi
  stop_and_remove
  act mkdir -p -m 0700 "$RUN_DIR"
  if ! volume_exists "$USER_VOLUME"; then
    act_q "$RT" volume create "$USER_VOLUME"
    # 守护进程以 root 运行的 docker:容器以你的 uid 运行,新卷默认属于镜像里的 uid 1000,不是你时要改过来。
    if [ "$RT" = docker ] && [ "$RT_ROOTLESS" = 0 ] && [ "$(id -u)" != 1000 ]; then
      act docker run --rm --user 0:0 --entrypoint chown -v "$USER_VOLUME:/v" "$BACKEND_IMAGE" "$(id -u):$(id -g)" /v
    fi
  fi

  # 两个运行时的差别都在这里:
  # - podman(rootless)用 keep-id 把你的用户映射成容器里的 uid 1000,socket 和卷的属主因此对得上。
  # - docker 没有 keep-id:守护进程以 root 运行时让容器直接以你的 uid:gid 运行;rootless docker 里容器的 root 就是你,所以用 0:0。
  local common=(--detach --restart on-failure --security-opt label=disable --stop-signal SIGINT -v "$RUN_DIR:/run/pinshuo")
  case "$RT" in
    podman) common+=(--userns 'keep-id:uid=1000,gid=1000' --log-driver k8s-file --log-opt max-size=10mb) ;;
    docker)
      common+=(--log-driver json-file --log-opt max-size=10m --log-opt max-file=1)
      if [ "$RT_ROOTLESS" = 1 ]; then common+=(--user 0:0); else common+=(--user "$(id -u):$(id -g)"); fi
      ;;
  esac
  # 启动前删掉上次留下的 socket:崩溃或强杀时进程不会删它,留着会让下次启动失败。
  # 入口统一用 /bin/sh -c(docker 的 --entrypoint 只收一个字符串,不收 JSON 数组),参数跟在镜像名后面。
  local backend_script='rm -f /run/pinshuo/wanxiang.sock && exec /usr/local/bin/pinshuo-backend-wanxiang "$@"'
  local gateway_script='rm -f /run/pinshuo/gateway.sock && exec /usr/local/bin/pinshuo-gateway "$@"'

  local backend=("${common[@]}" --name "$BACKEND_CONTAINER" --init --memory "$BACKEND_MEMORY" --memory-swap "$BACKEND_MEMORY"
    -v "$USER_VOLUME:/var/lib/pinshuo/wanxiang" --entrypoint /bin/sh)
  # 不挂目录时用镜像里的万象数据;挂了就盖住它。
  [ -n "$WANXIANG_DIR" ] && backend+=(-v "$WANXIANG_DIR:/var/lib/pinshuo/wanxiang-data:ro")
  backend+=("$BACKEND_IMAGE" -c "$backend_script" pinshuo-backend-wanxiang
    --listen unix:/run/pinshuo/wanxiang.sock --engine-id wanxiang --schema "$SCHEMA"
    --user-data-dir /var/lib/pinshuo/wanxiang --shared-data-dir /var/lib/pinshuo/wanxiang-data)

  local gateway=("${common[@]}" --name "$GATEWAY_CONTAINER" --memory 256m --memory-swap 256m --entrypoint /bin/sh)
  [ -n "$GATEWAY_CONFIG" ] && gateway+=(-v "$GATEWAY_CONFIG:/etc/pinshuo/gateway.toml:ro")
  gateway+=("$GATEWAY_IMAGE" -c "$gateway_script" pinshuo-gateway --config /etc/pinshuo/gateway.toml)

  act_q "$RT" run "${backend[@]}"
  act_q "$RT" run "${gateway[@]}"
  [ "$DRY_RUN" = 1 ] || say "容器已启动。"
  wait_ready
}

cmd_restart() {
  need_runtime
  # 先确认镜像拿得到,再停容器:拉不到时不要把正在运行的容器停掉。
  if ! have_images; then
    [ "$LOCAL" = 1 ] && die "本机没有 $GATEWAY_IMAGE_NAME:local 和 $BACKEND_IMAGE_NAME:local。先运行: pinshuo-mini.sh build"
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
      printf '%-26s 运行中  %s\n' "$c" "$("$RT" inspect -f '{{.Config.Image}}' "$c")"
    elif container_exists "$c"; then
      printf '%-26s 已停止(%s)\n' "$c" "$("$RT" inspect -f '{{.State.Status}}' "$c")"
      ok=0
    else
      printf '%-26s 不存在\n' "$c"
      ok=0
    fi
  done
  printf 'socket 目录                %s\n' "$RUN_DIR"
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
  [ "$LOCAL" = 1 ] && die "本机构建的镜像用 build 更新,不用 update。"
  cmd_pull
  step "用新镜像重建容器"
  stop_and_remove
  cmd_up
  save_config
  say "前端不在这里更新:Fedora 用 sudo dnf upgrade 'pinshuo-mini-*',Debian/Ubuntu 用 sudo apt install --only-upgrade 'pinshuo-mini-*'。"
}

# ---------- 前端 ----------

OPT_FRONTEND=""

# shellcheck disable=SC1090
os_field() { ( . "${PINSHUO_OS_RELEASE:-/etc/os-release}" 2>/dev/null && eval "printf '%s' \"\${$1:-}\"" ); }

# 打印 fedora、debian 或 unsupported。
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
    *) die "--frontend 只能是 fcitx5、ibus 或 none,收到: $OPT_FRONTEND" ;;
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
      say "按 --frontend none,不装前端。"
    else
      say "没有选前端(本机没找到 fcitx5 或 IBus)。只装了后端。"
      say "要装前端:先装 fcitx5(或 IBus),再运行 pinshuo-mini install --frontend fcitx5。"
    fi
    return 0
  fi
  family=$(os_family)
  arch=$(uname -m)
  step "安装前端 pinshuo-mini-$fe($family)"
  case "$arch" in x86_64|amd64) ;; *) warn "前端包只有 x86_64。当前是 $arch,跳过前端。"; return 0 ;; esac
  case "$family" in
    fedora)
      priv dnf -y copr enable "$COPR_PROJECT"
      priv dnf -y install "pinshuo-mini-$fe"
      ;;
    debian)
      command -v curl >/dev/null 2>&1 || die "需要 curl 来取 APT 源的签名密钥: sudo apt install curl ca-certificates"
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
      warn "Arch/Manjaro 的包(AUR pinshuo-mini-$fe)还没有上线,跳过前端。后端已装好,前端要自己从源码构建,见 frontends/$fe/README.md。"
      return 0
      ;;
    *)
      warn "不认识的发行版($(os_field ID)),跳过前端。后端已装好。支持:Fedora 44+、Debian 13+、Ubuntu 25.04+。"
      return 0
      ;;
  esac
  FRONTEND_INSTALLED=$fe
}

FRONTEND_INSTALLED=""

frontend_next_steps() {
  case "$1" in
    fcitx5) cat <<'EOF'
下一步(前端):
  1. 让 fcitx5 重新加载插件:注销再登录最稳妥(KDE Wayland 上不要直接 kill fcitx5,会丢失输入;其他桌面可以用 fcitx5 -r)
  2. 在 fcitx5 配置里把「Pinshuo mini」(拼说mini)加进输入法列表,切过去在任意文本框输入 nihao,应该出现「你好」
  3. 打不出候选:pinshuo-mini doctor;重启后要自动起后端:pinshuo-mini autostart on
EOF
      ;;
    ibus) cat <<'EOF'
下一步(前端):
  1. 运行 ibus restart
  2. 在系统的输入法设置里添加「拼说mini」,切过去在任意文本框输入 nihao,应该出现「你好」
  3. 打不出候选:pinshuo-mini doctor;重启后要自动起后端:pinshuo-mini autostart on
EOF
      ;;
  esac
}

# ---------- 脚本本身、自启动 ----------

install_self() {
  step "安装命令 pinshuo-mini"
  if [ "$DRY_RUN" = 1 ]; then say "[dry-run] 安装脚本到 $BIN"; return 0; fi
  mkdir -p "$BIN_DIR"
  if [ -n "$SELF" ] && [ -f "$SELF" ]; then
    [ "$(readlink -f "$SELF")" = "$(readlink -f "$BIN" 2>/dev/null || true)" ] || install -m 0755 "$SELF" "$BIN"
  else
    # 经 curl | bash 运行时没有脚本文件,从发布里再取一份(同一个版本)。
    local url="$REPO_URL/releases/latest/download/pinshuo-mini.sh"
    [ "$DEFAULT_VERSION" = latest ] || url="$REPO_URL/releases/download/v$DEFAULT_VERSION/pinshuo-mini.sh"
    if curl -fsSL "$url" -o "$BIN.tmp"; then
      chmod 0755 "$BIN.tmp" && mv -f "$BIN.tmp" "$BIN"
    else
      rm -f "$BIN.tmp"
      warn "没能下载脚本($url),没有安装 pinshuo-mini 命令。重新下载后运行 bash pinshuo-mini.sh install 即可。"
      return 0
    fi
  fi
  say "已装到 $BIN"
  case ":$PATH:" in *":$BIN_DIR:"*) ;; *) say "注意: $BIN_DIR 不在 PATH 里,需要时用完整路径,或把它加进 PATH。" ;; esac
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
      cmd=$(installed_command) || die "没有找到已安装的 pinshuo-mini 命令。先运行 install。"
      systemd_user_ok || die "这台机器没有可用的 systemd 用户会话,不能自启动。"
      if [ "$DRY_RUN" = 1 ]; then say "[dry-run] 写 $UNIT_FILE 并 systemctl --user enable"; return 0; fi
      mkdir -p "$UNIT_DIR"
      cat >"$UNIT_FILE" <<EOF
[Unit]
Description=拼说mini:Gateway 和万象后端(podman 或 docker 容器)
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
      say "已开启:登录后自动启动。关闭用 pinshuo-mini autostart off。"
      ;;
    off)
      if [ -f "$UNIT_FILE" ]; then
        if [ "$DRY_RUN" = 1 ]; then say "[dry-run] systemctl --user disable pinshuo-mini.service 并删 $UNIT_FILE"; return 0; fi
        systemctl --user disable pinshuo-mini.service >/dev/null 2>&1 || true
        rm -f "$UNIT_FILE"
        systemctl --user daemon-reload 2>/dev/null || true
      fi
      say "已关闭自动启动。"
      ;;
    status)
      if [ -f "$UNIT_FILE" ]; then
        say "自启动:已配置($UNIT_FILE),$(systemctl --user is-enabled pinshuo-mini.service 2>/dev/null || echo 未启用)"
      else
        say "自启动:未开启(pinshuo-mini autostart on)"
      fi
      ;;
    *) die "autostart 的参数是 on、off 或 status" ;;
  esac
}

# ---------- install / uninstall / doctor / version ----------

OPT_AUTOSTART=0
OPT_PURGE=0
OPT_SAVE=0

cmd_install() {
  need_runtime
  [ "$DRY_RUN" = 1 ] && say "(--dry-run:下面只打印命令,不执行)"
  step "环境"
  say "$RT: $("$RT" --version)$([ "$RT_ROOTLESS" = 1 ] && echo ',rootless');镜像版本: $([ "$LOCAL" = 1 ] && echo 本机构建 || echo "$VERSION")"
  install_self
  cmd_up
  save_config
  install_frontend
  [ "$OPT_AUTOSTART" = 1 ] && cmd_autostart on
  step "完成"
  [ "$DRY_RUN" = 1 ] || say "Gateway 和万象后端: $(container_running "$GATEWAY_CONTAINER" && echo 运行中 || echo 未运行)"
  [ -n "$FRONTEND_INSTALLED" ] && frontend_next_steps "$FRONTEND_INSTALLED"
  say "常用命令: pinshuo-mini status | doctor | logs wanxiang -f | down | update | autostart on"
  say "想用自己的万象数据: pinshuo-mini restart --wanxiang-dir <目录>(加 --save 就记住,以后 up、update 和自启动都用它)"
}

cmd_uninstall() {
  need_runtime
  step "卸载"
  stop_and_remove
  cmd_autostart off
  act rm -f "$BIN"
  act rm -rf "$CONFIG_DIR"
  if [ "$OPT_PURGE" = 1 ]; then
    volume_exists "$USER_VOLUME" && act_q "$RT" volume rm -f "$USER_VOLUME"
    act "$RT" rmi -f "$GATEWAY_IMAGE" "$BACKEND_IMAGE" >/dev/null 2>&1 || true
    say "已删除用户词库卷和镜像。"
  else
    say "保留了用户词库卷 $USER_VOLUME 和镜像。要一起删: pinshuo-mini uninstall --purge"
  fi
  case "$(os_family)" in
    fedora) say "前端要自己卸: sudo dnf remove 'pinshuo-mini-*'" ;;
    debian) say "前端要自己卸: sudo apt remove 'pinshuo-mini-*'" ;;
  esac
}

cmd_frontend() {
  need_linux
  [ "$DRY_RUN" = 1 ] && say "(--dry-run:下面只打印命令,不执行)"
  install_frontend
  [ -z "$FRONTEND_INSTALLED" ] || frontend_next_steps "$FRONTEND_INSTALLED"
  return 0
}

cmd_version() {
  say "脚本默认版本: $DEFAULT_VERSION"
  say "后端镜像: $BACKEND_IMAGE"
  say "Gateway 镜像: $GATEWAY_IMAGE"
}

DOCTOR_FAIL=0
check() { # check <名称> <命令...>:命令成功就是通过
  local name="$1"; shift
  if "$@" >/dev/null 2>&1; then printf '  [通过] %s\n' "$name"; else printf '  [失败] %s\n' "$name"; DOCTOR_FAIL=1; return 1; fi
}
hint() { printf '         → %s\n' "$*"; }

cmd_doctor() {
  need_linux
  echo "环境"
  # 两个都没装时 detect_runtime 会退出;doctor 要报告而不是退出。
  if [ -n "$RUNTIME_SETTING" ] || command -v podman >/dev/null 2>&1 || command -v docker >/dev/null 2>&1; then detect_runtime; else RT=podman; fi
  check "容器运行时已安装($RT)" command -v "$RT" || hint "$(runtime_install_hint);要用另一个运行时就加 --runtime podman 或 --runtime docker"
  if command -v "$RT" >/dev/null 2>&1; then
    case "$RT" in
      podman)
        check "podman 是 rootless" test "$(podman info --format '{{.Host.Security.Rootless}}' 2>/dev/null)" = true \
          || hint "用普通用户运行,并确认 /etc/subuid、/etc/subgid 里有这个用户"
        ;;
      docker)
        check "能连上 docker 守护进程" docker info || hint "守护进程没有运行,或当前用户没有权限(加入 docker 组后重新登录,或改用 rootless docker)"
        ;;
    esac
  fi
  check "不是 root 用户" test "$(id -u)" != 0 || hint "用普通用户运行"
  check "socket 目录存在($RUN_DIR)" test -d "$RUN_DIR" || hint "pinshuo-mini up 会创建它;重启后它会消失,需要重新 up(autostart on 可以自动做)"

  echo "容器"
  local c
  for c in "$BACKEND_CONTAINER" "$GATEWAY_CONTAINER"; do
    check "$c 在运行" container_running "$c" || hint "pinshuo-mini up;已经 up 的话看日志: pinshuo-mini logs"
  done
  check "gateway.sock 存在" test -S "$RUN_DIR/gateway.sock" || hint "Gateway 没起来,或 socket 目录不是默认的(PINSHUO_RUN_DIR)"
  if container_running "$GATEWAY_CONTAINER"; then
    check "拼音可用(pinshuo-cli status)" gateway_status || {
      hint "刚启动的话,第一次要部署万象方案,等一两分钟再试"
      hint "一直不行:pinshuo-mini logs wanxiang"
    }
  fi

  echo "前端"
  local found=0
  if command -v rpm >/dev/null 2>&1 && rpm -q pinshuo-mini-fcitx5 >/dev/null 2>&1; then found=1; echo "  [通过] 已装 pinshuo-mini-fcitx5(rpm)"; fi
  if command -v rpm >/dev/null 2>&1 && rpm -q pinshuo-mini-ibus >/dev/null 2>&1; then found=1; echo "  [通过] 已装 pinshuo-mini-ibus(rpm)"; fi
  if command -v dpkg >/dev/null 2>&1 && dpkg -s pinshuo-mini-fcitx5 >/dev/null 2>&1; then found=1; echo "  [通过] 已装 pinshuo-mini-fcitx5(deb)"; fi
  if command -v dpkg >/dev/null 2>&1 && dpkg -s pinshuo-mini-ibus >/dev/null 2>&1; then found=1; echo "  [通过] 已装 pinshuo-mini-ibus(deb)"; fi
  if [ "$found" = 0 ]; then
    echo "  [失败] 没有找到前端包"
    hint "pinshuo-mini install --frontend fcitx5(或 ibus)"
    DOCTOR_FAIL=1
  fi

  echo "其他"
  cmd_autostart status | sed 's/^/  /'
  if [ "$DOCTOR_FAIL" = 0 ]; then echo "一切正常。"; else echo "有问题,按上面的提示处理。"; fi
  return "$DOCTOR_FAIL"
}

# ---------- 参数 ----------

OPT_RUNTIME="" OPT_VERSION="" OPT_WANXIANG_DIR="" OPT_GATEWAY_CONFIG="" OPT_SCHEMA="" OPT_LOCAL=""
CMD="" ARGS=()

usage() {
  if [ -n "$SELF" ] && [ -f "$SELF" ]; then
    sed -n '2,/^set -euo/p' "$SELF" | sed '$d' | sed 's/^# \{0,1\}//'
  else
    echo "用法: pinshuo-mini.sh <install|frontend|up|down|restart|status|logs|doctor|update|build|autostart|uninstall|version> [选项]"
    echo "完整说明: $REPO_URL/blob/main/deploy/README.md"
  fi
}

parse_args() {
  while [ "$#" -gt 0 ]; do
    # logs 后面的参数原样交给容器运行时的 logs(例如 -f、--tail 50)。
    if [ "$CMD" = logs ]; then ARGS+=("$@"); break; fi
    case "$1" in
      -h|--help) usage; exit 0 ;;
      --runtime) [ "$#" -ge 2 ] || die "--runtime 缺少参数"; OPT_RUNTIME="$2"; shift 2 ;;
      --runtime=*) OPT_RUNTIME="${1#*=}"; shift ;;
      --frontend) [ "$#" -ge 2 ] || die "--frontend 缺少参数"; OPT_FRONTEND="$2"; shift 2 ;;
      --frontend=*) OPT_FRONTEND="${1#*=}"; shift ;;
      --version) [ "$#" -ge 2 ] || die "--version 缺少参数"; OPT_VERSION="${2#v}"; shift 2 ;;
      --version=*) OPT_VERSION="${1#*=}"; OPT_VERSION="${OPT_VERSION#v}"; shift ;;
      --wanxiang-dir) [ "$#" -ge 2 ] || die "--wanxiang-dir 缺少参数"; OPT_WANXIANG_DIR="$2"; shift 2 ;;
      --wanxiang-dir=*) OPT_WANXIANG_DIR="${1#*=}"; shift ;;
      --schema) [ "$#" -ge 2 ] || die "--schema 缺少参数"; OPT_SCHEMA="$2"; shift 2 ;;
      --schema=*) OPT_SCHEMA="${1#*=}"; shift ;;
      --gateway-config) [ "$#" -ge 2 ] || die "--gateway-config 缺少参数"; OPT_GATEWAY_CONFIG="$2"; shift 2 ;;
      --gateway-config=*) OPT_GATEWAY_CONFIG="${1#*=}"; shift ;;
      --local) OPT_LOCAL=1; shift ;;
      --autostart) OPT_AUTOSTART=1; shift ;;
      --purge) OPT_PURGE=1; shift ;;
      --save) OPT_SAVE=1; shift ;;
      --no-wait) NO_WAIT=1; shift ;;
      --quiet) QUIET=1; shift ;;
      --dry-run) DRY_RUN=1; shift ;;
      --) shift; ARGS+=("$@"); break ;;
      -*) die "不认识的选项: $1(--help 看用法)" ;;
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
    *) die "不认识的命令: $CMD(--help 看用法)" ;;
  esac
  case "$CMD" in up|restart) [ "$OPT_SAVE" = 1 ] && save_config ;; esac
  return 0
}

main "$@"
