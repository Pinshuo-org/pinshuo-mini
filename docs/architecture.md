# 架构与交互

拼说mini 的组件关系和一次打字的调用过程。图是画好的 AVIF(在 [`images/`](images/README.md),英文版在同一目录),Mermaid 源留在每张图下面的折叠块里,改内容时两边一起改。

换后端(雾凇、白霜、青简、libime)只是 Gateway 配置里登记的那一个后端不同,Gateway 和协议不变,见 [`deploy/README.md`](../deploy/README.md#换后端)。

依据:`protocol/`、`gateway/src/frontend/pinyin.rs`、`gateway/src/route.rs`、`frontends/core/README.md`、`deploy/compose.yaml`。改了这些之后,这里要同步。

## 1. 架构图

![架构图:前端、Gateway 和后端的组件关系](images/mini-architecture.zh.avif)

<details>
<summary>Mermaid 源(改图时和上面的图一起改)</summary>

```mermaid
flowchart LR
    subgraph desk["用户的桌面(宿主机)"]
        APP["应用<br/>文本框"]
        subgraph fw["输入法框架(各平台自带,候选用框架自带的候选窗)"]
            direction TB
            FIBUS["IBus<br/>ibus-daemon"]
            FFCITX["fcitx5"]
            FTSF["Windows TSF"]
        end
        subgraph fe["拼说mini 前端(每个框架一个适配层,共用一个核心)"]
            direction TB
            AIBUS["IBus 适配层<br/>frontends/ibus(M5,完成)"]
            AFCITX["fcitx5 适配层<br/>frontends/fcitx5(M5b,完成)"]
            ATSF["TSF 适配层<br/>frontends/tsf(M5c,完成,Windows runner 上验证过)"]
            CORE["前端核心(框架无关)<br/>frontends/core<br/>PinyinController + gRPC 客户端"]
        end
        CLI["pinshuo-cli<br/>tools/pinshuo-cli<br/>(只用于测试和冒烟)"]
    end

    subgraph ctr["容器编排 deploy/compose.yaml(rootless podman)"]
        GW["Gateway<br/>gateway/<br/>会话 / 组合状态 / 分页 / 路由 / 健康检查 / 降级"]
        BE["拼音后端(一次一个)<br/>默认万象 backends/wanxiang<br/>备选:雾凇、白霜、青简、libime<br/>EngineService"]
        RIME["librime<br/>手写 FFI"]
        DATA[("万象方案数据<br/>只读挂载")]
        USER[("wanxiang-user 卷<br/>build/ 与用户词库")]
    end

    PROTO["protocol/<br/>client.proto / engine.proto<br/>crates/pinshuo-proto 生成代码"]

    APP <-->|"按键 / 上屏 / 预编辑"| fw
    FIBUS <-->|"IBus 协议"| AIBUS
    FFCITX <-.->|"fcitx5 插件接口"| AFCITX
    FTSF <-.->|"TSF 接口"| ATSF
    AIBUS --> CORE
    AFCITX -.-> CORE
    ATSF -.-> CORE
    CORE -->|"ClientService (gRPC)<br/>gateway.sock"| GW
    CLI -->|"ClientService (gRPC)<br/>gateway.sock"| GW
    GW -->|"EngineService (gRPC)<br/>&lt;后端id&gt;.sock"| BE
    BE --> RIME
    RIME --- DATA
    RIME --- USER

    PROTO -.定义.- GW
    PROTO -.定义.- BE
    PROTO -.定义.- CORE
```

</details>

要点:

| 边界 | 协议 | 传输 | 说明 |
| --- | --- | --- | --- |
| 前端 ↔ Gateway | `pinshuo.client.v1.ClientService` | Unix socket `gateway.sock`(Windows 用宿主回环 TCP,见 `deploy/compose.tcp.yaml`) | 会话、能力快照、按键、翻页、选词、重置。业务错误放在响应的 `error` 里,不用 gRPC 状态 |
| Gateway ↔ 后端 | `pinshuo.engine.v1.EngineService` | Unix socket `<后端id>.sock`,默认 `wanxiang.sock`(也可以是 TCP) | 能力声明、健康检查、按键、选词、重置 |
| 后端 ↔ 输入法 | `librime` C API | 进程内 FFI | 驱动万象方案 |

各框架的适配层只做框架一侧的事,事件映射和适配层要实现的接口(`UiHost`、`PinyinHost`)见 `frontends/core/README.md`:

| 框架 | 平台 | 适配层 | 候选显示 | 连 Gateway | 状态 |
| --- | --- | --- | --- | --- | --- |
| IBus | Linux | `frontends/ibus` | `IBusLookupTable` | Unix socket | 完成(容器里端到端通过,真桌面未验证) |
| fcitx5 | Linux | `frontends/fcitx5` | fcitx5 自带候选窗 | Unix socket | 完成(容器里的集成测试通过,真桌面未验证) |
| TSF | Windows | `frontends/tsf` | DLL 自己画的 GDI 候选窗 | 回环 TCP(经代理进程) | 完成(Linux 测试、Windows runner 上的管道测试和桌面端到端通过;要求语言列表里有 zh-CN;个人桌面版 Windows 未验证) |

两个 socket 放在同一个宿主机目录里(`PINSHUO_RUN_DIR`,默认 `$XDG_RUNTIME_DIR/pinshuo-mini`),挂进两个容器。宿主机上的前端和命令行客户端经这个目录里的 `gateway.sock` 连 Gateway。不做端口映射。

各部分的职责分界:

| 部分 | 负责 | 不负责 |
| --- | --- | --- |
| 适配层(每个框架一个) | 接框架的按键、焦点、重置、鼠标点选事件;过滤抬起事件和带 Ctrl、Alt、Super、Shift 的键;把预编辑、候选、上屏交给框架 | 组合状态、分页、任何协议细节 |
| 前端核心(各框架共用) | 按键分流、keysym 转虚拟键码、会话 ID、带截止时间的调用、失败处理 | 任何框架类型 |
| Gateway | 会话、组合状态、候选分页(每页 5 个)和高亮、空格和数字键和翻页键的处理、后端登记和健康检查、超时降级、断线重连 | 拼音转换 |
| 万象后端 | 字母、退格、Esc 等键的转换,返回完整候选表,选词 | 分页、会话 |

## 2. 交互图

### 2.1 启动:能力发现与健康检查

![启动:能力发现与健康检查](images/mini-startup.zh.avif)

<details>
<summary>Mermaid 源(改图时和上面的图一起改)</summary>

```mermaid
sequenceDiagram
    autonumber
    participant GW as Gateway
    participant BE as 万象后端

    Note over GW: 读 gateway.toml,登记后端 wanxiang
    loop 连接失败时退避重连(200 ms 起,每次翻倍,上限 5 s)
        GW->>BE: 建立连接(超时 1 s)
    end
    GW->>BE: GetCapabilities
    BE-->>GW: 协议版本、引擎标识、拼音能力声明
    Note over GW: 恰好一个后端声明拼音且 major 版本兼容<br/>路由到它;否则拼音不可用
    loop 每 1 s
        GW->>BE: GetHealth
        BE-->>GW: 就绪 / 降级 / 不可用 + 原因
    end
```

</details>

### 2.2 打字:一次完整输入(输入 `ni`,选词上屏)

所有框架走同一条路径,图里的「输入法框架」在 Linux 上是 IBus 或 fcitx5,在 Windows 上是 TSF。「框架的按键回调」在 IBus 里是 `process_key_event`,其他框架对应各自的回调。

![打字:一次完整输入,输入 ni 后选词上屏](images/mini-typing.zh.avif)

<details>
<summary>Mermaid 源(改图时和上面的图一起改)</summary>

```mermaid
sequenceDiagram
    autonumber
    actor U as 用户
    participant APP as 应用
    participant FW as 输入法框架<br/>(IBus / fcitx5 / TSF)
    participant IB as 拼说mini 前端<br/>适配层 + 核心
    participant GW as Gateway
    participant BE as 万象后端

    Note over IB,GW: 聚焦时不做任何事,第一个字母才开始组合
    U->>APP: 按 n
    APP->>FW: 按键
    FW->>IB: 框架的按键回调(n)
    IB->>GW: OpenSession(前端标识 ibus)<br/>首次按键时懒打开
    GW-->>IB: 会话 ID
    IB->>GW: PinyinKey(会话, VK_N)
    GW->>BE: PinyinKey(n, 页大小 5)
    BE-->>GW: COMPOSING + 预编辑 + 候选全表 + 快照
    Note over GW: 保存组合、全表、高亮<br/>只取第 1 页返回
    GW-->>IB: COMPOSING + 预编辑 + 第 1 页(5 个)
    IB->>FW: 更新预编辑和候选(框架自带的候选窗)
    IB-->>FW: 返回「已消费」

    U->>APP: 按 i
    APP->>FW: 按键
    FW->>IB: 框架的按键回调(i)
    IB->>GW: PinyinKey(VK_I)
    GW->>BE: PinyinKey(i)
    BE-->>GW: COMPOSING(ni)
    GW-->>IB: COMPOSING

    alt 按空格,或数字 1 到 5
        U->>APP: 按 空格 / 数字
        APP->>FW: 按键
        FW->>IB: 框架的按键回调
        IB->>GW: PinyinKey(空格或数字)
        Note over GW: 空格、数字、翻页、上下键只在 Gateway 处理<br/>页内下标换算成全表下标
        GW->>BE: PinyinSelect(全表下标, 快照)
        BE-->>GW: COMMITTED + commit_text
        GW-->>IB: COMMITTED + commit_text
        IB->>FW: 上屏文字(先上屏,后刷新)
        IB->>FW: 清空预编辑和候选
    else 按 PgDn
        IB->>GW: PinyinKey(VK_NEXT)
        Note over GW: 只翻页,不调用后端
        GW-->>IB: COMPOSING + 第 2 页
    else 按 Esc
        IB->>GW: PinyinKey(VK_ESCAPE)
        GW->>BE: PinyinKey(Esc)
        BE-->>GW: CANCELLED
        GW-->>IB: CANCELLED
        IB->>FW: 清空预编辑,不上屏
    end
```

</details>

不由拼音处理的键:没有组合时的空格、数字、翻页、上下键,以及任一修饰键按下的键,返回 `UNHANDLED`,按键交还应用。鼠标点候选走 `PinyinSelect`(页内下标)。

### 2.3 焦点离开与应用重置

![焦点离开与应用重置](images/mini-reset.zh.avif)

<details>
<summary>Mermaid 源(改图时和上面的图一起改)</summary>

```mermaid
sequenceDiagram
    participant IB as 拼说mini 前端<br/>核心控制器
    participant GW as Gateway
    participant BE as 万象后端

    alt 应用重置输入框(会话保留)
        IB->>GW: PinyinReset(如有组合)
        GW->>BE: PinyinReset
    else 焦点离开 / 切换输入法 / 销毁
        IB->>GW: PinyinReset(如有组合)
        GW->>BE: PinyinReset
        IB->>GW: CloseSession
        Note over GW: 先从会话表移出,再释放后端占用
    end
```

</details>

### 2.4 后端失败:降级与恢复

![后端失败:降级与恢复](images/mini-fallback.zh.avif)

<details>
<summary>Mermaid 源(改图时和上面的图一起改)</summary>

```mermaid
sequenceDiagram
    autonumber
    participant IB as 拼说mini 前端
    participant GW as Gateway
    participant BE as 万象后端

    Note over IB,BE: 正在组合 "ni"
    BE--xGW: 连接断开 / 请求超时(500 ms)
    Note over GW: 拼音能力变为不可用<br/>组合被丢弃,记下「待告知」
    IB->>GW: PinyinKey(下一个键)
    GW-->>IB: error = CAPABILITY_UNAVAILABLE
    IB->>IB: 清空预编辑,按键交还应用

    loop 退避重连 + 健康检查
        GW->>BE: 重连 / GetHealth
    end
    Note over GW: 后端恢复,能力重新可用

    IB->>GW: PinyinKey(字母)
    GW->>BE: PinyinKey
    BE-->>GW: COMPOSING
    GW-->>IB: COMPOSING + composition_lost = true
    Note over IB: 第一次成功响应里带一次 composition_lost<br/>前端据此确认旧组合已丢,清空旧预编辑

    Note over IB,GW: OpenSession 在拼音不可用时直接返回<br/>CAPABILITY_UNAVAILABLE,不打开会话,前端稍后重试
```

</details>

后端在两次前端调用之间重启、且快于健康检查周期时,Gateway 没有记录断开。所以进入会话时,如果组合存在,会先做一次 `GetHealth` 探测,比较连接代数,发现重建就按组合丢失处理。

## 3. 前端状态

![前端状态:空闲与组合中](images/mini-states.zh.avif)

<details>
<summary>Mermaid 源(改图时和上面的图一起改)</summary>

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Composing: 字母键(COMPOSING)
    Idle --> Idle: 其他键(UNHANDLED,交还应用)
    Composing --> Composing: 字母 / 退格 / 翻页 / 上下(COMPOSING)
    Composing --> Idle: 空格或数字选词(COMMITTED,先上屏)
    Composing --> Idle: Esc(CANCELLED)
    Composing --> Idle: 焦点离开 / 应用重置
    Composing --> Idle: CAPABILITY_UNAVAILABLE(组合丢失,按键交还)
```

</details>

## 4. 没有画的部分

- fcitx5(M5b)和 Windows TSF(M5c)适配层已经实现,图里用虚线表示的是还没有在真桌面里验证的路径。它们复用同一个前端核心,交互图里的路径对三者相同,差别只在适配层和框架之间的接口、候选窗和 Gateway 的传输方式。
- TSF 比另外两个多一层:DLL 只依赖系统库,经命名管道把按键交给每用户一个的代理进程,前端核心和 gRPC 客户端在代理里。
- Windows 连 Gateway:容器里监听 `127.0.0.1` 时宿主经端口映射连不上,所以 Gateway 多了配置项 `allow_non_loopback`,`deploy/compose.tcp.yaml` 让容器监听 `0.0.0.0:7001` 并只把端口映射到宿主的 `127.0.0.1`(前端协议没有鉴权,不能暴露到别的地址)。Linux 上宿主经回环 TCP 走完五步冒烟;Windows 上 podman 的端口转发和 TSF 代理连容器里的 Gateway 还没有验证。
- 语音、多后端融合、事件流(`PinyinEvents`)、界面辅助进程,mini 都不做,见 `protocol/README.md`。
- 隐私:拼音、预编辑、候选和上屏文字不写入任何组件的日志。
