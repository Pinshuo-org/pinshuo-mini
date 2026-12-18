## What and why

<!-- Link the issue if there is one. -->

## How you tested it

<!-- List the commands you actually ran (for example `cargo test --locked`, a container test, `shellcheck deploy/pinshuo-mini.sh`). Do not claim what you did not run. -->

## Checklist

- [ ] The commit title follows Conventional Commits (`feat(scope): …`).
- [ ] I did not change version numbers (the version comes from the release tag).
- [ ] If I changed `protocol/` or the files listed in `AGENTS.md`, I updated `docs/architecture.md`.
- [ ] If I changed `deploy/pinshuo-mini.sh` or `deploy/compose.yaml`, both still match and `shellcheck` passes.
- [ ] No secrets, tokens or build output are included.
