# 前端核心(`frontends/core`)

拼说mini 的前端核心,crate 名 `pinshuo-frontend-core`(库名 `pinshuo_frontend_core`)。IBus、fcitx5 和 Windows TSF 的适配层都用它。

核心是框架无关的:不引用任何输入法框架的类型,不依赖 glib,也不写死 Linux 专有的假设。Gateway 地址的写法与 Gateway 的 `gateway.listen` 一致:Linux 可以用 `unix:/绝对路径`,Windows 用 `tcp:127.0.0.1:端口`。

完整版的同名核心在 `repos/pinshuo/frontends/core`,只作参考,本核心没有依赖它。

## 模块

| 模块 | 作用 | 完整版对应 |
| --- | --- | --- |
| `address` | 解析 Gateway 地址(`unix:/绝对路径` 或 `tcp:127.0.0.1:端口`),环境变量名 `PINSHUO_MINI_GATEWAY` | `gateway-address.*` |
| `connection` | 惰性的 tonic channel、共享的 tokio 运行时、带截止时间的同步调用 | `gateway-connection.*` |
| `client` | `OpenSession`、`CloseSession`、`GetCapabilities`、`PinyinKey`、`PinyinPage`、`PinyinSelect`、`PinyinReset`,返回核心自己的类型 | `pinyin-client.*` |
| `session` | 一个输入上下文的会话 ID:打开、遗忘、关闭 | `gateway-session.*` |
| `keymap` | X11 keysym → Windows 虚拟键码;数字键 1 到 9 的选词下标 | `pinyin.rs` 里的 `map_key_sym` |
| `pinyin` | 拼音控制器:按键分流、组合状态、失败处理、会话的使用 | `pinyin-controller.*` |
| `host` | 适配层要实现的 trait(见下) | `ui-host.h` |
| `types` | 对外的数据类型:`PinyinView`、`PinyinReply`、`CandidatePageView`、`CallFailure` 等 | `pinyin-client.h`、`pinyin-view.h` |

去掉的部分:语音、界面辅助进程(ui helper,拼说mini 不做)、多引擎、流式分段组合、词表、符号设置、状态托盘、`PinyinEvents` 事件流(mini 的协议没有)。

## 适配层要实现的 trait

定义在 `host.rs`:

```rust
pub trait UiHost {
    fn start_timer(&self, delay: Duration, f: Box<dyn FnOnce()>) -> TimerHandle;
    fn main_thread_poster(&self) -> MainPoster;
    fn log_info(&self, message: &str);
    fn log_warn(&self, message: &str);
}

pub trait PinyinHost: UiHost {
    fn render(&self, view: &PinyinView);   // 状态变了,重画预编辑和候选;composing 为假时清空
    fn commit(&self, text: &str);          // 上屏
}
```

- `render`:每次状态变化都调用一次。`PinyinView` 含 `composing`、`preedit`、`cursor`(预编辑中的光标位置,原样使用)和 `page`(当前页:`texts`、`highlight_in_page`、`page_index`、`page_count`、`total`)。适配层据此更新框架的预编辑和候选窗。
- `commit`:上屏一段文字。核心保证先 `commit`、后 `render`。
- `start_timer`、`main_thread_poster`:当前的同步核心不调用它们(没有事件流)。它们是为将来的事件流或后台任务留的接口,适配层照常实现即可。
- 日志:核心只写方法名、gRPC 状态码、ClientError 码和状态变化。**不写**拼音、预编辑、候选和上屏文字,适配层也不要把它们写进日志。

## 适配层怎么接

1. 地址:读环境变量 `PINSHUO_MINI_GATEWAY`(见 `address::GATEWAY_ADDR_ENV`)。没设置时用适配层自己的默认值。默认值由适配层决定,核心不定。IBus 的默认值是 `unix:$XDG_RUNTIME_DIR/pinshuo-mini/gateway.sock`。
2. 连接:`let conn = Connection::new(&GatewayAddress::parse(text)?)?;`。连接是惰性的,Gateway 没起来也不会在这里失败。
3. 客户端:`let client = Rc::new(Client::new(conn, DEFAULT_CALL_TIMEOUT, "ibus"));`。`"ibus"` 是前端标识,只用于 Gateway 的日志。
4. 控制器:每个输入上下文一个 `PinyinController::new(client.clone(), host)`。
5. 事件映射:
   - 聚焦/开始输入:什么也不用做,第一个字母会开始组合。
   - 按下的键:适配层先过滤掉**抬起事件**、带 Ctrl、Alt、Super 或 Shift 的键(字母加 Shift 也交还应用),其余交给 `controller.key(keysym)`。返回 `true` 表示消费,`false` 表示交还应用。
   - 鼠标点中候选:`controller.pick_row(行号)`。
   - 应用重置了输入框(例如 IBus 的 `reset`):`controller.reset_by_application()`。
   - 焦点离开、切换输入法、销毁:`controller.release()`(`Drop` 也会调用它)。
6. 候选翻页按键(PgUp、PgDn)由 `key` 处理;适配层不必单独处理。

线程:控制器和 `Client` 只在框架的主线程上使用。每个调用都带截止时间(普通 700 ms,选词 2500 ms),主线程最多等一个超时长度。核心不能在 tokio 运行时自己的线程上调用(`block_on` 会 panic),适配层不会遇到这种情况,除非它自己在 tokio 里调用核心。

## 失败时的行为

| 情况 | 核心的做法 | 按键 |
| --- | --- | --- |
| 连不上、超时、Gateway 断开(传输失败) | 丢弃本地组合,记日志,会话保留 | 交还应用 |
| `UNKNOWN_SESSION`(Gateway 重启过) | 忘掉会话 ID。没有组合时,字母键重新打开会话并重试一次;组合中则丢弃组合 | 组合中交还应用;字母键重试后消费 |
| `CAPABILITY_UNAVAILABLE` 等其他业务错误 | 丢弃组合,会话保留 | 交还应用 |
| Gateway 报告组合丢失(`composition_lost`) | 先清空本地预编辑,再应用本次结果 | 按结果 |
| 选词的快照过期或下标越界 | 丢弃组合 | 交还应用 |
| 该页没有第 n 个候选时按数字 n | 数字被吞掉,组合不变,不发请求 | 消费 |

没有组合时,只有字母键会发给 Gateway;其余键直接交还应用,不发请求。组合中的键由 Gateway 决定结果(`UNHANDLED`、`COMPOSING`、`COMMITTED`、`CANCELLED`)。

## 测试

```bash
cargo test --offline -p pinshuo-frontend-core
```

测试对着进程内的假 Gateway 跑:真的 tonic 服务端,真的 Unix socket 和回环 TCP。假 Gateway 的拼音表只有 `ni` 和 `hao`,够测按键流程。

- `src/address.rs`、`src/keymap.rs`:地址解析、键映射的单元测试。
- `tests/controller.rs`(23 个):输入、候选、翻页、选词、上屏、取消、退格、重置、焦点离开、后端错误、组合丢失、Gateway 断开和重连、超时、Gateway 晚于前端启动、两种传输跑同一流程、日志不含输入内容。
- `tests/client.rs`(8 个):快照过期、下标越界、翻页边界、会话过期、协议版本不一致、能力快照、连不上时不 panic。

没有对接真实 Gateway 的集成测试:M4(Gateway 的前端服务)推送后再加。

## 不做的事

- 不做语音、界面辅助进程、多引擎、流式分段、词表、符号设置、状态托盘。
- 不改 `protocol/`。协议是完整版的子集,字段号和名字与完整版一致。
