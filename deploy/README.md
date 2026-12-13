# 部署(`deploy/`)

拼说mini 的容器编排:万象拼音后端和 Gateway 两个容器,通过同一个目录里的 Unix socket 通信。
前端(输入法框架)和命令行客户端都从宿主机连 Gateway 的 socket。

| 文件 | 作用 |
| --- | --- |
| [`pinshuo-mini.sh`](pinshuo-mini.sh) | **一键脚本(日常用这个)**:拉镜像、起容器、装前端、诊断、更新、自启动;podman 或 docker 都行,不需要 `podman.socket` 和 compose,万象数据在镜像里 |
| [`compose.yaml`](compose.yaml) | 开发和冒烟用的编排:两个服务:`wanxiang`(后端)和 `gateway`;一个具名卷 `wanxiang-user` |
| [`gateway.example.toml`](gateway.example.toml) | Gateway 配置示例,每个配置项都列出并写了注释。compose 默认挂载它 |
| `gateway.<后端>.example.toml` | 换后端用的 Gateway 配置,只写必填项:`rime-ice`、`rime-frost`、`qingjian`、`libime`,见[换后端](#换后端) |
| [`smoke-image.sh`](smoke-image.sh) | 用已构建的镜像起一个备选后端(青简、libime)加 Gateway,输入 `ni` 看候选。CI 的 `backends-extra` 和发布的 `images` 任务用 |
| [`smoke.sh`](smoke.sh) | 冒烟:起两个容器,用 `pinshuo-cli` 走完一条完整路径,再验证后端停止和恢复 |

Gateway 的镜像在 [`gateway/Containerfile`](../gateway/Containerfile),万象后端的镜像在 [`backends/wanxiang/Containerfile`](../backends/wanxiang/Containerfile)。两者都以仓库根为构建上下文。

## 一键脚本(`pinshuo-mini.sh`)

```bash
curl -fsSL https://github.com/Pinshuo-org/pinshuo-mini/releases/latest/download/pinshuo-mini.sh | bash -s -- install
```

发布里的脚本已经把 `DEFAULT_VERSION` 写成发布的版本号,拉的是同一版本的镜像;仓库里的脚本默认拉 `latest`。`--version X.Y.Z` 或 `PINSHUO_VERSION` 指定版本。

| 命令 | 做什么 |
| --- | --- |
| `install` | 检查容器运行时(podman 或 docker)→ 拉镜像并启动(等拼音就绪)→ 装前端 → 把脚本装到 `~/.local/bin/pinshuo-mini` → 记下配置。`--frontend fcitx5\|ibus\|none`、`--autostart`、`--dry-run` |
| `frontend` | 只装输入法前端(`--frontend fcitx5\|ibus`):已有后端、或重装前端时用。root 运行时不用 sudo |
| `up` / `down` / `restart` | 启动、停止并删除容器(用户词库在卷里,保留)、重启。已经在运行时 `up` 什么也不做 |
| `status` | 容器状态加 `pinshuo-cli status`;拼音可用时退出码 0 |
| `doctor` | 逐项检查容器运行时、socket、容器、Gateway、前端包,失败项给出处理办法 |
| `logs [gateway\|wanxiang] [选项]` | 容器运行时的 `logs`,选项原样传给它,例如 `logs wanxiang -f`(全局选项如 `--runtime` 要写在 `logs` 前面) |
| `update` | 拉新镜像并重建容器。前端用包管理器更新(脚本会提示命令) |
| `build` | 在仓库里从源码构建镜像,标签 `:local`;再用 `--local` 启动。`PINSHUO_WANXIANG_DATA=none` 不内置万象数据 |
| `autostart on\|off\|status` | 登录后自动启动:写一个 systemd 用户服务 `pinshuo-mini.service`,启动时运行 `pinshuo-mini up`。socket 目录在 `/run` 下,重启后会消失,所以需要它 |
| `uninstall [--purge]` | 停容器、去掉自启动、删脚本和配置;`--purge` 还删用户词库卷和镜像。前端包要自己卸(脚本打印命令) |

脚本做的和不做的:

- **容器运行时**:有 podman 就用 podman,没有再用 docker;两个都装了想用 docker,加 `--runtime docker`(或 `PINSHUO_RUNTIME=docker`,`--save`、`install`、`update` 会把选择记进配置)。两者各有自己的容器和卷,**不会共享用户词库**,而且用的是同一个 socket 目录,所以**同一时间只跑一个**:换运行时之前先用旧的 `down`。
  - podman(rootless):`--userns keep-id:uid=1000,gid=1000`,把你的用户映射成容器里的 uid 1000,socket 和卷的属主因此对得上;日志驱动 `k8s-file`。
  - docker 没有 `keep-id`。守护进程以 root 运行时(常见的 docker 组用法),容器以你的 `uid:gid` 运行,这样宿主上的前端才连得上容器创建的 socket;新建的用户词库卷默认属于 uid 1000,不是你时脚本会用后端镜像里的 `chown` 改成你。rootless docker 里容器的 root 就是你,所以用 `--user 0:0`。日志驱动 `json-file`,单文件 10 MB。
  - 脚本不要求 root;docker 要求当前用户能直接用(在 `docker` 组里,或用 rootless docker)。注意:docker 组等同于 root 权限,这是 docker 本身的性质。
  - 入口统一写成 `--entrypoint /bin/sh` 加 `-c`(docker 的 `--entrypoint` 只收一个字符串,不收 JSON 数组),podman 下行为相同。
- **容器**:`podman run` 或 `docker run`,参数和 [`compose.yaml`](compose.yaml) 一致(用户映射按上面的运行时处理、内存上限、`SIGINT` 停止、启动前删旧 socket、卷 `pinshuo-mini_wanxiang-user`)。万象后端的内存上限是 2 GB(`PINSHUO_WANXIANG_MEMORY` 改):第一次启动要部署万象方案(编译词典),真实万象数据下内存峰值约 0.8 到 1 GB;部署完成后稳态只有约 150 MB(`podman stats`,后端匿名内存约 50 MB)。上限低于部署峰值(例如 512 MB)时,第一次启动会被 OOM 杀掉(`OOMKilled`,实测);已部署好的数据在 256 MB 上限下也能正常打字(2026-12-12 在同版本 librime 上实测)。Gateway 是 256 MB。容器名、卷名和 compose 的相同,所以**脚本和 compose 只用一种**。
- **镜像**:`ghcr.io/pinshuo-org/pinshuo-mini-backend-wanxiang` 和 `…/pinshuo-mini-gateway`,标签是版本号(发布时同时打 `latest`)。`PINSHUO_REGISTRY`、`PINSHUO_GATEWAY_IMAGE`、`PINSHUO_WANXIANG_IMAGE` 可以改。
- **万象数据**:在后端镜像的 `/var/lib/pinshuo/wanxiang-data`(版本、来源、许可证见 [`backends/wanxiang/README.md`](../backends/wanxiang/README.md#万象数据在镜像里))。`--wanxiang-dir` 把你的目录只读挂到同一个路径,盖住它;`--schema` 改方案标识。个人 `*.custom.yaml` 补丁放进你自己的数据目录里。
- **Gateway 配置**:镜像里是 [`gateway.example.toml`](gateway.example.toml);`--gateway-config` 换成自己的文件。
- **配置**:`install`、`update` 或加了 `--save` 时,把 `--runtime`、`--version`、`--wanxiang-dir`、`--schema`、`--gateway-config`、`--local` 记进 `~/.config/pinshuo-mini/config`(只认这几个键),`up`、`restart`、自启动沿用。
- **sudo 只用在装前端包**(root 直接运行,例如在容器里):Fedora 是 `dnf copr enable` 加 `dnf install`,Debian、Ubuntu 是加 APT 源加 `apt-get install`。不认识的发行版或 Arch 只装后端并说明原因。
- **实测范围(2026-12-12,Fedora)**:podman 6.2.1(rootless)和 docker 29.10.2(守护进程以 root 运行,用户 uid 是 1000)都用本机构建的镜像跑过 `up`、`status`、`logs`、`doctor`、`restart`、`down`,拼音候选正常;docker 下用户词库卷的 `chown` 步骤(uid 不是 1000 的情形)只单独验证了卷能写,没有用别的 uid 完整跑过;**没有验证**:rootless docker、`docker build`(`build` 命令在 docker 下)、Debian 和 Ubuntu 上的 docker、podman-docker 外壳(脚本检测到会让你改用 `--runtime podman`)。
- **不碰输入法进程**:不重启 fcitx5 或 IBus(在 KDE Wayland 上直接杀掉 fcitx5 会让桌面丢失输入),装好后打印要你自己做的步骤。
- **实测过的前端安装**:在干净的 Debian 13 和 Fedora 45 容器里(root,`frontend --frontend fcitx5`)加 APT 源或 COPR、装上 `pinshuo-mini-fcitx5` 0.2.0,Debian 上又装了 `pinshuo-mini-ibus`,重复运行不出错。容器里没有桌面,所以没有验证打字。**真实桌面的验证**:Fedora 45(KDE Wayland、fcitx5)上,用 v0.3.0 的两个公开镜像(脚本 `install --frontend none`,拉镜像不用登录)加 DNF 装的 `pinshuo-mini-fcitx5`,能打字出候选。
- **不支持**:Windows(用安装包加 [TCP 版](#tcp-版windows-前端用))、非 x86_64 的前端包、root 用户。

镜像第一次启动要部署万象方案(编译词典),一两分钟,`install` 和 `up` 会等到拼音可用。之后的启动很快(部署产物在卷里)。

## compose 编排(开发和冒烟)

下面是 `compose.yaml` 的用法。默认按 podman 写,需要 `podman.socket`;用 docker 见[用 docker 跑 compose](#用-docker-跑-compose)。它还要挂载你自己准备的万象数据目录;本地构建的镜像默认不内置万象数据(`PINSHUO_WANXIANG_BUNDLE=bundled` 才内置)。

## 前置条件

- rootless podman,用户是 uid 1000(`compose.yaml` 里的 `keep-id:uid=1000,gid=1000` 依赖它)。用 docker 见下一节。
- `podman compose` 需要用户态 podman socket。本仓库不替你启用它:

  ```bash
  systemctl --user enable --now podman.socket
  ```

  不想启用就换成别的编排方式;compose 文件本身不依赖它(`podman compose config` 不需要 socket)。
- 万象数据(见下文)。没有的话冒烟会用后端自带的测试方案,但不能用于日常输入。

### 用 docker 跑 compose

`compose.yaml` 里 podman 专有的几项都能用环境变量改掉,不用 `podman.socket`,用 `docker compose`(`compose.tcp.yaml` 用同样的变量,但没在 docker 下跑过):

| 变量 | podman 默认 | 用 docker 时 |
| --- | --- | --- |
| `PINSHUO_USERNS_MODE` | `keep-id:uid=1000,gid=1000` | 设成空(`PINSHUO_USERNS_MODE=`),docker 没有 keep-id |
| `PINSHUO_USER` | 空(不指定) | 守护进程以 root 运行时设成 `$(id -u):$(id -g)`;rootless docker 设成 `0:0` |
| `PINSHUO_LOG_DRIVER` | `k8s-file` | `json-file` |
| `PINSHUO_LOG_MAX_SIZE` | `10mb` | `10m` |

```bash
PINSHUO_USERNS_MODE= PINSHUO_USER="$(id -u):$(id -g)" PINSHUO_LOG_DRIVER=json-file PINSHUO_LOG_MAX_SIZE=10m \
  docker compose -f deploy/compose.yaml up -d
```

注意:具名卷 `wanxiang-user` 由 docker 按镜像里的属主(uid 1000)创建,你的 uid 不是 1000 时先改属主,否则后端写不进去:`docker run --rm --user 0:0 --entrypoint chown -v pinshuo-mini_wanxiang-user:/v pinshuo-mini-backend-wanxiang:local "$(id -u):$(id -g)" /v`。socket 目录 `PINSHUO_RUN_DIR` 要先存在、属于你(不然 docker 会以 root 创建它)。实测:docker 29.10.2 加 Compose v5.8.1(守护进程以 root 运行,uid 1000),`up` 后拼音 `ni` 出候选;`smoke.sh` 和 `smoke-image.sh` 仍然只用 podman。

## 和完整版拼说的区别

完整版(`repos/pinshuo`)在同一台机器上可能正在运行。mini 与它分开的地方:

| 项 | 完整版 | mini |
| --- | --- | --- |
| 共享 socket 目录 | `$XDG_RUNTIME_DIR/pinshuo` | `$XDG_RUNTIME_DIR/pinshuo-mini` |
| 万象数据目录 | `~/.local/share/pinshuo/wanxiang` | `~/.local/share/pinshuo-mini/wanxiang` |
| 容器名 | `pinshuo-gateway`、`pinshuo-wanxiang` | `pinshuo-mini-gateway`、`pinshuo-mini-wanxiang` |
| 镜像名 | `pinshuo-gateway:local`、`pinshuo-backend-wanxiang:local` | `pinshuo-mini-gateway:local`、`pinshuo-mini-backend-wanxiang:local` |
| 构建缓存、测试用的卷和工具链镜像 | `pinshuo-wanxiang-cargo`、`pinshuo-wanxiang-target`、`pinshuo-wanxiang-toolchain:local` | `pinshuo-mini-wanxiang-*`;`Containerfile` 的缓存挂载写了 `id=pinshuo-mini-*`(不写 id 时以挂载路径为键,会和完整版共用同一份缓存,拿到它编译过的协议 crate) |

mini 不会写到完整版的 socket 或镜像标签上。自己设 `PINSHUO_RUN_DIR` 指向完整版目录是错误的,别这样做。

## 准备万象数据(只有 compose 要)

用一键脚本不用做这一步:发布的镜像里有万象数据。用 compose 时才要自己准备。

万象方案数据(方案文件、词典、`lua/`、语法模型)是一份只读的共享数据,挂到后端的 `/var/lib/pinshuo/wanxiang-data`。
librime 的部署产物 `build/` 和用户词库写在具名卷 `wanxiang-user`(挂到 `/var/lib/pinshuo/wanxiang`)里,不写进数据目录。

- 数据目录默认是 `~/.local/share/pinshuo-mini/wanxiang`,用 `PINSHUO_WANXIANG_DIR` 覆盖。里面要有 `wanxiang.schema.yaml`。
- 建议从一份现成的万象目录复制一份专用拷贝,不要直接指向正在使用的 Rime 目录:

  ```bash
  mkdir -p ~/.local/share/pinshuo-mini/wanxiang
  cp -a ~/.local/share/fcitx5/rime/. ~/.local/share/pinshuo-mini/wanxiang/
  ```
- 个人的 `*.custom.yaml` 补丁要放进用户目录(卷),而不是只读的数据目录。这件事还没有用真实万象数据验证,归 M7。

## 起和停

```bash
cd repos/pinshuo-mini
podman compose -f deploy/compose.yaml up -d             # 启动(本机没有镜像时才构建)
podman compose -f deploy/compose.yaml up -d --build     # 强制重新构建镜像再启动(改了代码后用)
podman compose -f deploy/compose.yaml ps                # 状态
podman logs -f pinshuo-mini-gateway                     # 日志(k8s-file 驱动,单文件 10 MB)
podman compose -f deploy/compose.yaml down              # 停止并删除容器,保留卷(用户词库)
```

- 两个服务的 `stop_signal` 都是 `SIGINT`,`down` 会让它们优雅退出。
- 两个服务的启动命令先删掉上次留下的 socket 文件(`wanxiang.sock`、`gateway.sock`),再启动进程。原因:
  - 后端正常停止(退出码 0)后不删自己的 `wanxiang.sock`(已观察到两次),下次启动会报"监听路径已存在,不会覆盖"并退出。这是后端的缺陷,待 M2 修;这里的删除是部署侧的规避。
  - Gateway 正常停止时会删 `gateway.sock`(已观察到);崩溃或被强杀时不会,所以启动前也删。
  - 前提是一个后端独占一个 `PINSHUO_RUN_DIR`,不要让两套部署共用同一个目录。
- `down -v` 会删掉 `wanxiang-user` 卷,即用户词库和部署产物。只在要从头开始时使用。
- 环境变量(都有默认值,见 `compose.yaml` 开头的注释):

| 变量 | 默认值 | 说明 |
| --- | --- | --- |
| `PINSHUO_RUN_DIR` | `/run/user/1000/pinshuo-mini` | 共享 socket 目录,两个容器挂到 `/run/pinshuo` |
| `PINSHUO_WANXIANG_DIR` | `~/.local/share/pinshuo-mini/wanxiang` | 万象数据目录(只读) |
| `PINSHUO_WANXIANG_SCHEMA` | `wanxiang` | 方案标识;冒烟的测试方案用 `mini` |
| `PINSHUO_GATEWAY_CONFIG` | `./gateway.example.toml`(即 `deploy/gateway.example.toml`) | Gateway 配置(只读) |

要改 Gateway 配置,复制 `gateway.example.toml` 后用 `PINSHUO_GATEWAY_CONFIG` 指向复制的文件。

## 换后端

mini 一次只接一个拼音后端。除了默认的万象,`compose.yaml` 里还有四个按 profile 启用的备选,换后端 = 换 Gateway 配置加换后端容器:

| 后端 | 服务 / profile | Gateway 配置 | 数据 | 状态 |
| --- | --- | --- | --- | --- |
| 万象(默认) | `wanxiang` | `gateway.example.toml` | 镜像里有;compose 用 `PINSHUO_WANXIANG_DIR` | 完成 |
| 雾凇 | `rime-ice` | `gateway.rime-ice.example.toml` | `backends/wanxiang/scripts/prepare-rime-data.sh ice`,目录 `PINSHUO_RIME_ICE_DIR`(可写) | 同一个万象后端镜像换数据 |
| 白霜 | `rime-frost` | `gateway.rime-frost.example.toml` | `prepare-rime-data.sh frost`,目录 `PINSHUO_RIME_FROST_DIR`(可写) | 同上 |
| 青简 | `qingjian` | `gateway.qingjian.example.toml` | 镜像里只有样例词库;真词库只读挂进 `/data` | 原型,GPL-3.0-or-later |
| libime | `libime` | `gateway.libime.example.toml` | 镜像里装 Fedora 的 `libime-data` | 原型 |

```bash
cd repos/pinshuo-mini
podman compose -f deploy/compose.yaml down                      # 先停掉当前的(用户词库在卷里,保留)
backends/wanxiang/scripts/prepare-rime-data.sh ice              # 只有雾凇、白霜要
PINSHUO_GATEWAY_CONFIG=$PWD/deploy/gateway.rime-ice.example.toml \
  podman compose -f deploy/compose.yaml --profile rime-ice up -d --build gateway rime-ice
# 换回万象:down 之后 `podman compose -f deploy/compose.yaml up -d`
```

- 只写 `up -d gateway <后端>`:`gateway` 不依赖 `wanxiang`,万象不会被带起来。`down` 要带上同一个 `--profile`,否则 profile 里的容器不会被停掉。
- 各后端的套接字是 `<id>.sock`,和 Gateway 配置里的 `id`、`address` 一致;自己写配置时三处要对上。
- 换后端不会带走用户词库:各后端的用户词库各自存放(万象在卷里,雾凇、白霜在各自数据目录里)。
- **一键脚本 `pinshuo-mini.sh` 只认万象后端,不加换后端选项**(决定见 [`docs/development.md`](../docs/development.md) 的 M8):青简和 libime 没有发布镜像,脚本的容器参数又要和 `compose.yaml` 保持一致、还受发布流程的 `deploy-script` 任务约束,不值得为原型扩大它。**雾凇和白霜例外,脚本已经能用**:它们就是万象后端换一份数据,所以
  `pinshuo-mini restart --wanxiang-dir ~/.local/share/pinshuo-mini/rime-ice --schema rime_ice --save`(白霜同理,`rime-frost`、`rime_frost`)。这条路径里数据目录是**只读**挂载、用户词库在卷里,和 compose 的 `rime-ice` 服务(数据目录可写)不同;用一份刚克隆、librime 没往里写过的拷贝(`prepare-rime-data.sh` 取的)。`status` 里引擎标识仍显示 `wanxiang`。这条路径用 compose 的 `wanxiang` 服务加同样的 `PINSHUO_WANXIANG_DIR`、`PINSHUO_WANXIANG_SCHEMA` 验证过,没有直接跑脚本。
- 青简和 libime 是原型。发布的镜像在 `ghcr.io/pinshuo-org/pinshuo-mini-backend-qingjian` 和 `…-libime`(标签是版本号或 `latest`),不想本地构建就设 `PINSHUO_QINGJIAN_IMAGE`、`PINSHUO_LIBIME_IMAGE` 指到它们;一键脚本仍不起它们。适配测试和最终镜像的冒烟(`deploy/smoke-image.sh`)在 CI 的 `backends-extra` 任务里。雾凇、白霜是万象后端换数据,不单独进 CI(数据在本机)。换了后端先用 `pinshuo-cli` 冒烟(见下)。
- 许可证:雾凇、白霜(GPL-3.0)的数据只在你本机,不进镜像;青简镜像按 GPL-3.0-or-later 分发。见 [`docs/compliance/open-source-pinyin-samples.md`](../docs/compliance/open-source-pinyin-samples.md)。

## TCP 版(Windows 前端用)

Windows 的 TSF 前端只能连 `tcp:127.0.0.1:端口`,而 `compose.yaml` 里 Gateway 只在 Unix socket 上提供服务。TCP 版是另一个编排文件,和 `compose.yaml` 只有三处不同:

| | `compose.yaml` | `compose.tcp.yaml` |
| --- | --- | --- |
| 两个容器共享的 `/run/pinshuo` | 宿主目录 `PINSHUO_RUN_DIR` | 具名卷 `run`(宿主目录挂不进 Windows 上 podman 的虚拟机) |
| Gateway 配置 | `gateway.example.toml`,`listen = "unix:/run/pinshuo/gateway.sock"` | `gateway.tcp.example.toml`,`listen = "tcp:0.0.0.0:7001"` 加 `allow_non_loopback = true` |
| Gateway 的端口 | 不映射 | `127.0.0.1:7001`(`PINSHUO_GATEWAY_PORT` 改端口) |

```bash
podman compose -f deploy/compose.tcp.yaml up -d --build
# 前端连 tcp:127.0.0.1:7001(TSF 代理的默认地址);命令行客户端:
pinshuo-cli --address tcp:127.0.0.1:7001 status
```

两个文件用同一个项目名,**只能起一个**。

**为什么 Gateway 要在容器里监听 `0.0.0.0`:** 容器里监听 `127.0.0.1` 时,宿主经端口映射连不上(在 podman 6.2.1、rootless、pasta 下实验过);必须监听容器的所有网卡,宿主才能映射到它。Gateway 默认只接受回环地址,所以多了一个配置项 `allow_non_loopback`,不写就还是拒绝 `0.0.0.0`。

**安全:前端协议没有鉴权。** 谁能连上这个端口,谁就能读到输入的拼音和上屏文字。所以 `compose.tcp.yaml` 把端口只映射到宿主的 `127.0.0.1`,**不要改成别的地址,也不要去掉地址前缀**(只写 `7001:7001` 会监听所有网卡)。`PINSHUO_SMOKE_TRANSPORT=tcp deploy/smoke.sh` 会检查 `podman port` 的结果恰好是 `127.0.0.1:<端口>`。

验证过的:Linux 上 rootless podman,宿主经 `tcp:127.0.0.1:7001` 走完冒烟的五步(CI 的 `compose-smoke` 每次都跑)。**没验证的:** Windows 上的 podman(`podman machine`)能不能把虚拟机里的端口转到 Windows 的 `127.0.0.1`,以及 TSF 代理连它。这两件事 CI 的 Windows runner 做不了(没有 Linux 容器)。

## socket 在哪

- Gateway 前端服务:`$PINSHUO_RUN_DIR/gateway.sock`,默认是 `$XDG_RUNTIME_DIR/pinshuo-mini/gateway.sock`。前端和命令行客户端都连它。
- 后端引擎服务:`$PINSHUO_RUN_DIR/wanxiang.sock`。只有 Gateway 应该连它。
- 两个 socket 都是 Unix socket,不做端口映射。

## 用 pinshuo-cli 冒烟

命令行客户端只用于测试和冒烟,不是产品前端。先构建:

```bash
cd repos/pinshuo-mini
cargo build --locked -p pinshuo-cli
export PINSHUO_GATEWAY_ADDR="unix:$XDG_RUNTIME_DIR/pinshuo-mini/gateway.sock"
target/debug/pinshuo-cli status          # 能力和后端状态,拼音可用时退出码 0
target/debug/pinshuo-cli type ni         # 逐键输入,每步打印预编辑和候选页
target/debug/pinshuo-cli pick ni --index 0   # 选第一个候选上屏
target/debug/pinshuo-cli session ni --index 0   # 输入 → 翻页 → 选词 → 重置
target/debug/pinshuo-cli session --interactive  # 从标准输入逐行读 type/next/prev/pick/reset/quit
```

输出是 `键=值` 行,字段固定。退出码:0 成功;1 连接或请求失败;2 参数无效(未发请求);3 拼音能力不可用。
`--address` 写在子命令前面的全局参数里;不写时读 `PINSHUO_GATEWAY_ADDR`。

完整的自动冒烟:

```bash
deploy/smoke.sh                          # 测试方案(backends/wanxiang/tests/data,真 librime)
deploy/smoke.sh ~/.local/share/pinshuo-mini/wanxiang   # 真实万象数据
```

它会起两个容器,依次验证:状态可用 → 输入 `ni` 有候选 → 选词上屏 → 停掉后端后状态和输入都是退出码 3 → 重新启动后端后恢复可用。
测试方案下 `ni` 的第一个候选应为 `你`,上屏也是 `你`。任何一步不通过就以退出码 1 结束,并打印两个容器的最近日志。
冒烟结束时会关掉两个容器;测试方案的卷会删掉,真实数据的卷保留。
冒烟默认不重建镜像(本机已有 `pinshuo-mini-*` 镜像时直接用);改了代码后用 `PINSHUO_SMOKE_BUILD=1 deploy/smoke.sh` 强制重建。

冒烟时如果已经有 `pinshuo-mini-*` 的容器在运行,脚本会拒绝启动,避免动到正在用的那一套。

## 常见问题

- `podman compose` 报连接错误:没有启用 `podman.socket`,见前置条件。
- Gateway 一直报拼音不可用:后端没起来或数据没挂对。看 `podman logs pinshuo-mini-wanxiang`;没有 `wanxiang.schema.yaml` 时后端会报找不到方案。
- 启动时报 socket 已存在:compose 启动时会先删掉旧 socket,正常不会出现。如果出现,说明不是通过 compose 启动的(例如手动 `podman run` 且没有删除旧文件),先 `down`,再删除 `$PINSHUO_RUN_DIR/*.sock`。
- 装好前端、后端也在跑,但切到拼说mini 没有候选:先 `pinshuo-mini doctor`。它检查容器运行时(podman 或 docker)、容器、`gateway.sock`、拼音能力和前端包,并给出处理办法。前端连 Gateway 是惰性的,第一次按键才建立连接,所以后端晚于前端启动也没关系。
- 重启或重新登录后不能用了:socket 目录在 `/run` 下,重启后会消失,容器也不会自己回来。`pinshuo-mini up` 再起一次,或 `pinshuo-mini autostart on` 一劳永逸。
- fcitx5 里找不到「Pinshuo mini」:包装上之后 fcitx5 要重新加载(注销再登录最稳;KDE Wayland 上不要 kill fcitx5),然后在 fcitx5 配置里把它加进输入法列表。
- 后端容器反复重启、状态是 `OOMKilled`:内存上限低于部署峰值(约 1 GB)。默认是 2 GB,检查有没有把 `PINSHUO_WANXIANG_MEMORY` 改小。部署完成后(部署产物在用户词库卷里)稳态远低于这个数,所以通常只在第一次启动,或用 `down -v` 删掉卷之后才会撞上限。
- 拉镜像报 403 或 unauthorized:镜像应该是公开的。自己 fork 或换了 `PINSHUO_REGISTRY` 时,确认那边的包也设成了 Public(GHCR 的包默认私有,见 [`docs/development.md`](../docs/development.md))。
