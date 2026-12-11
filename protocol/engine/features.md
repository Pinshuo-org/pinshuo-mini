# 引擎声明:版本、标签、注解与特性(mini 子集)

后端用 `GetCapabilities` 声明自己是什么、能做什么。写法与完整版 Pinshuo 的 `protocol/engine/features.md` 相同,这里只留 mini 用到的部分:新能力加一个键就行,不用改 `engine.proto`。

## 声明的结构

`GetCapabilitiesResponse`:

| 字段 | 含义 |
| --- | --- |
| `protocol` | `ProtocolVersion{major, minor}`,后端实现的协议版本 |
| `engine_id` | 引擎标识,用于配置和日志(必填) |
| `engine_version` | 后端自己的版本,自由格式,只用于显示和排查 |
| `labels` | 身份和分类,例如 `pinshuo.dev/kind: ime` |
| `annotations` | 特性和参数,例如 `feature.pinshuo.dev/candidate-depth: "1"` |

声明在后端一次进程生命里保持不变;要改变就重启后端,Gateway 重连后重新读取。

## 版本

- `protocol.major` 不同就是不兼容的协议:Gateway 不路由给 `major` 与自己不同的后端。
- `protocol.minor` 只做记录和排查,**不参与兼容判断**。具体能用什么,看注解里的特性。
- 当前 `major = 1`。

## 键的写法

`[前缀/]名字`,**键必须带前缀**,没有前缀的键无效。

- 前缀:小写域名,总长不超过 253。名字:小写字母、数字、`-`、`.`,首尾是字母或数字,最长 63。
- 值:字符串,最长 256 字节。标签和注解两张表合计不超过 16 KiB。
- `pinshuo.dev` 和 `*.pinshuo.dev` 归项目保留。

| 前缀 | 放在 | 含义 |
| --- | --- | --- |
| `pinshuo.dev/` | 标签 | 身份和分类 |
| `feature.pinshuo.dev/` | 注解 | 特性。值是**修订号**(正整数,十进制) |
| `param.pinshuo.dev/` | 注解 | 特性的参数 |

## 读声明的规则(Gateway)

1. **未知的键一律忽略**,不报错,不拒绝后端。
2. 特性只有在**修订号是自己认识的那一个**时才使用,否则当作没有声明。
3. 缺少 `protocol` 按 `major = 0` 处理,即不兼容。
4. 不得从 `engine_id`、容器名、目录名推断能力。

## 写声明的规则(后端)

1. 只声明真正实现的特性。声明了就必须实现对应的 rpc。
2. 没声明的可选特性,对应 rpc 返回 gRPC `UNIMPLEMENTED`(Gateway 不会调用)。
3. 填写 `engine_id`、`engine_version`;标签里至少有 `pinshuo.dev/kind`。

## 已登记的特性

修订号都是 `1`。键全名是 `feature.pinshuo.dev/<名字>`。

| 名字 | 含义 | 门控的 rpc |
| --- | --- | --- |
| `pinyin` | 拼音输入(mini 的后端必须声明) | `PinyinKey`、`PinyinSelect`、`PinyinReset` |
| `candidate-depth` | 接受读深 | `PinyinCandidates` |

完整版里还有 `speech`、`exclusive`、`speech-level`、`vocabulary`、`resource-usage`,mini 不用,也不要声明。

## 已登记的标签

| 键 | 取值 | 含义 |
| --- | --- | --- |
| `pinshuo.dev/kind` | `ime` | 输入法后端 |
