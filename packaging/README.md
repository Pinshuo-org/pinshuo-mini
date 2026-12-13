# 发行版打包(`packaging/`)

把 fcitx5 前端(包名 `pinshuo-mini-fcitx5`)和 IBus 前端(包名 `pinshuo-mini-ibus`)发布到 Linux 的包管理器。四条通道,每条都出这两个前端包,两个包可以同时装,按自己用的输入法框架装其中一个就行:Gateway 和万象后端目前靠容器运行,没有打成系统包;[`deploy/pinshuo-mini.sh`](../deploy/README.md) 一条命令把容器和这里的前端包一起装好。

| 通道 | 用户 | 文件 | 谁触发 |
| --- | --- | --- | --- |
| Fedora COPR | Fedora | [`rpm/pinshuo-mini.spec`](rpm/pinshuo-mini.spec)、[`../.copr/Makefile`](../.copr/Makefile)、[`rpm/copr-srpm.sh`](rpm/copr-srpm.sh) | 发布后 `release.yml` 的 `copr` 任务 |
| Arch AUR | Arch、Manjaro | [`arch/PKGBUILD`](arch/PKGBUILD)、[`arch/PKGBUILD-ibus`](arch/PKGBUILD-ibus)(发布版);[`arch/PKGBUILD-git`](arch/PKGBUILD-git)、[`arch/PKGBUILD-ibus-git`](arch/PKGBUILD-ibus-git)(跟 main) | 发布后 `release.yml` 的 `aur` 任务(只更新发布版) |
| APT 仓库 | Debian 13+、Ubuntu 25.04+ | [`deb/debian/`](deb/debian)、[`deb/build-deb.sh`](deb/build-deb.sh)、发布工具的 `apt-repo` | 发布时 `fcitx5-deb` 构建,之后 `apt-repo` 任务重建并签名仓库 |
| Launchpad PPA | Ubuntu 26.04+(resolute 起) | [`deb/debian/`](deb/debian)、[`deb/build-ppa-source.sh`](deb/build-ppa-source.sh)、发布工具的 `upload-ppa` | 发布后 `release.yml` 的 `ppa` 任务:传源码包,由 Launchpad 构建 |

IBus 包的目录布局(引擎、组件文件、图标)只在 [`ibus/install.sh`](ibus/install.sh) 里定义一次,rpm 的 `%install`、PKGBUILD 的 `package()`、`debian/rules` 都调它。引擎放在 Fedora 的 `/usr/libexec/`,Debian 和 Arch 的 `/usr/lib/ibus-pinshuo-mini/`;图标文件名和 fcitx5 包的不同,所以两个包同时装不冲突。

版本号一律取自发布标签 `vX.Y.Z`,`Cargo.toml` 和 CMake 里的 `0.1.0` 只是占位,不要为发布去改。

## 用户怎么装

```bash
# Fedora(COPR)
sudo dnf copr enable <COPR 账号>/<项目名>
sudo dnf install pinshuo-mini-fcitx5      # fcitx5
sudo dnf install pinshuo-mini-ibus        # IBus

# Arch(AUR)
yay -S pinshuo-mini-fcitx5          # 或 pinshuo-mini-fcitx5-git
yay -S pinshuo-mini-ibus            # 或 pinshuo-mini-ibus-git

# Ubuntu 26.04+(Launchpad PPA)
sudo add-apt-repository ppa:newbe36524/pinshuo-mini
sudo apt install pinshuo-mini-fcitx5      # 或 pinshuo-mini-ibus

# Debian 13+ / Ubuntu 25.04+(APT 仓库,网址以实际的 Pages 地址为准,见 index.html)
curl -fsSL https://pinshuo-org.github.io/pinshuo-mini/pinshuo-archive-keyring.gpg | sudo tee /usr/share/keyrings/pinshuo-archive-keyring.gpg >/dev/null
echo "deb [signed-by=/usr/share/keyrings/pinshuo-archive-keyring.gpg] https://pinshuo-org.github.io/pinshuo-mini stable main" | sudo tee /etc/apt/sources.list.d/pinshuo.list
sudo apt update && sudo apt install pinshuo-mini-fcitx5    # 或 pinshuo-mini-ibus
```

