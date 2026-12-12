# IBus 前端(`frontends/ibus`)

拼说mini 的 IBus 引擎,crate 名 `pinshuo-ibus`,引擎进程 `ibus-engine-pinshuo-mini`。纯 Rust:GObject 子类化用 glib-rs,libibus 的函数和结构体是手写的 FFI(`src/ffi.rs`)。核心逻辑全在 `frontends/core`(`pinshuo-frontend-core`),这里只做 IBus 一侧的适配。

## 模块

| 模块 | 作用 |
| --- | --- |
| `ffi` | libibus 的 FFI:函数声明、`IBusEngineClass` 的槽位偏移,以及运行时核对 `verify_layout()`(用 `g_type_query` 查 IBusEngine 的大小和槽位,和手写的数字对不上就不启动) |
| `engine_base` | `IBusEngine` 的 glib 包装类型、`IBusEngineImpl` 虚函数转发(每个入口都拦 panic,不让它穿过 C 帧),以及引擎向输入上下文发的东西:提交、预编辑、候选表 |
| `host` | 核心的 `UiHost` 和 `PinyinHost` 在 GLib 上的实现:预编辑和候选的刷新、上屏、日志、回主线程 |
| `keys` | 哪些按键交给拼音:只有不带修饰键的按下。抬起事件、Ctrl、Alt、Super、Shift 的键交还应用 |
| `config` | Gateway 地址的来源和优先级(见下) |
| `engine` | `PinshuoMiniEngine`:每个输入上下文一个控制器,按键、焦点、重置、翻页、鼠标点选都转给控制器 |
| `main.rs` | 引擎进程的入口 |

## 安装包

Fedora(COPR)、Arch(AUR)、Debian/Ubuntu(APT 仓库)的包名是 `pinshuo-mini-ibus`,安装方法和一次性的准备见 [`packaging/README.md`](../../packaging/README.md)。包里的布局(引擎、组件文件、图标)由 [`packaging/ibus/install.sh`](../../packaging/ibus/install.sh) 决定。装好后 `ibus restart`,在输入法设置里添加「拼说mini」。

## 组件文件

`src/pinshuo-mini.xml.in` 是模板,安装前替换两个占位符:

- `@PINSHUO_ENGINE_EXEC@`:引擎可执行文件的绝对路径。
- `@PINSHUO_ICON@`:图标名或路径。

组件名 `org.pinshuo.IBus.Mini`,引擎标识(identifier)是 `pinshuo-mini`,输入法列表里显示的名字是 `拼说mini`。安装到 `/usr/share/ibus/component/` 或 `~/.local/share/ibus/component/` 后,`ibus restart` 或重新登录生效。

引擎进程有两种启动方式:

- `ibus-engine-pinshuo-mini --ibus`:由 ibus-daemon 按组件文件的 `<exec>` 启动,只请求总线名。
- 不带参数:自己向守护进程注册组件(开发时手动运行)。

## Gateway 地址

写法与 Gateway 的 `gateway.listen` 一致:`unix:/绝对路径`(Linux)。优先级从高到低:

1. 环境变量 `PINSHUO_MINI_GATEWAY`。
2. 配置文件 `$XDG_CONFIG_HOME/pinshuo-mini/frontend.toml`(没有 `XDG_CONFIG_HOME` 时是 `~/.config/pinshuo-mini/frontend.toml`),里面只认一个键 `gateway`,未知的键会报错:

   ```toml
   gateway = "unix:/run/user/1000/pinshuo-mini/gateway.sock"
   ```

3. 默认值:`unix:$XDG_RUNTIME_DIR/pinshuo-mini/gateway.sock`。

都没有、地址写错、或者既没有 `XDG_RUNTIME_DIR` 也没有设置地址时,引擎报错退出,不用别的地址凑合运行。Gateway 没起来不影响启动:连接是惰性的,按键时才连,连不上就把按键交还应用。

## 测试

