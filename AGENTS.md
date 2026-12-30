# AGENTS.md

给 agent 的指南。人读的产品介绍和安装见 [README.md](README.md),范围、进度、CI 和发布见 [docs/development.md](docs/development.md),组件关系和一次打字的调用过程见 [docs/architecture.md](docs/architecture.md)。

## 目录

- `protocol/`:两份 gRPC 契约。`client/client.proto` 是前端 ↔ Gateway,`engine/engine.proto` 是 Gateway ↔ 拼音后端。契约先于实现:改动时,同一个提交里同步更新用到它的组件和说明。字段号和名字与完整版一致(见 `protocol/README.md`)。
- `crates/pinshuo-proto/`:协议的 Rust crate,`build.rs` 从 `protocol/` 生成客户端和服务端桩。
- `gateway/`:Gateway 核心,包括配置、后端登记、能力发现、健康检查、超时降级、会话。
- `backends/wanxiang/`:万象拼音后端,用 librime 驱动万象方案;同一个镜像换数据目录和 `--schema` 也跑雾凇、白霜(`scripts/prepare-rime-data.sh` 取数据)。
- `backends/qingjian/`、`backends/libime/`:青简(GPL-3.0-or-later,原型)和 libime(LGPL 动态链接,原型)后端,各是独立的 Cargo 工作区、独立的镜像,不在根工作区里。青简源码按 `QINGJIAN_REF` 检出到 `backends/qingjian-src`,已忽略,不提交。mini 一次只接一个拼音后端,换后端见 `deploy/README.md`。许可证核对在 `docs/compliance/open-source-pinyin-samples.md`。
- `frontends/core/`:框架无关的前端核心。`frontends/ibus/`(纯 Rust)、`frontends/fcitx5/`(Rust cdylib 加 C++ 薄壳)是 Linux 前端。`frontends/tsf/` 是 Windows 前端,`frontends/macos/` 是 macOS 前端(InputMethodKit,候选用系统的 `IMKCandidates`),两者各是独立的 Cargo 工作区,不在根工作区里。
- `tools/pinshuo-cli/`:测试和冒烟用的命令行客户端,不是产品前端。
- `deploy/`:一键脚本 `pinshuo-mini.sh`(Linux 用户日常用它)、`macos/pinshuo-mini.sh`(macOS,从仓库里运行:本机构建镜像、起容器、装输入法)、compose 编排(开发和冒烟)、示例配置和 `smoke.sh`。
- `packaging/`:COPR、AUR、APT、Launchpad PPA、deb 打包。PPA 用的 `debian/` 和 Debian 13 的 deb 共用 `packaging/deb/debian/`,改它之后两条都要跑:`packaging/deb/build-deb.sh` 和 `packaging/deb/build-ppa-source.sh` 加 `packaging/deb/test-ppa.sh`。
- `.release/`:`assets.expect` 是发布上必须有的资产清单,`release.yml` 的 `verify` 任务读它;`images.conf` 是 `images` 任务构建推送的镜像清单。`.release-kit/` 和 `.release-config/` 是工作流检出的发布工具和清单副本,已被忽略,不要提交(否则会混进源码包)。`verify` 和 `images` 任务的清单取自运行工作流的提交而不是标签,所以给加入清单之前的旧标签重跑也能用。
- `.github/workflows/`:GitHub 上的 CI 和发布。`.gitea/workflows/sync-main.yml` 把 `main` 同步到 GitHub。

## 构建与测试

根工作区,与 CI 的 `rust` 任务一致。不需要 librime,万象后端用模拟输入法:

```bash
cargo test --locked
cargo test --locked -p pinshuo-gateway    # 单个 crate 同理
```

容器测试只需要 rootless podman,在 Fedora 45 容器里跑:

```bash
backends/wanxiang/tests/run-in-container.sh test    # 真 librime
backends/qingjian/tests/run-in-container.sh test    # 青简(原型),要联网取源码
backends/libime/tests/run-in-container.sh test      # libime(原型),出现"跳过"算失败
frontends/ibus/tests/run-in-container.sh all        # 真 ibus-daemon
frontends/fcitx5/tests/run-in-container.sh all      # 真 fcitx5;package 为 RPM 打包检查
frontends/tsf/tests/run-in-container.sh all         # Linux 逻辑测试、Windows 目标交叉编译、NSIS 安装器
deploy/smoke.sh                                     # 起 Gateway 和后端容器,走完五步
```

