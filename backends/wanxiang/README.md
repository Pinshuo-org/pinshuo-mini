# Wanxiang backend (backends/wanxiang)

Pinshuo's Wanxiang pinyin backend. It uses `librime` to drive the Wanxiang pinyin scheme (`rime_wanxiang`) and declares only the pinyin capability (`feature.pinshuo.dev/pinyin`). It does not declare exclusivity (no `feature.pinshuo.dev/exclusive`), so several sessions can compose at the same time. mini's protocol has no speech or vocabulary RPCs.

This directory was copied from `backends/wanxiang` of the full [Pinshuo](https://github.com/Pinshuo-org/pinshuo) repository and trimmed down. "Decision NNNN" in this text refers to the record with the same number in `docs/decisions/` of the full repository; the mini repository does not have those files yet.

- External: provides the gRPC service `pinshuo.engine.v1.EngineService` per `protocol/engine/engine.proto`.
- Internal: calls librime's C API directly from Rust (the function table returned by `rime_get_api()`, in `src/rime.rs`), with no C code (decision 0017). The protocol layer (`src/engine.rs`) turns partial selections into "commit on the spot, clear, and replay the remaining pinyin", and replaces the syllable spaces in the pre-edit with apostrophes (`'`), consistent with the Gateway's multi-pinyin replay convention (decision 0010).

## What the automatic tests cover, and what they do not

**Covered** (on the host and in the Fedora 45 toolchain container):

- Build and fallback on a host without `librime-devel`: when `build.rs` cannot find `rime_api.h`, librime is not linked and the build uses a placeholder; after startup the health status reports `DependencyMissing`.
- Protocol-layer unit tests (`src/engine.rs`, `src/keymap.rs`) and gRPC contract tests (`tests/contract.rs`, using the deterministic stand-in `MockIme`): capability declaration, health status transitions, key mapping, full-table candidates, snapshot increment and invalidation, partial selection committed on the spot, Enter committing raw pinyin, Esc and backspace cancellation, independent multiple sessions, eviction of idle sessions (limit 32), business error codes, and `UNIMPLEMENTED` for speech and vocabulary.
- Real `librime` integration tests (`tests/real_rime.rs`, `tests/real_rime_cap.rs`, using the minimal scheme `tests/data/mini.schema.yaml` in the Fedora 45 container): deployment, typing, the full table and the `max_candidates` cap, partial selection split into a commit plus replay of the remaining pinyin, backspace, Enter, Esc, independent sessions, and reset.
- Container build and orchestration entry points: the `Containerfile` builds `pinshuo-mini-backend-wanxiang`; orchestration and the one-step script are in [`deploy/`](../../deploy/README.md).

**Not covered** (requires real Wanxiang data supplied by the user):

- First-deployment time in the container, candidate ordering, and latency for the real Wanxiang scheme's Lua plugin, the `wanxiang-lts-zh-hans.gram` grammar model, and personal `.custom.yaml` patches: requires running the manual smoke script `tests/smoke-real-wanxiang.sh` with real Wanxiang data.
- End-to-end multi-engine aggregation of input (`pinyin_engines`) with the Gateway and `backends/doubao` under a real container orchestration.

## Build and test

Run in the repository root `repos/pinshuo-mini`:

```bash
# Host (no librime-devel needed; runs unit tests and the MockIme gRPC contract tests)
cargo test -p pinshuo-backend-wanxiang --locked

# Fedora 45 toolchain container (includes the real librime integration tests)
backends/wanxiang/tests/run-in-container.sh test
backends/wanxiang/tests/run-in-container.sh build

# Build the runtime image
podman build -f backends/wanxiang/Containerfile -t pinshuo-mini-backend-wanxiang:local .   # downloads about 400 MB of Wanxiang data; --build-arg WANXIANG_DATA=none skips this
podman run --rm pinshuo-mini-backend-wanxiang:local --help
```

- The build and package source is `registry.fedoraproject.org/fedora:45` (it ships `librime`, `librime-lua` and `librime-octagram`); override it with `--build-arg BASE_IMAGE=...`. The runtime image starts from `scratch`: `dnf --installroot` installs only `librime` and its two plugins, `bash` and `coreutils-single` (the entry commands need `sh` and `rm`), without the full Fedora base layer. The binary is built with `--profile container` (stripped, LTO; see the root `Cargo.toml`). With the data bundled, the image is about 494 MB (previously about 680 MB), of which the data is about 454 MB; without bundled data it is only a few tens of MB.
- The image runs as the non-root user `pinshuo` (uid 1000) and contains only the binary and the `librime` runtime libraries, not the Wanxiang scheme data or dictionaries.

### After upgrading librime: measure the layout again

`src/rime.rs` has hand-written librime C structs and the `RimeApi` function table (decision 0017). After changing the librime version or the base image, measure them on the new `rime_api.h` with C's `offsetof` and `sizeof`, and compare with the numbers in the `rime::real::layout` test. Inside the toolchain container (`run-in-container.sh shell`), write a temporary C file (do not commit it) that `#include <rime_api.h>` and `<stddef.h>`, prints `sizeof` for `RimeTraits`, `RimeCommit`, `RimeContext` and `RimeCandidateListIterator`, prints `offsetof(type, field)` for the fields listed in the tests, and compile and run it with `gcc`. If the numbers differ, change the Rust declarations and tests, then run `run-in-container.sh test` again.

## Wanxiang data in the image

`Containerfile` downloads the Wanxiang data from upstream at build time, verifies its checksums, and puts it in the image at `/var/lib/pinshuo/wanxiang-data` (read-only use); the `--shared-data-dir` startup argument points there by default. No separate data preparation is needed: `podman run` can deploy the scheme right away.

| Content | Source | Pinned at |
| --- | --- | --- |
| Scheme, dictionaries, Lua scripts (base edition `rime-wanxiang-base.zip`) | release of [amzxyz/rime_wanxiang](https://github.com/amzxyz/rime_wanxiang) | `ARG WANXIANG_VERSION` (currently `v18.3.0`) and `WANXIANG_ZIP_SHA256` |
| Grammar model `wanxiang-lts-zh-hans.gram` (for octagram, about 384 MB) | `LTS` release of [amzxyz/rime-wanxiang-data](https://github.com/amzxyz/rime-wanxiang-data) | `WANXIANG_GRAM_SHA256` |

- **Upgrading Wanxiang**: change the three `ARG`s in `Containerfile`. Take the checksums from each file's digest on the release page (`gh api repos/amzxyz/rime_wanxiang/releases/tags/<version> --jq '.assets[] | {name, digest}'`). If a checksum does not match, the build fails and the data is not silently replaced. `LTS` is a rolling upstream tag; if its files change, the build also fails, and in that case first check what upstream changed, then update the checksum.
- **License**: both are CC-BY-4.0. Attribution and modification notes are in `/usr/share/licenses/pinshuo-mini-wanxiang-data/NOTICE` in the image. The only change is removing the images (`*.jpg`) from the scheme package's `custom/` directory. The backend code is still Apache-2.0; the two are independent. The image's `org.opencontainers.image.licenses` label is `Apache-2.0 AND CC-BY-4.0`.
- **Image size**: the data layer is placed before the binary, so when only code changes this layer is unchanged, and both rebuilds and pulls reuse it.
- **Not bundled**: `--build-arg WANXIANG_DATA=none` builds only the binary (faster and smaller), and a data directory must be mounted at run time. The local build of `deploy/compose.yaml` defaults to this.
- **Your own data**: mount a directory read-only at `/var/lib/pinshuo/wanxiang-data` to cover the bundled one. The directory must contain `<scheme>.schema.yaml`, `lua/`, the grammar model and your `*.custom.yaml` patches. **Use a dedicated copy; do not point it directly at the desktop `~/.local/share/fcitx5/rime` that is in use**, so the two do not read and write `*.userdb` or `build/` at the same time, which would cause lock conflicts or dictionary cross-contamination.
- **User dictionaries and deployment output**: written to the writable user directory `/var/lib/pinshuo/wanxiang` (one volume), not into the data directory, so the data directory can be read-only.

## Run and parameters

The container's default entry point is `pinshuo-backend-wanxiang`; its main command-line parameters are:

| Parameter | Default | Description |
| --- | --- | --- |
| `--listen` | `unix:/run/pinshuo/wanxiang.sock` | `unix:/absolute path` or `tcp:127.0.0.1:port` (loopback addresses only) |
| `--engine-id` | `wanxiang` | engine identifier written into the capability declaration |
| `--user-data-dir` | `/var/lib/pinshuo/wanxiang` | read-write user data directory: scheme files, deployment output `build/` and user dictionaries all live here |
| `--shared-data-dir` | same as `--user-data-dir` | optional read-only shared data directory |
| `--schema` | `wanxiang` | Rime scheme identifier to load |
| `--max-candidates` | `100` | maximum number of candidates returned per key press (`1..=1000`) |
| `--depth-pages` | `0` | Deep candidate paging: how many pages may be read ahead (`0..=20`, 5 per page). When greater than 0, key presses return only page 1, and deeper candidates are read by the Gateway through `PinyinCandidates` after a pause. Off by default: librime runs in-process, so fetching the full table takes almost no time, and letting the Gateway see the full table on the first merge makes page 1 of multi-path ranking more accurate |
| `--rime-log-level` | `2` | librime log level (`0` info, `1` warning, `2` error, `3` fatal); output goes only to stderr, no log file is written to disk |
| `--full-check` | false | force a full check and recompile of all schemes at deployment |

Exit codes: `0` normal exit; `1` startup or run failure; `2` invalid argument or value (not started).

## Connecting to the Gateway and orchestration

The Gateway and orchestration are in [`deploy/`](../../deploy/README.md): the one-step script `pinshuo-mini.sh` starts two containers, the Gateway config already registers `wanxiang` (`deploy/gateway.example.toml`), and the data is in the image; to change it, mount a directory as described above.
mini's Gateway connects to only one pinyin backend, so `pinyin_engines` is not needed.

## Other Rime schemes: rime-ice and rime-frost

The Wanxiang backend is really "librime plus one scheme's data". Changing the data directory, `--schema` and `--engine-id` lets the same image run rime-ice (`rime-ice`) and rime-frost (`rime-frost`). mini connects to only one pinyin backend at a time, so these are **interchangeable alternatives**, not concurrent multi-path engines.

```bash
# 1. Get the data (shallow-clone into ~/.local/share/pinshuo-mini/rime-ice and rime-frost; a writable dedicated copy, not in the image)
backends/wanxiang/scripts/prepare-rime-data.sh all        # or ice, frost

# 2. Start with compose (for the full steps to switch backends, see deploy/README.md):
podman compose -f deploy/compose.yaml --profile rime-ice up -d gateway rime-ice
```

| Instance | Engine ID | Scheme | Data directory variable | First deployment (measured on the full version) |
| --- | --- | --- | --- | --- |
| Wanxiang | `wanxiang` | `wanxiang` | `PINSHUO_WANXIANG_DIR` | about ten-plus seconds |
| rime-frost | `rime-frost` | `rime_frost` | `PINSHUO_RIME_FROST_DIR` | about 29 seconds |
| rime-ice | `rime-ice` | `rime_ice` | `PINSHUO_RIME_ICE_DIR` | about 15 seconds |

The three schemes have different licenses (Wanxiang CC-BY-4.0; rime-ice and rime-frost GPL-3.0). The rime-ice and rime-frost data stays on your machine and is not in the image; see [`docs/compliance/open-source-pinyin-samples.md`](../../docs/compliance/open-source-pinyin-samples.md).

## Manual smoke script

This runs the full gRPC typing smoke test in a separate temporary container with real Wanxiang data (ignored by default; not part of the automatic gate):

```bash
backends/wanxiang/tests/smoke-real-wanxiang.sh /path/to/wanxiang-data-copy
```

The script builds the runtime and toolchain images, mounts `<Wanxiang data directory>` into a temporary container, waits for the scheme to deploy and become ready, then runs `cargo test -p pinshuo-backend-wanxiang --locked --test smoke_live -- --ignored --nocapture`, verifying Chinese typing, whole-sentence commit, partial selection committed on the spot, the pre-edit format, Enter committing raw pinyin, and per-key-press latency (< 500 ms).

## Privacy

- The backend code never writes pinyin, pre-edit text, candidates or committed text to logs; it prints only startup status, counts and file paths.
- The minimum librime log level defaults to `2` (errors only), and the log directory is given as an empty string, so no log file is written into the user directory.
