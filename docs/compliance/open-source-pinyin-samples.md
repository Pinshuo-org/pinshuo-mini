# License review of the open-source pinyin samples

The open-source pinyin backends that mini brings in (Rime-ice, Rime-frost, Qingjian, libime; chosen in decision 0031 / ADR 0031 of the full version; this document does not reference the full version's repository). The data and code are **not put in the image or the repository** (unless stated otherwise). This document only records what must be checked before a release.
License information was checked on 2026-12-11 against each project's current repository; re-check before a release.

| Sample | Engine / data | License | Where it is in Pinshuo | Notes |
| --- | --- | --- | --- | --- |
| Rime-ice `rime-ice` | Data (Rime scheme and dictionary) | GPL-3.0 | The user obtains it; mounted at runtime; not in the image | Qingjian states that it is incompatible with Qingjian's GPL-3.0-or-later (Rime-ice is GPL-3.0 only), so do not put the Rime-ice dictionary in the Qingjian backend image |
| Rime-frost `rime-frost` | Data | GPL-3.0 | Same as above | Same as above |
| Wanxiang `rime-wanxiang` | Data | CC-BY-4.0 (as shown on GitHub) | Same as above | Its license differs from Rime-ice and Rime-frost; when the three coexist, attribute and explain each separately |
| `librime` | Engine | BSD-3-Clause | A distribution package installed in the Wanxiang backend image | |
| Qingjian `qingjian` | Engine (Rust) | GPL-3.0-or-later | `backends/qingjian`, separate workspace; the image is distributed under GPL-3.0-or-later | Ship the license text and provide the corresponding source (`QINGJIAN_REF` plus the adapter code). The project name and logo are not covered by the code license; do not use its logo in the image or the UI |
| `libime` | Engine (C++), plus Fedora's `libime-data` (system dictionary `sc.dict`, language model `zh_CN.lm`) | LGPL-2.1-or-later (`libime-data`: see the license statement in the distribution package) | `backends/libime`, separate workspace; the image installs the distribution's `libime` and `libime-data` packages, dynamically linked, unmodified, not statically linked, no bundled data | Dynamic linking does not spread the license; the adapter code stays Apache-2.0. The image carries the libime license text (the distribution package ships `/usr/share/licenses/libime*`). If it is changed to static linking, or libime is modified, provide a way to relink and the corresponding source. Re-check the `libime-data` dictionary license against its package metadata before a release |

The Qingjian sample dictionary bundled in the image comes from the `assets/sample/` of the Qingjian repository. It is under that project's GPL-3.0-or-later and is only for demonstration and testing.

## When publishing to GHCR

The `images` job of `release.yml` also pushes the Qingjian and libime images to GHCR (`pinshuo-mini-backend-qingjian`, `pinshuo-mini-backend-libime`).

- The Qingjian image is distributed under GPL-3.0-or-later; the `org.opencontainers.image.licenses` label is `GPL-3.0-or-later`. Inside the image, `/usr/share/licenses/pinshuo-backend-qingjian/` contains `LICENSE` (the GPL text of Qingjian) and `SOURCE` (the corresponding source: Qingjian's commit and this repository's `backends/qingjian`). The corresponding source must remain available: Qingjian's commit is pinned in `QINGJIAN_REF`, and this repository's version tag matches the image's version tag.
- The libime image's label is `Apache-2.0 AND LGPL-2.1-or-later AND MIT AND LicenseRef-Callaway-BSD`. It installs Fedora 45's `libime` and `libime-data` 1.1.18; the license metadata of both packages is `LGPLv2+ AND MIT AND BSD` (checked with `rpm -q` in the image on 2026-12-12). The specific BSD variant is not given in the package metadata, so the label uses Callaway's name. Linking is dynamic, and the license texts are in the image at `/usr/share/licenses/libime/` (including `LGPL-2.1-or-later.txt`). Re-check after upgrading the base image or the `libime` version.
- Rime-ice and Rime-frost do not get images: they are the Wanxiang backend with different data, and the data (GPL-3.0) stays only on the user's machine.
- A new package is private after its first push; it must be changed to public manually in the organization settings (see `docs/development.md`).
