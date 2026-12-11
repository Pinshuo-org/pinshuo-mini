# Windows TSF 前端(`frontends/tsf`)

拼说mini 的 Windows 文本服务(TSF)前端,只做拼音。**在 GitHub Actions 的 `windows-latest` 上跑过:命名管道测试(权限、低完整性标签、拒绝远程客户端、单实例、断开清理等)原生通过;桌面端到端测试在 zh-CN 加进语言列表后 9 项断言全部通过**(DLL 被加载、代理启动并监听、预编辑是 TSF 组合、候选窗出现、数字键上屏、无组合时空格交还应用)。连续两次运行通过。构建、Linux 上的逻辑测试、交叉编译和 NSIS 安装包在容器里跑过;安装包的安装和卸载、个人桌面版 Windows 上的行为没有验证。

**前提:用户的语言列表里要有中文(zh-CN)。** 配置文件登记在 zh-CN 下,系统的语言列表里没有它时不会加载 DLL:输入法看上去已激活,按键却原样交给应用,代理也不会启动。第一次在 runner 上跑就是这样失败的(默认只有 en-US)。CI 里用 `Set-WinUserLanguageList` 加入 zh-CN 后通过。

结构沿用完整版的 TSF 前端:DLL 要被加载进每一个应用,所以只做薄薄一层 COM,不带 gRPC;按键经命名管道交给一个每用户一个的代理进程,代理用 `frontends/core`(`pinshuo-frontend-core`)里的拼音控制器连 Gateway。这个目录是**独立的 Cargo 工作区**(有自己的 `Cargo.toml` 和 `Cargo.lock`),通过路径依赖用根工作区的 `frontends/core` 和 `crates/pinshuo-proto`。

## 与完整版的差别

- 只有拼音。没有语音、界面辅助进程、候选卡片、悬浮工具栏、托盘、符号设置、词库、事件流。
- 候选画在 DLL 自己的 GDI 候选窗里(类名 `PinshuoMiniCandidateWindow`)。
- 线协议去掉了 `Caret`(0x06)和 `Render` 末尾的 `card` 标志,其余字节与完整版一致。
- 名字全部带 mini,不会和完整版冲突(见下表)。

| 项 | 取值 |
| --- | --- |
| DLL | `pinshuo_mini_tsf.dll` |
| 代理 | `pinshuo-mini-proxy.exe`(DLL 在自己所在目录找它,第一个字母键时才拉起) |
| CLSID | `{ACA3475B-A4E4-400A-B75D-E3ED2ED36363}` |
| 语言配置 GUID | `{BA5073AE-1544-4A8B-9878-95C208F239AC}` |
| 显示名 | `拼说mini`(语言 0x0804,注册时 `bEnabledByDefault=false`:只注册,不启用) |
| 命名管道 | `\\.\pipe\pinshuo-mini-tsf-<用户SID>` |
| 单实例互斥量 | `Local\pinshuo-mini-tsf-proxy-<用户SID>` |
| 环境变量 | `PINSHUO_MINI_GATEWAY`、`PINSHUO_MINI_TSF_PIPE`(测试用管道名)、`PINSHUO_MINI_PROXY_LOG`(日志文件) |
| 配置文件 | `%APPDATA%\pinshuo-mini\frontend.toml` |
| 安装包 | `pinshuo-mini-windows-x86_64-setup.exe`,卸载键 `PinshuoMini` |
| 镜像与卷前缀 | `pinshuo-mini-tsf` |

## 布局

| 目录 | crate | 作用 |
| --- | --- | --- |
| `ipc/` | `pinshuo-mini-tsf-ipc` | DLL 与代理之间的线协议(`u32` 小端长度 + `u8` 类型 + 字段),黄金字节测试 |
| `proxy/` | `pinshuo-mini-tsf-proxy`(库 `pinshuo_mini_tsf_proxy`,可执行文件 `pinshuo-mini-proxy`) | `addr` Gateway 地址解析;`host` 核心的 `UiHost`/`PinyinHost` 实现(收集效果);`conn` 一条连接一个控制器;`server` 主循环;`transport` 传输抽象;`winpipe` 命名管道(仅 Windows);`log` |
| `dll/` | `pinshuo-mini-tsf-dll`(库 `pinshuo_mini_tsf`,cdylib) | `com` COM 类与注册;`service` 按键与组合;`client` 管道客户端;`keys` 虚拟键转 keysym;`window` GDI 候选窗;`text` UTF-16 换算 |
| `desktop-test/` | `pinshuo-mini-tsf-desktop-test` | `fake-gateway`(只听回环 TCP 的假 Gateway,真 tonic 服务)和 Windows 桌面测试程序 `desktop-test` |
| `scripts/` | | `build.sh`、`build-installer.sh`、`sign.sh`、`register.ps1`、`desktop-test.ps1` |
| `installer/` | | NSIS 脚本 `pinshuo-mini.nsi` |
| `tests/` | | `run-in-container.sh` |

