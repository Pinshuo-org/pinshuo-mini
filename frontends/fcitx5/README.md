# fcitx5 frontend (`frontends/fcitx5`)

The fcitx5 input method plugin for Pinshuo mini: a Rust cdylib (the core, crate `pinshuo-fcitx5-core`) plus the thinnest possible C++ shell (one fcitx5 plugin library). The pinyin logic is all in `PinyinController` in `frontends/core` (`pinshuo-frontend-core`). This directory only does the fcitx5-side adaptation: candidates use fcitx5's own candidate window (`CommonCandidateList`), the preedit uses fcitx5's preedit, and commit uses `commitString`.

The scope is pinyin only: no voice, no accessibility helper process, no custom-drawn candidate card, no symbol settings, no lexicon.

## Layout and modules

| Path | Role |
| --- | --- |
| `core/src/lib.rs` | C ABI entry points (`pinshuo_mini_*`, `pinshuo_ic_*`, `pinshuo_task_*`). Every entry point is wrapped in `catch_unwind`, so panics do not cross the C frames. The frontend identifier of `Client` is `"fcitx5"` |
| `core/src/host.rs` | Implementation of the core's `UiHost` and `PinyinHost` on the shell callback table: rendering (preedit, character cursor, candidates, highlight, labels), commit, timers, the poster that returns to the main thread, and logging. `Gate` ensures the core stops calling the shell's function pointers after the plugin is closed |
| `core/src/keys.rs` | Which keys go to pinyin: only presses without modifiers. Key releases, and keys with Shift, Ctrl, Alt, Super, Hyper or Meta, go back to the application (same as the IBus frontend; CapsLock and NumLock do not count) |
| `core/src/config.rs` | Source and priority of the Gateway address (see below) |
| `core/include/pinshuo_mini_fcitx5.h` | Hand-written C ABI header, the only interface between the shell and the core |
| `core/build.rs` | soname `libpinshuo_mini_fcitx5_core.so`, link option `-z nodelete` (the core is not unloaded while fcitx5 is running) |
| `src/shell.{h,cpp}` | The shell: input context properties, `Shell` (event scheduler, callback table), and the shutdown order (`pinshuo_mini_close` → tear down the scheduler → `pinshuo_mini_free`) |
| `src/pinyin.cpp` | The plugin class (`InputMethodEngineV2`): `keyEvent`, `deactivate`, `reset` and `CandidateWord::select` are forwarded to the core; `FCITX_ADDON_FACTORY` |
| `src/pinshuo-mini.conf.in`, `src/pinshuo-mini-im.conf` | The plugin's addon conf and the input method entry |
| `fake-gateway/` | The fake Gateway process for tests (`pinshuo-fcitx5-fake-gateway`), reusing `frontends/core/tests/common` directly |
| `tests/` | Integration test programs and container scripts (see below) |

The shell has no logic: keys, focus, reset and candidate selection are all passed straight to the core, and the core tells the shell what to draw through the callback table.

## Component files