```bash
frontends/ibus/tests/run-in-container.sh        # 全部(unit + e2e)
frontends/ibus/tests/run-in-container.sh unit   # 只跑 cargo test --lib
frontends/ibus/tests/run-in-container.sh e2e    # 只跑端到端
```

宿主需要 podman。Rust 工具链、ibus-devel、glib2-devel 都只在容器镜像里(`Containerfile`),宿主不需要装它们。依赖在构建时联网下到卷里,之后的 `cargo` 都是 `--offline --locked`,测试容器 `--network=none`。

- `unit`:`src/` 里的单元测试(地址解析与优先级、按键过滤、字符光标换算、FFI 布局核对)。
- `e2e`:构建引擎进程和假 Gateway(`tests/fake-gateway/main.rs`,直接复用核心的 `tests/common`),在容器里起一个真实的 `ibus-daemon`,让它拉起真实的引擎进程。`tests/e2e/scenarios.py` 用 IBus 的 GObject 接口当输入法客户端发按键、收预编辑和候选表和上屏的信号。场景:

  - 组件出现在引擎列表里,设为全局引擎;
  - 没有 Gateway 时字母键交还应用;
  - 输入 `ni`,候选表第一页是 你尼妮泥倪,数字键上屏;
  - 空格上屏第一个候选;
  - 翻页后选中第二页的候选;
  - 句号、Ctrl 组合键、抬起事件交还应用;Esc 取消组合;
  - 焦点离开丢弃组合,再次输入正常;
  - Gateway 断开时丢弃组合、按键交还应用,Gateway 重启后第一个字母重新开始组合;
  - ibus-daemon 的日志里没有候选字。

  脚本只输出场景名和 ok / FAIL,不输出输入或候选的文字。

## 状态与未验证的部分

结论以最近一次完整容器运行为准(`run-in-container.sh all`,镜像 Fedora 45,ibus 1.5.35):

- 单元测试:15 个全部通过。
- 端到端:35 项检查全部通过(0 项失败),真 ibus-daemon 拉起真引擎进程,引擎注册、按键、候选表、翻页、选词、上屏、焦点离开、Gateway 断开和重连、日志不含候选字。
- 核心(`frontends/core`)在宿主机上另跑:45 个测试通过(14 单元 + 8 客户端 + 23 控制器),它们对着进程内假 Gateway,不依赖 glib。
- 变异检查:把按键过滤里的抬起事件判断去掉,`keys::tests::releases_are_never_pinyin_keys` 变红;恢复后转绿。

构建时的环境注意:镜像构建用 `--network=host`,并且只用 Fedora 的 release 源(`--disablerepo=updates`)。这台机器上 updates 源的镜像连不上,不是包的问题。release 源里的 ibus、rust、glib2 都能装。

没有做的或未验证的:

- 手写 FFI 的偏移和大小(`measured` 模块里的数字)是从参考实现抄来的,本仓库没有用 `offsetof` 重新量过。容器里引擎启动时 `verify_layout()` 对运行时的布局做了核对并通过,`run-in-container.sh` 只覆盖 ibus 1.5.35。打成包之后,`packaging/ibus/smoke.sh` 在装好的包上又试过:引擎在真 ibus-daemon 下启动并保持运行(没有报布局不一致),版本是 Fedora 45 的 1.5.35-beta2、Arch 的 1.5.35-rc1、Debian 13 的 1.5.32;只是启动,没有再跑按键场景。其他版本没有验证。
- 没有在真实桌面会话里用 GNOME 或 KDE 的输入法设置切换过,也没有在真实应用里打字。
- `start_timer` 返回的定时器不可取消(核心的同步控制器目前不用定时器)。
- 没有语音、界面辅助进程、多引擎、托盘:M5 的范围只有拼音。
- 没有对接 M4 的真实 Gateway 做集成测试;e2e 用的是核心的假 Gateway。

## 日志

引擎的日志只写核心给的方法名、gRPC 状态码、错误码和状态变化,经 GLib 日志写到 ibus-daemon 的日志里。**不写**拼音、预编辑、候选和上屏文字。端到端脚本会检查这一点。