macOS 前端在它自己的目录里测(`logic/` 在 Linux 上也能测,`app/` 只在 macOS 上编译出内容):

```bash
cd frontends/macos && cargo test --locked && cargo clippy --locked --all-targets -- -D warnings
```

Windows 专用的测试(命名管道、桌面端到端、安装器)只在 `windows-latest` 上跑,见 `.github/workflows/ci.yml`。在本机没有跑过的,不要写成已验证。

## 约定

- 提交标题用 Conventional Commits(`feat(scope): …`、`fix(scope): …`)。标题决定版本号和发布说明。不进说明、不升版本的提交,标题里带 `skip-release-notes`。
- 版本号只取自标签。`Cargo.toml` 和 CMake 里的 `0.1.0` 是占位,为发布去改它们是错的。
- `Cargo.lock` 随仓库提交。依赖版本集中在根 `Cargo.toml` 的 `[workspace.dependencies]`。
- 改了 `protocol/`、`gateway/src/frontend/pinyin.rs`、`gateway/src/route.rs`、`frontends/core/README.md` 或 `deploy/compose.yaml` 之一,同步更新 `docs/architecture.md`。它开头的 `Sources:` 行列出了这些来源。
- `docs/images/` 里的图(AVIF,中英文各一份)是 `epic-infographics` 的剖面图风格画的,README 和 `docs/architecture.md` 引用它们;生成脚本在 `docs/images/src/`,用法见 `docs/images/README.md`。改了 `docs/architecture.md` 的图对应的内容后,重画那张图(Mermaid 源留在文档里的折叠块中),并同步文档站 `Pinshuo.Docs` 的 `src/assets/mini/`。图是 AVIF,PNG 只是中间产物,不提交。
- 一键脚本 `deploy/pinshuo-mini.sh` 用 `podman run` 或 `docker run`(`--runtime`、`PINSHUO_RUNTIME` 指定,默认有 podman 用 podman),不依赖 `podman.socket` 和 compose。两个运行时的差别(用户映射、日志驱动)只放在 `cmd_up` 里,别处统一用 `"$RT"`,不要写死 `podman`;入口用 `--entrypoint /bin/sh` 加 `-c`,不要用 JSON 数组(docker 不认)。它的容器参数要和 `deploy/compose.yaml` 保持一致(改一边就同步另一边);`DEFAULT_VERSION` 那一行带 `# release-stamp` 标记,发布时由 `release.yml` 的 `deploy-script` 任务替换,不要手动改成版本号,也不要改掉这个标记。脚本不重启 fcitx5 或 IBus,不要加这个动作。提交前跑 `shellcheck deploy/pinshuo-mini.sh`。
- `deploy/macos/pinshuo-mini.sh` 要能在 macOS 自带的 bash 3.2 上运行。它的容器参数和网关配置与 `deploy/compose.tcp.yaml`、`deploy/gateway.tcp.example.toml` 一致,改一边就同步另一边。它默认在本机构建 `:local` 镜像;`--version X.Y.Z` 拉发布的镜像(0.6.0 起有 arm64)。发布资产里的 `pinshuo-mini-<版本>-macos-universal.zip` 只有输入法本身,临时签名、未公证(还没有 Developer ID 证书),安装步骤在两份 README 里。
- `.dockerignore` 是 `.containerignore` 的副本(docker 不读后者),改一个就同步另一个。
- 万象数据在后端镜像里(`backends/wanxiang/Containerfile` 的 `WANXIANG_VERSION`、`WANXIANG_ZIP_SHA256`、`WANXIANG_GRAM_SHA256`)。升级时三个一起改,校验和取自上游发布的 digest;许可证是 CC-BY-4.0,署名文件在镜像里,不要去掉。
- 两个镜像的运行阶段从 `scratch` 起,用 `dnf --installroot` 装最小根文件系统,二进制用根 `Cargo.toml` 的 `[profile.container]` 构建。Gateway 约 14 MB:`glibc`、`libgcc` 加静态 `busybox`(只给入口命令用 `sh` 和 `rm`),并删掉了 bash、`ldconfig`、iconv 数据和 rpmdb(所以镜像扫描工具认不出里面的包版本)。后端不含数据几十 MB:`librime` 及插件加 `bash`、`coreutils-single`。要在镜像里多一个命令或库,加到 `rootfs` 阶段;Gateway 里 busybox 目前只链了 `sh` 和 `rm`,要别的命令得自己加链接。
- 容器的 Fedora 软件源缓存由 Containerfile 的 `FEDORA_CACHE` 控制:默认 `auto`,连得上 NAS 才启用;`--build-arg FEDORA_CACHE=off` 关闭。相关行带有 `# package-cache: nas-fedora` 标记,便于检索。
- 镜像在 x86_64 和 arm64 两个原生 runner 上分别构建(`images` 任务,标签带 `-<arch>`),`image-manifests` 任务再合成版本号和 `latest` 标签。合成用发布工具的 `images join`。不带 tag 手动运行 `release.yml` 会构建并冒烟两种架构,不推送。
- `release.yml` 的平台无关步骤调用 `pinshuo-release-kit`(固定在顶部的 `RELEASE_KIT_REF`,值是 kit 版本标签指向的提交,注释里写版本号;`sync-main` 不同步标签)。要改这些步骤的行为,去那个仓库改并跑它的 `tests/run.sh`,给 kit 打新标签,再更新这里的提交和版本号;不要把逻辑写回工作流里。APT 仓库的建库签名(`apt-repo`)、PPA 的签名上传(`upload-ppa`)、AUR 更新(`publish-aur`)也在 kit 里,本仓库的 `packaging/` 不再有这三个脚本,产品相关的参数写在 `release.yml` 的命令行上。检出顺序是先本仓库、再发布工具(本仓库的检出会清掉多余目录)。

