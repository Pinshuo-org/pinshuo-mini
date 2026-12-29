# Architecture and interaction

The component relationships of Pinshuo mini and the call flow of one keystroke. The diagrams are finished AVIF images (in [`images/`](images/README.md); the Chinese versions are in the same directory). The Mermaid source is kept in a collapsed block under each diagram; change both together when the content changes.

Switching backends (Rime-ice, Rime-frost, Qingjian, libime) only changes which backend is registered in the Gateway config. The Gateway and the protocol stay the same; see [`deploy/README.md`](../deploy/README.md#switching-backends).

Sources: `protocol/`, `gateway/src/frontend/pinyin.rs`, `gateway/src/route.rs`, `frontends/core/README.md`, `deploy/compose.yaml`. When these change, this document must be updated.

## 1. Architecture diagram

![Architecture: components of the frontend, Gateway and backend](images/mini-architecture.en.avif)

<details>
<summary>Mermaid source (change it together with the diagram above)</summary>

```mermaid
flowchart LR
    subgraph desk["User's desktop (host)"]
        APP["Application<br/>text box"]
        subgraph fw["Input method framework (built into each platform; candidates use the framework's own candidate window)"]
            direction TB
            FIBUS["IBus<br/>ibus-daemon"]
            FFCITX["fcitx5"]
            FTSF["Windows TSF"]
        end
        subgraph fe["Pinshuo mini frontend (one adapter per framework, one shared core)"]
            direction TB
            AIBUS["IBus adapter<br/>frontends/ibus (M5, done)"]
            AFCITX["fcitx5 adapter<br/>frontends/fcitx5 (M5b, done)"]
            ATSF["TSF adapter<br/>frontends/tsf (M5c, done, verified on the Windows runner)"]
            CORE["Frontend core (framework-independent)<br/>frontends/core<br/>PinyinController + gRPC client"]
        end
        CLI["pinshuo-cli<br/>tools/pinshuo-cli<br/>(for testing and smoke tests only)"]
    end

    subgraph ctr["Container orchestration deploy/compose.yaml (rootless podman)"]
        GW["Gateway<br/>gateway/<br/>sessions / composition state / paging / routing / health checks / fallback"]
        BE["Pinyin backend (one at a time)<br/>default Wanxiang backends/wanxiang<br/>alternatives: Rime-ice, Rime-frost, Qingjian, libime<br/>EngineService"]
        RIME["librime<br/>hand-written FFI"]
        DATA[("Wanxiang scheme data<br/>read-only mount")]
        USER[("wanxiang-user volume<br/>build/ and user dictionary")]
    end

    PROTO["protocol/<br/>client.proto / engine.proto<br/>code generated in crates/pinshuo-proto"]

    APP <-->|"keys / commit / pre-edit"| fw
    FIBUS <-->|"IBus protocol"| AIBUS
    FFCITX <-.->|"fcitx5 plugin interface"| AFCITX
    FTSF <-.->|"TSF interface"| ATSF
    AIBUS --> CORE
    AFCITX -.-> CORE
    ATSF -.-> CORE
    CORE -->|"ClientService (gRPC)<br/>gateway.sock"| GW
    CLI -->|"ClientService (gRPC)<br/>gateway.sock"| GW
    GW -->|"EngineService (gRPC)<br/>&lt;backend id&gt;.sock"| BE
    BE --> RIME
    RIME --- DATA
    RIME --- USER

    PROTO -.defines.- GW
    PROTO -.defines.- BE
    PROTO -.defines.- CORE
```

</details>

Key points:

| Boundary | Protocol | Transport | Notes |
| --- | --- | --- | --- |
| Frontend ↔ Gateway | `pinshuo.client.v1.ClientService` | Unix socket `gateway.sock` (on Windows, a loopback TCP port on the host; see `deploy/compose.tcp.yaml`) | Sessions, capability snapshots, keys, paging, picking, reset. Business errors go in the response's `error`, not in gRPC status |
| Gateway ↔ backend | `pinshuo.engine.v1.EngineService` | Unix socket `<backend id>.sock`, by default `wanxiang.sock` (TCP is also possible) | Capability declaration, health checks, keys, picking, reset |
| Backend ↔ input method | `librime` C API | In-process FFI | Drives the Wanxiang scheme |

Each framework's adapter only handles the framework side. Event mapping, and the interfaces an adapter must implement (`UiHost`, `PinyinHost`), are described in `frontends/core/README.md`:

| Framework | Platform | Adapter | Candidate display | Connects to Gateway | Status |
| --- | --- | --- | --- | --- | --- |
| IBus | Linux | `frontends/ibus` | `IBusLookupTable` | Unix socket | Done (end to end in a container; not verified on a real desktop) |
| fcitx5 | Linux | `frontends/fcitx5` | fcitx5's own candidate window | Unix socket | Done (integration tests pass in a container; not verified on a real desktop) |
| InputMethodKit | macOS | `frontends/macos` | System `IMKCandidates` panel | Loopback TCP (see `deploy/macos/pinshuo-mini.sh`) | In progress (logic tests pass; basic typing works on an arm64 Mac; not in the diagrams on this page) |
| TSF | Windows | `frontends/tsf` | GDI candidate window drawn by the DLL | Loopback TCP (through the proxy process) | Done (Linux tests, pipe tests and desktop end-to-end pass on the Windows runner; requires zh-CN in the language list; not verified on a personal Windows desktop) |

The two sockets live in the same host directory (`PINSHUO_RUN_DIR`, by default `$XDG_RUNTIME_DIR/pinshuo-mini`), which is mounted into both containers. The frontend and the command-line client on the host connect to the Gateway through `gateway.sock` in that directory. No port mapping.

Responsibilities of each part:

| Part | Responsible for | Not responsible for |
| --- | --- | --- |
| Adapter (one per framework) | Framework key, focus, reset and mouse-click events; filters key releases and keys with Ctrl, Alt, Super or Shift; hands pre-edit, candidates and commit to the framework | Composition state, paging, any protocol detail |
| Frontend core (shared by all frameworks) | Key dispatch, keysym-to-virtual-key conversion, session IDs, calls with deadlines, failure handling | Any framework type |
| Gateway | Sessions, composition state, candidate paging (5 per page) and highlighting, handling of space, number, paging and arrow keys, backend registration and health checks, fallback on timeout, reconnect after disconnect | Pinyin conversion |
| Wanxiang backend | Converting letters, backspace, Esc and similar keys; returning the full candidate table; picking | Paging, sessions |

## 2. Interaction diagrams

### 2.1 Startup: capability discovery and health checks

![Startup: capability discovery and health checks](images/mini-startup.en.avif)

<details>
<summary>Mermaid source (change it together with the diagram above)</summary>

```mermaid
sequenceDiagram
    autonumber
    participant GW as Gateway
    participant BE as Wanxiang backend

    Note over GW: Read gateway.toml, register backend wanxiang
    loop On connection failure, back off and reconnect (starts at 200 ms, doubles each time, capped at 5 s)
        GW->>BE: Connect (timeout 1 s)
    end
    GW->>BE: GetCapabilities
    BE-->>GW: protocol version, engine ID, pinyin capability declaration
    Note over GW: Exactly one backend declares pinyin and its major version is compatible<br/>route to it; otherwise pinyin is unavailable
    loop Every 1 s
        GW->>BE: GetHealth
        BE-->>GW: ready / degraded / unavailable + reason
    end
```

</details>

### 2.2 Typing: one complete input (type `ni`, pick and commit)

All frameworks follow the same path. The "input method framework" in the diagram is IBus or fcitx5 on Linux, and TSF on Windows. The "framework key callback" is `process_key_event` in IBus; the other frameworks have their own callbacks.

![Typing: one complete input, typing ni then picking and committing](images/mini-typing.en.avif)

<details>
<summary>Mermaid source (change it together with the diagram above)</summary>

```mermaid
sequenceDiagram
    autonumber
    actor U as User
    participant APP as Application
    participant FW as Input method framework<br/>(IBus / fcitx5 / TSF)
    participant IB as Pinshuo mini frontend<br/>adapter + core
    participant GW as Gateway
    participant BE as Wanxiang backend

    Note over IB,GW: Nothing happens on focus; composition starts with the first letter
    U->>APP: press n
    APP->>FW: key
    FW->>IB: framework key callback (n)
    IB->>GW: OpenSession (frontend ID ibus)<br/>opened lazily on the first key
    GW-->>IB: session ID
    IB->>GW: PinyinKey(session, VK_N)
    GW->>BE: PinyinKey(n, page size 5)
    BE-->>GW: COMPOSING + pre-edit + full candidate table + snapshot
    Note over GW: Save composition, full table and highlight<br/>return only page 1
    GW-->>IB: COMPOSING + pre-edit + page 1 (5 items)
    IB->>FW: update pre-edit and candidates (framework's own candidate window)
    IB-->>FW: return "consumed"

    U->>APP: press i
    APP->>FW: key
    FW->>IB: framework key callback (i)
    IB->>GW: PinyinKey(VK_I)
    GW->>BE: PinyinKey(i)
    BE-->>GW: COMPOSING (ni)
    GW-->>IB: COMPOSING

    alt press space, or digit 1 to 5
        U->>APP: press space / digit
        APP->>FW: key
        FW->>IB: framework key callback
        IB->>GW: PinyinKey(space or digit)
        Note over GW: space, digits, paging and arrow keys are handled only in the Gateway<br/>page index is converted to a full-table index
        GW->>BE: PinyinSelect(full-table index, snapshot)
        BE-->>GW: COMMITTED + commit_text
        GW-->>IB: COMMITTED + commit_text
        IB->>FW: commit text (commit first, refresh after)
        IB->>FW: clear pre-edit and candidates
    else press PgDn
        IB->>GW: PinyinKey(VK_NEXT)
        Note over GW: paging only; no backend call
        GW-->>IB: COMPOSING + page 2
    else press Esc
        IB->>GW: PinyinKey(VK_ESCAPE)
        GW->>BE: PinyinKey(Esc)
        BE-->>GW: CANCELLED
        GW-->>IB: CANCELLED
        IB->>FW: clear pre-edit, no commit
    end
```

</details>

Keys not handled by pinyin: with no composition, space, digits, paging and arrow keys, and any key pressed with a modifier, return `UNHANDLED` and the key goes back to the application. Mouse clicks on candidates use `PinyinSelect` (page index).

### 2.3 Focus loss and application reset

![Focus loss and application reset](images/mini-reset.en.avif)

<details>
<summary>Mermaid source (change it together with the diagram above)</summary>

```mermaid
sequenceDiagram
    participant IB as Pinshuo mini frontend<br/>core controller
    participant GW as Gateway
    participant BE as Wanxiang backend

    alt Application resets the input box (session kept)
        IB->>GW: PinyinReset (if a composition exists)
        GW->>BE: PinyinReset
    else Focus lost / input method switched / destroyed
        IB->>GW: PinyinReset (if a composition exists)
        GW->>BE: PinyinReset
        IB->>GW: CloseSession
        Note over GW: remove from the session table first, then release the backend hold
    end
```

</details>

### 2.4 Backend failure: fallback and recovery

![Backend failure: fallback and recovery](images/mini-fallback.en.avif)

<details>
<summary>Mermaid source (change it together with the diagram above)</summary>

```mermaid
sequenceDiagram
    autonumber
    participant IB as Pinshuo mini frontend
    participant GW as Gateway
    participant BE as Wanxiang backend

    Note over IB,BE: Composing "ni"
    BE--xGW: connection dropped / request timeout (500 ms)
    Note over GW: pinyin capability becomes unavailable<br/>composition is dropped, "to be told" recorded
    IB->>GW: PinyinKey(next key)
    GW-->>IB: error = CAPABILITY_UNAVAILABLE
    IB->>IB: clear pre-edit, key goes back to the application

    loop Backoff reconnect + health checks
        GW->>BE: reconnect / GetHealth
    end
    Note over GW: backend recovers, capability is available again

    IB->>GW: PinyinKey(letter)
    GW->>BE: PinyinKey
    BE-->>GW: COMPOSING
    GW-->>IB: COMPOSING + composition_lost = true
    Note over IB: the first successful response carries composition_lost once<br/>the frontend uses it to confirm the old composition is gone and clears the old pre-edit

    Note over IB,GW: While pinyin is unavailable, OpenSession returns<br/>CAPABILITY_UNAVAILABLE right away without opening a session; the frontend retries later
```

</details>

If the backend restarts between two frontend calls, and faster than the health-check interval, the Gateway does not record a disconnect. So when a session is entered and a composition exists, the Gateway first runs a `GetHealth` probe and compares the connection generation; if it finds the connection was rebuilt, it treats the composition as lost.

## 3. Frontend states

![Frontend states: idle and composing](images/mini-states.en.avif)

<details>
<summary>Mermaid source (change it together with the diagram above)</summary>

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Composing: letter key (COMPOSING)
    Idle --> Idle: other key (UNHANDLED, back to the application)
    Composing --> Composing: letter / backspace / paging / arrows (COMPOSING)
    Composing --> Idle: space or digit picks (COMMITTED, commit first)
    Composing --> Idle: Esc (CANCELLED)
    Composing --> Idle: focus lost / application reset
    Composing --> Idle: CAPABILITY_UNAVAILABLE (composition lost, key returned)
```

</details>

## 4. Parts not drawn

- The fcitx5 (M5b) and Windows TSF (M5c) adapters are implemented; the dashed lines in the diagrams mark paths not yet verified on a real desktop. They reuse the same frontend core, the interaction diagrams apply equally to all three, and the differences lie only in the interface between the adapter and the framework, the candidate window, and how the Gateway is reached.
- TSF has one more layer: the DLL depends only on system libraries and hands keys over a named pipe to a proxy process, one per user; the frontend core and the gRPC client run in the proxy.
- Windows connecting to the Gateway: when the container listens on `127.0.0.1`, the host cannot connect through the port mapping, so the Gateway has the extra config item `allow_non_loopback`, and `deploy/compose.tcp.yaml` has the container listen on `0.0.0.0:7001` and maps the port only to the host's `127.0.0.1` (the frontend protocol has no authentication, so it must not be exposed to other addresses). On Linux, the host ran the five smoke-test steps over loopback TCP; on Windows, port forwarding in podman and the TSF proxy connecting to the Gateway in the container have not been verified yet.
- Voice, multi-backend fusion, the event stream (`PinyinEvents`) and the UI helper process are not part of mini; see `protocol/README.md`.
- Privacy: pinyin, pre-edit, candidates and committed text are not written to the logs of any component.
</content>
