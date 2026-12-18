# Windows TSF frontend (`frontends/tsf`)

The Windows TSF text-service frontend of Pinshuo mini, pinyin only. **Run on a GitHub Actions `windows-latest` runner: the named-pipe tests (permissions, low integrity label, remote-client rejection, single instance, disconnect cleanup, etc.) pass natively; the desktop end-to-end test passes all 9 assertions after zh-CN is added to the language list** (the DLL is loaded, the proxy starts and listens, the preedit is a TSF composition, the candidate window appears, a digit key commits, and a space with no composition is handed back to the application). Two consecutive runs passed. The build, the Linux logic tests, cross-compilation and the NSIS installer were run in a container; installing and uninstalling the installer, and behavior on a personal (non-enterprise) desktop edition of Windows, have not been verified.

**Prerequisite: the user's language list must include Chinese (zh-CN).** The profile is registered under zh-CN. Without it in the system language list the DLL is not loaded: the input method looks active, but keys pass straight through to the application and the proxy does not start. This is how the first run on the runner failed (the default list has only en-US). CI adds zh-CN with `Set-WinUserLanguageList` and then passes.

The structure follows the full version's TSF frontend. The DLL is loaded into every application, so it is only a thin COM layer with no gRPC. Keys go over a named pipe to one proxy process per user, which uses the pinyin controller in `frontends/core` (`pinshuo-frontend-core`) to talk to the Gateway. This directory is a **standalone Cargo workspace** (with its own `Cargo.toml` and `Cargo.lock`) and uses `frontends/core` and `crates/pinshuo-proto` from the root workspace as path dependencies.

## Differences from the full version

- Pinyin only. No voice, UI helper process, candidate cards, floating toolbar, tray, symbol settings, lexicon or event stream.
- Candidates are drawn in the DLL's own GDI candidate window (class name `PinshuoMiniCandidateWindow`).
- The wire protocol drops `Caret` (0x06) and the trailing `card` flag of `Render`; the other bytes match the full version.
- All names carry the mini suffix so they do not conflict with the full version (see the table below).

| Item | Value |
| --- | --- |
| DLL | `pinshuo_mini_tsf.dll` |
| Proxy | `pinshuo-mini-proxy.exe` (the DLL looks for it in its own directory and starts it on the first letter key) |
| CLSID | `{ACA3475B-A4E4-400A-B75D-E3ED2ED36363}` |
| Language profile GUID | `{BA5073AE-1544-4A8B-9878-95C208F239AC}` |
| Display name | `拼说mini` (language 0x0804; registered with `bEnabledByDefault=false`: registered only, not enabled) |
| Named pipe | `\\.\pipe\pinshuo-mini-tsf-<user SID>` |
| Single-instance mutex | `Local\pinshuo-mini-tsf-proxy-<user SID>` |
| Environment variables | `PINSHUO_MINI_GATEWAY`, `PINSHUO_MINI_TSF_PIPE` (pipe name for tests), `PINSHUO_MINI_PROXY_LOG` (log file) |
| Config file | `%APPDATA%\pinshuo-mini\frontend.toml` |
| Installer | `pinshuo-mini-windows-x86_64-setup.exe`, uninstall key `PinshuoMini` |
| Image and volume prefix | `pinshuo-mini-tsf` |

## Layout

| Directory | crate | Role |
| --- | --- | --- |
| `ipc/` | `pinshuo-mini-tsf-ipc` | Wire protocol between the DLL and the proxy (`u32` little-endian length + `u8` type + fields), golden-byte tests |
| `proxy/` | `pinshuo-mini-tsf-proxy` (library `pinshuo_mini_tsf_proxy`, executable `pinshuo-mini-proxy`) | `addr` Gateway address parsing; `host` implementations of the core's `UiHost`/`PinyinHost` (collect effects); `conn` one controller per connection; `server` main loop; `transport` transport abstraction; `winpipe` named pipe (Windows only); `log` |
| `dll/` | `pinshuo-mini-tsf-dll` (library `pinshuo_mini_tsf`, cdylib) | `com` COM classes and registration; `service` keys and composition; `client` pipe client; `keys` virtual key to keysym; `window` GDI candidate window; `text` UTF-16 conversion |
| `desktop-test/` | `pinshuo-mini-tsf-desktop-test` | `fake-gateway` (a fake Gateway that only listens on loopback TCP, a real tonic service) and the Windows desktop test program `desktop-test` |
| `scripts/` | | `build.sh`、`build-installer.sh`、`sign.sh`、`register.ps1`、`desktop-test.ps1` |
| `installer/` | | NSIS script `pinshuo-mini.nsi` |
| `tests/` | | `run-in-container.sh` |

## Key handling

