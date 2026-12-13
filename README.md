# Pinshuo mini

English · [简体中文](README.zh-CN.md)

A pinyin input method for Linux and Windows, using the Wanxiang Pinyin (`rime_wanxiang`) dictionary and schema. It is a trimmed-down version of [Pinshuo](https://github.com/Pinshuo-org/pinshuo): pinyin only, one short end-to-end path.

## Why it exists

Pinshuo aims to be an input method whose engine can be swapped. The frontend you type with (IBus, fcitx5, Windows TSF) is separate from the engine that produces candidates, and a session layer called the Gateway connects them. You can change the engine without changing the frontend, and the other way round.

The full Pinshuo also puts pinyin and voice in one session. That is a large project, so Pinshuo mini comes first:

- Pinyin only. No voice, and no mixing of several engines.
- One engine: `librime` running Wanxiang Pinyin.
- Frontends for IBus and fcitx5 on Linux, and TSF on Windows.
- Candidates appear in each framework's own candidate window.

The goal is to get the whole "frontend ↔ Gateway ↔ engine" path working first, so people can use it, try it and give feedback before it grows into the full version.

## Structure

![Pinshuo mini, cut open: the app, the input method framework, the Pinshuo mini frontend, the Gateway and the Wanxiang backend, from top to bottom](docs/images/mini-overview.en.avif)

```text
the app you type in
   └─ input method framework (IBus / fcitx5 / Windows TSF)
        └─ Pinshuo mini frontend
             └─ Gateway (session, paging, selection, health checks, timeout fallback)
                  └─ Wanxiang Pinyin backend (librime + Wanxiang schema)
```

The frontend is the input method installed on your system. The Gateway and the Wanxiang backend run as containers in the background, and you rarely need to touch them. The Gateway has health checks, timeout fallback and reconnection, so the frontend does not hang when the backend has a problem.

## Install

### Linux: one command

You need a container runtime: rootless podman (Fedora: `sudo dnf install podman`; Debian/Ubuntu: `sudo apt install podman`) or docker (the daemon running, and your user allowed to use it without `sudo`, or rootless docker). `podman.socket`, `podman compose` and `docker compose` are not needed. If both are installed the script uses podman; add `--runtime docker` to use docker. podman and docker keep separate containers and volumes, so run `down` with the old one before switching.

```bash
curl -fsSL https://github.com/Pinshuo-org/pinshuo-mini/releases/latest/download/pinshuo-mini.sh | bash -s -- install
```

To read the script first, download `pinshuo-mini.sh` and `SHA256SUMS` from [Releases](https://github.com/Pinshuo-org/pinshuo-mini/releases), check them with `sha256sum -c --ignore-missing SHA256SUMS`, then run `bash pinshuo-mini.sh install`. With `--dry-run` it only prints the commands and changes nothing.

The script does these things in order:

1. Checks the container runtime (podman or docker).
2. Pulls the Gateway and Wanxiang backend images and starts them. The Wanxiang data is already in the image. The first start deploys the schema and can take a minute or two.
3. Installs the input method frontend for your system (COPR on Fedora, an APT repository on Debian/Ubuntu). This uses `sudo`, and every command is printed before it runs.
4. Installs itself to `~/.local/bin/pinshuo-mini`.

![The four steps of the one-command install, and what you still do yourself](docs/images/mini-install-flow.en.avif)

Notes:

- If fcitx5 is present it installs `pinshuo-mini-fcitx5`; otherwise, if IBus is present, `pinshuo-mini-ibus`. Use `--frontend fcitx5|ibus|none` to choose. The Arch packages are not published yet, so only the backend is installed there.
- The script does not restart your input method. After installing, reload fcitx5 or IBus and add "Pinshuo mini". See [After installing](#after-installing-your-first-keystrokes).
- Common commands: `pinshuo-mini status`, `doctor` (checks each item and suggests fixes), `logs wanxiang -f`, `down`, `update`, `autostart on` (start at login) and `uninstall`. `install --autostart` turns on autostart in one step.
- To use your own Wanxiang data, for example with personal `*.custom.yaml` patches, run `pinshuo-mini restart --wanxiang-dir <dir> --save`. It overrides the data in the image.
- To build the images from source, run `deploy/pinshuo-mini.sh build` in the repository, then `deploy/pinshuo-mini.sh install --local`.

For options and troubleshooting, see [`deploy/README.md`](deploy/README.md) (in Chinese).

### Windows

Download `pinshuo-mini-<version>-windows-x86_64-setup.exe` from [Releases](https://github.com/Pinshuo-org/pinshuo-mini/releases) and run it. The installer is not code-signed, so Windows may show a warning. zh-CN must be in your language list, or the input method will not load. The Gateway and the Wanxiang backend must be started separately in their TCP variant. See [`deploy/README.md`](deploy/README.md#tcp-版windows-前端用) and [`frontends/tsf/README.md`](frontends/tsf/README.md) (both in Chinese).

### Manual install

Typing needs two parts: the frontend (installed from a package) and the Gateway plus the Wanxiang backend (run as containers). The frontend alone cannot type.

**Step 1: start the Gateway and the Wanxiang backend.** You need rootless podman or docker. You can pull the images yourself, or use compose. With podman, compose needs `podman.socket`; in both cases you provide your own Wanxiang data; see [`deploy/README.md`](deploy/README.md).

```bash
podman compose -f deploy/compose.yaml up -d
```

The compose files default to podman. With docker, set the variables described in [`deploy/README.md`](deploy/README.md) (`PINSHUO_USERNS_MODE`, `PINSHUO_USER`, `PINSHUO_LOG_DRIVER`, `PINSHUO_LOG_MAX_SIZE`) and use `docker compose`.

By default the frontend connects to `$XDG_RUNTIME_DIR/pinshuo-mini/gateway.sock` on Linux, or `tcp:127.0.0.1:7001` on Windows (see [`frontends/tsf/README.md`](frontends/tsf/README.md)).

**Step 2: install the frontend.** Pick the package for your system and input method framework:

| System | fcitx5 | IBus |
| --- | --- | --- |
| Fedora 44, 45, rawhide (x86_64) | `sudo dnf copr enable newbe36524/pinshuo-mini`<br>`sudo dnf install pinshuo-mini-fcitx5` | `sudo dnf copr enable newbe36524/pinshuo-mini`<br>`sudo dnf install pinshuo-mini-ibus` |
| Ubuntu 26.04+ (amd64) | `sudo add-apt-repository ppa:newbe36524/pinshuo-mini`<br>`sudo apt install pinshuo-mini-fcitx5` | `sudo add-apt-repository ppa:newbe36524/pinshuo-mini`<br>`sudo apt install pinshuo-mini-ibus` |
| Debian 13+ (amd64) | `sudo apt install pinshuo-mini-fcitx5` (add the APT repository first, below) | `sudo apt install pinshuo-mini-ibus` (add the APT repository first, below) |
| Arch, Manjaro | `yay -S pinshuo-mini-fcitx5` (not published yet) | `yay -S pinshuo-mini-ibus` (not published yet) |

On Ubuntu 26.04 and later, the Launchpad PPA above is all you need. On Debian (and Ubuntu 25.04, which has not been tested), add the signed APT repository once:

```bash
curl -fsSL https://pinshuo-org.github.io/pinshuo-mini/pinshuo-archive-keyring.gpg | sudo tee /usr/share/keyrings/pinshuo-archive-keyring.gpg >/dev/null
echo "deb [signed-by=/usr/share/keyrings/pinshuo-archive-keyring.gpg] https://pinshuo-org.github.io/pinshuo-mini stable main" | sudo tee /etc/apt/sources.list.d/pinshuo.list
sudo apt update
```

For more on the distribution packages, see [`packaging/README.md`](packaging/README.md).

### After installing: your first keystrokes

Both the one-command script and the manual install continue here. Make sure the backend is running before you enable the input method.

1. **Check that the backend is ready.** Run `pinshuo-mini doctor`. For a manual install, run `podman ps` and check that both `pinshuo-mini-gateway` and `pinshuo-mini-wanxiang` are running. Continue once you see "拼音可用" (pinyin is available). If the frontend is installed but the backend is not running, you can switch to the input method but no candidates appear.
2. **Make the input method load the new frontend.**
   - fcitx5: after a new install or an upgrade, fcitx5 must reload its plugins. The safest way is to log out and back in. On KDE Wayland, do not `kill` fcitx5 by hand, because the whole desktop loses input. On other desktops you can use `fcitx5 -r`.
   - IBus: run `ibus restart`.
   - Windows: see the next step.
3. **Add Pinshuo mini to your input method list** (once).
   - fcitx5: in `fcitx5-configtool`, move "Pinshuo mini" (shown as "拼说mini" in a Chinese UI) from the right-hand list to the left. If it is missing from the right-hand list, the previous step has not taken effect yet.
   - IBus: add "Pinshuo mini" in your system's input method settings.
   - Windows: add it under Settings > Time & language > Language & region > Chinese > Keyboards, and make sure the Gateway address is reachable (see [`frontends/tsf/README.md`](frontends/tsf/README.md)).
4. **Type.** In any text box, switch to Pinshuo mini and type `nihao`. "你好" should be among the candidates. Then try `zhongwen`. Paging, selecting and committing work like any other pinyin input method.

**Start at login.** The Gateway socket lives under `/run`, which is cleared on reboot or re-login, and the containers do not come back by themselves. Run `pinshuo-mini autostart on` once (or install with `--autostart`), and the backend will start at every login.

### Troubleshooting

- **Pinshuo mini is selected but no candidates appear.** Run `pinshuo-mini doctor`; it checks each item and suggests a fix. The usual cause is a backend that did not restart after a reboot because autostart is off. Run `pinshuo-mini up`.
- **"Pinshuo mini" is not in the input method list.** The frontend package is not installed, or fcitx5/IBus has not reloaded. Confirm the package with `rpm -q pinshuo-mini-fcitx5` (on Debian-based systems, `dpkg -l pinshuo-mini-fcitx5`), then log out and back in.
- **The backend exits soon after starting, and `podman ps -a` shows OOMKilled.** The memory limit is too low. The backend defaults to 2 GB (the first deployment compiles the dictionaries and peaks at about 0.8 to 1 GB; after that it uses about 150 MB). A limit below the deployment peak gets the container killed on its first start. If you lowered `PINSHUO_WANXIANG_MEMORY`, set it back.
- **Pulling the images fails.** Make sure `ghcr.io` is reachable. The images are public and need no login.
- **The first start is slow.** The Wanxiang schema is being deployed, which takes from ten-odd seconds to a minute or two. `install` and `up` wait until pinyin is available. Later starts are quick.
- **Installing alongside the full Pinshuo.** The two use separate sockets, containers, volumes and input method entries, so they can coexist. Choose each one in the input method list.

More in [`deploy/README.md`](deploy/README.md#常见问题) (in Chinese).

## Other engines

Pinshuo mini connects to one pinyin backend at a time, and Wanxiang is the default. The repository also provides:

- **Rime-ice (雾凇) and Rime-frost (白霜)**: the same backend image with different data. `pinshuo-mini restart --wanxiang-dir <dir> --schema rime_ice --save` switches to them (`rime_frost` for Rime-frost).
- **Qingjian (青简) and libime**: two prototype backends with their own images (`pinshuo-mini-backend-qingjian`, `pinshuo-mini-backend-libime` on `ghcr.io/pinshuo-org`). The one-command script does not start them; switch with compose. Qingjian is distributed under GPL-3.0-or-later.

The steps and license notes are in [`deploy/README.md`](deploy/README.md#换后端) (in Chinese).

## Status and limitations

Pinshuo mini is under development. Treat it as a trial version. The latest release is on the [Releases](https://github.com/Pinshuo-org/pinshuo-mini/releases) page.

- Typing has been tested on one real desktop: Fedora 45 (KDE Wayland, fcitx5), with the two images of v0.3.0 (real Wanxiang data included) and `pinshuo-mini-fcitx5` installed through DNF. Typing pinyin produces candidates and commits text. Later releases are covered by CI and container tests. For the other platforms (IBus, Debian, Ubuntu, Windows), the frontend, Gateway and backend were tested only in containers or CI, not typed on a desktop.
- fcitx5 5.1.9 or later is required, so Ubuntu 24.04 LTS (fcitx5 5.1.7) is not supported.
- The RPM was tested only on Fedora 45 and the deb only on Debian 13. The Ubuntu PPA package (26.04, amd64) is built by Launchpad and was installed in a clean container, but not typed on a desktop. The PPA is updated after the release is published, so it can lag behind the latest release. The Arch (AUR) packages are not published yet; on Arch only the backend can be installed for now. Windows is built for x86_64 only.
- The `.rpm` and `.deb` files are not signed. The APT repository metadata is signed.
- The Gateway and the Wanxiang backend have no system packages yet and run as containers (the one-command script handles this).
- The one-command script and the public GHCR images are available since v0.3.0. The script's commands (start and stop, status, diagnosis, generating the autostart unit) were tested on Fedora with podman 6.2. The frontend install steps were run in clean Debian 13 and Fedora 45 containers (recorded with 0.2.0). Typing was not verified on Debian or Ubuntu desktops, and Ubuntu was not tested.
- On Windows the Gateway and backend must be started separately in their TCP variant, and port forwarding from podman on Windows has not been verified.

## Feedback and contributing

Found a problem or have an idea? Open an [issue](https://github.com/Pinshuo-org/pinshuo-mini/issues); for installation problems, include the output of `pinshuo-mini doctor`. To contribute code or documentation, read [`CONTRIBUTING.md`](CONTRIBUTING.md) first. To report a security problem, see [`SECURITY.md`](SECURITY.md). Community conduct is described in [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md).

## Further reading

The linked documents are in Chinese.

- How the components fit together and what happens on one keystroke: [`docs/architecture.md`](docs/architecture.md)
- Scope, progress, build and test, CI and releases: [`docs/development.md`](docs/development.md)
- Deployment and preparing Wanxiang data: [`deploy/README.md`](deploy/README.md)
- Protocol contracts: [`protocol/README.md`](protocol/README.md)
- The full Pinshuo: [Pinshuo-org/pinshuo](https://github.com/Pinshuo-org/pinshuo)

## License

The Pinshuo mini code is Apache-2.0. See [LICENSE](LICENSE) and [NOTICE](NOTICE).

The Wanxiang Pinyin data bundled in the Wanxiang backend image (schema, dictionaries, Lua scripts, grammar model) comes from [amzxyz/rime_wanxiang](https://github.com/amzxyz/rime_wanxiang) and [amzxyz/rime-wanxiang-data](https://github.com/amzxyz/rime-wanxiang-data) and is licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/legalcode), separately from the code license. The attribution is in the image at `/usr/share/licenses/pinshuo-mini-wanxiang-data/NOTICE`. The data is unmodified except that the images in the schema package were removed.
