# 拼说mini

[English](README.md) · 简体中文

拼说 mini 是一款适用于 Linux、Windows 和 macOS 的中文拼音输入法，默认使用万象拼音，在输入法的候选窗里显示候选词。如果你想用拼音打中文，不需要语音听写，可以选 mini。

## 在 Linux 上安装

在 x86_64 的 Fedora 44+、Debian 13+ 或 Ubuntu 26.04+ 上，可以用[发布页的安装脚本](https://github.com/Pinshuo-org/pinshuo-mini/releases)搭配 fcitx5 或 IBus。先确认当前用户能运行 Podman 或 Docker。脚本会启动内置万象词库的后台服务，并安装输入法。

```bash
curl -fsSL https://github.com/Pinshuo-org/pinshuo-mini/releases/latest/download/pinshuo-mini.sh | bash -s -- install
```

### 装好之后:第一次打字

1. 使用 fcitx5 时，注销并重新登录以重新加载输入法；使用 IBus 时，运行 `ibus restart`。
2. 在输入法设置中添加**拼说mini**。
3. 在文本框里切到拼说 mini，输入 `nihao`，在候选词里找「你好」。

如果没有候选词，运行 `pinshuo-mini doctor` 排查。想在登录时自动启动后台服务，运行 `pinshuo-mini autostart on`。

## 在 Windows 上安装

1. 前往[发布页](https://github.com/Pinshuo-org/pinshuo-mini/releases)下载并运行 `pinshuo-mini-<版本>-windows-x86_64-setup.exe`。安装包未签名，Windows 可能会提示警告。
2. 按 [TCP 部署指南](deploy/README.md#tcp-version-for-the-windows-frontend)单独启动后台服务。仅运行安装包不会让输入法出候选词。
3. 在系统语言列表添加「中文（简体，中国）」，再在该语言的键盘设置中添加**拼说mini**。切到该输入法，试着输入 `nihao`。

## 在 macOS 上安装

macOS 下载包里只有输入法本身，没有 Apple Developer ID 签名，也没有公证。后台服务在你 Mac 上的容器里运行，所以还需要一个容器运行时（Docker Desktop、OrbStack、Colima 或 Podman machine）和 Git。

1. 用你要安装的版本启动后台服务（把 `X.Y.Z` 换成 0.6.0 或更新的版本号；首次运行要下载几百 MB，含万象词库）：

   ```bash
   git clone --depth 1 --branch vX.Y.Z https://github.com/Pinshuo-org/pinshuo-mini.git
   pinshuo-mini/deploy/macos/pinshuo-mini.sh up --version X.Y.Z
   ```

2. 从[发布页](https://github.com/Pinshuo-org/pinshuo-mini/releases)下载 `pinshuo-mini-X.Y.Z-macos-universal.zip` 到当前目录，然后安装并注册：

   ```bash
   mkdir -p ~/Library/Input\ Methods
   ditto -x -k pinshuo-mini-X.Y.Z-macos-universal.zip ~/Library/Input\ Methods
   xattr -dr com.apple.quarantine ~/Library/Input\ Methods/PinshuoMini.app
   ~/Library/Input\ Methods/PinshuoMini.app/Contents/MacOS/pinshuo-mini-macos --register ~/Library/Input\ Methods/PinshuoMini.app
   ```

   `xattr` 用来去掉浏览器给下载文件打的标记。不做这一步，macOS 会拦下这个未签名的应用。

3. 在「系统设置 → 键盘 → 输入法」里添加**拼说 mini 拼音**。列表里没有的话，注销后重新登录。

想自己构建输入法，就用 rustup 装好 Rust，运行 `deploy/macos/pinshuo-mini.sh install`。哪些验证过、哪些还没有，见 [frontends/macos](frontends/macos/README.md)。

## 更多资料

- [安装选项、手动部署和故障排查](deploy/README.md)
- [各发行版安装包](packaging/README.md#how-users-install-it)。安装脚本不会在 Arch 上安装输入法前端。
- [架构](docs/architecture.md)和[开发进度](docs/development.md)
- [报告问题](https://github.com/Pinshuo-org/pinshuo-mini/issues)或阅读[贡献指南](CONTRIBUTING.md)。反馈 Linux 安装问题时，请附上 `pinshuo-mini doctor` 的输出。

## 许可证

拼说mini 的代码是 Apache-2.0,见 [LICENSE](LICENSE) 和 [NOTICE](NOTICE)。

万象后端镜像里内置的万象拼音数据(方案、词库、Lua 脚本、语法模型)来自 [amzxyz/rime_wanxiang](https://github.com/amzxyz/rime_wanxiang) 和 [amzxyz/rime-wanxiang-data](https://github.com/amzxyz/rime-wanxiang-data),按 [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/legalcode) 授权,与代码的许可证各自独立。署名在镜像的 `/usr/share/licenses/pinshuo-mini-wanxiang-data/NOTICE`,除删掉方案包里的图片外没有改动。
