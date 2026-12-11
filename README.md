# 拼说mini

[拼说(Pinshuo)](https://github.com/Pinshuo-org/pinshuo) 的精简版:只实现核心结构,走通一条最短的路径。

*A trimmed-down Pinshuo: only the core structure, one end-to-end path.*

## 目标

把 Pinshuo 的核心结构在本仓库里实现一遍,范围是两部分:

- **Gateway**:会话的中枢,前端通过它拿到候选,后端通过它接入。
- **万象拼音后端**:用 `librime` 驱动万象方案(`rime_wanxiang`)的拼音提供者,作为第一条要走通的路径。

完整版里这两部分的设计见 Pinshuo 仓库的决策记录 `docs/decisions/0010-wanxiang-pinyin-provider.md` 和 `docs/decisions/0017-wanxiang-ffi-in-rust.md`。

## 状态

进行中。

| 步骤 | 内容 | 状态 |
| --- | --- | --- |
| M0 | 协议子集([`protocol/`](protocol/README.md)) | 完成 |
| M1 | 协议 crate([`crates/pinshuo-proto`](crates/pinshuo-proto)) | 完成 |
| M2 | 万象后端([`backends/wanxiang`](backends/wanxiang/README.md)) | 完成(宿主机和 Fedora 45 容器里的真 `librime` 测试都通过) |
| M3 | Gateway 核心([`gateway`](gateway)):配置、后端登记、能力发现、健康检查、超时降级、断线重连 | 完成(没有前端服务) |
| M4 | Gateway 的 `ClientService`(会话、拼音按键、翻页、选词、重置),供 IBus 引擎连接 | 完成(`gateway/tests/frontend.rs` 22 个集成测试:经真 gRPC 客户端,回环 TCP 和 unix socket 各有覆盖,后端为 MockIme,未用真 librime;`cargo test --offline --locked` 全工作区通过) |
| M5 | 前端核心([`frontends/core`](frontends/core/README.md),框架无关)和 IBus 引擎([`frontends/ibus`](frontends/ibus/README.md),纯 Rust):按键转给 Gateway,候选交给 IBus 自带的候选表显示 | 完成(范围只到核心和 IBus:核心 45 个测试通过,对着进程内假 Gateway,未对接真 Gateway;IBus 在 Fedora 45 容器里 15 个单元测试和 35 项端到端检查全部通过,真 ibus-daemon 拉起引擎进程;未在真桌面会话或真应用里验证打字;fcitx5 和 TSF 未做) |
| M5b | fcitx5 引擎(`frontends/fcitx5`):用 fcitx5 自带的候选窗 | 未开始 |
| M5c | Windows TSF 前端(`frontends/tsf`):用 Windows 输入法自带的候选窗 | 未开始 |
| M6 | 编排(`deploy/compose.yaml`、`gateway.toml`)、命令行客户端冒烟 | 完成(`tools/pinshuo-cli` 29 个测试:单元 10、集成 16、示例配置 3;`deploy/smoke.sh` 用测试方案(真 librime、真 Gateway、真 socket)连续两次通过全部五步;真实万象数据的冒烟归 M7;`cargo test --offline --locked` 全工作区 191 通过) |
| M7 | 用真实万象数据,在各平台前端里端到端冒烟 | 未开始 |

## 构建和测试

```bash
cargo test            # 协议 crate、万象后端(没有 librime-devel 时用模拟输入法)和 Gateway
backends/wanxiang/tests/run-in-container.sh test   # Fedora 45 容器里,含真 librime
```

## 范围

- **只做拼音**:不做语音,也不做语音相关的协议、特性和错误码。
- **只接一个拼音后端**:不做多路融合、候选来源和慢路淘汰。Gateway 配置里登记的拼音后端只有万象一个。
- **前端用各平台的默认输入法框架**:Linux 上支持 IBus 和 fcitx5,Windows 上支持 TSF。候选都用框架自带的候选窗显示(例如 `IBusLookupTable`)。**不做独立的候选面板或界面辅助进程**。命令行客户端只用于测试和冒烟,不是产品前端。

协议是完整版的子集,字段号和名字与完整版一致,见 [`protocol/README.md`](protocol/README.md)。代码从完整版复制后精简,不引用完整版仓库。

## 许可证

Apache-2.0,见 [LICENSE](LICENSE) 和 [NOTICE](NOTICE)。