## 按键规则

与 IBus 前端一致:抬起事件和带 Ctrl、Alt、Super、Shift 的键一律交还应用。没有组合时只有 a 到 z 会开始一个组合,空格、数字、Esc、翻页键、标点都交还应用;有组合时按键交给拼音控制器(数字选词、空格上屏、Esc 取消、翻页键翻页)。`OnTestKeyDown` 走探测(`probe`)请求,只回答"会不会吃掉",不碰 Gateway。焦点离开时先重置组合,再关会话,下次输入重新开会话。Gateway 不可用或传输失败时丢弃本地组合,按键交还应用。

DLL 等代理应答最多 3500 毫秒(比核心的选词超时 2500 毫秒长一点)。

## Gateway 地址

代理的地址来源,优先级从高到低:

1. 环境变量 `PINSHUO_MINI_GATEWAY`。
2. 配置文件 `%APPDATA%\pinshuo-mini\frontend.toml`,只认一个键 `gateway`,未知键报错:

   ```toml
   gateway = "tcp:127.0.0.1:7001"
   ```

**默认值是 `tcp:127.0.0.1:7001`**,即 `deploy/compose.tcp.yaml` 映射到宿主回环的端口,两处都没有配置时用它。写了但无效的值,代理报错退出(日志里写原因),不会退回默认值。Gateway 没起来不影响代理启动:连接是惰性的,连不上就把按键交还应用。

## 怎么让 Windows 连上 Gateway

Gateway 在容器里,容器里监听 `127.0.0.1` 时宿主经端口映射连不上(在本机 podman 6.2.1、rootless、pasta 下实验过);监听 `0.0.0.0` 才能映射出来。所以:

- Gateway 多了配置项 `allow_non_loopback`(默认 false,仍然只接受回环地址)。
- `deploy/compose.tcp.yaml` 让容器里的 Gateway 监听 `0.0.0.0:7001`,并把端口**只**映射到宿主的 `127.0.0.1:7001`。前端协议没有鉴权,映射到别的地址会把输入内容暴露出去。
- 前端连 `tcp:127.0.0.1:7001`。

```bash
podman compose -f deploy/compose.tcp.yaml up -d --build
```

验证过:Linux 上宿主经 `tcp:127.0.0.1:7001` 走完五步冒烟(`PINSHUO_SMOKE_TRANSPORT=tcp deploy/smoke.sh`,CI 每次都跑)。**没验证:** Windows 上的 podman 把虚拟机里的端口转到 Windows 的 `127.0.0.1`,以及真的 TSF 代理连到容器里的 Gateway(Windows runner 没有 Linux 容器)。也可以在 Windows 本机直接跑 Gateway,但万象后端依赖 librime,没有 Windows 版。

## 构建与测试

宿主需要 podman。Rust 工具链、`cargo-xwin`、`makensis` 都只在容器镜像里(`Containerfile`,镜像 `pinshuo-mini-tsf-test`),宿主不需要装。依赖和 Windows SDK 在 `lock`/`cross` 里联网下到卷里(`pinshuo-mini-tsf-cargo`、`-target`、`-xwin`),之后的 `cargo` 都是 `--offline --locked`。

```bash
frontends/tsf/tests/run-in-container.sh lock       # 生成/更新 Cargo.lock 并把依赖下到卷里(联网)
frontends/tsf/tests/run-in-container.sh unit       # Linux 上 cargo test --workspace(--network=none)
frontends/tsf/tests/run-in-container.sh cross      # 交叉编译到 x86_64-pc-windows-msvc,Windows 测试只 --no-run,产物放进 dist/x86_64/
frontends/tsf/tests/run-in-container.sh installer  # 在 cross 的产物上用 makensis 生成安装包,放进 dist/
frontends/tsf/tests/run-in-container.sh all        # unit、cross、installer
```

`dist/` 已被 `frontends/tsf/.gitignore` 忽略。不用容器时:`scripts/build.sh [x86_64|i686|aarch64]` 和 `scripts/build-installer.sh`(需要 `cargo-xwin` 和 `makensis`);容器里只构建过 x86_64。

`unit` 跑的测试(Linux,共 43 个):