装好后:

- fcitx5:重启 fcitx5(`fcitx5 -r`),在 fcitx5 配置里把「Pinshuo mini」加进输入法列表(见 [`frontends/fcitx5/README.md`](../frontends/fcitx5/README.md))。
- IBus:`ibus restart`,在系统的输入法设置里添加「拼说mini」(见 [`frontends/ibus/README.md`](../frontends/ibus/README.md))。

两者都要让 Gateway 运行起来。

## 一次性的准备(需要账号和密钥,没有它们对应的任务会跳过)

这些是在仓库之外做的事,代码不能替你做。

### COPR

1. 在 <https://copr.fedorainfracloud.org> 用 Fedora 账号登录,新建项目(例如 `pinshuo/pinshuo-mini`),Chroots 选 Fedora rawhide、当前和上一个 Fedora 版本的 x86_64(aarch64 按需)。
2. 不需要在项目里设置"SRPM 构建依赖"(COPR 的项目和包设置里没有这一项):`.copr/Makefile` 会自己 `dnf -y install git cargo rust tar xz rpm-build`。`make_srpm` 这一步有网络,要联网做 `cargo vendor`;之后的 rpm 构建没有网络,依赖从 vendor 包来。"Other options"保持默认(尤其不要填 Delete after days,不要开 Enable internet access during builds)。
3. 在 <https://copr.fedorainfracloud.org/api/> 取 API 配置,把整份文件内容存为仓库机密 `COPR_CONFIG`,把 `owner/project` 存为仓库变量 `COPR_PROJECT`。
4. 也可以不用 `release.yml`,在 COPR 里加一个指向本仓库的 SCM 包(Type `git`、Build method `make_srpm`、spec 路径 `packaging/rpm/pinshuo-mini.spec`),再用它的 webhook 在推送时自动构建;这样得到的是快照版本(发布号 `1.<提交数>.git<哈希>`)。

### AUR

1. 注册 <https://aur.archlinux.org> 账号,把一把 SSH 公钥加到账号里。
2. 第一次手动创建包:`git clone ssh://aur@aur.archlinux.org/pinshuo-mini-fcitx5.git`,放进 `arch/PKGBUILD`(版本和校验和用发布工具的 `publish-aur --dry-run` 生成的)和 `.SRCINFO`,提交、推送。IBus 包同理(AUR 包 `pinshuo-mini-ibus`,同样用 `publish-aur --dry-run` 生成)。`-git` 包同理(把 `PKGBUILD-git`、`PKGBUILD-ibus-git` 改名为 `PKGBUILD`),它们不需要每个版本更新。
3. 把私钥存为仓库机密 `AUR_SSH_PRIVATE_KEY`。之后每次发布由 `release.yml` 更新。

### APT 仓库

1. 生成一把专用的签名密钥(不要用个人密钥),建议无口令或把口令放进机密:

   ```bash
   gpg --batch --passphrase '' --quick-generate-key 'Pinshuo APT <noreply@pinshuo.hagicode.com>' rsa4096 sign never
   gpg --armor --export-secret-keys <指纹>      # 存为仓库机密 APT_GPG_PRIVATE_KEY
   ```

   有口令时另存为 `APT_GPG_PASSPHRASE`。公钥由 `apt-repo` 一并发布(`pinshuo-archive-keyring.gpg`),换密钥会让所有用户重新导入,所以密钥要长期保管。
2. 仓库设置 → Pages → Source 选 **GitHub Actions**。
3. 仓库网址默认是 `https://pinshuo-org.github.io/pinshuo-mini`;要换成自己的域名,改 `release.yml` 的 `--base-url`(只影响首页的安装说明)并在 Pages 里设自定义域名。

