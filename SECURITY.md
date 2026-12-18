# Security Policy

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
