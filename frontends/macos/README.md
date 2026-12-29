# macOS frontend

Pinshuo mini as a macOS input method (InputMethodKit): pinyin only, with the system candidate panel (`IMKCandidates`). One process, started by macOS, links [`frontends/core`](../core/README.md) and talks to the Gateway on a loopback TCP port.

| Directory | Contents |
| --- | --- |
| `logic/` | Key mapping, marked text, the per-client engine, the Gateway address. No AppKit, so it is tested on any platform |
| `app/` | The InputMethodKit glue and `Info.plist.in` |
| `resources/` | Icons and localized names |
| `scripts/` | `bundle.sh` (builds `PinshuoMini.app`), `install-dev.sh`, `uninstall.sh` |

It is its own Cargo workspace.

## Install

[`deploy/macos/pinshuo-mini.sh install`](../../deploy/macos/pinshuo-mini.sh) starts the containers and installs the input method. For the input method alone: `scripts/install-dev.sh`. It copies `PinshuoMini.app` to `~/Library/Input Methods` and registers it; no root is needed. Add **Pinshuo mini Pinyin** in System Settings → Keyboard → Input Sources; log out and back in if it is not listed.

- Gateway address: `PINSHUO_MINI_GATEWAY`, then `gateway = "tcp:127.0.0.1:port"` in `~/.config/pinshuo-mini/frontend.toml`, then `tcp:127.0.0.1:7001`. It is read when the input method starts.
- Log: `~/Library/Logs/PinshuoMini/pinshuo-mini-macos.log`. It records method names and status codes, never what you type.
- Every Shift key goes to the application.

## Test

```bash
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

## What has and has not been checked

Checked on an arm64 Mac (2026-12-29): the tests and clippy pass; the arm64 bundle builds, installs, registers and starts, and serves its InputMethodKit connection; `deploy/macos/pinshuo-mini.sh install` (Colima, with `--wanxiang-dir`) builds the two images and starts them, and `pinshuo-cli` in the Gateway container gets `你好` for `nihao`; after adding the input method by hand, typing with it produces Chinese.

On that Mac, `--register` reported success but the input method was not added to the enabled input sources: it has to be added by hand in System Settings.

Not checked: candidate selection, paging and focus changes in detail, more than one application, a build with the Wanxiang data baked in, Docker Desktop, OrbStack and Podman, the x86_64 and universal builds, and Secure Input fields. There is no installer package and no Developer ID signature or notarization. Releases carry the universal app as `pinshuo-mini-<version>-macos-universal.zip`, signed ad hoc; installing it is described in the [README](../../README.md#install-on-macos).

The controller class must be registered before `IMKServer` is created. Registered later, applications still activate the input method but every key comes through as a Latin letter.
