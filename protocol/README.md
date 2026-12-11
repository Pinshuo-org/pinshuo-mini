# 协议(`protocol/`)

拼说mini 的两份契约,都是 gRPC 的 `.proto`,独立于任何一种语言。契约先于实现:改动这里的文件时,同一个提交里同步更新用到它的组件和说明。

| 契约 | 双方 | 说明 |
| --- | --- | --- |
| [`client/client.proto`](client/client.proto) | 前端 ↔ Gateway | 会话、能力快照、拼音按键、翻页、选词、重置 |
| [`engine/engine.proto`](engine/engine.proto) | Gateway ↔ 拼音后端 | 能力声明、健康检查、拼音按键、选词、重置、读深。声明的写法见 [`engine/features.md`](engine/features.md) |

## 与完整版的关系

这两份是完整版 [Pinshuo](https://github.com/Pinshuo-org/pinshuo) 里 `protocol/client/client.proto` 和 `protocol/engine/engine.proto` 的**子集**:

- 包名(`pinshuo.client.v1`、`pinshuo.engine.v1`)、字段号、枚举值、rpc 的名字和消息类型,与完整版逐项一致。mini 的后端因此可以接到完整版 Gateway,mini 的 Gateway 也能服务完整版的前端,只是后者用不到的功能这边没有。
- 去掉的部分一律用 `reserved` 留下号和名字,不复用,以后要补回来时直接用原来的号。

mini 只做拼音,而且只接一个拼音后端,所以去掉了:

| 去掉的内容 | 原因 |
| --- | --- |
| 语音:`Speech*`、`SessionEvents`、多引擎语音、`SetVocabulary` | 不做语音 |
| 多拼音后端:`CandidatePage` 的 `sources`、`lanes`、`preferred`,`PinyinKeyRequest.pinyin_engines` | 不做多路 |
| `PinyinResolve*`、`PinyinEvents`、`WatchStatus` | 流式分段输入和事件推送先不做;组合丢失只经下一次按键或选词结果里的 `composition_lost` 送达 |
| 输入上下文 `InputContext` | 只影响候选重排,mini 没有重排 |
| 资源占用、托管方式 | 只用于托盘展示 |

## 演进规则

- 不复用字段号。删除字段时用 `reserved` 保留它的号和名字。
- 新增字段一律可选,调用方不得依赖某个新字段一定存在。
- 不兼容的改动新建 `v2` 包,不在 `v1` 里改。
- 拼音输入内容(`commit_text`、`preedit`、`texts`)不得写入日志。

## 校验

改动 `.proto` 后,用 `protoc` 编译一遍,并和完整版对比字段号、名字、类型,不得有不一致。
