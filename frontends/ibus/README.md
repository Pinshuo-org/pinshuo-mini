# IBus frontend (`frontends/ibus`)

The IBus engine for Pinshuo mini. Crate name `pinshuo-ibus`, engine process `ibus-engine-pinshuo-mini`. Pure Rust: GObject subclassing uses glib-rs, and the libibus functions and structs are a hand-written FFI (`src/ffi.rs`). All core logic lives in `frontends/core` (`pinshuo-frontend-core`); this crate only does the IBus-side adaptation.

## Modules

| Module | Role |
| --- | --- |
| `ffi` | libibus FFI: function declarations, `IBusEngineClass` slot offsets, and the runtime check `verify_layout()` (uses `g_type_query` to read the size and slots of IBusEngine; if they do not match the hand-written numbers, the engine does not start) |
| `engine_base` | glib wrapper type for `IBusEngine`, `IBusEngineImpl` virtual function forwarding (every entry point catches panics so they do not unwind through C frames), and what the engine sends to the input context: commit, preedit, candidate table |
| `host` | GLib implementations of the core's `UiHost` and `PinyinHost`: refreshing preedit and candidates, commit, logging, returning to the main thread |
| `keys` | Which keys go to pinyin: only presses without modifiers. Key releases and keys with Ctrl, Alt, Super or Shift go back to the application |
| `config` | Source and priority of the Gateway address (see below) |
| `engine` | `PinshuoMiniEngine`: one controller per input context; keys, focus, reset, paging and mouse selection are all forwarded to the controller |
| `main.rs` | Entry point of the engine process |

## Packages

The package name is `pinshuo-mini-ibus` on Fedora (COPR), Arch (AUR) and Debian/Ubuntu (APT repository). For installation and one-time setup, see [`packaging/README.md`](../../packaging/README.md). The package layout (engine, component file, icon) is defined by [`packaging/ibus/install.sh`](../../packaging/ibus/install.sh). After installing, run `ibus restart` and add 「拼说mini」 in the input method settings.

## Component file

`src/pinshuo-mini.xml.in` is a template. Before installing, replace its two placeholders:

- `@PINSHUO_ENGINE_EXEC@`: absolute path of the engine executable.
- `@PINSHUO_ICON@`: icon name or path.

The component name is `org.pinshuo.IBus.Mini`. The engine identifier is `pinshuo-mini`, and the name shown in the input method list is `拼说mini`. After installing into `/usr/share/ibus/component/` or `~/.local/share/ibus/component/`, run `ibus restart` or log in again to take effect.

The engine process can be started in two ways:

- `ibus-engine-pinshuo-mini --ibus`: started by ibus-daemon through the `<exec>` in the component file; it only requests the bus name.
- No arguments: registers the component with the daemon itself (manual run during development).

## Gateway address

The format matches the Gateway's `gateway.listen`: `unix:/absolute/path` (Linux). Priority from highest to lowest:

1. The environment variable `PINSHUO_MINI_GATEWAY`.
2. The config file `$XDG_CONFIG_HOME/pinshuo-mini/frontend.toml` (`~/.config/pinshuo-mini/frontend.toml` when `XDG_CONFIG_HOME` is unset). It accepts only one key, `gateway`; unknown keys are an error:

   ```toml
   gateway = "unix:/run/user/1000/pinshuo-mini/gateway.sock"
   ```

3. The default: `unix:$XDG_RUNTIME_DIR/pinshuo-mini/gateway.sock`.

If none of these is set, if the address is wrong, or if neither `XDG_RUNTIME_DIR` nor an address is set, the engine reports an error and exits; it does not run on some other address. A Gateway that is not running does not prevent startup: the connection is lazy, made when a key is pressed, and if it cannot connect the key goes back to the application.

## Testing

```bash
frontends/ibus/tests/run-in-container.sh        # all (unit + e2e)
frontends/ibus/tests/run-in-container.sh unit   # cargo test --lib only
frontends/ibus/tests/run-in-container.sh e2e    # end-to-end only
```

The host needs podman. The Rust toolchain, ibus-devel and glib2-devel are only in the container image (`Containerfile`); the host does not need them. Dependencies are downloaded into a volume over the network at build time. After that, `cargo` runs with `--offline --locked`, and the test container uses `--network=none`.

- `unit`: unit tests in `src/` (address parsing and priority, key filtering, character cursor conversion, FFI layout checks).
- `e2e`: builds the engine process and the fake Gateway (`tests/fake-gateway/main.rs`, which reuses the core's `tests/common` directly), starts a real `ibus-daemon` in the container, and lets it start the real engine process. `tests/e2e/scenarios.py` uses IBus's GObject interface as the input method client: it sends key presses and receives the preedit, candidate table and commit signals. Scenarios:

  - the component appears in the engine list and is set as the global engine;
  - without a Gateway, letter keys go back to the application;
  - typing `ni` shows a first candidate page of 你尼妮泥倪, and a digit key commits;
  - space commits the first candidate;
  - after paging, a candidate on the second page is selected;
  - the period, Ctrl combinations and key releases go back to the application; Esc cancels the composition;
  - leaving focus discards the composition, and typing again works;
  - when the Gateway disconnects, the composition is discarded and keys go back to the application; after the Gateway restarts, the first letter starts a new composition;
  - the ibus-daemon log contains no candidate characters.

  The script prints only scenario names and ok / FAIL. It never prints the input or candidate text.

## Status and unverified parts

The results below are from the most recent full container run (`run-in-container.sh all`, Fedora 45 image, ibus 1.5.35):

- Unit tests: all 15 pass.
- End to end: all 35 checks pass (0 failures). A real ibus-daemon starts a real engine process; the engine registers, handles key presses, the candidate table, paging, selection, commit, focus loss, Gateway disconnect and reconnect, and the log contains no candidate characters.
- The core (`frontends/core`) was run separately on the host: 45 tests pass (14 unit + 8 client + 23 controller). They run against an in-process fake Gateway and do not depend on glib.
- Mutation check: removing the release-event check from key filtering turns `keys::tests::releases_are_never_pinyin_keys` red; restoring it turns it green again.

Note on the build environment: the image build uses `--network=host` and only the Fedora release repo (`--disablerepo=updates`). The updates repo's mirror is unreachable from this machine; this is not a package problem. The ibus, rust and glib2 packages install fine from the release repo.

Not done or not verified:

- The hand-written FFI offsets and sizes (the numbers in the `measured` module) were taken from the reference implementation. This repository has not re-measured them with `offsetof`. At engine startup in the container, `verify_layout()` checks the runtime layout and passes; `run-in-container.sh` covers only ibus 1.5.35. After packaging, `packaging/ibus/smoke.sh` ran on the installed packages: the engine starts under a real ibus-daemon and keeps running (no layout mismatch reported). The versions were Fedora 45 1.5.35-beta2, Arch 1.5.35-rc1 and Debian 13 1.5.32. That was startup only; the key scenarios were not run again. Other versions are not verified.
- Not switched in a real desktop session with the GNOME or KDE input method settings, and no typing in real applications.
- The timer returned by `start_timer` cannot be cancelled (the core's synchronous controller does not use timers at present).
- No voice, accessibility helper process, multiple engines or tray: the M5 scope is pinyin only.
- No integration tests against the real M4 Gateway; e2e uses the core's fake Gateway.

## Logging

The engine logs only the method names, gRPC status codes, error codes and state changes that the core provides, written through GLib logging into the ibus-daemon log. It **never** logs pinyin, preedit, candidate or commit text. The end-to-end script checks this.
