# Security Policy / 安全策略

## English

### Supported versions

Pinshuo mini is a trial version. Security fixes go into the latest release only. Please update to the latest release (`pinshuo-mini update`, and your package manager for the frontend) before you report.

### Reporting a vulnerability

Please do **not** open a public issue for a security problem.

1. Open the [Security tab](https://github.com/Pinshuo-org/pinshuo-mini/security) of this repository and choose **Report a vulnerability**. This creates a private report only the maintainers can read.
2. If that option is not shown, open an issue titled "Security contact request" **without any details**. A maintainer will arrange a private channel.

Please include: the affected version, what you did, what you expected and what happened, and the impact you see. We will acknowledge a report as soon as we can, tell you whether we consider it a vulnerability, and credit you in the fix if you wish.

### What counts

Examples that matter for this project:

- The frontend protocol has **no authentication**: whoever can reach the Gateway can read the pinyin you type and the text you commit. By default the Gateway listens on a Unix socket under `$XDG_RUNTIME_DIR` (Linux) and on `127.0.0.1` (the TCP variant for Windows). A way to reach it from another user or another machine is a vulnerability. Widening the port mapping yourself is not.
- Anything in the installers, packages, the one-command script or the images that lets someone run code you did not intend, or that weakens the signed APT repository.
- Leaking typed text through logs, files or the network.

Problems in the upstream data or engines (Wanxiang, librime, Qingjian, libime) should be reported to those projects.

## 简体中文

### 支持的版本

拼说mini 是试用版,安全修复只进最新发布版。报告之前请先更新到最新版本(容器用 `pinshuo-mini update`,前端用包管理器)。

### 报告漏洞

请**不要**为安全问题开公开的 Issue。

1. 打开本仓库的 [Security 页](https://github.com/Pinshuo-org/pinshuo-mini/security),选 **Report a vulnerability**,这会建一份只有维护者能看到的私密报告。
2. 如果没有这个选项,开一个标题为"Security contact request"的 Issue,**不要写任何细节**,维护者会安排私下的联系渠道。

请写明:受影响的版本、你做了什么、预期是什么、实际发生了什么,以及你认为的影响。我们会尽快确认收到,告诉你是否认定为漏洞,你愿意的话会在修复里署名致谢。

### 哪些算

对本项目重要的例子:

- 前端协议**没有鉴权**:谁能连上 Gateway,谁就能读到输入的拼音和上屏文字。Gateway 默认只监听 `$XDG_RUNTIME_DIR` 下的 Unix socket(Linux)和 `127.0.0.1`(Windows 用的 TCP 版)。如果有办法从别的用户或别的机器连上它,就是漏洞;自己把端口映射改宽则不算。
- 安装包、软件包、一键脚本或镜像里,让别人能执行你不期望的代码的问题,或削弱已签名 APT 仓库的问题。
- 通过日志、文件或网络泄露输入的文字。

上游数据和引擎(万象、librime、青简、libime)自身的问题,请报告给对应的项目。
