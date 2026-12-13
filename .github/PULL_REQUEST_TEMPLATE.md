## What and why / 改了什么、为什么

<!-- Link the issue if there is one. / 有对应 Issue 的话附上链接。 -->

## How you tested it / 怎么测的

<!-- List the commands you actually ran (for example `cargo test --locked`, a container test, `shellcheck deploy/pinshuo-mini.sh`). Do not claim what you did not run. / 列出你实际跑过的命令,没跑过的不要写成已验证。 -->

## Checklist / 自查

- [ ] The commit title follows Conventional Commits (`feat(scope): …`). / 提交标题符合 Conventional Commits。
- [ ] I did not change version numbers (the version comes from the release tag). / 没有改版本号。
- [ ] If I changed `protocol/` or the files listed in `AGENTS.md`, I updated `docs/architecture.md`. / 改了协议或 `AGENTS.md` 列出的文件时,已更新 `docs/architecture.md`。
- [ ] If I changed `deploy/pinshuo-mini.sh` or `deploy/compose.yaml`, both still match and `shellcheck` passes. / 改了一键脚本或 compose 时,两边保持一致且 `shellcheck` 通过。
- [ ] No secrets, tokens or build output are included. / 没有提交密钥、令牌或构建产物。