Consistent with the IBus frontend: key-release events and keys with Ctrl, Alt, Super or Shift are always handed back to the application. With no composition, only a to z start one; space, digits, Esc, paging keys and punctuation are handed back to the application. With a composition, keys go to the pinyin controller (digits select a candidate, space commits, Esc cancels, paging keys page). `OnTestKeyDown` sends a `probe` request that only answers "would this key be swallowed" and does not touch the Gateway. When focus leaves, the composition is reset first and then the session is closed; the next input opens a new session. If the Gateway is unavailable or the transport fails, the local composition is dropped and the key is handed back to the application.

The DLL waits at most 3500 ms for the proxy's reply (slightly longer than the core's 2500 ms candidate-selection timeout).

## Gateway address

The proxy's address sources, highest priority first:

1. The environment variable `PINSHUO_MINI_GATEWAY`.
2. The config file `%APPDATA%\pinshuo-mini\frontend.toml`. Only the key `gateway` is recognized; unknown keys are an error:

   ```toml
   gateway = "tcp:127.0.0.1:7001"
   ```

**The default is `tcp:127.0.0.1:7001`**, the port that `deploy/compose.tcp.yaml` maps to the host's loopback; it is used when neither source is set. An invalid value that is set makes the proxy exit with an error (the reason is written to the log); it does not fall back to the default. The Gateway not running does not stop the proxy from starting: the connection is lazy, and if it cannot connect, keys are handed back to the application.

## Connecting Windows to the Gateway

The Gateway runs in a container. When it listens on `127.0.0.1` inside the container, the host cannot connect through the port mapping (tested with podman 6.2.1, rootless, pasta on this machine); it must listen on `0.0.0.0` to be mapped. So:

- The Gateway has a new config option `allow_non_loopback` (default false; it still only accepts loopback addresses).
- `deploy/compose.tcp.yaml` makes the Gateway in the container listen on `0.0.0.0:7001` and maps the port **only** to the host's `127.0.0.1:7001`. The frontend protocol has no authentication; mapping it to any other address would expose the typed input.
- The frontend connects to `tcp:127.0.0.1:7001`.

```bash
podman compose -f deploy/compose.tcp.yaml up -d --build
```

Verified: on Linux, the host runs the five-step smoke test over `tcp:127.0.0.1:7001` (`PINSHUO_SMOKE_TRANSPORT=tcp deploy/smoke.sh`; CI runs it every time). **Not verified:** podman on Windows forwarding the VM's port to the Windows `127.0.0.1`, and a real TSF proxy connecting to the Gateway in the container (Windows runners have no Linux containers). The Gateway could also run directly on Windows, but the Wanxiang backend depends on librime, which has no Windows build.

## Build and test

The host needs podman. The Rust toolchain, `cargo-xwin` and `makensis` are only in the container image (`Containerfile`, image `pinshuo-mini-tsf-test`); the host does not need them. Dependencies and the Windows SDK are downloaded over the network into volumes during `lock`/`cross` (`pinshuo-mini-tsf-cargo`, `-target`, `-xwin`); later `cargo` runs are all `--offline --locked`.

```bash
frontends/tsf/tests/run-in-container.sh lock       # generate/update Cargo.lock and download dependencies into the volume (network)
frontends/tsf/tests/run-in-container.sh unit       # cargo test --workspace on Linux (--network=none)
frontends/tsf/tests/run-in-container.sh cross      # cross-compile for x86_64-pc-windows-msvc; Windows tests are --no-run only; artifacts go into dist/x86_64/
frontends/tsf/tests/run-in-container.sh installer  # build the installer with makensis from the cross artifacts, into dist/
frontends/tsf/tests/run-in-container.sh all        # unit, cross, installer
```

`dist/` is ignored by `frontends/tsf/.gitignore`. Without a container: `scripts/build.sh [x86_64|i686|aarch64]` and `scripts/build-installer.sh` (they need `cargo-xwin` and `makensis`); only x86_64 has been built in the container.

Tests run by `unit` (Linux, 43 in total):

