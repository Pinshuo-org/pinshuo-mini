# libime backend (backends/libime, prototype)

Pinshuo mini's libime backend. It drives whole-sentence pinyin with [`libime`](https://github.com/fcitx/libime) (the engine library of fcitx5's pinyin input method, C++), declares only the pinyin capability (`feature.pinshuo.dev/pinyin`), and does not declare exclusivity. Speech and vocabulary RPCs always return `UNIMPLEMENTED`.

This is a **prototype**: it shows that swapping in a C++ engine and a completely different data source can work with Pinshuo's engine protocol. Known gaps are listed below.

## How it is wired

- The protocol layer (gRPC service, sessions, candidate snapshots, result codes) reuses the `backends/wanxiang` library directly; this backend only implements its `Ime` interface (`src/ime.rs`).
- libime only has a C++ interface, so there is a very thin C++ shim, `cpp/shim.cpp`: it wraps "load the dictionary and language model, create a context, input letters, backspace, get the pre-edit and candidates, select" as C functions, and no function lets an exception cross the boundary. `build.rs` compiles it with `cc`, and the Rust side (`src/ffi.rs`) is a safe wrapper.
- One `PinyinIME` per process (the system dictionary `sc.dict`, the language model `zh_CN.lm`, and the in-memory input history), and one `PinyinContext` per Pinshuo session. libime is not thread-safe, so all access is under one lock.
- Partial selection: libime keeps the selected text at the start of the pre-edit (as librime does), so `sel_start` reports the byte count of the selected text, and the protocol layer commits the selected text on the spot, clears, and replays the remaining pinyin. When the whole segment is selected, this layer calls `learn()`, clears, and hands the whole sentence to the commit.
- The pre-edit uses the pinyin segmentation form (`ni hao`), and the protocol layer replaces the spaces with apostrophes. Enter commits the raw pinyin; Esc clears without committing.
- Up to 100 candidates are fetched, and the page size reports 5. Pinyin, candidates and committed text are not logged.
- Engine identifier `libime`, socket `libime.sock`. mini connects only one pinyin backend at a time; to use this one, register it in the Gateway config (see `deploy/README.md`).

## License

libime is LGPL-2.1-or-later. This backend **dynamically links** the distribution's `libime` package, does not modify it, and does not link it statically, so the adapter code (`src/`, `cpp/`, `tests/`) remains Apache-2.0, and the image carries the license text shipped with the distribution package.

- It is a **separate Cargo workspace** (`Cargo.toml` has its own `[workspace]`, and the root `Cargo.toml`'s `exclude` lists it). The reason is the build, not the license: the C++ shim needs `libime-devel` and `fcitx5-devel`, which the host may not have. Without those two development packages it builds in "no-engine" mode, and the health status reports the missing dependency.
- The data in the image (`sc.dict`, `zh_CN.lm`) comes from Fedora's `libime-data` package and is not in this repository. Its license follows the package metadata; check it against `docs/compliance/open-source-pinyin-samples.md` before release.
- If it is later changed to static linking, or libime itself is modified, a way to relink and the corresponding source must be provided.

## Build and test

On the host, only podman is needed:

```bash
# Build the image
podman build -f backends/libime/Containerfile -t pinshuo-mini-backend-libime:local .

# Adapter tests: run in the toolchain container (CI's backends-extra job runs the same command); if "skipped:" appears in the output, the run fails
backends/libime/tests/run-in-container.sh test
```

When libime development packages or data are missing (for example, running a plain `cargo test` on the host), the adapter tests print "skipped:" and pass; this does not count as verified. `run-in-container.sh test` fails if "skipped:" appears in the output.

Gateway smoke test: start the `libime` profile per [`deploy/README.md`](../../deploy/README.md#switching-backends), then type pinyin with `pinshuo-cli`. mini does not have the full version's `pinshuo-probe`.

## Run and parameters

| Parameter | Default | Description |
| --- | --- | --- |
| `--listen` | required (the image default is `unix:/run/pinshuo/libime.sock`) | `unix:/absolute path` or `tcp:127.0.0.1:port` |
| `--engine-id` | `libime` | engine identifier written into the capability declaration |
| `--dict` | `/usr/share/libime/sc.dict` | libime's binary system dictionary |
| `--lm` | `/usr/lib64/libime/zh_CN.lm` | libime's language model |

The socket is used only once it is registered in the Gateway config (mini does not register it automatically); see `deploy/gateway.libime.example.toml`. With compose, add `--profile libime`.

## Verified and known gaps

Verified (Fedora 45, libime 1.1.17):

- Adapter tests, 6 items (typing produces candidates, whole-segment selection commits, partial selection keeps the selected text, Enter commits the pinyin, backspace and Esc, independent sessions).
- The runtime image (about 277 MB) starts, and `pinshuo-probe --profile pinyin --strict` (the verification program of the full version) passes all 22 items. Idle container memory is on the order of 13 MB (a reading taken after startup; it grows once the dictionary is loaded, and it has not been observed over the long term).
- It builds in "no-engine" mode when the libime development packages are missing.

Gaps:

- **Learning is not persisted**: `learn()` only changes the input history in process memory; it is lost on restart, and there is no user dictionary file. libime's `UserLanguageModel` has `load`/`save`, which are not yet wired up.
- **Learning is shared across the whole process**: all sessions share one history; a multi-user setup must split instances per user.
- **Only lowercase letters, apostrophes, backspace, Esc and Enter are handled**: double pinyin, fuzzy pinyin, correction, auxiliary codes, association prediction (`PinyinPrediction`), English mode and punctuation are not exposed to the Pinshuo protocol.
- **No `consumed_lens`**: candidates do not report how many pinyin letters they consume. mini has no concurrent multi-backend setup, so this is not needed yet; add it when multi-path fusion is needed.
- **No latency or quality data**; there are only behavior tests and the probe.
- **The C++ shim is a small piece of code to maintain**: when libime is upgraded and its interface changes, the shim has to follow (it uses about ten methods of `PinyinContext`).
