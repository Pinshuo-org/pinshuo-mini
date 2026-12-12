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

装好能打字需要两部分:**前端**(输入法,有安装包)和 **Gateway 加万象后端**(目前没有系统包,用容器运行)。只装前端包不能打字。

### 第一步:起 Gateway 和万象后端

需要 rootless podman 和一份万象方案数据。准备数据、配置和常见问题见 [`deploy/README.md`](deploy/README.md)。数据准备好后:

```bash
podman compose -f deploy/compose.yaml up -d
```

前端默认连 `$XDG_RUNTIME_DIR/pinshuo-mini/gateway.sock`(Linux)或 `tcp:127.0.0.1:7001`(Windows,见 [`frontends/tsf/README.md`](frontends/tsf/README.md))。

### 第二步:装前端

按你的系统和输入法框架选一个包:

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

**Windows**:从 [Releases](https://github.com/Pinshuo-org/pinshuo-mini/releases) 下载 `pinshuo-mini-<版本>-windows-x86_64-setup.exe` 运行。安装包没有代码签名,系统可能弹出警告。Windows 的用户语言列表里需要有 zh-CN,否则输入法不会加载。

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
- Gateway 和万象后端还没有系统包,需要用容器运行。

## 想深入了解

- 组件怎么配合、一次打字经过哪些步骤:[`docs/architecture.md`](docs/architecture.md)
- 实现范围、进度、构建测试、持续集成和发布流程:[`docs/development.md`](docs/development.md)
- 部署和万象数据准备:[`deploy/README.md`](deploy/README.md)
- 协议契约:[`protocol/README.md`](protocol/README.md)
- 完整版的拼说:[Pinshuo-org/pinshuo](https://github.com/Pinshuo-org/pinshuo)

## 许可证

Apache-2.0,见 [LICENSE](LICENSE) 和 [NOTICE](NOTICE)。