- `dll`(8):`keys` 虚拟键转 keysym(字母、数字与小键盘、美式标点、回车区分小键盘、修饰键、未知键为 0),`text` UTF-16 偏移与代理对。
- `ipc`(6):黄金字节(两个方向)、拒绝垃圾输入、帧长上限、有损 UTF-8 不 panic、`Caret` 不在 mini 协议里。
- `proxy` 单元(9):`addr` 的优先级、空值、写错报错、未知键报错、配置目录;`host` 效果顺序和画面换算。
- `proxy/tests/behavior.rs`(19):真的 `Server` + 真的 tonic 假 Gateway,回环 TCP 代替命名管道,线协议客户端扮演 DLL。场景:Hello/HelloAck;输入 `n i` 得到预编辑和第一页候选;数字上屏后先 `Commit` 再清空;空格上屏;翻页后选词;超出当前页的数字被吞掉且不发请求;Esc 取消不上屏;鼠标点选一行;抬起事件和各种修饰键不发请求;没有组合时只有字母开始组合、不开会话;探测不碰 Gateway 且不改状态;焦点离开先 Reset 再 CloseSession、再输入重新开会话;应用重置保留会话;连接断开也先 Reset 再关会话;`Bye`;两条连接各有会话;Gateway 停掉时丢弃组合并交还按键、Gateway 回来后恢复;拼音能力不可用;Gateway 丢了组合;版本不对、未知类型、方向不对、超长帧长只断开那一条连接;没有 Hello 就发按键。
- `proxy/tests/logging.rs`(1):走一遍正常路径和各条失败路径,日志文件里不能出现拼音、预编辑、候选和上屏文字,并且日志不能是空的。

Windows 专用、只做了编译检查(`cargo xwin test --no-run`),**没有运行过**:

- `proxy/tests/winpipe.rs`:真的命名管道。首实例抢占(同名第二个监听器被拒、被别的管道占了名字也被拒)、DACL 只有当前用户和应用容器、低完整性标签、拒绝远程客户端(尽力而为的间接验证,验证不了时打印说明)、坏帧只断开一条连接、突然断开后的清理、并发连接、`SECURITY_IDENTIFICATION` 客户端、停服后管道名释放、单实例互斥量(默认 `#[ignore]`)。
- `desktop-test`:见下。

变异检查:把 `proxy/src/conn.rs` 里 `on_key` 的"抬起事件和修饰键交还应用"判断改成永远不成立,`behavior` 里有 2 个测试变红(`releases_and_modifier_chords_are_handed_back_without_a_request`、`a_probe_answers_without_changing_anything`),改回后恢复全绿。

`cross` 与 `installer` 的结果:`pinshuo_mini_tsf.dll`(约 228 KB)、`pinshuo-mini-proxy.exe`(约 1.6 MB)、`desktop-test.exe`、`fake-gateway.exe` 都是 PE32+ x86-64;安装包 `pinshuo-mini-windows-x86_64-setup.exe` 约 800 KB,`file` 识别为 Nullsoft 安装器。构建没有警告。

## 在 Windows 上手动验证(没有做过)

下面是写给将来要在真实 Windows 上验证的人的步骤,**未经验证**:

1. 管理员 PowerShell:`.\scripts\register.ps1 -Dir .\dist\x86_64`(卸载加 `-Unregister`)。注册只让系统认得"拼说mini",不会设成当前输入法。
2. 交互式桌面会话里:`.\scripts\desktop-test.ps1 -Dir .\dist\x86_64 -Out C:\temp\pinshuo-mini-desktop`。它启动 `fake-gateway.exe`,再运行 `desktop-test.exe`:只对测试进程自己激活输入法,敲 `n i`,断言组合期间缓冲区为空、候选窗可见,再敲 `1` 上屏"你",随后一个空格得到"你 "。会话 0(SSH)里没有桌面,不能跑。
3. 或者用安装包 `pinshuo-mini-windows-x86_64-setup.exe`(`/S` 静默),再在"设置 > 时间和语言 > 语言和区域 > 中文 > 键盘"里添加"拼说mini",并设置 `PINSHUO_MINI_GATEWAY` 或 `frontend.toml`。

## 签名

`scripts/sign.sh` 是签名钩子:设了 `PINSHUO_MINI_SIGN_CMD`(待签文件路径在 `$PINSHUO_MINI_SIGN_FILE`)就签载荷里的 DLL 和代理、卸载器和安装器;没设就提示后放过;`PINSHUO_MINI_REQUIRE_SIGN=1` 时没设就失败。只验证过"没设命令"的两条路径和一个占位命令,没有用真实证书签过。

## 日志

只写方法名、状态码、错误码一类的短说明,不含拼音、预编辑、候选和上屏文字(`proxy/tests/logging.rs` 检查)。代理没有控制台:设了 `PINSHUO_MINI_PROXY_LOG` 就把日志追加到那个文件,Windows 上同时发给 `OutputDebugString`。

## 其他

- Release 配置保持 `panic = "unwind"`,COM 入口用 `catch_unwind` 拦住 panic,不让它穿过 C 帧。
- 代理主循环是单线程(核心控制器和 `Client` 用 `Rc`),读线程把任务投进通道。
- 管道:重叠 I/O,DACL 只给当前用户和应用容器,低完整性标签,`PIPE_REJECT_REMOTE_CLIENTS`,`FILE_FLAG_FIRST_PIPE_INSTANCE`。这些都只在源码层面,没有在 Windows 上运行验证。
