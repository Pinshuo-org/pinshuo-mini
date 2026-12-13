# fcitx5 前端(`frontends/fcitx5`)

拼说mini 的 fcitx5 输入法插件:一个 Rust cdylib(核心,crate `pinshuo-fcitx5-core`)加一层最薄的 C++ 壳(一个 fcitx5 插件库)。拼音逻辑全在 `frontends/core`(`pinshuo-frontend-core`)的 `PinyinController`,这里只做 fcitx5 一侧的适配:候选用 fcitx5 自己的候选窗(`CommonCandidateList`),预编辑用 fcitx5 的预编辑,上屏用 `commitString`。

范围只有拼音:没有语音、界面辅助进程、自绘候选卡、符号设置、词库。

## 布局与模块

| 路径 | 作用 |
| --- | --- |
| `core/src/lib.rs` | C ABI 入口(`pinshuo_mini_*`、`pinshuo_ic_*`、`pinshuo_task_*`)。每个入口都包在 `catch_unwind` 里,panic 不穿过 C 帧;`Client` 的前端标识是 `"fcitx5"` |
| `core/src/host.rs` | 核心的 `UiHost` 和 `PinyinHost` 在壳回调表上的实现:渲染(预编辑、字符光标、候选、高亮、标签)、上屏、定时器、回主线程的投递器、日志;`Gate` 保证插件关闭后核心不再调壳的函数指针 |
| `core/src/keys.rs` | 哪些按键交给拼音:只有不带修饰键的按下。抬起事件,以及带 Shift、Ctrl、Alt、Super、Hyper、Meta 的键交还应用(与 IBus 前端一致;CapsLock、NumLock 不算) |
| `core/src/config.rs` | Gateway 地址的来源和优先级(见下) |
| `core/include/pinshuo_mini_fcitx5.h` | 手写的 C ABI 头文件,壳和核心之间唯一的接口 |
| `core/build.rs` | soname `libpinshuo_mini_fcitx5_core.so`,链接选项 `-z nodelete`(fcitx5 运行期间核心不被卸载) |
| `src/shell.{h,cpp}` | 壳:输入上下文属性、`Shell`(事件调度器、回调表)、关闭顺序(`pinshuo_mini_close` → 拆调度器 → `pinshuo_mini_free`) |
| `src/pinyin.cpp` | 插件类(`InputMethodEngineV2`):`keyEvent`、`deactivate`、`reset`、`CandidateWord::select` 转给核心;`FCITX_ADDON_FACTORY` |
| `src/pinshuo-mini.conf.in`、`src/pinshuo-mini-im.conf` | 插件的 addon conf 和输入法条目 |
| `fake-gateway/` | 测试用的假 Gateway 进程(`pinshuo-fcitx5-fake-gateway`),直接复用核心的 `frontends/core/tests/common` |
| `tests/` | 壳的集成测试程序和容器脚本(见下) |

壳里没有逻辑:按键、焦点、重置、选词都直接转给核心,核心通过回调表告诉壳画什么。

## 组件文件

