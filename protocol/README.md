# Protocol (`protocol/`)

Pinshuo mini has two contracts. Both are gRPC `.proto` files, independent of any language. The contract comes before the implementation: when a file here changes, the components and documentation that use it are updated in the same commit.

| Contract | Parties | Description |
| --- | --- | --- |
| [`client/client.proto`](client/client.proto) | Frontend ↔ Gateway | Sessions, capability snapshot, pinyin keys, paging, selection, reset |
| [`engine/engine.proto`](engine/engine.proto) | Gateway ↔ pinyin backend | Capability declaration, health check, pinyin keys, selection, reset, reading depth. The declaration format is described in [`engine/features.md`](engine/features.md) |

## Relationship to the full edition

These two are **subsets** of `protocol/client/client.proto` and `protocol/engine/engine.proto` in the full edition [Pinshuo](https://github.com/Pinshuo-org/pinshuo):

- The package names (`pinshuo.client.v1`, `pinshuo.engine.v1`), field numbers, enum values, rpc names and message types match the full edition item by item. A mini backend can therefore connect to a full-edition Gateway, and the mini Gateway can serve a full-edition frontend; only the features the latter does not need are absent here.
- Removed parts always keep their numbers and names as `reserved`. They are not reused, so when they are added back, the original numbers are used.

Mini only does pinyin and connects only one pinyin backend, so the following were removed:

| Removed | Reason |
| --- | --- |
| Speech: `Speech*`, `SessionEvents`, multi-engine speech, `SetVocabulary` | No speech support |
| Multiple pinyin backends: `CandidatePage`'s `sources`, `lanes`, `preferred`, `PinyinKeyRequest.pinyin_engines` | No multi-backend support |
| `PinyinResolve*`, `PinyinEvents`, `WatchStatus` | Streaming segmented input and event push are not done yet; a lost composition is delivered only through `composition_lost` in the next key or selection result |
| Input context `InputContext` | Only affects candidate re-ranking, and mini has no re-ranking |
| Resource usage and hosting mode | Only used for tray display |

## Evolution rules

- Never reuse a field number. When a field is removed, keep its number and name as `reserved`.
- New fields are always optional; callers must not depend on a new field always being present.
- Incompatible changes go into a new `v2` package, not into `v1`.
- Pinyin input content (`commit_text`, `preedit`, `texts`) must not be written to logs.

## Verification

After changing a `.proto`, compile it with `protoc`, and compare field numbers, names and types with the full edition; there must be no inconsistencies.
