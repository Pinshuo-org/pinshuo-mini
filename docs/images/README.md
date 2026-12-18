# Images

Diagrams used in the README and `docs/architecture.md`. Each diagram has a Chinese (`*.zh.avif`) and an English (`*.en.avif`) version, in AVIF format.

| File | Content | Used in |
| --- | --- | --- |
| `mini-cover` | Cover: pinyin only, one backend, frontend ↔ Gateway ↔ backend | Share previews |
| `mini-overview` | The five-layer call chain in the README's "Structure" section | README |
| `mini-install-flow` | The four things the one-command script does, in order | README |
| `mini-architecture` | Architecture diagram | `docs/architecture.md` §1 |
| `mini-startup` | Startup: capability discovery and health checks | `docs/architecture.md` §2.1 |
| `mini-typing` | Typing: one complete input | `docs/architecture.md` §2.2 |
| `mini-reset` | Focus loss and application reset | `docs/architecture.md` §2.3 |
| `mini-fallback` | Backend failure: fallback and recovery | `docs/architecture.md` §2.4 |
| `mini-states` | Frontend states | `docs/architecture.md` §3 |

The Pinshuo.Docs site (`src/assets/mini/`) keeps copies of the same set of images; when an image changes, update both.

## Regenerating

The images are drawn in the "cutaway" style of the `epic-infographics` skill: each `mini-*.mjs` under `src/` generates both the Chinese and English HTML, the skill's check script runs a preflight, the pages are rendered to PNG, and the PNG is converted to AVIF. PNG is only an intermediate product and is not committed.

```bash
cd docs/images/src
npm install                      # only needs sharp
export EPIC_SKILL=<epic-infographics skill directory>   # playwright and chromium must be installed
./make.sh mini-architecture wide 1920   # presets: wide 1920, square 1080, og 1200
```

`mini-overview` uses `square 1080`, `mini-cover` uses `og 1200`, and the rest use `wide 1920`. When the content of `docs/architecture.md` or `protocol/` changes, the matching images must change too; the images do not show whether something was verified on a real desktop.