- `dll` (8): `keys` virtual key to keysym (letters, digits and numeric keypad, US punctuation, Enter distinguished from keypad Enter, modifier keys, unknown keys map to 0); `text` UTF-16 offsets and surrogate pairs.
- `ipc` (6): golden bytes (both directions), rejects garbage input, frame length limit, lossy UTF-8 does not panic, `Caret` is not in the mini protocol.
- `proxy` unit tests (9): `addr` priority, empty values, malformed-value errors, unknown-key errors, config directory; `host` effect order and screen conversion.
- `proxy/tests/behavior.rs` (19): a real `Server` and a real tonic fake Gateway, with loopback TCP in place of the named pipe and a wire-protocol client playing the DLL. Scenarios: Hello/HelloAck; typing `n i` gets the preedit and the first page of candidates; after a digit commit, `Commit` is sent before clearing; space commits; selecting after paging; digits beyond the current page are swallowed without a request; Esc cancels without committing; mouse-clicking a row; key releases and various modifier keys send no request; without a composition only letters start one and no session is opened; probes do not touch the Gateway or change state; focus loss sends Reset then CloseSession, and typing again opens a new session; app reset keeps the session; a dropped connection also sends Reset before closing the session; `Bye`; two connections each have their own session; when the Gateway stops the composition is dropped and keys are handed back, and it recovers when the Gateway returns; pinyin capability unavailable; the Gateway loses the composition; wrong version, unknown type, wrong direction or oversized frame length disconnect only that one connection; sending keys without Hello.
- `proxy/tests/logging.rs` (1): runs the normal path and each failure path; the log file must not contain pinyin, preedit, candidate or committed text, and the log must not be empty.

Windows-only; only compile-checked (`cargo xwin test --no-run`), **not run**:

- `proxy/tests/winpipe.rs`: a real named pipe. First-instance takeover (a second listener with the same name is rejected, and so is a name already taken by another pipe), a DACL granting only the current user and the app container, low integrity label, rejecting remote clients (a best-effort indirect check; it prints a note when it cannot verify), a bad frame disconnects only one connection, cleanup after a sudden disconnect, concurrent connections, `SECURITY_IDENTIFICATION` clients, the pipe name is released after the server stops, and the single-instance mutex (`#[ignore]` by default).
- `desktop-test`: see below.

Mutation check: making the "key release and modifier keys are handed back to the application" check in `on_key` in `proxy/src/conn.rs` never true turns 2 `behavior` tests red (`releases_and_modifier_chords_are_handed_back_without_a_request` and `a_probe_answers_without_changing_anything`); reverting it restores all green.

Results of `cross` and `installer`: `pinshuo_mini_tsf.dll` (about 228 KB), `pinshuo-mini-proxy.exe` (about 1.6 MB), `desktop-test.exe` and `fake-gateway.exe` are all PE32+ x86-64; the installer `pinshuo-mini-windows-x86_64-setup.exe` is about 800 KB and `file` identifies it as a Nullsoft installer. The build produced no warnings.

## Manual verification on Windows (not done)

The steps below are for whoever verifies this on real Windows later. **Unverified**:

1. Administrator PowerShell: `.\scripts\register.ps1 -Dir .\dist\x86_64` (add `-Unregister` to uninstall). Registration only makes the system recognize the input method "拼说mini"; it does not make it the current one.
2. In an interactive desktop session: `.\scripts\desktop-test.ps1 -Dir .\dist\x86_64 -Out C:\temp\pinshuo-mini-desktop`. It starts `fake-gateway.exe`, then runs `desktop-test.exe`: it activates the input method only for the test process itself, types `n i`, asserts that the buffer is empty during composition and the candidate window is visible, then types `1` to commit "你", and a following space gives "你 ". Session 0 (SSH) has no desktop and cannot run it.
3. Or use the installer `pinshuo-mini-windows-x86_64-setup.exe` (`/S` for silent install), then add "拼说mini" under Settings > 时间和语言 > 语言和区域 > 中文 > 键盘 (the zh-CN Settings labels), and set `PINSHUO_MINI_GATEWAY` or `frontend.toml`.

## Signing

`scripts/sign.sh` is the signing hook. If `PINSHUO_MINI_SIGN_CMD` is set (the file path is in `$PINSHUO_MINI_SIGN_FILE`), it signs the DLL and proxy in the payload, the uninstaller and the installer; if not set, it prints a notice and continues; with `PINSHUO_MINI_REQUIRE_SIGN=1` it fails when not set. Only the two "command not set" paths and a placeholder command have been verified; nothing has been signed with a real certificate.

## Logging

Logs only brief notes such as method names, status codes and error codes. They never contain pinyin, preedit, candidate or committed text (checked by `proxy/tests/logging.rs`). The proxy has no console: if `PINSHUO_MINI_PROXY_LOG` is set, logs are appended to that file; on Windows they are also sent to `OutputDebugString`.

## Other

- The release profile keeps `panic = "unwind"`; COM entry points use `catch_unwind` to stop panics so they do not unwind through C frames.
- The proxy main loop is single-threaded (the core controller and `Client` use `Rc`); a reader thread sends tasks through a channel.
- Pipe: overlapped I/O, a DACL granting only the current user and the app container, low integrity label, `PIPE_REJECT_REMOTE_CLIENTS`, `FILE_FLAG_FIRST_PIPE_INSTANCE`. These exist only at the source level and have not been verified by running on Windows.
