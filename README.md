# 拼说mini

[拼说(Pinshuo)](https://github.com/Pinshuo-org/pinshuo) 的精简版:只实现核心结构,走通一条最短的路径。

*A trimmed-down Pinshuo: only the core structure, one end-to-end path.*

## 目标

把 Pinshuo 的核心结构在本仓库里实现一遍,范围是两部分:

- **Gateway**:会话的中枢,前端通过它拿到候选,后端通过它接入。
- **万象拼音后端**:用 `librime` 驱动万象方案(`rime_wanxiang`)的拼音提供者,作为第一条要走通的路径。

完整版里这两部分的设计见 Pinshuo 仓库的决策记录 `docs/decisions/0010-wanxiang-pinyin-provider.md` 和 `docs/decisions/0017-wanxiang-ffi-in-rust.md`。

## 状态

规划中,尚未实现。语音、其他拼音后端和多前端不在当前范围内。

## 许可证

Apache-2.0,见 [LICENSE](LICENSE) 和 [NOTICE](NOTICE)。
