# Engine declaration: versions, labels, annotations and features (mini subset)

A backend uses `GetCapabilities` to declare what it is and what it can do. The format is the same as the full-edition Pinshuo `protocol/engine/features.md`; this file keeps only the parts mini uses. A new capability is just a new key; `engine.proto` does not change.

## Declaration structure

`GetCapabilitiesResponse`:

| Field | Meaning |
| --- | --- |
| `protocol` | `ProtocolVersion{major, minor}`, the protocol version the backend implements |
| `engine_id` | Engine identifier, used for configuration and logs (required) |
| `engine_version` | The backend's own version, free-form, only for display and troubleshooting |
| `labels` | Identity and classification, e.g. `pinshuo.dev/kind: ime` |
| `annotations` | Features and parameters, e.g. `feature.pinshuo.dev/candidate-depth: "1"` |

The declaration stays unchanged for the whole life of a backend process. To change it, restart the backend; the Gateway reads it again after it reconnects.

## Versions

- A different `protocol.major` means an incompatible protocol: the Gateway does not route to a backend whose `major` differs from its own.
- `protocol.minor` is only recorded for reference and troubleshooting, and **does not take part in compatibility decisions**. What can actually be used is determined by the features in the annotations.
- The current value is `major = 1`.

## Key format

`[prefix/]name`. **Keys must have a prefix**; a key without one is invalid.

- Prefix: a lowercase domain name, at most 253 characters in total. Name: lowercase letters, digits, `-` and `.`, starting and ending with a letter or digit, at most 63 characters.
- Value: a string, at most 256 bytes. The labels and annotations tables together must not exceed 16 KiB.
- `pinshuo.dev` and `*.pinshuo.dev` are reserved for the project.

| Prefix | Placed in | Meaning |
| --- | --- | --- |
| `pinshuo.dev/` | Labels | Identity and classification |
| `feature.pinshuo.dev/` | Annotations | Feature. The value is a **revision number** (a positive integer, decimal) |
| `param.pinshuo.dev/` | Annotations | Parameter of a feature |

## Rules for reading a declaration (Gateway)

1. **Unknown keys are always ignored**: no error, and the backend is not rejected.
2. A feature is used only if its **revision number is the one the reader knows**; otherwise it is treated as not declared.
3. A missing `protocol` is treated as `major = 0`, that is, incompatible.
4. Capabilities must not be inferred from `engine_id`, the container name or the directory name.

## Rules for writing a declaration (backend)

1. Declare only the features that are really implemented. Once declared, the matching rpc must be implemented.
2. For an optional feature that is not declared, the matching rpc returns gRPC `UNIMPLEMENTED` (the Gateway will not call it).
3. Fill in `engine_id` and `engine_version`; the labels must include at least `pinshuo.dev/kind`.

## Registered features

All revision numbers are `1`. The full key name is `feature.pinshuo.dev/<name>`.

| Name | Meaning | RPCs it gates |
| --- | --- | --- |
| `pinyin` | Pinyin input (required for the mini backend) | `PinyinKey`, `PinyinSelect`, `PinyinReset` |
| `candidate-depth` | Accepts reading depth | `PinyinCandidates` |

The full edition also has `speech`, `exclusive`, `speech-level`, `vocabulary` and `resource-usage`. Mini does not use them and must not declare them.

## Registered labels

| Key | Value | Meaning |
| --- | --- | --- |
| `pinshuo.dev/kind` | `ime` | Input method backend |
