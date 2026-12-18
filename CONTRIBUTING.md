# Contributing to Pinshuo mini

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