### Launchpad PPA

PPA 收的是**源码包**,由 Launchpad 在自己的构建机上为每个 Ubuntu 系列构建并签名二进制包;用户用 `add-apt-repository` 加源。

1. 在 <https://launchpad.net> 注册账号,创建一个 PPA(账号页 → Create a new PPA)。需要在账号的 OpenPGP keys 页面填入签名密钥的指纹(Launchpad 从 Ubuntu 密钥服务器取公钥,再发一封加密邮件确认)。
2. 生成并登记专用的签名密钥(可以和 APT 仓库的不是同一把,但要长期保管):

   ```bash
   # Launchpad 要给密钥发加密邮件来确认,所以必须有加密子密钥(只有签名的密钥登记不上)
   gpg --batch --passphrase '' --quick-generate-key 'Pinshuo PPA <登记在 Launchpad 的邮箱>' rsa4096 cert never
   gpg --batch --passphrase '' --quick-add-key <指纹> rsa4096 sign never
   gpg --batch --passphrase '' --quick-add-key <指纹> rsa4096 encr never
   gpg --keyserver hkps://keyserver.ubuntu.com --send-keys <指纹>   # 公钥先传到 Ubuntu 密钥服务器;Launchpad 只收指纹,再从这里取公钥
   gpg --armor --export-secret-keys <指纹>      # 存为仓库机密 PPA_GPG_PRIVATE_KEY
   ```

   有口令时另存为机密 `PPA_GPG_PASSPHRASE`。
3. 签署 Launchpad 的行为准则(Code of Conduct),否则上传会被拒。
4. 仓库变量(Settings → Variables):`PPA_TARGET`(例如 `ppa:你的账号/pinshuo-mini`)、`PPA_SERIES`(系列代号,空格分隔,例如 `resolute`)。三项(两个变量加机密)缺一项,`ppa` 任务就跳过。
5. PPA 的 Change details 页只能选构建架构(默认 amd64,够用;arm64 没有验证过);系列不用选,由源码包 changelog 里的发行版名决定。

只能选带 Rust 1.92 以上的系列:`debian/control` 在 PPA 源码包里加了 `cargo (>= 1.92)`,更早的系列(24.04、25.04、25.10)的 `cargo` 没有这么新,构建会因依赖不满足而失败,也不要选。fcitx5 要 5.1.9 以上,26.04 有 5.1.19。

源码包的版本号是 `X.Y.Z-1~<系列>N`(N 是修订号,默认 1),orig 压缩包 `pinshuo-mini_X.Y.Z.orig.tar.xz` 里带 `vendor/`(`cargo vendor --locked` 的结果,Launchpad 的构建没有网络)。同一个上游版本的 orig 必须逐字节相同,所以 `ppa` 任务第一次生成后把它挂在发布上,重传时下载同一份;要重传同一系列、同一版本,手动运行 `release.yml`,填 `tag` 并把 `ppa_revision` 加一。

## 在本机验证(只需要 podman,构建要联网)

