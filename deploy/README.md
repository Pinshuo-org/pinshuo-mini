# Deployment (`deploy/`)

Pinshuo mini's container orchestration: the Wanxiang pinyin backend and the Gateway, two containers that communicate over Unix sockets in the same directory.
The frontend (input method framework) and the command-line client connect to the Gateway's socket from the host.

| File | Purpose |
| --- | --- |
| [`pinshuo-mini.sh`](pinshuo-mini.sh) | **One-command script (use this day to day)**: pulls images, starts containers, installs the frontend, diagnoses, updates, enables autostart. Works with podman or docker; does not need `podman.socket` or compose; the Wanxiang data is in the image |
| [`compose.yaml`](compose.yaml) | Orchestration for development and smoke tests: two services, `wanxiang` (backend) and `gateway`; one named volume `wanxiang-user` |
| [`gateway.example.toml`](gateway.example.toml) | Example Gateway config, every config item listed with comments. compose mounts it by default |
| `gateway.<backend>.example.toml` | Gateway configs for switching backends, listing only the required items: `rime-ice`, `rime-frost`, `qingjian`, `libime`; see [Switching backends](#switching-backends) |
| [`smoke-image.sh`](smoke-image.sh) | Starts an alternative backend (Qingjian, libime) and the Gateway from built images, types `ni` and checks the candidates. Used by the `backends-extra` CI job and the `images` release job |
| [`smoke.sh`](smoke.sh) | Smoke test: starts both containers, walks one full path with `pinshuo-cli`, then verifies backend stop and recovery |

The Gateway image is built from [`gateway/Containerfile`](../gateway/Containerfile), and the Wanxiang backend image from [`backends/wanxiang/Containerfile`](../backends/wanxiang/Containerfile). Both use the repository root as the build context.

## One-command script (`pinshuo-mini.sh`)

```bash
curl -fsSL https://github.com/Pinshuo-org/pinshuo-mini/releases/latest/download/pinshuo-mini.sh | bash -s -- install
```

The script in a release already has `DEFAULT_VERSION` set to the release version number and pulls images of that same version; the script in the repository pulls `latest` by default. Use `--version X.Y.Z` or `PINSHUO_VERSION` to pick a version.

| Command | What it does |
| --- | --- |
| `install` | Checks the container runtime (podman or docker) → pulls images and starts them (waits until pinyin is available) → installs the frontend → installs the script to `~/.local/bin/pinshuo-mini` → records the config. `--frontend fcitx5\|ibus\|none`, `--autostart`, `--dry-run` |
| `frontend` | Installs only the input method frontend (`--frontend fcitx5\|ibus`). Use it when a backend already exists, or to reinstall the frontend. No sudo when run as root |
| `up` / `down` / `restart` | Start, stop and remove containers (the user dictionary is in a volume and is kept), restart. `up` does nothing if they are already running |
| `status` | Container status plus `pinshuo-cli status`; exit code 0 when pinyin is available |
| `doctor` | Checks the container runtime, socket, containers, Gateway and frontend package one by one, and gives a fix for each failing item |
| `logs [gateway\|wanxiang] [options]` | The container runtime's `logs`; options are passed through unchanged, for example `logs wanxiang -f` (global options such as `--runtime` go before `logs`) |
| `update` | Pulls new images and recreates the containers. The frontend is updated with the package manager (the script prints the command) |
| `build` | Builds images from source in the repository, tag `:local`; start them with `--local`. `PINSHUO_WANXIANG_DATA=none` does not bundle the Wanxiang data |
| `autostart on\|off\|status` | Starts at login: writes a systemd user service `pinshuo-mini.service` that runs `pinshuo-mini up` on start. The socket directory is under `/run` and disappears on reboot, which is why this is needed |
| `uninstall [--purge]` | Stops containers, removes autostart, deletes the script and config; `--purge` also deletes the user dictionary volume and the images. The frontend package must be removed by hand (the script prints the command) |

What the script does and does not do:

- **Container runtime**: uses podman if it is installed, otherwise docker. If both are installed and you want docker, add `--runtime docker` (or `PINSHUO_RUNTIME=docker`; `--save`, `install` and `update` record the choice in the config). Each runtime has its own containers and volumes, so they **do not share the user dictionary**; they also use the same socket directory, so **only one can run at a time**. Before switching runtimes, run `down` with the old one first.
  - podman (rootless): `--userns keep-id:uid=1000,gid=1000` maps your user to uid 1000 in the container, so the owner of the socket and the volume matches; log driver `k8s-file`.
  - docker has no `keep-id`. When the daemon runs as root (the common docker group setup), the container runs as your `uid:gid`, so the frontend on the host can connect to the socket the container creates. A newly created user dictionary volume is owned by uid 1000 by default; if your uid is not 1000, the script changes the owner to you with `chown` using the backend image. In rootless docker, the container's root is you, so `--user 0:0` is used. Log driver `json-file`, 10 MB per file.
  - The script does not require root, but docker requires the current user to use it directly (in the `docker` group, or with rootless docker). Note: membership in the docker group is equivalent to root privileges; this is a property of docker itself.
  - The entrypoint is always `--entrypoint /bin/sh` with `-c` (docker's `--entrypoint` takes a single string, not a JSON array); behavior is the same under podman.
- **Containers**: `podman run` or `docker run`, with options matching [`compose.yaml`](compose.yaml) (user mapping handled per runtime as above, memory limits, `SIGINT` stop, removing the old socket before start, volume `pinshuo-mini_wanxiang-user`). The Wanxiang backend's memory limit is 2 GB (change with `PINSHUO_WANXIANG_MEMORY`). The first start deploys the Wanxiang scheme (compiles the dictionaries), with a peak of about 0.8 to 1 GB with the real Wanxiang data; after deployment, steady state is only about 150 MB (`podman stats`; backend anonymous memory about 50 MB). With a limit below the deployment peak (for example 512 MB), the first start is OOM-killed (`OOMKilled`, measured); already deployed data types normally under a 256 MB limit (measured 2026-12-12 with the same librime version). The Gateway is 256 MB. Container names and volume names are the same as in compose, so **the script and compose use one set of names**.
- **Images**: `ghcr.io/pinshuo-org/pinshuo-mini-backend-wanxiang` and `…/pinshuo-mini-gateway`, tagged with the version number (releases also tag `latest`). `PINSHUO_REGISTRY`, `PINSHUO_GATEWAY_IMAGE` and `PINSHUO_WANXIANG_IMAGE` can be changed.
- **Wanxiang data**: in the backend image at `/var/lib/pinshuo/wanxiang-data` (version, source and license in [`backends/wanxiang/README.md`](../backends/wanxiang/README.md#万象数据在镜像里)). `--wanxiang-dir` mounts your own directory read-only at the same path, overriding it; `--schema` changes the scheme ID. Personal `*.custom.yaml` patches go into your own data directory.
- **Gateway config**: the image contains [`gateway.example.toml`](gateway.example.toml); use `--gateway-config` to point to your own file.
- **Config**: when `install`, `update` or `--save` runs, `--runtime`, `--version`, `--wanxiang-dir`, `--schema`, `--gateway-config` and `--local` are recorded in `~/.config/pinshuo-mini/config` (only these keys are read). `up`, `restart` and autostart reuse them.
- **sudo is used only to install frontend packages** (or run directly as root, for example in a container): on Fedora it runs `dnf copr enable` and `dnf install`; on Debian and Ubuntu it adds the APT source and runs `apt-get install`. Unrecognized distributions and Arch install only the backend and explain why.
- **Tested scope (2026-12-12, Fedora)**: podman 6.2.1 (rootless) and docker 29.10.2 (daemon running as root, user uid 1000) both ran `up`, `status`, `logs`, `doctor`, `restart` and `down` with images built on this machine, and pinyin candidates were correct. Under docker, the `chown` step for the user dictionary volume (when the uid is not 1000) was verified only for the volume being writable; it was not run end to end with another uid. **Not verified**: rootless docker, `docker build` (the `build` command under docker), docker on Debian and Ubuntu, and the podman-docker shell (the script detects it and asks you to use `--runtime podman`).
- **Does not touch the input method process**: does not restart fcitx5 or IBus (killing fcitx5 directly on KDE Wayland makes the desktop lose input); after installation it prints the steps you need to do yourself.
- **Frontend install tested**: in clean Debian 13 and Fedora 45 containers (as root, `frontend --frontend fcitx5`), the APT source or COPR was added and `pinshuo-mini-fcitx5` 0.2.0 installed; on Debian `pinshuo-mini-ibus` was also installed; repeated runs did not fail. The containers have no desktop, so typing was not verified there. **Real desktop verification**: on Fedora 45 (KDE Wayland, fcitx5), using the two public v0.3.0 images (the script with `install --frontend none`; pulling the images needs no login) plus `pinshuo-mini-fcitx5` installed with DNF, typing produced candidates.
- **Not supported**: Windows (use the installer and the [TCP version](#tcp-version-for-the-windows-frontend)), frontend packages for non-x86_64, and the root user.

The first start of the image deploys the Wanxiang scheme (compiles the dictionaries), which takes a minute or two; `install` and `up` wait until pinyin is available. Later starts are fast (the deployment output is in the volume).

## macOS (`macos/pinshuo-mini.sh`)

Run [`macos/pinshuo-mini.sh`](macos/pinshuo-mini.sh) from a clone of the repository (`--help` lists the commands). It differs from the Linux script:

- By default the images are built on the Mac (`:local`); `--version X.Y.Z` pulls the published ones instead (x86_64 and arm64 from 0.6.0 on). With `--wanxiang-dir DIR` the Wanxiang data is not baked in; `DIR` is mounted instead.
- The Gateway listens on loopback TCP, `127.0.0.1:7001` (`--port`), with the same config as [`gateway.tcp.example.toml`](gateway.tcp.example.toml): a Unix socket cannot be shared with the virtual machine that runs the containers. The same security note as [TCP version](#tcp-version-for-the-windows-frontend) applies.
- The containers restart with the container runtime; the runtime has to be set to start at login.
- With Colima and no `docker buildx` on the Mac, the build runs through `colima ssh`, so the repository must be under a directory Colima mounts (your home directory by default).

## compose orchestration (development and smoke tests)

This section covers `compose.yaml`. It is written for podman by default and needs `podman.socket`; for docker see [Running compose with docker](#running-compose-with-docker). It also mounts a Wanxiang data directory you prepare yourself; images built locally do not bundle the Wanxiang data by default (only with `PINSHUO_WANXIANG_BUNDLE=bundled`).

## Prerequisites

- Rootless podman, with the user at uid 1000 (`keep-id:uid=1000,gid=1000` in `compose.yaml` depends on this). For docker, see the next section.
- `podman compose` needs the user-level podman socket. This repository does not enable it for you:

  ```bash
  systemctl --user enable --now podman.socket
  ```

  If you do not want to enable it, use another orchestration method; the compose file itself does not depend on it (`podman compose config` does not need the socket).
- Wanxiang data (see below). Without it, the smoke test uses the backend's own test scheme, but that cannot be used for daily typing.

### Running compose with docker

Podman-specific settings in `compose.yaml` can be changed with environment variables, so you can use `docker compose` without `podman.socket`. `compose.tcp.yaml` uses the same variables, but it has not been run under docker:

| Variable | podman default | With docker |
| --- | --- | --- |
| `PINSHUO_USERNS_MODE` | `keep-id:uid=1000,gid=1000` | Set to empty (`PINSHUO_USERNS_MODE=`); docker has no keep-id |
| `PINSHUO_USER` | empty (not set) | Set to `$(id -u):$(id -g)` when the daemon runs as root; set to `0:0` for rootless docker |
| `PINSHUO_LOG_DRIVER` | `k8s-file` | `json-file` |
| `PINSHUO_LOG_MAX_SIZE` | `10mb` | `10m` |

```bash
PINSHUO_USERNS_MODE= PINSHUO_USER="$(id -u):$(id -g)" PINSHUO_LOG_DRIVER=json-file PINSHUO_LOG_MAX_SIZE=10m \
  docker compose -f deploy/compose.yaml up -d
```

Note: the named volume `wanxiang-user` is created by docker with the owner from the image (uid 1000). If your uid is not 1000, change the owner first, otherwise the backend cannot write to it: `docker run --rm --user 0:0 --entrypoint chown -v pinshuo-mini_wanxiang-user:/v pinshuo-mini-backend-wanxiang:local "$(id -u):$(id -g)" /v`. The socket directory `PINSHUO_RUN_DIR` must exist first and belong to you (otherwise docker creates it as root). Verified: docker 29.10.2 with Compose v5.8.1 (daemon running as root, uid 1000); after `up`, typing pinyin `ni` produced candidates. `smoke.sh` and `smoke-image.sh` still use only podman.

## Differences from the full Pinshuo

The full Pinshuo (`repos/pinshuo`) may be running on the same machine. Here is how mini is kept separate:

| Item | Full Pinshuo | mini |
| --- | --- | --- |
| Shared socket directory | `$XDG_RUNTIME_DIR/pinshuo` | `$XDG_RUNTIME_DIR/pinshuo-mini` |
| Wanxiang data directory | `~/.local/share/pinshuo/wanxiang` | `~/.local/share/pinshuo-mini/wanxiang` |
| Container names | `pinshuo-gateway`, `pinshuo-wanxiang` | `pinshuo-mini-gateway`, `pinshuo-mini-wanxiang` |
| Image names | `pinshuo-gateway:local`, `pinshuo-backend-wanxiang:local` | `pinshuo-mini-gateway:local`, `pinshuo-mini-backend-wanxiang:local` |
| Build cache, test volumes and toolchain image | `pinshuo-wanxiang-cargo`, `pinshuo-wanxiang-target`, `pinshuo-wanxiang-toolchain:local` | `pinshuo-mini-wanxiang-*`; the `Containerfile` cache mounts use `id=pinshuo-mini-*` (without an id, the cache is keyed by the mount path and the full version would share its cache, getting protocol crates it compiled) |

mini never writes to the full Pinshuo's sockets or image tags. Do not set `PINSHUO_RUN_DIR` to a full Pinshuo directory; that is a mistake.

## Preparing Wanxiang data (compose only)

The one-command script does not need this step: the published image contains the Wanxiang data. Only compose requires you to prepare it yourself.

The Wanxiang scheme data (scheme files, dictionaries, `lua/`, grammar models) is shared read-only data, mounted at the backend's `/var/lib/pinshuo/wanxiang-data`.
librime's deployment output `build/` and the user dictionary are written to the named volume `wanxiang-user` (mounted at `/var/lib/pinshuo/wanxiang`), not to the data directory.

- The data directory defaults to `~/.local/share/pinshuo-mini/wanxiang`; override it with `PINSHUO_WANXIANG_DIR`. It must contain `wanxiang.schema.yaml`.
- Make a dedicated copy from an existing Wanxiang directory; do not point at a Rime directory that is in use:

  ```bash
  mkdir -p ~/.local/share/pinshuo-mini/wanxiang
  cp -a ~/.local/share/fcitx5/rime/. ~/.local/share/pinshuo-mini/wanxiang/
  ```
- Personal `*.custom.yaml` patches belong in the user directory (the volume), not in the read-only data directory. This has not yet been verified with the real Wanxiang data; it is tracked under M7.

## Start and stop

```bash
cd repos/pinshuo-mini
podman compose -f deploy/compose.yaml up -d             # start (builds only if the image is missing on this machine)
podman compose -f deploy/compose.yaml up -d --build     # force an image rebuild, then start (use after changing code)
podman compose -f deploy/compose.yaml ps                # status
podman logs -f pinshuo-mini-gateway                     # logs (k8s-file driver, 10 MB per file)
podman compose -f deploy/compose.yaml down              # stop and remove containers, keep volumes (user dictionary)
```

- Both services have `stop_signal` set to `SIGINT`, so `down` lets them exit gracefully.
- Both services delete the socket file left by the last run (`wanxiang.sock`, `gateway.sock`) before starting the process. Reasons:
  - After a normal stop (exit code 0) the backend does not delete its own `wanxiang.sock` (observed twice); on the next start it reports "listen path already exists, will not overwrite" and exits. This is a backend defect, to be fixed under M2; the deletion here is a deployment-side workaround.
  - The Gateway deletes `gateway.sock` on a normal stop (observed); after a crash or a forced kill it does not, so it is also deleted before start.
  - This assumes one backend has exclusive use of a `PINSHUO_RUN_DIR`; do not let two deployments share a directory.
- `down -v` deletes the `wanxiang-user` volume, that is, the user dictionary and the deployment output. Use it only when you want to start from scratch.
- Environment variables (all have defaults; see the comments at the top of `compose.yaml`):

| Variable | Default | Description |
| --- | --- | --- |
| `PINSHUO_RUN_DIR` | `/run/user/1000/pinshuo-mini` | Shared socket directory, mounted at `/run/pinshuo` in both containers |
| `PINSHUO_WANXIANG_DIR` | `~/.local/share/pinshuo-mini/wanxiang` | Wanxiang data directory (read-only) |
| `PINSHUO_WANXIANG_SCHEMA` | `wanxiang` | Scheme ID; the smoke test's test scheme uses `mini` |
| `PINSHUO_GATEWAY_CONFIG` | `./gateway.example.toml` (that is, `deploy/gateway.example.toml`) | Gateway config (read-only) |

To change the Gateway config, copy `gateway.example.toml` and point `PINSHUO_GATEWAY_CONFIG` at the copy.

## Switching backends

Pinshuo mini connects only one pinyin backend at a time. Besides the default Wanxiang, `compose.yaml` has four alternatives enabled by profile. Switching backends means switching the Gateway config and the backend container:

| Backend | Service / profile | Gateway config | Data | Status |
| --- | --- | --- | --- | --- |
| Wanxiang (default) | `wanxiang` | `gateway.example.toml` | In the image; compose uses `PINSHUO_WANXIANG_DIR` | Done |
| Rime-ice | `rime-ice` | `gateway.rime-ice.example.toml` | `backends/wanxiang/scripts/prepare-rime-data.sh ice`, directory `PINSHUO_RIME_ICE_DIR` (writable) | Same Wanxiang backend image with different data |
| Rime-frost | `rime-frost` | `gateway.rime-frost.example.toml` | `prepare-rime-data.sh frost`, directory `PINSHUO_RIME_FROST_DIR` (writable) | Same as above |
| Qingjian | `qingjian` | `gateway.qingjian.example.toml` | The image has only sample dictionaries; the real dictionary is mounted read-only at `/data` | Prototype, GPL-3.0-or-later |
| libime | `libime` | `gateway.libime.example.toml` | The image installs Fedora's `libime-data` | Prototype |

```bash
cd repos/pinshuo-mini
podman compose -f deploy/compose.yaml down                      # stop the current one first (the user dictionary is in the volume and is kept)
backends/wanxiang/scripts/prepare-rime-data.sh ice              # only needed for Rime-ice and Rime-frost
PINSHUO_GATEWAY_CONFIG=$PWD/deploy/gateway.rime-ice.example.toml \
  podman compose -f deploy/compose.yaml --profile rime-ice up -d --build gateway rime-ice
# To switch back to Wanxiang: after down, run `podman compose -f deploy/compose.yaml up -d`
```

- Running only `up -d gateway <backend>`: `gateway` does not depend on `wanxiang`, so Wanxiang is not started. `down` must be given the same `--profile`, otherwise the containers in that profile are not stopped.
- Each backend's socket is `<id>.sock`, matching the `id` and `address` in the Gateway config; when writing your own config, the three must agree.
- Switching backends does not carry the user dictionary over: each backend keeps its own (Wanxiang in the volume, Rime-ice and Rime-frost in their own data directories).
- **The one-command script `pinshuo-mini.sh` supports only the Wanxiang backend and has no option for switching backends** (see M8 in [`docs/development.md`](../docs/development.md) for the decision). Qingjian and libime have no published images; the script's container options must match `compose.yaml`, and it is constrained by the `deploy-script` job of the release workflow, so it is not worth expanding it for prototypes. **Rime-ice and Rime-frost are the exception, and the script already handles them**: they are the Wanxiang backend with a different set of data, so
  `pinshuo-mini restart --wanxiang-dir ~/.local/share/pinshuo-mini/rime-ice --schema rime_ice --save` (Rime-frost likewise, with `rime-frost` and `rime_frost`). On this path the data directory is mounted **read-only** and the user dictionary is in the volume, unlike the compose `rime-ice` service (whose data directory is writable). Use a fresh copy that librime has never written to (the one `prepare-rime-data.sh` produces). `status` still shows the engine ID as `wanxiang`. This path was verified with compose's `wanxiang` service plus the same `PINSHUO_WANXIANG_DIR` and `PINSHUO_WANXIANG_SCHEMA`; the script itself was not run directly.
- Qingjian and libime are prototypes. Their published images are `ghcr.io/pinshuo-org/pinshuo-mini-backend-qingjian` and `…-libime` (tagged with the version number or `latest`); set `PINSHUO_QINGJIAN_IMAGE` and `PINSHUO_LIBIME_IMAGE` to them if you do not want to build locally. The one-command script still does not start them. Adapter tests and the final image smoke test (`deploy/smoke-image.sh`) run in the `backends-extra` CI job. Rime-ice and Rime-frost are Wanxiang backend with different data and do not get their own CI job (the data is on this machine). After switching backends, smoke-test with `pinshuo-cli` (see below).
- Licenses: the Rime-ice and Rime-frost (GPL-3.0) data stays on your machine and is not in an image; the Qingjian image is distributed under GPL-3.0-or-later. See [`docs/compliance/open-source-pinyin-samples.md`](../docs/compliance/open-source-pinyin-samples.md).

## TCP version (for the Windows frontend)

The TSF frontend on Windows can only connect to `tcp:127.0.0.1:port`, while in `compose.yaml` the Gateway only serves on a Unix socket. The TCP version is a separate orchestration file. It differs from `compose.yaml` in three places:

| | `compose.yaml` | `compose.tcp.yaml` |
| --- | --- | --- |
| `/run/pinshuo` shared by the two containers | Host directory `PINSHUO_RUN_DIR` | Named volume `run` (a host directory cannot be mounted into the podman virtual machine on Windows) |
| Gateway config | `gateway.example.toml`, `listen = "unix:/run/pinshuo/gateway.sock"` | `gateway.tcp.example.toml`, `listen = "tcp:0.0.0.0:7001"` plus `allow_non_loopback = true` |
| Gateway port | Not mapped | `127.0.0.1:7001` (`PINSHUO_GATEWAY_PORT` changes the port) |

```bash
podman compose -f deploy/compose.tcp.yaml up -d --build
# The frontend connects to tcp:127.0.0.1:7001 (the default address of the TSF proxy); command-line client:
pinshuo-cli --address tcp:127.0.0.1:7001 status
```

The two files use the same project name, so **only one of them can run**.

**Why the Gateway listens on `0.0.0.0` in the container:** when the container listens on `127.0.0.1`, the host cannot connect through the port mapping (tested with podman 6.2.1, rootless, pasta); it must listen on all of the container's interfaces so the host can map to it. The Gateway accepts only loopback addresses by default, so there is an extra config item `allow_non_loopback`; without it, `0.0.0.0` is still refused.

**Security: the frontend protocol has no authentication.** Anyone who can connect to the port can read the pinyin being typed and the text committed. So `compose.tcp.yaml` maps the port only to the host's `127.0.0.1`. **Do not change it to another address, and do not drop the address prefix** (writing only `7001:7001` listens on all interfaces). `PINSHUO_SMOKE_TRANSPORT=tcp deploy/smoke.sh` checks that the `podman port` result is exactly `127.0.0.1:<port>`.

Verified: on Linux with rootless podman, the host ran the five smoke-test steps over `tcp:127.0.0.1:7001` (CI's `compose-smoke` job runs this every time). **Not verified:** whether podman on Windows (`podman machine`) forwards the port from its virtual machine to Windows' `127.0.0.1`, and whether the TSF proxy connects to it. CI's Windows runners cannot test either (there are no Linux containers there).

## Where the sockets are

- Gateway frontend service: `$PINSHUO_RUN_DIR/gateway.sock`, by default `$XDG_RUNTIME_DIR/pinshuo-mini/gateway.sock`. The frontend and the command-line client both connect to it.
- Backend engine service: `$PINSHUO_RUN_DIR/wanxiang.sock`. Only the Gateway should connect to it.
- Both sockets are Unix sockets; no port mapping.

## Smoke test with pinshuo-cli

The command-line client is only for testing and smoke tests; it is not a product frontend. Build it first:

```bash
cd repos/pinshuo-mini
cargo build --locked -p pinshuo-cli
export PINSHUO_GATEWAY_ADDR="unix:$XDG_RUNTIME_DIR/pinshuo-mini/gateway.sock"
target/debug/pinshuo-cli status          # capability and backend status; exit code 0 when pinyin is available
target/debug/pinshuo-cli type ni         # key-by-key input; prints the pre-edit and candidate page at each step
target/debug/pinshuo-cli pick ni --index 0   # pick the first candidate and commit it
target/debug/pinshuo-cli session ni --index 0   # type → page → pick → reset
target/debug/pinshuo-cli session --interactive  # reads type/next/prev/pick/reset/quit line by line from stdin
```

The output is `key=value` lines with fixed fields. Exit codes: 0 success; 1 connection or request failure; 2 invalid arguments (no request sent); 3 pinyin capability unavailable.
`--address` is a global option written before the subcommand; when omitted, `PINSHUO_GATEWAY_ADDR` is read.

The complete automatic smoke test:

```bash
deploy/smoke.sh                          # test scheme (backends/wanxiang/tests/data, real librime)
deploy/smoke.sh ~/.local/share/pinshuo-mini/wanxiang   # real Wanxiang data
```

It starts two containers and checks in turn: status available → typing `ni` gives candidates → pick and commit → after the backend is stopped, status and typing both exit with code 3 → after the backend restarts, it becomes available again.
With the test scheme, the first candidate for `ni` should be `你`, and the committed text is also `你`. If any step fails, it exits with code 1 and prints the recent logs of both containers.
When the smoke test finishes it shuts down both containers; the volume of the test scheme is deleted, the volume of real data is kept.
By default the smoke test does not rebuild images (if `pinshuo-mini-*` images are already on the machine, they are used); after changing code, force a rebuild with `PINSHUO_SMOKE_BUILD=1 deploy/smoke.sh`.

If `pinshuo-mini-*` containers are already running when the smoke test starts, the script refuses to start, so it does not disturb the set you are using.

## Troubleshooting

- `podman compose` reports a connection error: `podman.socket` is not enabled; see Prerequisites.
- The Gateway keeps reporting that pinyin is unavailable: the backend did not start, or the data is not mounted correctly. Check `podman logs pinshuo-mini-wanxiang`; without `wanxiang.schema.yaml` the backend reports that the scheme cannot be found.
- Startup reports that the socket already exists: compose deletes the old socket before starting, so this normally does not happen. If it does, the container was not started through compose (for example a manual `podman run` without deleting the old file); run `down` first, then delete `$PINSHUO_RUN_DIR/*.sock`.
- The frontend and backend are both installed and running, but switching to Pinshuo mini gives no candidates: run `pinshuo-mini doctor` first. It checks the container runtime (podman or docker), the containers, `gateway.sock`, pinyin capability and the frontend package, and suggests fixes. The frontend connects to the Gateway lazily, on the first keystroke, so it does not matter if the backend starts after the frontend.
- Not working after a reboot or re-login: the socket directory is under `/run`, disappears on reboot, and the containers do not come back on their own. Run `pinshuo-mini up` again, or `pinshuo-mini autostart on` to fix it permanently.
- "Pinshuo mini" cannot be found in fcitx5: after installing the package, fcitx5 has to reload (logging out and back in is safest; on KDE Wayland do not kill fcitx5), then add it to the input method list in the fcitx5 configuration.
- The backend container restarts repeatedly and its status is `OOMKilled`: the memory limit is below the deployment peak (about 1 GB). The default is 2 GB; check whether `PINSHUO_WANXIANG_MEMORY` was set lower. After deployment (the deployment output is in the user dictionary volume) steady state is far below this number, so this usually only happens on the first start, or after the volume has been deleted with `down -v`.
- Pulling images fails with 403 or unauthorized: the images should be public. If you forked the project or changed `PINSHUO_REGISTRY`, make sure the packages there are also set to Public (GHCR packages are private by default; see [`docs/development.md`](../docs/development.md)).
