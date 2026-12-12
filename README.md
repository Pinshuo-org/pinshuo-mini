# 拼说mini

在 Linux 和 Windows 上用拼音打字的输入法,词库和方案用的是万象拼音(`rime_wanxiang`)。它是 [拼说(Pinshuo)](https://github.com/Pinshuo-org/pinshuo) 的精简版:只做拼音,走通一条最短的路径。

*A trimmed-down Pinshuo: pinyin typing only, one short end-to-end path.*

## 为什么有这个产品

拼说想做的是一个"输入法引擎可以更换"的输入法:你打字用的前端(IBus、fcitx5、Windows 的 TSF)和背后出候选词的引擎分开,中间由一个统一的会话层(Gateway)连接。这样换引擎不用换前端,换前端也不用重做引擎。

完整版的拼说还要把拼音和语音放进同一个会话。那是一个大工程,所以先有了 拼说mini:

- 只做拼音,不做语音,也不做多个引擎的融合。
- 引擎只接一个:用 `librime` 驱动万象拼音。
- 前端覆盖三个常见的输入法框架:Linux 上的 IBus 和 fcitx5,Windows 上的 TSF。
- 候选词用各框架自带的候选窗显示,不另外弹一个界面。

它的用处是:先把"前端 ↔ Gateway ↔ 引擎"这条结构完整走通,让你能用上、能试、能反馈,再往完整版扩展。

## 它是什么样的

```text
你打字的应用
   └─ 输入法框架(IBus / fcitx5 / Windows TSF)
        └─ 拼说mini 前端
             └─ Gateway(会话、翻页、选词、健康检查、超时降级)
                  └─ 万象拼音后端(librime + 万象方案)
```

- **前端**是装在系统里的输入法,你平时看到的就是它。
- **Gateway 和万象后端**在后台以容器运行,你不用直接操作它们。
- Gateway 带健康检查、超时降级和断线重连,后端出问题时不会让前端一直等下去。

## 怎么使用

### Linux:一条命令装好

需要 rootless podman(Fedora 的 `sudo dnf install podman`,Debian/Ubuntu 的 `sudo apt install podman`),不需要 `podman.socket` 和 `podman compose`。

```bash
curl -fsSL https://github.com/Pinshuo-org/pinshuo-mini/releases/latest/download/pinshuo-mini.sh | bash -s -- install
```

想先看过再运行:从 [Releases](https://github.com/Pinshuo-org/pinshuo-mini/releases) 下载 `pinshuo-mini.sh` 和 `SHA256SUMS`,`sha256sum -c --ignore-missing SHA256SUMS` 核对后 `bash pinshuo-mini.sh install`。加 `--dry-run` 只打印会执行的命令,不改任何东西。

它依次做:检查 podman → 拉 Gateway 和万象后端的镜像并启动(**万象数据已经在镜像里**,不用另外准备;第一次启动要部署方案,可能要一两分钟)→ 按你的系统装输入法前端(Fedora 走 COPR,Debian/Ubuntu 走 APT 源,用 `sudo`,每条命令执行前都会打印)→ 把脚本装到 `~/.local/bin/pinshuo-mini`。

- 前端选哪个:本机有 fcitx5 就装 `pinshuo-mini-fcitx5`,否则有 IBus 就装 `pinshuo-mini-ibus`;用 `--frontend fcitx5|ibus|none` 指定。Arch 的包还没有上线,只装后端。
- 脚本**不会**重启你的输入法。装完后按最后打印的提示,自己重启 fcitx5(`fcitx5 -r`)或 IBus(`ibus restart`),再添加「Pinshuo mini」/「拼说mini」,见 [第三步](#第三步启用输入法并打字)。
- 之后用 `pinshuo-mini status`、`doctor`(逐项检查并给出处理办法)、`logs wanxiang -f`、`down`、`update`、`autostart on`(登录后自动启动)、`uninstall`。`install --autostart` 一步开启自启动。
- 想用自己的万象数据(比如带个人 `*.custom.yaml` 补丁):`pinshuo-mini restart --wanxiang-dir 目录 --save`,它会盖住镜像里的数据。
- 要从源码构建镜像:在仓库里 `deploy/pinshuo-mini.sh build`,再 `deploy/pinshuo-mini.sh install --local`。

详细说明、选项和排查见 [`deploy/README.md`](deploy/README.md)。

### Windows

从 [Releases](https://github.com/Pinshuo-org/pinshuo-mini/releases) 下载 `pinshuo-mini-<版本>-windows-x86_64-setup.exe` 运行。安装包没有代码签名,系统可能弹出警告。Windows 的用户语言列表里需要有 zh-CN,否则输入法不会加载。Gateway 和万象后端要另外起 TCP 版,见 [`deploy/README.md`](deploy/README.md#tcp-版windows-前端用) 和 [`frontends/tsf/README.md`](frontends/tsf/README.md)。

### 手动安装(不用脚本)

装好能打字需要两部分:**前端**(输入法,有安装包)和 **Gateway 加万象后端**(用容器运行)。只装前端包不能打字。

**第一步:起 Gateway 和万象后端。** 需要 rootless podman。不想用脚本,可以自己拉镜像,或者用 compose(需要 `podman.socket`,还要自己准备一份万象数据,见 [`deploy/README.md`](deploy/README.md)):

```bash
podman compose -f deploy/compose.yaml up -d
```

前端默认连 `$XDG_RUNTIME_DIR/pinshuo-mini/gateway.sock`(Linux)或 `tcp:127.0.0.1:7001`(Windows,见 [`frontends/tsf/README.md`](frontends/tsf/README.md))。

**第二步:装前端。** 按你的系统和输入法框架选一个包:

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

发行版安装包的更多细节见 [`packaging/README.md`](packaging/README.md)。

### 第三步:启用输入法并打字

- **fcitx5**:运行 `fcitx5 -r`,在 fcitx5 配置里把「Pinshuo mini」加进输入法列表(见 [`frontends/fcitx5/README.md`](frontends/fcitx5/README.md))。
- **IBus**:运行 `ibus restart`,在系统的输入法设置里添加「拼说mini」(见 [`frontends/ibus/README.md`](frontends/ibus/README.md))。
- **Windows**:在"设置 > 时间和语言 > 语言和区域 > 中文 > 键盘"里添加「拼说mini」,并保证 Gateway 的地址可达(见 [`frontends/tsf/README.md`](frontends/tsf/README.md))。

切到拼说mini 后,在任意文本框里输入拼音就会出候选词,翻页、选词、上屏的方式和你用惯的拼音输入法一致。

## 目前的状态和限制

拼说mini 还在进行中,请按试用版看待:

- 各平台的前端、Gateway 和后端都已经在容器或 CI 里测试通过,但**还没有在真实桌面里用真实万象数据打过字**,这一步正在进行。
- fcitx5 要 5.1.9 以上,所以 Ubuntu 24.04 LTS(fcitx5 5.1.7)不支持。
- RPM 只在 Fedora 45 上实测,deb 只在 Debian 13 上实测;Arch 的包只在容器里验证过;Windows 只构建了 x86_64。
- `.rpm`、`.deb` 文件本身未签名,APT 仓库的元数据有签名。
- Gateway 和万象后端还没有系统包,用容器运行(一键脚本会处理)。
- 一键脚本和 GHCR 镜像随下一个发布才有:脚本的各条命令在 Fedora 上用 podman 6.2 实测过(起停、状态、诊断、自启动单元的生成),装前端的步骤在干净的 Debian 13 和 Fedora 45 容器里实际装过包(0.2.0),没有在带桌面的 Debian、Ubuntu 上验证能不能打字,Ubuntu 没有测。

## 想深入了解

- 组件怎么配合、一次打字经过哪些步骤:[`docs/architecture.md`](docs/architecture.md)
- 实现范围、进度、构建测试、持续集成和发布流程:[`docs/development.md`](docs/development.md)
- 部署和万象数据准备:[`deploy/README.md`](deploy/README.md)
- 协议契约:[`protocol/README.md`](protocol/README.md)
- 完整版的拼说:[Pinshuo-org/pinshuo](https://github.com/Pinshuo-org/pinshuo)

## 许可证

拼说mini 的代码是 Apache-2.0,见 [LICENSE](LICENSE) 和 [NOTICE](NOTICE)。

万象后端镜像里内置的万象拼音数据(方案、词库、Lua 脚本、语法模型)来自 [amzxyz/rime_wanxiang](https://github.com/amzxyz/rime_wanxiang) 和 [amzxyz/rime-wanxiang-data](https://github.com/amzxyz/rime-wanxiang-data),按 [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/legalcode) 授权,与代码的许可证各自独立。署名在镜像的 `/usr/share/licenses/pinshuo-mini-wanxiang-data/NOTICE`;除删掉方案包里的图片外没有改动。
