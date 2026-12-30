# Development and release

Scope, progress, build and test, continuous integration, and the release process for Pinshuo mini. For the product overview and installation, see [README.md](../README.md); for how the components fit together, see [architecture.md](architecture.md).

## Goal

Implement the core structure of Pinshuo again in this repository. The scope has two parts:

- **Gateway**: the hub of sessions. Frontends get candidates through it; backends connect through it.
- **Wanxiang pinyin backend**: a pinyin provider that drives the Wanxiang scheme (`rime_wanxiang`) with `librime`; it is the first path to make work end to end.

The design of these two parts in the full version is in the Pinshuo repository's decision records `docs/decisions/0010-wanxiang-pinyin-provider.md` and `docs/decisions/0017-wanxiang-ffi-in-rust.md`.

## Scope

- **Pinyin only**: no voice, and no voice-related protocol, features or error codes.
- **Only one pinyin backend at a time**: no multi-backend fusion, candidate sources or slow-path elimination. The Gateway config registers only one pinyin backend. The optional open-source backends are Wanxiang (default), Rime-ice, Rime-frost, Qingjian (prototype) and libime (prototype). Switching backends means switching the config and the containers; see [`deploy/README.md`](../deploy/README.md#switching-backends). License checks for the backends are in [`compliance/open-source-pinyin-samples.md`](compliance/open-source-pinyin-samples.md).
- **Frontends use each platform's default input method framework**: IBus and fcitx5 on Linux, TSF on Windows, InputMethodKit on macOS. Candidates are shown in the framework's own candidate window (IBus's `IBusLookupTable`, fcitx5's candidate window, `IMKCandidates` on macOS). TSF has no general system candidate window to use, so the DLL draws its own GDI window. **No standalone candidate panel and no UI helper process.** The command-line client is only for testing and smoke tests; it is not a product frontend.

The protocol is a subset of the full version; field numbers and names match the full version. See [`protocol/README.md`](../protocol/README.md). The code was copied from the full version and trimmed; it does not reference the full version's repository.

## Status

In progress.

| Step | Content | Status |
| --- | --- | --- |
| M0 | Protocol subset ([`protocol/`](../protocol/README.md)) | Done |
| M1 | Protocol crate ([`crates/pinshuo-proto`](../crates/pinshuo-proto)) | Done |
| M2 | Wanxiang backend ([`backends/wanxiang`](../backends/wanxiang/README.md)) | Done (the real `librime` tests pass on the host and in a Fedora 45 container) |
| M3 | Gateway core ([`gateway`](../gateway)): config, backend registration, capability discovery, health checks, fallback on timeout, reconnect after disconnect | Done (no frontend service) |
| M4 | Gateway `ClientService` (sessions, pinyin keys, paging, picking, reset), for the IBus engine to connect to | Done (`gateway/tests/frontend.rs`, 22 integration tests: through a real gRPC client, covering both loopback TCP and Unix socket; the backend is MockIme, not the real librime; `cargo test --offline --locked` passes across the whole workspace) |
| M5 | Frontend core ([`frontends/core`](../frontends/core/README.md), framework-independent) and the IBus engine ([`frontends/ibus`](../frontends/ibus/README.md), pure Rust): keys go to the Gateway, candidates are shown in IBus's own candidate table | Done (scope limited to the core and IBus: 45 core tests pass against an in-process fake Gateway, not a real Gateway; IBus passes 15 unit tests and 35 end-to-end checks in a Fedora 45 container, with a real ibus-daemon launching the engine process; typing has not been verified in a real desktop session or real application; fcitx5 and TSF were not done) |
| M5b | fcitx5 engine ([`frontends/fcitx5`](../frontends/fcitx5/README.md)): Rust cdylib plus a thin C++ shell, using fcitx5's own candidate window | Done (scope limited to integration tests in a container: Fedora 45, fcitx5 5.1.23; 14 Rust core unit tests plus 19 C ABI tests; the real fcitx5 loads the plugin, with 7 modes, 16 pinyin scenarios and 6 shell callbacks all passing against a fake Gateway; 77 RPM packaging checks pass; packaging for three distribution channels (COPR, AUR, APT) is in [`packaging/`](../packaging/README.md); typing not verified on a real desktop; not connected to a real Gateway) |
| M5c | Windows TSF frontend ([`frontends/tsf`](../frontends/tsf/README.md)): thin TSF DLL plus a proxy process, with candidates drawn in the DLL's own GDI window; separate Cargo workspace | Done (43 tests pass on Linux; the DLL, proxy and NSIS installer build for `x86_64-pc-windows-msvc`; the named-pipe tests pass natively on GitHub's `windows-latest`; the desktop end-to-end, 9 assertions, passed twice in a row after zh-CN was added to the language list, **which requires zh-CN in the user's language list**; the installer, on `windows-latest`, is silently installed and its files and registry checked, the desktop end-to-end is run again against the installed copy, then it is silently uninstalled and the directory, registry and proxy process are confirmed cleaned up (`tsf-installer`); a personal Windows desktop has not been verified; only x86_64 is built; the Gateway is reached with `deploy/compose.tcp.yaml` (container listens on 0.0.0.0, port mapped only to the host's 127.0.0.1); the five smoke-test steps pass on Linux; port forwarding in podman on Windows is not verified; see the README in that directory) |
| M5d | macOS InputMethodKit frontend ([`frontends/macos`](../frontends/macos/README.md)): one input method process linking the frontend core, system candidate panel; separate Cargo workspace; [`deploy/macos/pinshuo-mini.sh`](../deploy/macos/pinshuo-mini.sh) builds the images on the Mac and installs it | In progress (on an arm64 Mac: the logic tests pass against a fake Gateway, the bundle installs, registers and starts, the containers built on the Mac answer `pinshuo-cli`, and typing Chinese works; paging, focus changes and other applications are not checked; no package, no signing, no published arm64 images) |
| M6 | Orchestration (`deploy/compose.yaml`, `gateway.toml`), command-line client smoke test | Done (`tools/pinshuo-cli` has 29 tests: unit 10, integration 16, example config 3; `deploy/smoke.sh` passes all five steps twice in a row with the test scheme (real librime, real Gateway, real socket); the smoke test with real Wanxiang data is under M7; `cargo test --offline --locked` passes 191 across the whole workspace) |
| M7 | End-to-end smoke test with real Wanxiang data in each platform's frontend (including IBus and fcitx5 on a real desktop, TSF on a real Windows machine, and the way Windows connects to the Gateway) | Not started |
| M8 | More open-source pinyin backends (switchable, one at a time): Rime-ice and Rime-frost (the Wanxiang backend image with different data, [`backends/wanxiang`](../backends/wanxiang/README.md#other-rime-schemes-rime-ice-rime-frost)), Qingjian ([`backends/qingjian`](../backends/qingjian/README.md), prototype), libime ([`backends/libime`](../backends/libime/README.md), prototype) | Done (scope covers the backends and orchestration: each of the four backends starts a container through its `compose.yaml` profile service and the matching `gateway.<id>.example.toml`; through mini's Gateway, `pinshuo-cli` types `nihao`, picks and commits "你好", pages and resets, all passing (Rime-ice ready in 14 seconds, Rime-frost in 24 seconds, Qingjian and libime in seconds); Qingjian adapter tests (6) and libime tests (6) pass against the real engines in a Fedora 45 container; CI's `backends-extra` runs the same scripts; the root workspace `cargo test` passes. **Not verified**: IBus and fcitx5 typing on a real desktop (under M7), the real Qingjian dictionary (only the sample dictionary is used, so few candidates), libime latency and quality, and publishing the final images on GitHub (`backends-extra` has passed on GitHub; the release `images` job only runs on the next real release) |

## Build and test

```bash
cargo test            # protocol crate, Wanxiang backend (uses a mock input method without librime-devel), and Gateway
backends/wanxiang/tests/run-in-container.sh test   # in a Fedora 45 container, with the real librime
backends/qingjian/tests/run-in-container.sh test   # Qingjian (prototype); fetches the Qingjian source over the network
backends/libime/tests/run-in-container.sh test     # libime (prototype)
```

## Continuous integration

All tests run in GitHub Actions ([`.github/workflows/ci.yml`](../.github/workflows/ci.yml)), once on each push to `main`, each pull request, and on manual trigger. The relay repository (Gitea) does not run them.

| Job | Platform | What it tests | Required to pass |
| --- | --- | --- | --- |
| `rust` | Linux | Protocol contracts, Gateway, Wanxiang backend (mock input method), command-line client, frontend core, fcitx5 core | Yes |
| `wanxiang-librime` | Linux container | Wanxiang backend against the real `librime` | Yes |
| `backends-extra` | Linux container | Qingjian backend (`backends/qingjian/tests/run-in-container.sh test`; fetches the source, then runs against the real `qingjian-core`) and libime backend (`backends/libime/tests/run-in-container.sh test`; runs against the real libime and `libime-data`; a "skipped" result counts as a failure) | Yes |
| `ibus` | Linux container | Real `ibus-daemon` launches the real engine process; keys, candidates, commit | Yes |
| `fcitx5` | Linux container | Real fcitx5 loads the plugin and runs the pinyin scenarios; builds the RPM, installs it in a clean system, and retests | Yes |
| `tsf-cross` | Linux container | TSF logic tests; cross-compiles the DLL, proxy and NSIS installer | Yes |
| `tsf-windows` | `windows-latest` | All TSF tests, including the named-pipe tests that can only run on Windows (passing) | Yes |
| `tsf-desktop` | `windows-latest` | Registers the DLL and runs end-to-end tests in a desktop session | Yes (add zh-CN to the language list first) |
| `tsf-installer` | `windows-latest` | Silently installs the NSIS package, checks files and registry entries, silently uninstalls and confirms clean removal | Yes |
| `macos` | `macos-15-intel` | macOS frontend logic tests against a fake Gateway, clippy, universal `PinshuoMini.app` bundle (not installed, no typing) | Yes |
| `compose-smoke` | Linux container | Gateway and Wanxiang backend in two containers; walks one full path with `pinshuo-cli` | Yes |
| `deploy-script` | Linux container | The one-command script `deploy/pinshuo-mini.sh`: `shellcheck`, `--dry-run` of the frontend install commands (Fedora, Debian, Ubuntu, Arch, unrecognized distributions), building images (without bundled Wanxiang data), starting the two containers with `podman run` (without `podman.socket`), checking pinyin with `pinshuo-cli` inside the container, then `down` | Yes |

Branch protection only needs to require `ci-pass`. Not covered by CI: typing with real Wanxiang data and on a real desktop (M7), and installing or typing on macOS.

## Release

Releases are done in two steps: "draft first, then publish". The workflows all run only on GitHub:

| Workflow | Trigger | What it does |
| --- | --- | --- |
| [`release-draft-action.yml`](../.github/workflows/release-draft-action.yml) | Push to `main`, manual | Uses `HagiCode-org/hagi-release-drafter` to draft the next `vX.Y.Z` from Conventional Commits. Only drafts, does not publish. A manual run can set `version` to choose the version number |
| [`release-publish-scheduled.yml`](../.github/workflows/release-publish-scheduled.yml) | Daily at 00:00 Pacific time, manual | Nightly release: publishes the latest draft only if `ci-pass` succeeded on the draft's target commit (GitHub then creates the tag), and starts `release.yml`; if it did not succeed, the draft is left as is. A manual run can set `dry_run` (only checks, does not publish) and `ignore_ci_gate` (skips the gate) |
| [`release.yml`](../.github/workflows/release.yml) | Automatically after the nightly release, automatically after a draft is published in the GitHub UI, manual (with `tag`) | Builds the Windows installer, the fcitx5 and IBus RPMs and debs; attaches the one-command script (with `DEFAULT_VERSION` set to the version number) and `SHA256SUMS` to the release and verifies them. After verification, pushes to the package managers (COPR, AUR, APT repository, Launchpad PPA; see [`packaging/README.md`](../packaging/README.md); skipped when secrets are missing; the PPA receives a source package, and the orig tarball is also attached to the release). It also builds the Gateway, Wanxiang backend, Qingjian backend and libime backend images; runs the one-command script in CI to start Wanxiang (with the bundled real Wanxiang data) and runs `deploy/smoke-image.sh` for Qingjian and libime; only if these pass are the images pushed to GHCR (`images` job, with the version number and `latest` tags). Without a `tag`, it only builds |

- The platform-independent steps in `release.yml` (checking the tag, collecting assets, writing the version number into the one-command script, generating checksums, attaching to the release, verifying assets) are done by `bin/release` from [`pinshuo-release-kit`](https://github.com/Pinshuo-org/pinshuo-release-kit). The `RELEASE_KIT_REF` at the top of the workflow pins it to one version tag (`v0.1.0`); each job checks it out to `.release-kit` before calling it. To upgrade, tag a new kit release and change this tag. The assets that must be on a release are listed in [`.release/assets.expect`](../.release/assets.expect); when adding a new kind of package, add a line there. The COPR, AUR, APT repository, PPA and image jobs also call it (skip logic, GPG import, COPR submission, AUR update, collecting published debs, building and signing the APT repository, signed PPA upload, image build and push); product-specific values such as package names and PKGBUILD paths are written on the workflow's command line. `packaging/` keeps only each platform's own packaging scripts (including generating the PPA source package). The image manifest is in [`.release/images.conf`](../.release/images.conf). These jobs only run for tagged releases.
- Commit titles must use Conventional Commits (`feat(scope): …`, `fix(scope): …`): the title decides the version number and the release notes. Commits with `skip-release-notes` in the title are not included in the notes and do not bump the version.
- The version number comes only from the tag. The `0.1.0` in `Cargo.toml` and CMake is a placeholder; do not change it for a release.
- A release includes the Windows installer (`pinshuo-mini-<version>-windows-x86_64-setup.exe`), the fcitx5 RPM (`pinshuo-mini-fcitx5-<version>-1.x86_64.rpm`, built on Fedora 45), the deb (`pinshuo-mini-fcitx5_<version>-1_amd64.deb`, built on Debian 13) and `SHA256SUMS`. The files themselves are **unsigned** (the APT repository metadata is signed). The IBus RPM and deb (`pinshuo-mini-ibus-<version>-1.x86_64.rpm`, `pinshuo-mini-ibus_<version>-1_amd64.deb`) are also in the release, along with the one-command script `pinshuo-mini.sh`. Images are not release assets; they are on GHCR: `ghcr.io/pinshuo-org/pinshuo-mini-gateway`, `ghcr.io/pinshuo-org/pinshuo-mini-backend-wanxiang`, and the alternative (prototype) backends `ghcr.io/pinshuo-org/pinshuo-mini-backend-qingjian` (**GPL-3.0-or-later**; the image contains the license text and a description of the corresponding source under `/usr/share/licenses/pinshuo-backend-qingjian/`) and `ghcr.io/pinshuo-org/pinshuo-mini-backend-libime`, tagged with the version number and `latest`. The backend images contain Wanxiang data (CC-BY-4.0; see [`backends/wanxiang/README.md`](../backends/wanxiang/README.md#wanxiang-data-in-the-image)).
- **After the first image push, one manual setting is needed**: GHCR packages are private by default. In the organization's Packages, change the two packages to public (the images carry the `org.opencontainers.image.source` label, which usually links them to this repository automatically; if not, link them manually in the package settings); otherwise `pinshuo-mini.sh install` cannot pull them. Until they are public, the one-command install does not work; the manual installation in the README still works. (The two v0.3.0 packages are already public; anonymous pulls and the one-command script were verified on this machine. For any new image package, the first push likewise needs a one-time manual change to public. **`pinshuo-mini-backend-qingjian` and `pinshuo-mini-backend-libime` are new packages; each must be made public manually once after the first release**, and check that it is linked to this repository; others cannot pull them until it is public.)
- Publishing a draft directly in the GitHub UI also triggers `release.yml` (the `release: published` event; the tag comes from that release). The nightly release uses `GITHUB_TOKEN`, which does not trigger that event, so `release-publish-scheduled.yml` still dispatches it explicitly, and nothing is built twice.
- Before a manual release, check: run `release-publish-scheduled.yml` with `dry_run` checked, look at the draft, the `ci-pass` of the target commit and the release notes in the run summary, and if all is well, run it again without `dry_run`.
- After pushing to `main`, before releasing, check `gh release list -R Pinshuo-org/pinshuo-mini`: if the draft name is wrong, redraft with `gh workflow run release-draft-action.yml -f version=X.Y.Z`.
