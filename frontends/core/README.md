# Frontend core (`frontends/core`)

The frontend core of Pinshuo mini. Crate name `pinshuo-frontend-core` (library name `pinshuo_frontend_core`). The IBus, fcitx5 and Windows TSF adapters all use it.

The core is framework-independent: it references no input-framework types, does not depend on glib, and does not hard-code Linux-specific assumptions. The Gateway address syntax matches the Gateway's `gateway.listen`: on Linux it can be `unix:/absolute/path`, on Windows `tcp:127.0.0.1:port`.

The same-named core in the full version lives at `repos/pinshuo/frontends/core`. It is for reference only; this core does not depend on it.

## Modules

| Module | Role | Full-version counterpart |
| --- | --- | --- |
| `address` | Parses the Gateway address (`unix:/absolute/path` or `tcp:127.0.0.1:port`); environment variable name `PINSHUO_MINI_GATEWAY` | `gateway-address.*` |
| `connection` | Lazy tonic channel, shared tokio runtime, synchronous calls with a deadline | `gateway-connection.*` |
| `client` | `OpenSession`, `CloseSession`, `GetCapabilities`, `PinyinKey`, `PinyinPage`, `PinyinSelect`, `PinyinReset`, returning the core's own types | `pinyin-client.*` |
| `session` | Session ID of one input context: open, forget, close | `gateway-session.*` |
| `keymap` | X11 keysym → Windows virtual key code; candidate-selection index for digit keys 1 to 9 | `map_key_sym` in `pinyin.rs` |
| `pinyin` | Pinyin controller: key routing, composition state, failure handling, session use | `pinyin-controller.*` |
| `host` | Traits the adapter implements (see below) | `ui-host.h` |
| `types` | Public data types: `PinyinView`, `PinyinReply`, `CandidatePageView`, `CallFailure`, etc. | `pinyin-client.h`, `pinyin-view.h` |

Removed parts: speech, the UI helper process (ui helper, not done in Pinshuo mini), multiple engines, streaming segmented composition, word lists, symbol settings, the status tray, and the `PinyinEvents` event stream (the mini protocol has none).

## Traits the adapter implements

Defined in `host.rs`:

```rust
pub trait UiHost {
    fn start_timer(&self, delay: Duration, f: Box<dyn FnOnce()>) -> TimerHandle;
    fn main_thread_poster(&self) -> MainPoster;
    fn log_info(&self, message: &str);
    fn log_warn(&self, message: &str);
}

pub trait PinyinHost: UiHost {
    fn render(&self, view: &PinyinView);   // state changed, redraw preedit and candidates; clear when composing is false
    fn commit(&self, text: &str);          // commit text
}
```

- `render`: called once for every state change. `PinyinView` contains `composing`, `preedit`, `cursor` (cursor position within the preedit, used as is) and `page` (current page: `texts`, `highlight_in_page`, `page_index`, `page_count`, `total`). The adapter updates the framework's preedit and candidate window from it.
- `commit`: commits a piece of text. The core guarantees that `commit` is called before `render`.
- `start_timer`, `main_thread_poster`: the current synchronous core does not call them (there is no event stream). They are interfaces kept for a future event stream or background tasks; the adapter implements them as usual.
- Logging: the core writes only method names, gRPC status codes, ClientError codes and state changes. It **never writes** pinyin, preedit, candidates or committed text, and adapters must not write them to the log either.

## How an adapter hooks in

1. Address: read the environment variable `PINSHUO_MINI_GATEWAY` (see `address::GATEWAY_ADDR_ENV`). When it is not set, use the adapter's own default. The adapter decides the default; the core does not. The IBus default is `unix:$XDG_RUNTIME_DIR/pinshuo-mini/gateway.sock`.
2. Connection: `let conn = Connection::new(&GatewayAddress::parse(text)?)?;`. The connection is lazy, so it does not fail here even if the Gateway is not running yet.
3. Client: `let client = Rc::new(Client::new(conn, DEFAULT_CALL_TIMEOUT, "ibus"));`. `"ibus"` is the frontend identifier, used only in the Gateway's logs.
4. Controller: one `PinyinController::new(client.clone(), host)` per input context.
5. Event mapping:
   - Focus in / start input: nothing to do; the first letter starts a composition.
   - Key press: the adapter first filters out **key-release events** and keys with Ctrl, Alt, Super or Shift (letters with Shift are also handed back to the application); the rest go to `controller.key(keysym)`. Returning `true` means consumed, `false` means handed back to the application.
   - Mouse click on a candidate: `controller.pick_row(row)`.
   - Application reset the input box (for example IBus `reset`): `controller.reset_by_application()`.
   - Focus out, input method switch, destroy: `controller.release()` (`Drop` calls it too).
6. Candidate paging keys (PgUp, PgDn) are handled by `key`; the adapter does not need to handle them separately.

Threading: the controller and `Client` are used only on the framework's main thread. Every call has a deadline (ordinary 700 ms, selection 2500 ms), so the main thread waits at most one timeout. The core must not be called on the tokio runtime's own threads (`block_on` would panic); adapters do not hit this unless they call the core from inside tokio themselves.

## Behavior on failure

| Situation | What the core does | Key |
| --- | --- | --- |
| Cannot connect, timeout, Gateway disconnected (transport failure) | Discards the local composition, logs, keeps the session | Handed back to the application |
| `UNKNOWN_SESSION` (the Gateway has restarted) | Forgets the session ID. With no composition, a letter key reopens the session and retries once; while composing, discards the composition | While composing, handed back to the application; a letter key is consumed after the retry |
| `CAPABILITY_UNAVAILABLE` and other business errors | Discards the composition, keeps the session | Handed back to the application |
| Gateway reports the composition lost (`composition_lost`) | Clears the local preedit first, then applies this result | Per the result |
| Picked candidate's snapshot expired or index out of range | Discards the composition | Handed back to the application |
| Digit n pressed when the page has no n-th candidate | Digit is swallowed, composition unchanged, no request sent | Consumed |

With no composition, only letter keys are sent to the Gateway; other keys are handed straight back to the application without a request. Keys during a composition get their result from the Gateway (`UNHANDLED`, `COMPOSING`, `COMMITTED`, `CANCELLED`).

## Tests

```bash
cargo test --offline -p pinshuo-frontend-core
```

The tests run against an in-process fake Gateway: a real tonic server, real Unix sockets and loopback TCP. The fake Gateway's pinyin table has only `ni` and `hao`, enough to test the key flows.

- `src/address.rs`, `src/keymap.rs`: unit tests for address parsing and key mapping.
- `tests/controller.rs` (23 tests): typing, candidates, paging, picking, commit, cancel, backspace, reset, focus loss, backend errors, composition lost, Gateway disconnect and reconnect, timeout, Gateway starting after the frontend, both transports running the same flow, logs not containing input.
- `tests/client.rs` (8 tests): expired snapshot, index out of range, paging bounds, expired session, protocol version mismatch, capability snapshot, no panic when the connection fails.

There are no integration tests against a real Gateway yet; they will be added after M4 (the Gateway's frontend service) is pushed.

## Out of scope

- No speech, UI helper process, multiple engines, streaming segmentation, word lists, symbol settings or status tray.
- `protocol/` is not changed. The protocol is a subset of the full version; field numbers and names match the full version.
