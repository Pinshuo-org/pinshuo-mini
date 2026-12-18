# 拼说mini

[English](README.md) · 简体中文

在 Linux 和 Windows 上用拼音打字的输入法,词库和方案用万象拼音(`rime_wanxiang`)。它是 [拼说(Pinshuo)](https://github.com/Pinshuo-org/pinshuo) 的精简版,只做拼音,先走通一条最短的路径。

## 为什么做它

拼说想做一个引擎可以更换的输入法:你打字用的前端(IBus、fcitx5、Windows 的 TSF)和出候选词的引擎分开,中间由会话层 Gateway 连接。换引擎不用换前端,换前端也不用重做引擎。

完整版还要让拼音和语音共用一个会话,工程量大,所以先做拼说mini:

- 只做拼音,不做语音,也不融合多个引擎。
- 引擎只接一个:用 `librime` 驱动万象拼音。
- 前端支持 Linux 上的 IBus 和 fcitx5,以及 Windows 上的 TSF。
- 候选词显示在各框架自带的候选窗里。

先把"前端 ↔ Gateway ↔ 引擎"这条路走通,让大家能用、能试、能反馈,再往完整版扩展。

## 结构

![拼说mini 剖面图:自上而下是应用、输入法框架、拼说mini 前端、Gateway、万象后端](docs/images/mini-overview.zh.avif)

```text
你打字的应用
   └─ 输入法框架(IBus / fcitx5 / Windows TSF)
        └─ 拼说mini 前端
             └─ Gateway(会话、翻页、选词、健康检查、超时降级)
                  └─ 万象拼音后端(librime + 万象方案)
```

前端是装在系统里的输入法。Gateway 和万象后端在后台以容器运行,平时不用管。Gateway 有健康检查、超时降级和断线重连,后端出问题时前端不会一直等。

## 安装

### Linux:一条命令

需要一个容器运行时:rootless podman(Fedora:`sudo dnf install podman`;Debian/Ubuntu:`sudo apt install podman`),或者 docker(守护进程在运行,当前用户不用 `sudo` 就能用,或者用 rootless docker)。不需要 `podman.socket`、`podman compose` 和 `docker compose`。两个都装了时脚本用 podman;想用 docker 就加 `--runtime docker`。podman 和 docker 的容器、卷互不相通,换运行时之前先用旧的运行 `down`。

```bash
curl -fsSL https://github.com/Pinshuo-org/pinshuo-mini/releases/latest/download/pinshuo-mini.sh | bash -s -- install
```

想先看再跑:从 [Releases](https://github.com/Pinshuo-org/pinshuo-mini/releases) 下载 `pinshuo-mini.sh` 和 `SHA256SUMS`,用 `sha256sum -c --ignore-missing SHA256SUMS` 核对,再运行 `bash pinshuo-mini.sh install`。加 `--dry-run` 只打印命令,不改任何东西。

脚本依次做这几件事:

1. 检查容器运行时(podman 或 docker)。
2. 拉取 Gateway 和万象后端的镜像并启动。万象数据已在镜像里,不用另外准备;第一次启动要部署方案,可能要一两分钟。
3. 按你的系统装输入法前端(Fedora 用 COPR,Debian/Ubuntu 用 APT 源),需要 `sudo`,每条命令执行前都会打印。
4. 把脚本装到 `~/.local/bin/pinshuo-mini`。

![一键安装脚本依次做的四件事,以及之后要你自己做的事](docs/images/mini-install-flow.zh.avif)

其他说明:

- 本机有 fcitx5 就装 `pinshuo-mini-fcitx5`,否则有 IBus 就装 `pinshuo-mini-ibus`。用 `--frontend fcitx5|ibus|none` 可以指定。Arch 的包还没上线,只会装后端。
- 脚本不会重启你的输入法。装完后请让 fcitx5 或 IBus 重新加载,再添加「拼说mini」,见[装好之后](#装好之后第一次打字)。
- 常用命令:`pinshuo-mini status`、`doctor`(逐项检查并给出处理办法)、`logs wanxiang -f`、`down`、`update`、`autostart on`(登录后自动启动)、`uninstall`。`install --autostart` 可以一步开启自启动。
- 想用自己的万象数据(比如带个人 `*.custom.yaml` 补丁):`pinshuo-mini restart --wanxiang-dir 目录 --save`,它会覆盖镜像里的数据。
- 从源码构建镜像:在仓库里运行 `deploy/pinshuo-mini.sh build`,再运行 `deploy/pinshuo-mini.sh install --local`。

选项和排查见 [`deploy/README.md`](deploy/README.md)。

### Windows

从 [Releases](https://github.com/Pinshuo-org/pinshuo-mini/releases) 下载 `pinshuo-mini-<版本>-windows-x86_64-setup.exe` 并运行。安装包没有代码签名,系统可能弹出警告。语言列表里要有 zh-CN,否则输入法不会加载。Gateway 和万象后端要另外起 TCP 版,见 [`deploy/README.md`](deploy/README.md#tcp-version-for-the-windows-frontend)和 [`frontends/tsf/README.md`](frontends/tsf/README.md)。

### 手动安装

能打字需要两部分:前端(有安装包)和 Gateway 加万象后端(用容器运行)。只装前端不能打字。

**第一步:起 Gateway 和万象后端。** 需要 rootless podman 或 docker。可以自己拉镜像,也可以用 compose(用 podman 时需要 `podman.socket`,两种运行时都要自己准备万象数据,见 [`deploy/README.md`](deploy/README.md)):

```bash
podman compose -f deploy/compose.yaml up -d
```

compose 文件默认按 podman 写。用 docker 时设置 [`deploy/README.md`](deploy/README.md) 里说明的变量(`PINSHUO_USERNS_MODE`、`PINSHUO_USER`、`PINSHUO_LOG_DRIVER`、`PINSHUO_LOG_MAX_SIZE`),再用 `docker compose`。

前端默认连 `$XDG_RUNTIME_DIR/pinshuo-mini/gateway.sock`(Linux)或 `tcp:127.0.0.1:7001`(Windows,见 [`frontends/tsf/README.md`](frontends/tsf/README.md))。

**第二步:装前端。** 按系统和输入法框架选一个包:

| 系统 | fcitx5 | IBus |
| --- | --- | --- |
| Fedora 44、45、rawhide(x86_64) | `sudo dnf copr enable newbe36524/pinshuo-mini`<br>`sudo dnf install pinshuo-mini-fcitx5` | `sudo dnf copr enable newbe36524/pinshuo-mini`<br>`sudo dnf install pinshuo-mini-ibus` |
| Ubuntu 26.04+(amd64) | `sudo add-apt-repository ppa:newbe36524/pinshuo-mini`<br>`sudo apt install pinshuo-mini-fcitx5` | `sudo add-apt-repository ppa:newbe36524/pinshuo-mini`<br>`sudo apt install pinshuo-mini-ibus` |
| Debian 13+(amd64) | `sudo apt install pinshuo-mini-fcitx5`(先加 APT 源,见下) | `sudo apt install pinshuo-mini-ibus`(先加 APT 源,见下) |
| Arch、Manjaro | `yay -S pinshuo-mini-fcitx5`(暂未上线) | `yay -S pinshuo-mini-ibus`(暂未上线) |

Ubuntu 26.04 及以后用上面的 Launchpad PPA 就够了。Debian(和没有测过的 Ubuntu 25.04)要先加一次签名的 APT 源:

```bash
curl -fsSL https://pinshuo-org.github.io/pinshuo-mini/pinshuo-archive-keyring.gpg | sudo tee /usr/share/keyrings/pinshuo-archive-keyring.gpg >/dev/null
echo "deb [signed-by=/usr/share/keyrings/pinshuo-archive-keyring.gpg] https://pinshuo-org.github.io/pinshuo-mini stable main" | sudo tee /etc/apt/sources.list.d/pinshuo.list
sudo apt update
```

各发行版安装包的细节见 [`packaging/README.md`](packaging/README.md)。

### 装好之后:第一次打字

一键脚本和手动安装都从这里接着做。先确认后端在跑,再启用输入法。

1. **确认后端就绪。** 运行 `pinshuo-mini doctor`(手动安装的用 `podman ps`,看 `pinshuo-mini-gateway` 和 `pinshuo-mini-wanxiang` 是否都在运行),看到「拼音可用」再继续。前端装了但后端没起,输入法能切过去,但不会出候选。
2. **让输入法加载新装的前端。**
   - fcitx5:新装或升级包之后要重新加载插件,最稳妥的办法是注销再登录。KDE Wayland 上不要手动 `kill` fcitx5,会让整个桌面丢失输入;其他桌面可以用 `fcitx5 -r`。
   - IBus:运行 `ibus restart`。
   - Windows:见下一步。
3. **把拼说mini 加进输入法列表**(只需一次)。
   - fcitx5:在 `fcitx5-configtool` 里,把「Pinshuo mini」(中文界面是「拼说mini」)从右侧列表加到左侧。右侧找不到它,说明上一步还没生效。
   - IBus:在系统的输入法设置里添加「拼说mini」。
   - Windows:在"设置 > 时间和语言 > 语言和区域 > 中文 > 键盘"里添加「拼说mini」,并保证 Gateway 的地址可达(见 [`frontends/tsf/README.md`](frontends/tsf/README.md))。
4. **打字。** 在任意文本框里切到拼说mini,输入 `nihao`,候选里应该有「你好」;再试 `zhongwen`。翻页、选词、上屏和平时用的拼音输入法一样。

**开机自启。** Gateway 的 socket 在 `/run` 下,重启或重新登录后会消失,容器不会自己回来。运行一次 `pinshuo-mini autostart on`(或安装时加 `--autostart`),以后登录就会自动起后端。

### 遇到问题

- **切到拼说mini 但没有候选词**:先运行 `pinshuo-mini doctor`,它会逐项检查并给出处理办法。最常见的原因是重启后后端没起(没开自启动),运行 `pinshuo-mini up` 即可。
- **输入法列表里找不到「Pinshuo mini」**:前端包没装上,或 fcitx5/IBus 还没重新加载。用 `rpm -q pinshuo-mini-fcitx5`(Debian 系用 `dpkg -l pinshuo-mini-fcitx5`)确认已安装,再重新登录。
- **后端启动后很快退出,`podman ps -a` 显示 OOMKilled**:内存上限太小。后端默认 2 GB(第一次部署词典时峰值约 0.8 到 1 GB,部署完成后稳态约 150 MB)。上限低于部署峰值时,第一次启动就会被杀。如果改小过 `PINSHUO_WANXIANG_MEMORY`,改回去。
- **拉镜像失败**:确认能访问 `ghcr.io`。镜像是公开的,不用登录。
- **第一次启动慢**:要部署万象方案,需要十几秒到一两分钟。`install` 和 `up` 会等到拼音可用,以后的启动很快。
- **和完整版拼说同时装**:两者的 socket、容器、卷和输入法条目都是分开的,可以并存,在输入法列表里各选各的。

更多排查见 [`deploy/README.md`](deploy/README.md#troubleshooting)。

## 其他引擎

拼说mini 一次只接一个拼音后端,默认是万象。仓库里还提供:

- **雾凇和白霜**:同一个后端镜像换一份数据。`pinshuo-mini restart --wanxiang-dir <目录> --schema rime_ice --save` 即可切换(白霜用 `rime_frost`)。
- **青简和 libime**:两个原型后端,各有独立的镜像(`ghcr.io/pinshuo-org` 下的 `pinshuo-mini-backend-qingjian`、`pinshuo-mini-backend-libime`)。一键脚本不会起它们,要用 compose 换。青简按 GPL-3.0-or-later 分发。

步骤和许可证说明见 [`deploy/README.md`](deploy/README.md#switching-backends)。

## 状态和限制

拼说mini 还在开发中,请当作试用版。最新版本见 [Releases](https://github.com/Pinshuo-org/pinshuo-mini/releases)。

- 真实桌面里打过字的只有一套:Fedora 45(KDE Wayland、fcitx5),用 v0.3.0 的两个镜像(内置真实万象数据)和 DNF 装的 `pinshuo-mini-fcitx5`,输入拼音能出候选并上屏。之后的版本由 CI 和容器测试覆盖。其他平台(IBus、Debian、Ubuntu、Windows)的前端、Gateway 和后端只在容器或 CI 里测过,没有在带桌面的环境里打过字。
- fcitx5 要 5.1.9 以上,所以 Ubuntu 24.04 LTS(fcitx5 5.1.7)不支持。
- RPM 只在 Fedora 45 上实测,deb 只在 Debian 13 上实测。Ubuntu PPA 的包(26.04、amd64)由 Launchpad 构建,并在干净容器里装过,但没有在桌面上打过字;PPA 在发布之后才更新,可能落后于最新版本。Arch(AUR)的包还没有上线,目前在 Arch 上只能装后端。Windows 只构建了 x86_64。
- `.rpm` 和 `.deb` 文件本身没有签名,APT 仓库的元数据有签名。
- Gateway 和万象后端还没有系统包,用容器运行(一键脚本会处理)。
- 一键脚本和公开的 GHCR 镜像从 v0.3.0 起提供。脚本的各条命令在 Fedora 上用 podman 6.2 实测过(起停、状态、诊断、自启动单元的生成)。装前端的步骤在干净的 Debian 13 和 Fedora 45 容器里装过包(记录的版本是 0.2.0),但没有在带桌面的 Debian、Ubuntu 上验证能否打字,Ubuntu 没有测。
- Windows 上 Gateway 和后端要单独用 TCP 版起,Windows 上 podman 的端口转发还没有验证过。

## 反馈与贡献

遇到问题或有想法,欢迎提 [Issue](https://github.com/Pinshuo-org/pinshuo-mini/issues);安装问题请附上 `pinshuo-mini doctor` 的输出。想贡献代码或文档,先读 [`CONTRIBUTING.md`](CONTRIBUTING.md)。安全问题请按 [`SECURITY.md`](SECURITY.md) 报告。社区行为准则见 [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md)。

## 延伸阅读

- 组件怎么配合、一次打字经过哪些步骤:[`docs/architecture.md`](docs/architecture.md)
- 实现范围、进度、构建测试、持续集成和发布:[`docs/development.md`](docs/development.md)
- 部署和万象数据准备:[`deploy/README.md`](deploy/README.md)
- 协议契约:[`protocol/README.md`](protocol/README.md)
- 完整版拼说:[Pinshuo-org/pinshuo](https://github.com/Pinshuo-org/pinshuo)

## 许可证

拼说mini 的代码是 Apache-2.0,见 [LICENSE](LICENSE) 和 [NOTICE](NOTICE)。

万象后端镜像里内置的万象拼音数据(方案、词库、Lua 脚本、语法模型)来自 [amzxyz/rime_wanxiang](https://github.com/amzxyz/rime_wanxiang) 和 [amzxyz/rime-wanxiang-data](https://github.com/amzxyz/rime-wanxiang-data),按 [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/legalcode) 授权,与代码的许可证各自独立。署名在镜像的 `/usr/share/licenses/pinshuo-mini-wanxiang-data/NOTICE`,除删掉方案包里的图片外没有改动。
