# 万象后端(backends/wanxiang)

拼说的万象拼音后端。用 `librime` 驱动万象拼音方案(`rime_wanxiang`),只声明拼音能力(`feature.pinshuo.dev/pinyin`),不声明独占(没有 `feature.pinshuo.dev/exclusive`):多个会话可以同时组合。mini 的协议里没有语音和词表 RPC。

本目录从完整版 [Pinshuo](https://github.com/Pinshuo-org/pinshuo) 的 `backends/wanxiang` 复制并精简。文中的「决策 NNNN」指完整版仓库 `docs/decisions/` 里的同号记录,mini 里还没有对应文件。

- 对外:按 `protocol/engine/engine.proto` 提供 gRPC 服务 `pinshuo.engine.v1.EngineService`。
- 对内:直接用 Rust 调 `librime` 的 C API(`rime_get_api()` 返回的函数表,`src/rime.rs`),没有 C 代码(决策 0017);协议层(`src/engine.rs`)把部分选词转换成"当场上屏 + 清空重放剩余拼音",并将预编辑里的音节空格换成撇号(`'`),与 Gateway 多拼音重放约定一致(决策 0010)。

## 自动测试覆盖什么,没有覆盖什么

**已覆盖**(宿主机与 Fedora 45 工具链容器):

- 宿主机无 `librime-devel` 时的编译与降级:`build.rs` 找不到 `rime_api.h` 时不链接 librime、以占位构建,启动后健康状态报告 `DependencyMissing`。
- 协议层单元测试(`src/engine.rs`、`src/keymap.rs`)与 gRPC 契约测试(`tests/contract.rs`,使用确定性替身 `MockIme`):能力声明、健康状态转换、按键映射、全表候选、快照递增与失效、部分选词当场上屏、回车上屏原始拼音、Esc/退格取消、多会话独立、空闲会话淘汰(上限 32)、业务错误码、语音/词表 `UNIMPLEMENTED`。
- 真实 `librime` 集成测试(`tests/real_rime.rs`、`tests/real_rime_cap.rs`,在 Fedora 45 容器里使用最小方案 `tests/data/mini.schema.yaml`):部署、打字、全表与 `max_candidates` 上限、部分选词拆出上屏与剩余拼音重放、退格、回车、Esc、会话独立与重置。
- 容器构建与编排入口:`Containerfile` 构建 `pinshuo-mini-backend-wanxiang`,编排和一键脚本在 [`deploy/`](../../deploy/README.md)。

**没有覆盖**(依赖用户自备的真实万象数据):

- 真实万象方案的 Lua 插件、`wanxiang-lts-zh-hans.gram` 语法模型与个人 `.custom.yaml` 补丁在容器内的首次部署耗时、选词排序与延迟,需要用真实万象数据运行手工冒烟脚本 `tests/smoke-real-wanxiang.sh`。
- 与 Gateway、`backends/doubao` 在真实容器编排下组成 `pinyin_engines` 的端到端多引擎聚合输入。

## 构建与测试

在仓库根 `repos/pinshuo-mini` 运行:

```bash
# 宿主机(不需要 librime-devel,跑单元测试与 MockIme gRPC 契约测试)
cargo test -p pinshuo-backend-wanxiang --locked

# Fedora 45 工具链容器(含真实 librime 集成测试)
backends/wanxiang/tests/run-in-container.sh test
backends/wanxiang/tests/run-in-container.sh build

# 构建运行时镜像
podman build -f backends/wanxiang/Containerfile -t pinshuo-mini-backend-wanxiang:local .   # 会下载约 400 MB 的万象数据;--build-arg WANXIANG_DATA=none 跳过
podman run --rm pinshuo-mini-backend-wanxiang:local --help
```

- 构建和包的来源是 `registry.fedoraproject.org/fedora:45`(自带 `librime`、`librime-lua`、`librime-octagram`),可用 `--build-arg BASE_IMAGE=...` 覆盖。运行镜像从 `scratch` 起:`dnf --installroot` 只装 `librime` 及两个插件、`bash`、`coreutils-single`(入口命令要 `sh` 和 `rm`),不带完整的 Fedora 基础层。二进制用 `--profile container` 构建(去符号、LTO,见根 `Cargo.toml`)。内置万象数据时镜像约 494 MB(之前约 680 MB),其中数据约 454 MB;不内置数据时只有几十 MB。
- 镜像以非 root 用户 `pinshuo`(uid 1000)运行,只包含二进制和 `librime` 运行时库,不包含万象方案数据或词库。

### 升级 librime 之后:重新量一次布局

`src/rime.rs` 里 librime 的 C 结构体和 `RimeApi` 函数表是手写的(决策 0017)。换了 librime 版本或基础镜像之后,用 C 的 `offsetof`、`sizeof` 在新的 `rime_api.h` 上量一遍,和 `rime::real::layout` 测试里的数比对。在工具链容器里(`run-in-container.sh shell`)写一个临时的 C 文件(不要提交),`#include <rime_api.h>` 和 `<stddef.h>`,对 `RimeTraits`、`RimeCommit`、`RimeContext`、`RimeCandidateListIterator` 打印 `sizeof`,对测试里列出的字段打印 `offsetof(类型, 字段)`,`gcc` 编译运行即可。数不一致就改 Rust 的声明和测试,再跑 `run-in-container.sh test`。

## 万象数据在镜像里

`Containerfile` 在构建时从上游下载万象数据并核对校验和,放进镜像的 `/var/lib/pinshuo/wanxiang-data`(只读用),启动参数 `--shared-data-dir` 默认指向它。不用另外准备数据,`podman run` 起来就能部署方案。

| 内容 | 来源 | 固定在 |
| --- | --- | --- |
| 方案、词典、Lua 脚本(基础版 `rime-wanxiang-base.zip`) | [amzxyz/rime_wanxiang](https://github.com/amzxyz/rime_wanxiang) 的发布 | `ARG WANXIANG_VERSION`(现在是 `v18.3.0`)和 `WANXIANG_ZIP_SHA256` |
| 语法模型 `wanxiang-lts-zh-hans.gram`(octagram 用,约 384 MB) | [amzxyz/rime-wanxiang-data](https://github.com/amzxyz/rime-wanxiang-data) 的 `LTS` 发布 | `WANXIANG_GRAM_SHA256` |

- **升级万象**:改 `Containerfile` 里的三个 `ARG`,校验和取自发布页每个文件的 digest(`gh api repos/amzxyz/rime_wanxiang/releases/tags/<版本> --jq '.assets[] | {name, digest}'`)。校验和对不上,构建就失败,不会悄悄换掉数据。`LTS` 是上游滚动的标签,它的文件换了也会让构建失败,这时先看一遍上游改了什么再更新校验和。
- **许可证**:两处都是 CC-BY-4.0。署名和修改说明在镜像的 `/usr/share/licenses/pinshuo-mini-wanxiang-data/NOTICE`。唯一的改动是删掉方案包 `custom/` 里的图片(`*.jpg`)。后端的代码仍是 Apache-2.0,二者各自独立;镜像的 `org.opencontainers.image.licenses` 标签是 `Apache-2.0 AND CC-BY-4.0`。
- **镜像大小**:数据层放在二进制之前,只改代码时这一层不变,重建和拉取更新都复用它。
- **不内置**:`--build-arg WANXIANG_DATA=none` 只构建二进制(更快更小),运行时必须挂数据目录。`deploy/compose.yaml` 的本地构建默认这样。
- **用自己的数据**:把目录只读挂到 `/var/lib/pinshuo/wanxiang-data`,盖住内置的。目录里要有 `<方案>.schema.yaml`、`lua/`、语法模型和你的 `*.custom.yaml` 补丁。**请准备一份专用拷贝,不要直接指向正在使用的桌面 `~/.local/share/fcitx5/rime`**,以免两者同时读写 `*.userdb` 或 `build/` 造成锁冲突或词库互相污染。
- **用户词库和部署产物**:写在可写的用户目录 `/var/lib/pinshuo/wanxiang`(一个卷)里,不写进数据目录,所以数据目录可以只读。

## 运行与参数

容器默认入口为 `pinshuo-backend-wanxiang`,主要命令行参数如下:

| 参数 | 默认值 | 说明 |
| --- | --- | --- |
| `--listen` | `unix:/run/pinshuo/wanxiang.sock` | `unix:/绝对路径` 或 `tcp:127.0.0.1:端口`(只允许回环地址) |
| `--engine-id` | `wanxiang` | 写在能力声明里的引擎标识 |
| `--user-data-dir` | `/var/lib/pinshuo/wanxiang` | 读写的用户数据目录:方案文件、部署产物 `build/` 与用户词库都在这里 |
| `--shared-data-dir` | 同 `--user-data-dir` | 可选只读共享数据目录 |
| `--schema` | `wanxiang` | 要加载的 Rime 方案标识 |
| `--max-candidates` | `100` | 每次按键最多返回的候选数(`1..=1000`) |
| `--depth-pages` | `0` | 读深最多读几页(`0..=20`,一页 5 个)。大于 0 时按键只返回第 1 页,更深的候选由 Gateway 在停顿后经 `PinyinCandidates` 读;默认关:librime 在进程内,取全表几乎不花时间,让 Gateway 第一次融合就看到全表,多路优选的第 1 页更准 |
| `--rime-log-level` | `2` | librime 日志级别(`0` 信息、`1` 警告、`2` 错误、`3` 致命),只输出到 stderr,不写磁盘日志文件 |
| `--full-check` | 假 | 部署时强制完整检查并重编全部方案 |

退出码:`0` 正常结束;`1` 启动或运行失败;`2` 参数或取值无效(未启动)。

## 接入 Gateway 与编排

Gateway 和编排在 [`deploy/`](../../deploy/README.md):一键脚本 `pinshuo-mini.sh` 起两个容器,Gateway 配置里已经登记了 `wanxiang`(`deploy/gateway.example.toml`),数据在镜像里,要换就按上面挂目录。
mini 的 Gateway 只接一个拼音后端,所以不需要 `pinyin_engines`。

## 其他 Rime 方案:雾凇、白霜

万象后端其实是"librime 加一份方案数据"。换数据目录、`--schema` 和 `--engine-id`,同一个镜像就能跑雾凇 `rime-ice`、白霜 `rime-frost`。mini 一次只接一个拼音后端,所以它们是**可替换的备选**,不是并存的多路。

```bash
# 1. 取数据(浅克隆到 ~/.local/share/pinshuo-mini/rime-ice、rime-frost;可写的专用拷贝,不进镜像)
backends/wanxiang/scripts/prepare-rime-data.sh all        # 或 ice、frost

# 2. 用 compose 起(换后端的完整步骤见 deploy/README.md):
podman compose -f deploy/compose.yaml --profile rime-ice up -d gateway rime-ice
```

| 实例 | 引擎标识 | 方案 | 数据目录变量 | 首次部署(完整版实测) |
| --- | --- | --- | --- | --- |
| 万象 | `wanxiang` | `wanxiang` | `PINSHUO_WANXIANG_DIR` | 约十几秒 |
| 白霜 | `rime-frost` | `rime_frost` | `PINSHUO_RIME_FROST_DIR` | 约 29 秒 |
| 雾凇 | `rime-ice` | `rime_ice` | `PINSHUO_RIME_ICE_DIR` | 约 15 秒 |

三个方案的许可证不同(万象 CC-BY-4.0,雾凇、白霜 GPL-3.0),雾凇和白霜的数据只在你本机,不进镜像,见 [`docs/compliance/open-source-pinyin-samples.md`](../../docs/compliance/open-source-pinyin-samples.md)。

## 手工冒烟脚本

用真实万象数据在独立临时容器里跑完整 gRPC 打字冒烟测试(默认忽略,不进自动门禁):

```bash
backends/wanxiang/tests/smoke-real-wanxiang.sh /path/to/wanxiang-data-copy
```

脚本会构建运行时与工具链镜像,挂载 `<万象数据目录>` 启动临时容器,等待方案部署就绪后执行 `cargo test -p pinshuo-backend-wanxiang --locked --test smoke_live -- --ignored --nocapture`,验证中文打字、整句上屏、部分选词当场上屏、预编辑格式、回车上屏原始拼音和单次按键延迟(< 500 ms)。

## 隐私

- 后端代码不将拼音、预编辑、候选或上屏文字写入日志,只打印启动状态、数量与文件路径。
- librime 最小日志级别默认为 `2`(仅错误),且日志目录传空串,不向用户目录落日志文件。
