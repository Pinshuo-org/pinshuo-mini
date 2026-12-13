# Contributing to Pinshuo mini / 贡献指南

English first, 简体中文在后面。

## English

Thanks for your interest. Pinshuo mini is a trial version, so bug reports, install feedback and small fixes are all useful.

### Before you start

- **Bugs and install problems:** open an [issue](https://github.com/Pinshuo-org/pinshuo-mini/issues) with the bug report template. For install problems, include the output of `pinshuo-mini doctor`.
- **Larger changes** (a new frontend, a new backend, a protocol change): open an issue first so we can agree on the scope. Pinshuo mini is deliberately small: pinyin only, one backend at a time (see [`docs/development.md`](docs/development.md)). Voice and multi-engine fusion belong to the full [Pinshuo](https://github.com/Pinshuo-org/pinshuo).
- **Documentation fixes** are welcome without an issue.

### How the repository is maintained

The maintainers work in their own source repository, which is relayed to GitHub. You can open a pull request on GitHub as usual, but accepted changes may be applied through the maintainers' repository, so the commit that lands on `main` can differ from your pull request. Your authorship is kept.

### Build and test

The root workspace needs no `librime` (the Wanxiang backend uses a mock engine in these tests):

```bash
cargo test --locked
cargo test --locked -p pinshuo-gateway    # a single crate
```

Container tests need only rootless podman. See [`AGENTS.md`](AGENTS.md) for the full list (real `librime`, real `ibus-daemon`, real `fcitx5`, the TSF frontend, `deploy/smoke.sh`). Windows-only tests run in CI on `windows-latest`. Please do not describe something as verified if you did not run it.

### Conventions

- Commit titles use [Conventional Commits](https://www.conventionalcommits.org/): `feat(scope): …`, `fix(scope): …`, `docs(scope): …`. The title decides the version number and the release notes. Add `skip-release-notes` to the title of a commit that should not appear in the notes.
- Do not change version numbers. The version comes only from the release tag; the `0.1.0` in `Cargo.toml` and CMake is a placeholder.
- `protocol/` comes first: change a contract and the components that use it in the same commit. If you touch `protocol/`, `gateway/src/frontend/pinyin.rs`, `gateway/src/route.rs`, `frontends/core/README.md` or `deploy/compose.yaml`, update [`docs/architecture.md`](docs/architecture.md) too.
- `deploy/pinshuo-mini.sh` and `deploy/compose.yaml` must keep the same container parameters. Run `shellcheck deploy/pinshuo-mini.sh` before you commit, and leave the `# release-stamp` marker on the `DEFAULT_VERSION` line alone.
- Commit `Cargo.lock` with your change. Do not commit `target/`, `packaging/dist/` or other build output.
- Never commit secrets, tokens or `.env` files.

### License

By contributing you agree that your contribution is licensed under [Apache-2.0](LICENSE), the license of this repository. Data and engines shipped by backends keep their own licenses (see [`NOTICE`](NOTICE) and [`docs/compliance/open-source-pinyin-samples.md`](docs/compliance/open-source-pinyin-samples.md)).

By taking part you also agree to follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## 简体中文

感谢关注。拼说mini 目前是试用版,问题报告、安装反馈和小修复都很有用。

### 开始之前

- **缺陷和安装问题**:用缺陷报告模板提 [Issue](https://github.com/Pinshuo-org/pinshuo-mini/issues)。安装问题请附上 `pinshuo-mini doctor` 的输出。
- **较大的改动**(新前端、新后端、改协议):先开 Issue 商定范围。拼说mini 刻意保持精简:只做拼音,一次只接一个后端(见 [`docs/development.md`](docs/development.md))。语音和多引擎融合属于完整版[拼说](https://github.com/Pinshuo-org/pinshuo)。
- **文档修正**可以直接提,不用先开 Issue。

### 仓库是怎么维护的

维护者在自己的源仓库里工作,再中转到 GitHub。你可以照常在 GitHub 上提拉取请求,但被接受的改动可能经由维护者的仓库合入,所以最终落在 `main` 的提交可能和你的拉取请求不同,你的署名会保留。

### 构建与测试

根工作区不需要 `librime`(这些测试里万象后端用模拟输入法):

```bash
cargo test --locked
cargo test --locked -p pinshuo-gateway    # 单个 crate
```

容器测试只需要 rootless podman,完整清单(真 `librime`、真 `ibus-daemon`、真 `fcitx5`、TSF 前端、`deploy/smoke.sh`)见 [`AGENTS.md`](AGENTS.md)。Windows 专用的测试只在 CI 的 `windows-latest` 上跑。没有亲自跑过的,不要写成已验证。

### 约定

- 提交标题用 [Conventional Commits](https://www.conventionalcommits.org/zh-hans/):`feat(scope): …`、`fix(scope): …`、`docs(scope): …`。标题决定版本号和发布说明;不想进说明的提交,标题里带 `skip-release-notes`。
- 不要改版本号。版本号只取自发布标签,`Cargo.toml` 和 CMake 里的 `0.1.0` 是占位。
- 契约先于实现:改了 `protocol/`,同一个提交里同步更新用到它的组件。改了 `protocol/`、`gateway/src/frontend/pinyin.rs`、`gateway/src/route.rs`、`frontends/core/README.md` 或 `deploy/compose.yaml` 之一,要同步更新 [`docs/architecture.md`](docs/architecture.md)。
- `deploy/pinshuo-mini.sh` 和 `deploy/compose.yaml` 的容器参数要保持一致。提交前跑 `shellcheck deploy/pinshuo-mini.sh`,不要动 `DEFAULT_VERSION` 那一行的 `# release-stamp` 标记。
- `Cargo.lock` 随改动一起提交;不要提交 `target/`、`packaging/dist/` 等构建产物。
- 不要提交密钥、令牌或 `.env` 文件。

### 许可证

提交贡献即表示你同意按本仓库的许可证 [Apache-2.0](LICENSE) 授权。后端带的数据和引擎保留各自的许可证(见 [`NOTICE`](NOTICE) 和 [`docs/compliance/open-source-pinyin-samples.md`](docs/compliance/open-source-pinyin-samples.md))。

参与即表示你同意遵守[行为准则](CODE_OF_CONDUCT.md)。