- Addon name `pinshuo-mini`, library `libpinshuo-mini.so`, `Category=InputMethod`.
- Input method entry `pinshuo-mini`, display name `Pinshuo mini` (under zh_CN it is `拼说mini`), label `拼`.
- Install locations (`CMAKE_INSTALL_PREFIX=/usr`): `/usr/lib64/fcitx5/libpinshuo-mini.so`, `/usr/lib64/fcitx5/libpinshuo_mini_fcitx5_core.so`, `/usr/share/fcitx5/addon/pinshuo-mini.conf`, `/usr/share/fcitx5/inputmethod/pinshuo-mini.conf`, `/usr/share/icons/hicolor/scalable/apps/pinshuo-mini.svg`.
- The plugin library's RPATH is `$ORIGIN`, so it finds the core library next to it in fcitx5's library directory.
- After installing, have fcitx5 reload the plugin. The safest way is to log out and log back in (on KDE Wayland, do not kill fcitx5 by hand). On other desktops, `fcitx5 -r` works. Then add "Pinshuo mini" to the input method list in the fcitx5 configuration.
- The frontend only handles the input UI. Candidates appear only when the Gateway and the Wanxiang backend are running: check with `pinshuo-mini doctor`, see [`../../README.zh-CN.md`](../../README.zh-CN.md#装好之后第一次打字). Typing has been tested in a real desktop on Fedora 45 (KDE Wayland).

## Gateway address

The format matches the Gateway's `gateway.listen`: `unix:/absolute/path` or `tcp:127.0.0.1:port`. Priority from highest to lowest:

1. The environment variable `PINSHUO_MINI_GATEWAY`.
2. The config file `$XDG_CONFIG_HOME/pinshuo-mini/frontend.toml` (`~/.config/pinshuo-mini/frontend.toml` when `XDG_CONFIG_HOME` is unset). It accepts only one key, `gateway`; unknown keys are an error:

   ```toml
   gateway = "unix:/run/user/1000/pinshuo-mini/gateway.sock"
   ```

3. The default: `unix:$XDG_RUNTIME_DIR/pinshuo-mini/gateway.sock`.

When none of the three sources is set, when the address is wrong (for example `localhost:50051`), or when the config file cannot be read or has unknown keys, the plugin **refuses to load** and the reason is written to the fcitx5 log. It does not fall back to another address. fcitx5 is the user's input method process, so the environment variable must be set in the environment that starts fcitx5 (in a desktop session, usually through `~/.config/environment.d/` or a configuration file).

A Gateway that is not running does not prevent loading, because the connection is lazy. The plugin asks for capabilities once at load time, which only goes to the log (whether pinyin is available, or unknown, is only a warning). The connection is actually used when a key is pressed: if it cannot connect, the key goes back to the application and the current composition is discarded. After the Gateway comes back, the first letter starts a new composition. Each call has a fixed deadline (the core's `DEFAULT_CALL_TIMEOUT`), so it cannot block fcitx5's main thread for longer than that.

## Build and test

```bash
frontends/fcitx5/tests/run-in-container.sh           # default all: rust + load + pinyin + shell
frontends/fcitx5/tests/run-in-container.sh rust      # the core's Rust tests
frontends/fcitx5/tests/run-in-container.sh load      # plugin loads in in-process fcitx5 (7 address and Gateway states)
frontends/fcitx5/tests/run-in-container.sh pinyin    # shell integration scenarios for pinyin input (16)
frontends/fcitx5/tests/run-in-container.sh shell     # direct tests of the shell callback table (6)
frontends/fcitx5/tests/run-in-container.sh package   # build the RPM, check contents and dependencies, install it, run tests against the installed files, uninstall
```

The host only needs podman. fcitx5-devel, cmake and the Rust toolchain are only in the image (`Containerfile`, Fedora 45). Build flow: a networked step `cargo fetch --locked` downloads the dependencies into the volume `pinshuo-mini-fcitx5-cargo`; afterwards the build and tests all use `--locked` and `CARGO_NET_OFFLINE=true`, and the test container uses `--network=none` (tests only use unix sockets and loopback addresses). The source is mounted read-only, and build output goes into the volume `pinshuo-mini-fcitx5-work`, not onto the host. The name prefix for the image and volumes can be changed with `PINSHUO_FCITX5_PREFIX`.

To build directly, without the script, on a machine that has fcitx5-devel installed:

```bash
cmake -S frontends/fcitx5 -B build/fcitx5 -G Ninja -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=/usr -DPINSHUO_BUILD_TESTS=OFF
cmake --build build/fcitx5
(cd build/fcitx5 && cpack -G RPM)
```

The cargo step in CMake uses `--locked`. Without `PINSHUO_TEST_HOOKS`, the core exports no `pinshuo_test_*` symbols (this is how the installed package is built).

### Test coverage

- **Rust unit tests** (`cargo test -p pinshuo-fcitx5-core`): address sources and priority, key filtering, character cursor conversion, `Gate`.
- **Rust ABI tests** (`core/tests/abi.rs`): through the C ABI, against an in-process fake Gateway and a fake shell written in Rust. Covers input, paging and selection, commit, Esc, modifier and release events, focus loss, Gateway not running, panics not crossing the ABI, and callbacks not being called after close.
- **load-harness**: `unix`, `tcp`, `file` (config file), `default` (default socket), `missing` (no address, refuses to load), `invalid` (wrong form, refuses to load and does not fall back to the default), `down` (Gateway not running, loads as usual).
- **pinyin-harness**: a real fcitx5 instance in the process, a recording fake input box, and a fake Gateway process. Scenarios:
  - `composing`: type `ni`, preedit `ni`, candidates 你尼妮泥倪, digit key 1 commits; after the commit the preedit and candidates are cleared; with no composition, digit keys go back to the application;
  - `space`: space commits the first candidate; `paging`: after paging, a candidate on the second page is selected; `backspace-escape`: Backspace and Esc cancel;
  - `modifiers`: Ctrl, Alt, Super and Shift combinations and release events go back to the application; the composition is unchanged and the Gateway receives no extra requests;
  - `unhandled`: with no composition, digits, space, Enter, Tab, Esc and F1 go back to the application without sending a request; during a composition, F1 (which has no matching virtual key) goes back to the application, and Tab, after the Gateway answers unhandled, also goes back to the application; `click`: mouse click on a candidate;
  - `focus-out`: focus loss discards the composition; `app-reset`: application reset; `destroy`: destroy the input context; `switch-im`: switch input method; `two-contexts`: two input contexts do not interfere with each other;
  - `gateway-down`: with the Gateway not running, keys go back to the application and return within the deadline; `gateway-restart`: after the Gateway restarts, composition starts again;
  - `log`: the log contains no candidate characters, preedit letters or commit text (it checks every candidate and preedit the input box showed); a failure leaves a warning with the method name and status code;
  - `main-thread`: preedit, candidates and commit all run on fcitx5's main thread.
- **shell-harness** (requires the core built with the `test-hooks` feature): timer precision (an 80 ms timer fires after about 80 ms), cancellation, posting from another thread back to the main thread, posting from many threads, and posting after the input context is destroyed or the scheduler is torn down (the task does not run and is released exactly once).
- **package** (`tests/package-check.sh`): the file list is exactly the core library, plugin library, two confs and icon; no gRPC, protobuf or abseil among the dependencies; the core library in the package exports `pinshuo_mini_new`, does not export `pinshuo_test_*`, and has the correct soname and NODELETE; after `rpm -i` (without `--nodeps`) into a clean system, `load-harness unix`, `file`, and `pinyin-harness composing`, `space`, `gateway-restart` pass against the installed files, and the core library mapped in the process is under `/usr/`; `rpm -V` shows no differences; after `rpm -e` nothing is left behind, and the system directories remain.

The scripts only print scenario names and the results of checks. They do not print input, candidate or commit text.

## Status and unverified parts

Results of the most recent full container run (Fedora 45, fcitx5 5.1.23):

- Rust: 14 core unit tests and 19 ABI tests, all pass.
- Shell integration: 7 load modes, 16 pinyin scenarios and 6 shell scenarios, all pass.
- RPM: all 77 checks in `package` pass (0 failures).
- Whole Cargo workspace `cargo test --offline --locked`: 224 pass, 0 fail.
- Mutation check: turning off the rule in `keys.rs` that hands back modifier and release events makes `keys::tests::releases_are_never_pinyin_keys`, `chords_and_shifted_keys_are_handed_back` and the pinyin scenario `modifiers` fail; restoring it makes them pass again.

Not done or not verified:

- **Not verified in a real desktop session**: not added to the input method list in KDE or GNOME (Wayland or X11), no typing in real applications, and the actual look of the fcitx5 classic UI or the KDE candidate window has not been checked. In the tests, fcitx5 is an in-process instance, and the input box is a recording fake.
- Not tested together with the real Gateway and the Wanxiang lexicon (M4, M7); the tests use the core's fake Gateway, which knows only a few pinyin such as `ni` and `hao`.
- Only the RPM is built here (the release is built and attached by `.github/workflows/release.yml`, with the version taken from the tag and passed in through `PINSHUO_MINI_VERSION`; after `package` passes locally, the RPM is exported to `frontends/fcitx5/dist/`). The deb, the Arch PKGBUILD and the COPR spec (which also ships the IBus frontend) are in [`packaging/`](../../packaging/README.md). fcitx5 must be 5.1.9 or newer (interfaces used by the source; CMake checks this). The `package` target here tests only the RPM; for builds on other distributions and other fcitx5 versions, see `packaging/README.md`. The package is unsigned (the tests use `rpm -i --nosignature`).
- The highlighted item in the fcitx5 candidate window is decided by the core; the fake Gateway does not handle the up and down arrow keys to move the highlight, so moving the highlight with the arrow keys has not been tested.
- The core's current synchronous controller does not use timers or posters. The shell's two callbacks for these were tested separately by shell-harness, but have not been exercised by a real pinyin flow.
- Whether the desktop session passes the Gateway address from an environment variable into the fcitx5 process depends on how the desktop environment starts it; this has not been verified.

## Logging

The core writes only method names, gRPC status codes, error codes and state changes, output through fcitx5's logging (`FCITX_INFO` / `FCITX_WARN` / `FCITX_ERROR` in the shell). It **never** writes pinyin, preedit, candidate or commit text. The `log` scenario of `pinyin-harness` checks this.