## 陷阱

- 青简、libime 后端不在根工作区,根的 `cargo test` 不含它们:青简要 Rust 1.100(Fedora 45 容器),libime 要 `libime-devel` 和 `fcitx5-devel`(宿主机没有时测试打印"跳过"并通过,不算验证过)。命令是各自的 `tests/run-in-container.sh test`(CI 的 `backends-extra` 任务跑它们)。青简的镜像按 GPL-3.0-or-later 分发,不要把雾凇词库放进去。
- 后端镜像默认会下载约 400 MB 的万象数据。只想验证代码、不要数据时加 `--build-arg WANXIANG_DATA=none`(compose 的本地构建默认就是这样)。
- GHCR 的包第一次推送后是私有的,要在组织设置里手动改成公开(见 `docs/development.md`)。青简、libime 两个后端镜像也在 `release.yml` 的 `images` 任务里发布,是新包,第一次发布后同样要公开。青简镜像按 GPL-3.0-or-later 分发:改 `backends/qingjian/Containerfile` 时保留镜像里的 `LICENSE` 和 `SOURCE`,`SOURCE` 要写对 `QINGJIAN_REF`。
- `target/`、`frontends/tsf/target/`、`frontends/tsf/dist/`、`packaging/dist/` 是构建产物,已被忽略,不要提交。
- `frontends/tsf/tests/run-in-container.sh lock` 会联网 `cargo fetch`(读写挂载,可能更新 `Cargo.lock`);其他模式只读挂载,用 `--locked`。提交前检查 `Cargo.lock` 的差异。
- 中转库(Gitea)不跑 CI。工作流都带 `github.server_url == 'https://github.com'` 判断。
- 推送 `main` 之后,`sync-main` 会快进同步到 GitHub。不要给本仓库加推送镜像,也不要强推。
- macOS 前端的控制器类必须在创建 `IMKServer` **之前**注册。顺序反了,应用照样激活输入法,但按键全部按英文字母上屏。
- TSF 桌面测试要求用户的语言列表里有 zh-CN。没有的话 DLL 不加载,测试会假失败。
- 发布走"先起草、再发布"两步。手动发布前先运行 `release-publish-scheduled.yml` 并勾选 `dry_run`,确认草稿、`ci-pass` 和发布说明,再正式运行。

## 不要碰

- `LICENSE` 和 `NOTICE`(Apache-2.0)。
- 不要把完整版 Pinshuo 的代码或仓库引用带进来。本仓库的代码是从完整版精简复制的,不引用完整版仓库。
- 不要提交 `target/`、`dist/`、`packaging/dist/` 等生成物。
