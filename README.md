# 拼说mini

[拼说(Pinshuo)](https://github.com/Pinshuo-org/pinshuo) 的精简版:只实现核心结构,走通一条最短的路径。

*A trimmed-down Pinshuo: only the core structure, one end-to-end path.*

## 目标

把 Pinshuo 的核心结构在本仓库里实现一遍,范围是两部分:

- **Gateway**:会话的中枢,前端通过它拿到候选,后端通过它接入。
- **万象拼音后端**:用 `librime` 驱动万象方案(`rime_wanxiang`)的拼音提供者,作为第一条要走通的路径。

完整版里这两部分的设计见 Pinshuo 仓库的决策记录 `docs/decisions/0010-wanxiang-pinyin-provider.md` 和 `docs/decisions/0017-wanxiang-ffi-in-rust.md`。

## 状态

进行中。

| 步骤 | 内容 | 状态 |
| --- | --- | --- |
| M0 | 协议子集([`protocol/`](protocol/README.md)) | 完成 |
| M1 | 协议 crate([`crates/pinshuo-proto`](crates/pinshuo-proto)) | 完成 |
| M2 | 万象后端([`backends/wanxiang`](backends/wanxiang/README.md)) | 完成(宿主机和 Fedora 45 容器里的真 `librime` 测试都通过) |
| M3 | Gateway 核心([`gateway`](gateway)):配置、后端登记、能力发现、健康检查、超时降级、断线重连 | 完成(没有前端服务) |
| M4 | Gateway 的 `ClientService`(会话、拼音按键、翻页、选词、重置),供 IBus 引擎连接 | 完成(`gateway/tests/frontend.rs` 22 个集成测试:经真 gRPC 客户端,回环 TCP 和 unix socket 各有覆盖,后端为 MockIme,未用真 librime;`cargo test --offline --locked` 全工作区通过) |
| M5 | 前端核心([`frontends/core`](frontends/core/README.md),框架无关)和 IBus 引擎([`frontends/ibus`](frontends/ibus/README.md),纯 Rust):按键转给 Gateway,候选交给 IBus 自带的候选表显示 | 完成(范围只到核心和 IBus:核心 45 个测试通过,对着进程内假 Gateway,未对接真 Gateway;IBus 在 Fedora 45 容器里 15 个单元测试和 35 项端到端检查全部通过,真 ibus-daemon 拉起引擎进程;未在真桌面会话或真应用里验证打字;fcitx5 和 TSF 未做) |
| M5b | fcitx5 引擎([`frontends/fcitx5`](frontends/fcitx5/README.md)):Rust cdylib 加一层 C++ 薄壳,用 fcitx5 自带的候选窗 | 完成(范围只到容器里的集成测试:Fedora 45、fcitx5 5.1.23,Rust 核心 14 个单元测试加 19 个 C ABI 测试,真 fcitx5 加载插件 7 个模式、拼音场景 16 个、壳回调 6 个全部通过,对着假 Gateway;RPM 打包检查 77 项通过;另有 COPR、AUR、APT 三条发行版通道的打包,见 [`packaging/`](packaging/README.md);未在真桌面里验证打字,未对接真 Gateway) |
| M5c | Windows TSF 前端([`frontends/tsf`](frontends/tsf/README.md)):薄 TSF DLL 加代理进程,候选画在 DLL 自己的 GDI 窗口里;独立 Cargo 工作区 | 完成(Linux 上 43 个测试通过;`x86_64-pc-windows-msvc` 编出 DLL、代理和 NSIS 安装器;GitHub 的 `windows-latest` 上命名管道测试原生通过,桌面端到端 9 项断言在 zh-CN 加进语言列表后连续两次通过,**要求用户的语言列表里有 zh-CN**;安装包在 `windows-latest` 上静默安装后检查文件和注册表、对安装出来的副本再跑一遍桌面端到端、静默卸载后确认目录、注册表和代理进程都清理干净(`tsf-installer`);个人桌面版 Windows 未验证;只构建了 x86_64;连 Gateway 用 `deploy/compose.tcp.yaml`(容器监听 0.0.0.0,端口只映射到宿主 127.0.0.1),Linux 上走通五步冒烟,Windows 上 podman 的端口转发未验证,见该目录 README) |
| M6 | 编排(`deploy/compose.yaml`、`gateway.toml`)、命令行客户端冒烟 | 完成(`tools/pinshuo-cli` 29 个测试:单元 10、集成 16、示例配置 3;`deploy/smoke.sh` 用测试方案(真 librime、真 Gateway、真 socket)连续两次通过全部五步;真实万象数据的冒烟归 M7;`cargo test --offline --locked` 全工作区 191 通过) |
| M7 | 用真实万象数据,在各平台前端里端到端冒烟(含真桌面里的 IBus、fcitx5,真实 Windows 上的 TSF,以及 Windows 连 Gateway 的方式) | 未开始 |

## 安装

装好能打字需要两部分:**前端**(输入法,有安装包)和 **Gateway 加万象后端**(目前没有系统包,用容器运行)。只装前端包不能打字。

### 1. 起 Gateway 和后端

需要 rootless podman,按 [`deploy/README.md`](deploy/README.md) 准备万象数据、起容器:

```bash
podman compose -f deploy/compose.yaml up -d
```

前端默认连 `$XDG_RUNTIME_DIR/pinshuo-mini/gateway.sock`(Linux)或 `tcp:127.0.0.1:7001`(Windows,见 [`frontends/tsf/README.md`](frontends/tsf/README.md))。

### 2. 装前端

按系统和输入法框架选一个包,发行版安装包的详情见 [`packaging/README.md`](packaging/README.md):

| 系统 | fcitx5 | IBus |
| --- | --- | --- |
| Fedora 44、45、rawhide(x86_64) | `sudo dnf copr enable newbe36524/pinshuo-mini`<br>`sudo dnf install pinshuo-mini-fcitx5` | `sudo dnf copr enable newbe36524/pinshuo-mini`<br>`sudo dnf install pinshuo-mini-ibus` |
| Debian 13+、Ubuntu 25.04+(amd64) | `sudo apt install pinshuo-mini-fcitx5`(先加 APT 源,见下) | `sudo apt install pinshuo-mini-ibus`(先加 APT 源,见下) |
| Arch、Manjaro | `yay -S pinshuo-mini-fcitx5`(**暂未上线**) | `yay -S pinshuo-mini-ibus`(**暂未上线**) |

Debian、Ubuntu 要先加签名的 APT 源(只需一次):

```bash
curl -fsSL https://pinshuo-org.github.io/pinshuo-mini/pinshuo-archive-keyring.gpg | sudo tee /usr/share/keyrings/pinshuo-archive-keyring.gpg >/dev/null
echo "deb [signed-by=/usr/share/keyrings/pinshuo-archive-keyring.gpg] https://pinshuo-org.github.io/pinshuo-mini stable main" | sudo tee /etc/apt/sources.list.d/pinshuo.list
sudo apt update
```

**Windows**:从 [Releases](https://github.com/Pinshuo-org/pinshuo-mini/releases) 下载 `pinshuo-mini-<版本>-windows-x86_64-setup.exe` 运行。安装包没有代码签名,系统可能弹出警告。

装好之后:

- fcitx5:`fcitx5 -r`,在 fcitx5 配置里把「Pinshuo mini」加进输入法列表(见 [`frontends/fcitx5/README.md`](frontends/fcitx5/README.md))。
- IBus:`ibus restart`,在输入法设置里添加「拼说mini」(见 [`frontends/ibus/README.md`](frontends/ibus/README.md))。

限制:fcitx5 要 5.1.9 以上,所以 Ubuntu 24.04 LTS(fcitx5 5.1.7)不支持;RPM 只在 Fedora 45 上实测,deb 只在 Debian 13 上实测;Arch 的包只在容器里验证过。所有前端都没有在真实桌面里用真实万象数据打过字(M7)。`.rpm`、`.deb` 文件本身未签名,APT 仓库的元数据有签名。

## 构建和测试

```bash
cargo test            # 协议 crate、万象后端(没有 librime-devel 时用模拟输入法)和 Gateway
backends/wanxiang/tests/run-in-container.sh test   # Fedora 45 容器里,含真 librime
```

## 持续集成

所有测试都在 GitHub Actions 里跑([`.github/workflows/ci.yml`](.github/workflows/ci.yml)),每次推送到 `main`、每个拉取请求和手动触发各一遍。中转库(Gitea)不跑。

| 任务 | 平台 | 测什么 | 必须通过 |
| --- | --- | --- | --- |
| `rust` | Linux | 协议契约、Gateway、万象后端(模拟输入法)、命令行客户端、前端核心、fcitx5 核心 | 是 |
| `wanxiang-librime` | Linux 容器 | 万象后端对着真 `librime` | 是 |
| `ibus` | Linux 容器 | 真 `ibus-daemon` 拉起真引擎进程,按键、候选、上屏 | 是 |
| `fcitx5` | Linux 容器 | 真 fcitx5 加载插件并走完拼音场景;构建 RPM,装进干净系统后复测 | 是 |
| `tsf-cross` | Linux 容器 | TSF 的逻辑测试,交叉编译 DLL、代理和 NSIS 安装器 | 是 |
| `tsf-windows` | `windows-latest` | TSF 全部测试,含只能在 Windows 上跑的命名管道测试(已通过) | 是 |
| `tsf-desktop` | `windows-latest` | 注册 DLL,在桌面会话里端到端测试 | 是(先把 zh-CN 加进语言列表) |
| `tsf-installer` | `windows-latest` | 静默安装 NSIS 安装包、检查文件和注册表项、静默卸载并确认清理干净 | 是 |
| `compose-smoke` | Linux 容器 | Gateway 和万象后端两个容器,用 `pinshuo-cli` 走一条完整路径 | 是 |

分支保护只需要要求 `ci-pass`。不在 CI 里的:真实万象数据和真桌面里的打字(M7)、macOS(没有前端)。

## 发布

发布走"先起草,再发布"两步,工作流都只在 GitHub 上跑:

| 工作流 | 触发 | 做什么 |
| --- | --- | --- |
| [`release-draft-action.yml`](.github/workflows/release-draft-action.yml) | 推送到 `main`、手动 | 用 `HagiCode-org/hagi-release-drafter` 按 Conventional Commits 起草下一个 `vX.Y.Z` 草稿,只起草不发布。手动运行可填 `version` 指定版本号 |
| [`release-publish-scheduled.yml`](.github/workflows/release-publish-scheduled.yml) | 每天太平洋时间 00:00、手动 | 夜间发布:草稿目标提交上的 `ci-pass` 成功,才把最新草稿发布(GitHub 随之创建标签),并启动 `release.yml`;没成功就留着草稿。手动运行可选 `dry_run`(只检查、不发布)和 `ignore_ci_gate`(跳过门禁) |
| [`release.yml`](.github/workflows/release.yml) | 夜间发布之后自动、手动(填 `tag`) | 构建 Windows 安装器、fcitx5 和 IBus 的 RPM 与 deb,连同 `SHA256SUMS` 挂到发布上并核对;核对通过后推到包管理器(COPR、AUR、APT 仓库,见 [`packaging/README.md`](packaging/README.md),缺机密就跳过);不填 `tag` 只构建 |

- 提交标题要写成 Conventional Commits(`feat(scope): …`、`fix(scope): …`):标题决定版本号和发布说明。标题里带 `skip-release-notes` 的提交不进说明、不升版本。
- 版本号只取自标签;`Cargo.toml` 和 CMake 里的 `0.1.0` 是占位,不要为发布去改。
- 发布里有 Windows 安装器(`pinshuo-mini-<版本>-windows-x86_64-setup.exe`)、fcitx5 的 RPM(`pinshuo-mini-fcitx5-<版本>-1.x86_64.rpm`,Fedora 45 构建)、deb(`pinshuo-mini-fcitx5_<版本>-1_amd64.deb`,Debian 13 构建)和 `SHA256SUMS`,文件本身都**未签名**(APT 仓库的元数据有签名)。IBus 的 RPM 和 deb(`pinshuo-mini-ibus-<版本>-1.x86_64.rpm`、`pinshuo-mini-ibus_<版本>-1_amd64.deb`)也在发布里;Gateway 镜像还没有进发布。
- 手动发布前先确认:运行 `release-publish-scheduled.yml` 并勾选 `dry_run`,在运行摘要里看草稿、目标提交的 `ci-pass` 和发布说明,没问题再不勾选重跑。
- 推送到 `main` 之后,发布前检查 `gh release list -R Pinshuo-org/pinshuo-mini`:草稿名不对就用 `gh workflow run release-draft-action.yml -f version=X.Y.Z` 重新起草。

## 范围

- **只做拼音**:不做语音,也不做语音相关的协议、特性和错误码。
- **只接一个拼音后端**:不做多路融合、候选来源和慢路淘汰。Gateway 配置里登记的拼音后端只有万象一个。
- **前端用各平台的默认输入法框架**:Linux 上支持 IBus 和 fcitx5,Windows 上支持 TSF。候选用框架自带的候选窗显示(IBus 的 `IBusLookupTable`、fcitx5 的候选窗);TSF 没有通用的系统候选窗可用,由 DLL 自己画一个 GDI 窗口。**不做独立的候选面板或界面辅助进程**。命令行客户端只用于测试和冒烟,不是产品前端。

协议是完整版的子集,字段号和名字与完整版一致,见 [`protocol/README.md`](protocol/README.md)。代码从完整版复制后精简,不引用完整版仓库。

## 许可证

Apache-2.0,见 [LICENSE](LICENSE) 和 [NOTICE](NOTICE)。
