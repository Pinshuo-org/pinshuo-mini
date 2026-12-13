# 图片

README 和 `docs/architecture.md` 里的图。每张图有中文(`*.zh.avif`)和英文(`*.en.avif`)两个版本,格式是 AVIF。

| 文件 | 内容 | 用在 |
| --- | --- | --- |
| `mini-cover` | 封面:只做拼音、一个后端、前端 ↔ Gateway ↔ 后端 | 分享预览 |
| `mini-overview` | README「结构」一节的五层调用链 | README |
| `mini-install-flow` | 一键脚本依次做的四件事 | README |
| `mini-architecture` | 架构图 | `docs/architecture.md` §1 |
| `mini-startup` | 启动:能力发现与健康检查 | `docs/architecture.md` §2.1 |
| `mini-typing` | 打字:一次完整输入 | `docs/architecture.md` §2.2 |
| `mini-reset` | 焦点离开与应用重置 | `docs/architecture.md` §2.3 |
| `mini-fallback` | 后端失败:降级与恢复 | `docs/architecture.md` §2.4 |
| `mini-states` | 前端状态 | `docs/architecture.md` §3 |

文档站(Pinshuo.Docs)的 `src/assets/mini/` 放同一批图的副本;改图之后两边都要更新。

## 重新生成

图用 `epic-infographics` 技能的「剖面图」(cutaway)风格画:`src/` 下每个 `mini-*.mjs` 同时生成中英文两份 HTML,技能的检查脚本做预检,渲染成 PNG,再转成 AVIF。PNG 只是中间产物,不提交。

```bash
cd docs/images/src
npm install                      # 只需要 sharp
export EPIC_SKILL=<epic-infographics 技能目录>   # 要装过 playwright 和 chromium
./make.sh mini-architecture wide 1920   # 预设:wide 1920、square 1080、og 1200
```

`mini-overview` 用 `square 1080`,`mini-cover` 用 `og 1200`,其余用 `wide 1920`。改了 `docs/architecture.md` 的内容或 `protocol/` 之后,对应的图要一起改,图上不画「是否在真桌面验证过」。
