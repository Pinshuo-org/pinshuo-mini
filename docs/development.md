# 开发与发布

拼说mini 的实现范围、进度、构建测试、持续集成和发布流程。产品介绍和安装见 [README.md](../README.md),组件关系见 [architecture.md](architecture.md)。

## 目标

把 Pinshuo 的核心结构在本仓库里实现一遍,范围是两部分:

- **Gateway**:会话的中枢,前端通过它拿到候选,后端通过它接入。
- **万象拼音后端**:用 `librime` 驱动万象方案(`rime_wanxiang`)的拼音提供者,作为第一条要走通的路径。

完整版里这两部分的设计见 Pinshuo 仓库的决策记录 `docs/decisions/0010-wanxiang-pinyin-provider.md` 和 `docs/decisions/0017-wanxiang-ffi-in-rust.md`。

## 范围

- **只做拼音**:不做语音,也不做语音相关的协议、特性和错误码。
- **一次只接一个拼音后端**:不做多路融合、候选来源和慢路淘汰。Gateway 配置里登记的拼音后端只有一个;可选的开源后端有万象(默认)、雾凇、白霜、青简(原型)、libime(原型),换后端是换配置加换容器,见 [`deploy/README.md`](../deploy/README.md#换后端)。后端的许可证核对见 [`compliance/open-source-pinyin-samples.md`](compliance/open-source-pinyin-samples.md)。
- **前端用各平台的默认输入法框架**:Linux 上支持 IBus 和 fcitx5,Windows 上支持 TSF。候选用框架自带的候选窗显示(IBus 的 `IBusLookupTable`、fcitx5 的候选窗);TSF 没有通用的系统候选窗可用,由 DLL 自己画一个 GDI 窗口。**不做独立的候选面板或界面辅助进程**。命令行客户端只用于测试和冒烟,不是产品前端。

协议是完整版的子集,字段号和名字与完整版一致,见 [`protocol/README.md`](../protocol/README.md)。代码从完整版复制后精简,不引用完整版仓库。

## 状态

进行中。

| 步骤 | 内容 | 状态 |
| --- | --- | --- |
| M0 | 协议子集([`protocol/`](../protocol/README.md)) | 完成 |
| M1 | 协议 crate([`crates/pinshuo-proto`](../crates/pinshuo-proto)) | 完成 |
| M2 | 万象后端([`backends/wanxiang`](../backends/wanxiang/README.md)) | 完成(宿主机和 Fedora 45 容器里的真 `librime` 测试都通过) |
| M3 | Gateway 核心([`gateway`](../gateway)):配置、后端登记、能力发现、健康检查、超时降级、断线重连 | 完成(没有前端服务) |
| M4 | Gateway 的 `ClientService`(会话、拼音按键、翻页、选词、重置),供 IBus 引擎连接 | 完成(`gateway/tests/frontend.rs` 22 个集成测试:经真 gRPC 客户端,回环 TCP 和 unix socket 各有覆盖,后端为 MockIme,未用真 librime;`cargo test --offline --locked` 全工作区通过) |
| M5 | 前端核心([`frontends/core`](../frontends/core/README.md),框架无关)和 IBus 引擎([`frontends/ibus`](../frontends/ibus/README.md),纯 Rust):按键转给 Gateway,候选交给 IBus 自带的候选表显示 | 完成(范围只到核心和 IBus:核心 45 个测试通过,对着进程内假 Gateway,未对接真 Gateway;IBus 在 Fedora 45 容器里 15 个单元测试和 35 项端到端检查全部通过,真 ibus-daemon 拉起引擎进程;未在真桌面会话或真应用里验证打字;fcitx5 和 TSF 未做) |
| M5b | fcitx5 引擎([`frontends/fcitx5`](../frontends/fcitx5/README.md)):Rust cdylib 加一层 C++ 薄壳,用 fcitx5 自带的候选窗 | 完成(范围只到容器里的集成测试:Fedora 45、fcitx5 5.1.23,Rust 核心 14 个单元测试加 19 个 C ABI 测试,真 fcitx5 加载插件 7 个模式、拼音场景 16 个、壳回调 6 个全部通过,对着假 Gateway;RPM 打包检查 77 项通过;另有 COPR、AUR、APT 三条发行版通道的打包,见 [`packaging/`](../packaging/README.md);未在真桌面里验证打字,未对接真 Gateway) |
| M5c | Windows TSF 前端([`frontends/tsf`](../frontends/tsf/README.md)):薄 TSF DLL 加代理进程,候选画在 DLL 自己的 GDI 窗口里;独立 Cargo 工作区 | 完成(Linux 上 43 个测试通过;`x86_64-pc-windows-msvc` 编出 DLL、代理和 NSIS 安装器;GitHub 的 `windows-latest` 上命名管道测试原生通过,桌面端到端 9 项断言在 zh-CN 加进语言列表后连续两次通过,**要求用户的语言列表里有 zh-CN**;安装包在 `windows-latest` 上静默安装后检查文件和注册表、对安装出来的副本再跑一遍桌面端到端、静默卸载后确认目录、注册表和代理进程都清理干净(`tsf-installer`);个人桌面版 Windows 未验证;只构建了 x86_64;连 Gateway 用 `deploy/compose.tcp.yaml`(容器监听 0.0.0.0,端口只映射到宿主 127.0.0.1),Linux 上走通五步冒烟,Windows 上 podman 的端口转发未验证,见该目录 README) |
| M6 | 编排(`deploy/compose.yaml`、`gateway.toml`)、命令行客户端冒烟 | 完成(`tools/pinshuo-cli` 29 个测试:单元 10、集成 16、示例配置 3;`deploy/smoke.sh` 用测试方案(真 librime、真 Gateway、真 socket)连续两次通过全部五步;真实万象数据的冒烟归 M7;`cargo test --offline --locked` 全工作区 191 通过) |
| M7 | 用真实万象数据,在各平台前端里端到端冒烟(含真桌面里的 IBus、fcitx5,真实 Windows 上的 TSF,以及 Windows 连 Gateway 的方式) | 未开始 |
| M8 | 更多开源拼音后端(可切换的单后端):雾凇、白霜(万象后端镜像换数据,[`backends/wanxiang`](../backends/wanxiang/README.md#其他-rime-方案雾凇白霜))、青简([`backends/qingjian`](../backends/qingjian/README.md),原型)、libime([`backends/libime`](../backends/libime/README.md),原型) | 完成(范围到后端和编排:四个后端各用 `compose.yaml` 的 profile 服务加对应的 `gateway.<id>.example.toml` 起容器,经 mini 的 Gateway 用 `pinshuo-cli` 输入 `nihao`、选词上屏"你好"、翻页、重置,全部通过(雾凇 14 秒、白霜 24 秒就绪,青简和 libime 秒级);青简适配测试 6 项、libime 6 项在 Fedora 45 容器里对着真引擎通过,CI 的 `backends-extra` 跑同样的脚本;根工作区 `cargo test` 通过。**没有验证**:真桌面里的 IBus、fcitx5 打字(归 M7)、青简真词库(只用样例词库,候选很少)、libime 的延迟和质量、最终镜像在 GitHub 上的发布(`backends-extra` 已在 GitHub 上通过;发布的 `images` 任务要等下一次真实发布才会跑到)) |

## 构建和测试

```bash
cargo test            # 协议 crate、万象后端(没有 librime-devel 时用模拟输入法)和 Gateway
backends/wanxiang/tests/run-in-container.sh test   # Fedora 45 容器里,含真 librime
backends/qingjian/tests/run-in-container.sh test   # 青简(原型),要联网取青简源码
backends/libime/tests/run-in-container.sh test     # libime(原型)
```

## 持续集成

所有测试都在 GitHub Actions 里跑([`.github/workflows/ci.yml`](../.github/workflows/ci.yml)),每次推送到 `main`、每个拉取请求和手动触发各一遍。中转库(Gitea)不跑。

| 任务 | 平台 | 测什么 | 必须通过 |
| --- | --- | --- | --- |
| `rust` | Linux | 协议契约、Gateway、万象后端(模拟输入法)、命令行客户端、前端核心、fcitx5 核心 | 是 |
| `wanxiang-librime` | Linux 容器 | 万象后端对着真 `librime` | 是 |
| `backends-extra` | Linux 容器 | 青简后端(`backends/qingjian/tests/run-in-container.sh test`,取源码后对着真 `qingjian-core`)和 libime 后端(`backends/libime/tests/run-in-container.sh test`,对着真 libime 和 `libime-data`;出现"跳过"算失败) | 是 |
| `ibus` | Linux 容器 | 真 `ibus-daemon` 拉起真引擎进程,按键、候选、上屏 | 是 |
| `fcitx5` | Linux 容器 | 真 fcitx5 加载插件并走完拼音场景;构建 RPM,装进干净系统后复测 | 是 |
| `tsf-cross` | Linux 容器 | TSF 的逻辑测试,交叉编译 DLL、代理和 NSIS 安装器 | 是 |
| `tsf-windows` | `windows-latest` | TSF 全部测试,含只能在 Windows 上跑的命名管道测试(已通过) | 是 |
| `tsf-desktop` | `windows-latest` | 注册 DLL,在桌面会话里端到端测试 | 是(先把 zh-CN 加进语言列表) |
| `tsf-installer` | `windows-latest` | 静默安装 NSIS 安装包、检查文件和注册表项、静默卸载并确认清理干净 | 是 |
| `compose-smoke` | Linux 容器 | Gateway 和万象后端两个容器,用 `pinshuo-cli` 走一条完整路径 | 是 |
| `deploy-script` | Linux 容器 | 一键脚本 `deploy/pinshuo-mini.sh`:`shellcheck`、装前端命令的 `--dry-run`(Fedora、Debian、Ubuntu、Arch、不认识的发行版)、构建镜像(不内置万象数据)、`podman run` 起两个容器(不用 `podman.socket`)、容器里的 `pinshuo-cli` 核对拼音、`down` | 是 |

分支保护只需要要求 `ci-pass`。不在 CI 里的:真实万象数据和真桌面里的打字(M7)、macOS(没有前端)。

## 发布

发布走"先起草,再发布"两步,工作流都只在 GitHub 上跑:

| 工作流 | 触发 | 做什么 |
| --- | --- | --- |
| [`release-draft-action.yml`](../.github/workflows/release-draft-action.yml) | 推送到 `main`、手动 | 用 `HagiCode-org/hagi-release-drafter` 按 Conventional Commits 起草下一个 `vX.Y.Z` 草稿,只起草不发布。手动运行可填 `version` 指定版本号 |
| [`release-publish-scheduled.yml`](../.github/workflows/release-publish-scheduled.yml) | 每天太平洋时间 00:00、手动 | 夜间发布:草稿目标提交上的 `ci-pass` 成功,才把最新草稿发布(GitHub 随之创建标签),并启动 `release.yml`;没成功就留着草稿。手动运行可选 `dry_run`(只检查、不发布)和 `ignore_ci_gate`(跳过门禁) |
| [`release.yml`](../.github/workflows/release.yml) | 夜间发布之后自动、在 GitHub 界面手动发布草稿后自动、手动(填 `tag`) | 构建 Windows 安装器、fcitx5 和 IBus 的 RPM 与 deb,把一键脚本(`DEFAULT_VERSION` 写成版本号)连同 `SHA256SUMS` 挂到发布上并核对;核对通过后推到包管理器(COPR、AUR、APT 仓库、Launchpad PPA,见 [`packaging/README.md`](../packaging/README.md),缺机密就跳过;PPA 传的是源码包,orig 压缩包也挂在发布上),并构建 Gateway、万象后端、青简后端和 libime 后端镜像,用一键脚本在 CI 里起一遍万象(内置的真实万象数据)、用 `deploy/smoke-image.sh` 各起一遍青简和 libime,通过才推到 GHCR(`images` 任务,版本号和 `latest` 两个标签);不填 `tag` 只构建 |

- `release.yml` 里与平台无关的步骤(校验标签、收集资产、写入一键脚本的版本号、生成校验和、挂到发布、核对资产)由 [`pinshuo-release-kit`](https://github.com/Pinshuo-org/pinshuo-release-kit) 的 `bin/release` 完成。工作流顶部的 `RELEASE_KIT_REF` 把它固定到一个提交,各任务先检出到 `.release-kit` 再调用;升级就改这个提交号。发布上必须有哪些资产写在 [`.release/assets.expect`](../.release/assets.expect),新增一种安装包时在那里加一行。COPR、AUR、APT 仓库、PPA 和镜像这几个任务也调用它(跳过判断、GPG 导入、COPR 提交、AUR 更新、收集已发布的 deb、APT 仓库的构建和签名、PPA 的签名上传、镜像构建和推送);包名、PKGBUILD 路径这类产品相关的值写在工作流的命令行里。`packaging/` 下只留各平台自己的打包脚本(含 PPA 源码包的生成)。镜像清单在 [`.release/images.conf`](../.release/images.conf)。这些任务只在带标签的发布里运行。
- 提交标题要写成 Conventional Commits(`feat(scope): …`、`fix(scope): …`):标题决定版本号和发布说明。标题里带 `skip-release-notes` 的提交不进说明、不升版本。
- 版本号只取自标签;`Cargo.toml` 和 CMake 里的 `0.1.0` 是占位,不要为发布去改。
- 发布里有 Windows 安装器(`pinshuo-mini-<版本>-windows-x86_64-setup.exe`)、fcitx5 的 RPM(`pinshuo-mini-fcitx5-<版本>-1.x86_64.rpm`,Fedora 45 构建)、deb(`pinshuo-mini-fcitx5_<版本>-1_amd64.deb`,Debian 13 构建)和 `SHA256SUMS`,文件本身都**未签名**(APT 仓库的元数据有签名)。IBus 的 RPM 和 deb(`pinshuo-mini-ibus-<版本>-1.x86_64.rpm`、`pinshuo-mini-ibus_<版本>-1_amd64.deb`)也在发布里,还有一键脚本 `pinshuo-mini.sh`。镜像不在发布资产里,在 GHCR:`ghcr.io/pinshuo-org/pinshuo-mini-gateway`、`ghcr.io/pinshuo-org/pinshuo-mini-backend-wanxiang`,以及备选后端(原型)`ghcr.io/pinshuo-org/pinshuo-mini-backend-qingjian`(**GPL-3.0-or-later**,镜像里的 `/usr/share/licenses/pinshuo-backend-qingjian/` 有许可证文本和对应源码说明)、`ghcr.io/pinshuo-org/pinshuo-mini-backend-libime`,标签是版本号和 `latest`;后端镜像里有万象数据(CC-BY-4.0,见 [`backends/wanxiang/README.md`](../backends/wanxiang/README.md#万象数据在镜像里))。
- **第一次推镜像之后要做一次手动设置**:GHCR 的包默认是私有的。在组织的 Packages 里把两个包改成公开(镜像带 `org.opencontainers.image.source` 标签,通常会自动关联到本仓库,没有就在包设置里手动关联),否则 `pinshuo-mini.sh install` 拉不下来。公开之前一键命令不可用,README 的手动安装方式仍然可用。(v0.3.0 的两个包已经设成公开,匿名拉取和一键脚本在本机验证过;以后新增镜像包,第一次推送后同样要手动公开一次。**`pinshuo-mini-backend-qingjian` 和 `pinshuo-mini-backend-libime` 是新包,第一次发布后各要手动公开一次**,检查关联到本仓库;没公开之前别人拉不下来。)
- 在 GitHub 界面直接发布草稿也会触发 `release.yml`(`release: published` 事件,标签取自这次发布);夜间发布用 `GITHUB_TOKEN`,不触发这个事件,仍由 `release-publish-scheduled.yml` 显式 dispatch,所以不会重复构建。
- 手动发布前先确认:运行 `release-publish-scheduled.yml` 并勾选 `dry_run`,在运行摘要里看草稿、目标提交的 `ci-pass` 和发布说明,没问题再不勾选重跑。
- 推送到 `main` 之后,发布前检查 `gh release list -R Pinshuo-org/pinshuo-mini`:草稿名不对就用 `gh workflow run release-draft-action.yml -f version=X.Y.Z` 重新起草。