- 插件(addon)名 `pinshuo-mini`,库 `libpinshuo-mini.so`,`Category=InputMethod`。
- 输入法条目 `pinshuo-mini`,显示名 `Pinshuo mini`(zh_CN 下是 `拼说mini`),标签 `拼`。
- 安装位置(`CMAKE_INSTALL_PREFIX=/usr`):`/usr/lib64/fcitx5/libpinshuo-mini.so`、`/usr/lib64/fcitx5/libpinshuo_mini_fcitx5_core.so`、`/usr/share/fcitx5/addon/pinshuo-mini.conf`、`/usr/share/fcitx5/inputmethod/pinshuo-mini.conf`、`/usr/share/icons/hicolor/scalable/apps/pinshuo-mini.svg`。
- 插件库的 RPATH 是 `$ORIGIN`,所以它在 fcitx5 的库目录里找得到旁边的核心库。
- 装好后让 fcitx5 重新加载插件:注销再登录最稳妥(KDE Wayland 上不要手动 kill fcitx5);其他桌面可用 `fcitx5 -r`。然后在 fcitx5 配置里把「Pinshuo mini」加进输入法列表。
- 前端只负责输入界面,要有 Gateway 和万象后端在运行才出候选:`pinshuo-mini doctor` 检查,见 [`../../README.zh-CN.md`](../../README.zh-CN.md#装好之后第一次打字)。已在 Fedora 45(KDE Wayland)的真实桌面里打过字。

## Gateway 地址

写法与 Gateway 的 `gateway.listen` 一致:`unix:/绝对路径` 或 `tcp:127.0.0.1:端口`。优先级从高到低:

1. 环境变量 `PINSHUO_MINI_GATEWAY`。
2. 配置文件 `$XDG_CONFIG_HOME/pinshuo-mini/frontend.toml`(没有 `XDG_CONFIG_HOME` 时是 `~/.config/pinshuo-mini/frontend.toml`),只认一个键 `gateway`,未知的键会报错:

   ```toml
   gateway = "unix:/run/user/1000/pinshuo-mini/gateway.sock"
   ```

3. 默认值:`unix:$XDG_RUNTIME_DIR/pinshuo-mini/gateway.sock`。

三个来源都没有、地址写错(例如 `localhost:50051`)、配置文件读不了或有未知的键时,插件**拒绝加载**,原因写进 fcitx5 的日志;不会退回别的地址凑合运行。fcitx5 是用户的输入法进程,所以环境变量要在启动 fcitx5 的环境里设置(桌面会话里通常用 `~/.config/environment.d/` 或配置文件)。

Gateway 没起来不影响加载:连接是惰性的。加载时问一次能力(只记日志,拼音可用与否,未知也只是警告);按键时才真正用连接,连不上就把按键交还应用并丢弃当前组合,Gateway 回来后第一个字母重新开始组合。每个调用有固定期限(核心的 `DEFAULT_CALL_TIMEOUT`),不会卡住 fcitx5 的主线程超过它。

## 构建与测试

```bash
frontends/fcitx5/tests/run-in-container.sh           # 默认 all:rust + load + pinyin + shell
frontends/fcitx5/tests/run-in-container.sh rust      # 核心的 Rust 测试
frontends/fcitx5/tests/run-in-container.sh load      # 插件在进程内 fcitx5 里加载(7 种地址和 Gateway 状态)
frontends/fcitx5/tests/run-in-container.sh pinyin    # 拼音输入的壳集成场景(16 个)
frontends/fcitx5/tests/run-in-container.sh shell     # 壳回调表的直接测试(6 个)
frontends/fcitx5/tests/run-in-container.sh package   # 构建 RPM、检查内容和依赖、装进系统、用装好的文件跑测试、卸载
```

宿主只需要 podman。fcitx5-devel、cmake、Rust 工具链都只在镜像里(`Containerfile`,Fedora 45)。构建流程:联网的一步 `cargo fetch --locked` 把依赖下到卷 `pinshuo-mini-fcitx5-cargo`;之后构建和测试都 `--locked`、`CARGO_NET_OFFLINE=true`,测试容器 `--network=none`(测试只用 unix socket 和回环地址)。源码只读挂载,构建产物在卷 `pinshuo-mini-fcitx5-work`,不落到宿主。镜像和卷的名字前缀可用 `PINSHUO_FCITX5_PREFIX` 改。

不用脚本、直接在装了 fcitx5-devel 的机器上构建:

```bash
cmake -S frontends/fcitx5 -B build/fcitx5 -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=/usr -DPINSHUO_BUILD_TESTS=OFF
cmake --build build/fcitx5
(cd build/fcitx5 && cpack -G RPM)
```

CMake 里的 cargo 步骤带 `--locked`;不带 `PINSHUO_TEST_HOOKS` 时核心不导出任何 `pinshuo_test_*` 符号(安装包就是这样构建的)。

### 测试覆盖

- **Rust 单元测试**(`cargo test -p pinshuo-fcitx5-core`):地址来源与优先级、按键过滤、字符光标换算、`Gate`。
- **Rust ABI 测试**(`core/tests/abi.rs`):经 C ABI、对着进程内假 Gateway 和一个 Rust 写的假壳:输入、翻页选词、上屏、Esc、修饰键和抬起事件、焦点离开、Gateway 不在、panic 不穿过 ABI、关闭后不再调回调。
- **load-harness**:`unix`、`tcp`、`file`(配置文件)、`default`(默认 socket)、`missing`(无地址,拒绝加载)、`invalid`(写法错误,拒绝加载且不退回默认)、`down`(Gateway 不在,照常加载)。
- **pinyin-harness**:进程内真实的 fcitx5 实例 + 记录一切的假输入框 + 假 Gateway 进程。场景:
  - `composing`:输入 `ni`,预编辑 `ni`,候选 你尼妮泥倪,数字键 1 上屏,上屏后预编辑和候选清空,没有组合时数字键交还应用;
  - `space`:空格上屏第一个候选;`paging`:翻页后选中第二页的候选;`backspace-escape`:退格和 Esc 取消;
  - `modifiers`:Ctrl、Alt、Super、Shift 的组合键和抬起事件交还应用,组合不变、Gateway 不收到多余请求;
  - `unhandled`:没有组合时的数字、空格、回车、Tab、Esc、F1 交还应用且不发请求;组合中 F1(没有对应虚拟键)交还应用,Tab 问过 Gateway 得到未处理后也交还应用;`click`:鼠标点候选;
  - `focus-out`:焦点离开丢弃组合;`app-reset`:应用重置;`destroy`:销毁输入上下文;`switch-im`:切换输入法;`two-contexts`:两个输入上下文互不干扰;
  - `gateway-down`:Gateway 不在时按键交还应用并在期限内返回;`gateway-restart`:Gateway 重启后重新开始组合;
  - `log`:日志里没有候选字、预编辑字母或上屏文字(检查输入框显示过的每一个候选和预编辑),失败会留下带方法名和状态码的警告;
  - `main-thread`:预编辑、候选和上屏都在 fcitx5 主线程上。
- **shell-harness**(需要核心带 `test-hooks` 特性):定时器精度(80 ms 的定时器约 80 ms 触发)、取消、别的线程投递回主线程、多线程投递、输入上下文销毁后和调度器拆除后的投递(任务不运行,恰好释放一次)。
- **package**(`tests/package-check.sh`):文件清单恰好是核心库、插件库、两个 conf、图标;依赖里没有 gRPC、protobuf、abseil;包里的核心库导出 `pinshuo_mini_new`、不导出 `pinshuo_test_*`、soname 和 NODELETE 正确;`rpm -i`(不带 `--nodeps`)装进干净系统后,`load-harness unix`、`file` 和 `pinyin-harness composing`、`space`、`gateway-restart` 用装好的文件通过,并且进程里映射的核心库在 `/usr/` 之下;`rpm -V` 无差异;`rpm -e` 之后什么都不留,系统目录还在。

脚本只输出场景名和检查项的结果,不输出输入、候选或上屏的文字。

## 状态与未验证的部分

最近一次完整容器运行的结果(Fedora 45,fcitx5 5.1.23):

- Rust:核心单元 14 个、ABI 19 个全部通过。
- 壳集成:load 7 个模式、pinyin 16 个场景、shell 6 个场景全部通过。
- RPM:`package` 的 77 项检查全部通过(0 项失败)。
- 整个 Cargo 工作区 `cargo test --offline --locked`:224 个通过,0 个失败。
- 变异检查:把 `keys.rs` 里交还修饰键和抬起事件的判断关掉后,`keys::tests::releases_are_never_pinyin_keys`、`chords_and_shifted_keys_are_handed_back` 和 pinyin 场景 `modifiers` 变红;恢复后转绿。

没有做的或未验证的:

- **没有在真实桌面会话里验证**:没有在 KDE 或 GNOME(Wayland、X11)里把它加进输入法列表,没有在真实应用里打字,没有看过 fcitx5 经典界面或 KDE 的候选窗的实际样子。测试里的 fcitx5 是进程内实例,输入框是记录型的假输入框。
- 没有用真实的 Gateway 和万象词库(M4、M7)联调;测试用的是核心的假 Gateway(候选只有 `ni`、`hao` 等少数几个拼音)。
- 只有 RPM(发布时由 `.github/workflows/release.yml` 构建并挂到发布上,版本取自标签,经 `PINSHUO_MINI_VERSION` 传入;本地 `package` 通过后把 RPM 导出到 `frontends/fcitx5/dist/`);deb、Arch 的 PKGBUILD 和 COPR 的 spec(同时出 IBus 前端的包)在 [`packaging/`](../../packaging/README.md);fcitx5 要 5.1.9 以上(源码用到的接口,CMake 会检查)。这里的 `package` 目标只测 RPM;别的发行版和别的 fcitx5 版本的构建结果见 `packaging/README.md`。包没有签名(测试里 `rpm -i --nosignature`)。
- fcitx5 的候选窗里高亮项由核心给出;假 Gateway 不处理上下方向键移动高亮,所以方向键移动高亮没有测过。
- 核心当前的同步控制器不用定时器和投递器;壳的这两个回调由 shell-harness 单独测过,但没有被真实的拼音流程用过。
- Gateway 地址写在环境变量里时,桌面会话是否把它传进 fcitx5 进程取决于桌面环境的启动方式,没有验证。

## 日志

核心只写方法名、gRPC 状态码、错误码和状态变化,经 fcitx5 的日志(壳里的 `FCITX_INFO` / `FCITX_WARN` / `FCITX_ERROR`)输出。**不写**拼音、预编辑、候选和上屏文字。`pinyin-harness` 的 `log` 场景会检查这一点。
