# Qingjian backend (backends/qingjian, prototype)

Pinshuo mini's Qingjian backend. It uses [`qingjian-core`](https://github.com/qingjian-team/qingjian) (the platform-independent core of the Qingjian input method, in Rust) to drive whole-sentence input, abbreviated pinyin, error correction and learning. It declares only the pinyin capability (`feature.pinshuo.dev/pinyin`) and does not declare exclusivity. Speech and vocabulary RPCs always return `UNIMPLEMENTED`.

This is a **prototype**: it shows that swapping in a completely different engine family can work with Pinshuo's engine protocol; it is not a finished product. Known gaps are listed below.

## How it is wired

- The protocol layer (gRPC service, sessions, candidate snapshots, result codes) reuses the `backends/wanxiang` library directly; this backend only implements its `Ime` interface (`src/ime.rs`):
  - One `Engine` per process (the dictionary and learned data exist only once). Each Pinshuo session is one `EngineSession`, which is swapped in with `swap_session` before each operation and swapped out after it. `Engine` is `Send` but not `Sync`, so the whole thing sits under one lock.
  - Selection turns off `hold_selections`: when the candidate is shorter than the input (`kaifazhe` selects "开发"), Qingjian returns the selected text immediately and the remaining pinyin stays in its buffer, which is exactly the "partial selection commits on the spot" the Pinshuo protocol wants. So `sel_start` is always 0, and the Wanxiang backend's "extract the selected text, clear, replay the remaining pinyin" path is not needed.
  - Enter commits the raw pinyin (`take_raw`); Esc clears without committing; backspace is handled by Qingjian (with no composition it is handed back to the application).
  - Up to 100 candidates are fetched, and the page size reports 5. Pinyin, candidates and committed text are not logged.
- Engine identifier `qingjian`, socket `qingjian.sock`. mini connects only one pinyin backend at a time; to use this one, register it in the Gateway config (see `deploy/README.md`).

## License

Qingjian Core is GPL-3.0-or-later. This backend links it, so **this binary and image are distributed under GPL-3.0-or-later**; the adapter code itself (`src/`, `tests/`) is also provided under GPL-3.0-or-later. Therefore:

- It is a **separate Cargo workspace** (`Cargo.toml` has its own `[workspace]`), not part of the root workspace (Apache-2.0). Building and testing the root workspace does not pull in Qingjian (the root `Cargo.toml`'s `exclude` lists `backends/qingjian` and `backends/qingjian-src`).
- The Qingjian source is not in this repository: during the build it is checked out per `QINGJIAN_REF` to `backends/qingjian-src` (ignored).
- Released images must include the license text (in the image at `/usr/share/licenses/pinshuo-backend-qingjian/`) and provide the corresponding source (the commit named by `QINGJIAN_REF`, plus this directory). Check each item against `docs/compliance/open-source-pinyin-samples.md` before release.
- Qingjian states that its license is incompatible with the rime-ice dictionary, so do not put the rime-ice dictionary into Qingjian.

## Build and test

On the host, only podman is needed (Qingjian requires Rust 1.100, which Fedora 45 ships):

```bash
# Fetch the Qingjian source (requires network; QINGJIAN_GIT_URL can be set to a mirror or a local clone)
backends/qingjian/scripts/fetch-qingjian.sh

# Build the image (the Containerfile fetches the source again)
podman build -f backends/qingjian/Containerfile -t pinshuo-mini-backend-qingjian:local .

# Adapter tests: fetch the source and run cargo test --locked in the toolchain container (CI's backends-extra job runs the same command)
backends/qingjian/tests/run-in-container.sh test
```

## Run and dictionaries

The image bundles only the **sample dictionary** from the Qingjian repository (very small, enough for demos and tests). For real use, fetch the real dictionary: Qingjian's `tools/release/dicts-fetch.py` downloads `.qj` files from its dictionary repository. Place them in a host directory and mount it read-only at `/data` in the container:

```bash
podman run --rm -v /run/user/1000/pinshuo:/run/pinshuo -v /path/to/dicts:/data:ro \
  pinshuo-mini-backend-qingjian:local --listen unix:/run/pinshuo/qingjian.sock --dict /data/dict.qj
```

| Parameter | Default | Description |
| --- | --- | --- |
| `--listen` | required | `unix:/absolute path` or `tcp:127.0.0.1:port` |
| `--engine-id` | `qingjian` | engine identifier written into the capability declaration |
| `--dict` | `/usr/share/pinshuo/qingjian/dict.tsv` | dictionary, `.qj` or `.tsv` |

The socket is used only once it is registered in the Gateway config (mini does not register it automatically); see `deploy/gateway.qingjian.example.toml`.

## Known gaps

- **No learning is persisted**: user word frequencies and personal n-grams exist only in process memory and are lost on restart (Qingjian's `FrequencyLearner` can persist to disk, but it is not wired up yet).
- **No local neural re-ranking and no cloud association**: Qingjian's whole-sentence neural re-ranking (including the 章·通变 and 知意 features) and cloud association are not wired up; only the dictionary, whole sentences and error correction are.
- **Only lowercase letters, backspace, Esc and Enter are handled**: English mode, punctuation, auxiliary codes, double pinyin and the nine-key layout are not exposed to the Pinshuo protocol.
- **No `consumed_lens`**: candidates do not report how many pinyin letters they consume. mini has no concurrent multi-backend setup, so this is not needed yet; add it when multi-path fusion is needed.
- **No latency or quality data for the real dictionary**; there are only behavior tests on the sample dictionary.