```bash
packaging/rpm/build-rpm.sh --version 0.1.0     # Fedora 45 容器,一个 spec 出两个包;rpm 构建步骤无网络,检查文件清单、两个包一起装、卸
packaging/arch/test-in-container.sh release    # Arch 容器:makepkg、namcap、装、卸(git:PKGBUILD-git;ibus、ibus-git:IBus 的两份)
packaging/deb/build-deb.sh --version 0.1.0     # Debian 13 容器:dpkg-buildpackage 出两个 deb、检查、一起装、卸
packaging/apt/test-in-container.sh             # 用上一步的 deb 建仓库,并在干净容器里按说明 apt install;未知密钥的仓库必须被拒绝
packaging/deb/build-ppa-source.sh --version 0.1.0 --series resolute   # Ubuntu 26.04 容器:生成 PPA 的源码包(orig 带 vendor/),不签名
packaging/deb/test-ppa.sh                      # 照 Launchpad 的样子:解开上一步的源码包,装构建依赖,无网络构建,装、冒烟、卸
# 下面两条用发布工具(仓库 Pinshuo-org/pinshuo-release-kit,本机克隆到本仓库旁边,下面记作 $KIT)
$KIT/bin/release upload-ppa --ppa ppa:账号/名字 --key <指纹> --dir packaging/dist/ppa --source pinshuo-mini --dry-run   # 签名并让 dput 模拟上传(去掉 --dry-run 才真的传)
$KIT/bin/release publish-aur --version 0.1.0 --tarball packaging/dist/pinshuo-mini-0.1.0.tar.gz --work packaging/dist/aur \
    --package pinshuo-mini-ibus=packaging/arch/PKGBUILD-ibus --dry-run   # 只生成 PKGBUILD 和 .SRCINFO,不推
```

产物都在 `packaging/dist/`(已被 `.gitignore` 忽略)。

## 已知限制

- **只有输入法前端。** Gateway 和万象后端没有系统包,所以只装前端包不能打字:还要按 `deploy/` 起容器。要让用户一条命令装好,需要把 Gateway(纯 Rust)和后端(要 librime、万象数据)也打成包并配 systemd 用户服务,这是单独的一项工作。
- **进不了发行版官方仓库。** 构建靠 `cargo vendor` 或联网下载依赖,协议 crate 的 `build.rs` 用 `protoc-bin-vendored` 自带的 `protoc` 二进制;Fedora、Debian 的官方仓库要求用发行版自己的 Rust crate 和系统 `protoc`。COPR、AUR 和自建 APT 不受这些限制。
- 万象词库的再分发许可没有核对过;包里不含词库(词库在后端容器里)。
- **PPA 只验证到装包为止。** `ppa:newbe36524/pinshuo-mini` 上的 0.4.0(resolute、amd64)由 `release.yml` 上传,Launchpad 构建成功,并在干净的 Ubuntu 26.04 容器里按 README 的命令装、检查文件和库、跑 IBus 冒烟、卸载都通过。26.10(`stonking`)用同样的方法在 Ubuntu 26.10 容器里离线构建、装包、冒烟都通过,`PPA_SERIES` 已含 `stonking`,从下一次发布起会上传。没有在带桌面的 Ubuntu 上打过字;arm64 没有测。只支持带 Rust 1.92 以上的系列,即 26.04 及以后。
- **fcitx5 要 5.1.9 以上**(源码用到的接口,CMake 会检查):Ubuntu 24.04 LTS 只有 5.1.7,编不过也装不上,所以 deb 不支持它。deb 在 Debian 13 上构建和测试;Ubuntu 25.04+ 的 APT 仓库用法没有实测,arm64 没有构建。
- **IBus 包只在容器里验证过。** 文件清单、安装和卸载、库都能解析、组件文件指向装好的引擎、引擎在真 `ibus-daemon` 下启动并保持运行(Fedora 45 的 ibus 1.5.35-beta2、Arch 的 1.5.35-rc1、Debian 13 的 1.5.32,见 `ibus/smoke.sh`)。没有在真实桌面会话里切换输入法或打过字;按键场景的端到端测试(`frontends/ibus/tests/run-in-container.sh`)用的是构建目录里的引擎,不是装好的包。
- RPM 只在 Fedora 45 上构建和测试;COPR 上的 Fedora rawhide、其他版本和 EPEL 没有实测。
- 包没有嵌入签名:rpm 和 deb 文件本身未签名(APT 仓库的元数据有签名,COPR 由它自己的密钥签名,AUR 靠校验和)。
- 没有在真实桌面会话里打过字,和 `frontends/fcitx5/README.md` 里写的一样。
