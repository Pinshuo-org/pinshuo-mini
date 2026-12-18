# Pinshuo mini

English · [简体中文](README.zh-CN.md)

Pinshuo mini is a Chinese pinyin input method for Linux and Windows. It uses Wanxiang Pinyin and shows suggestions in the input method's candidate window. Choose mini if you want to type Chinese with pinyin and don't need voice dictation.

## Install on Linux

On x86_64 Fedora 44+, Debian 13+ or Ubuntu 26.04+, use the [release installer](https://github.com/Pinshuo-org/pinshuo-mini/releases) with fcitx5 or IBus. Make sure you can run Podman or Docker as your regular user. The script starts the background typing services, which include the Wanxiang dictionary, and installs the input method.

```bash
curl -fsSL https://github.com/Pinshuo-org/pinshuo-mini/releases/latest/download/pinshuo-mini.sh | bash -s -- install
```

### After installing: your first keystrokes

1. Log out and back in to reload fcitx5, or run `ibus restart` if you use IBus.
2. Add **Pinshuo mini** in your input method settings.
3. Switch to Pinshuo mini in a text box and type `nihao`. Look for `你好` in the candidates.

If no candidates appear, run `pinshuo-mini doctor`. To start the background services automatically at login, run `pinshuo-mini autostart on`.

## Install on Windows

1. Download `pinshuo-mini-<version>-windows-x86_64-setup.exe` from [Releases](https://github.com/Pinshuo-org/pinshuo-mini/releases) and run it. The installer is unsigned, so Windows may show a warning.
2. Start the background typing services separately using the [TCP deployment guide](deploy/README.md#tcp-version-for-the-windows-frontend). The installer alone cannot produce pinyin candidates.
3. Add Chinese (Simplified, China) to your Windows language list, then add **Pinshuo mini** under that language's keyboards. Switch to it and try typing `nihao`.

## More information

- [Install options, manual deployment and troubleshooting](deploy/README.md)
- [Distribution packages](packaging/README.md#how-users-install-it). The installer does not install the frontend on Arch.
- [Architecture](docs/architecture.md) and [development status](docs/development.md)
- [Report a problem](https://github.com/Pinshuo-org/pinshuo-mini/issues) or read the [contribution guide](CONTRIBUTING.md). For Linux installation problems, include the output of `pinshuo-mini doctor`.

## License

The Pinshuo mini code is Apache-2.0. See [LICENSE](LICENSE) and [NOTICE](NOTICE).

The Wanxiang Pinyin data bundled in the Wanxiang backend image (schema, dictionaries, Lua scripts, grammar model) comes from [amzxyz/rime_wanxiang](https://github.com/amzxyz/rime_wanxiang) and [amzxyz/rime-wanxiang-data](https://github.com/amzxyz/rime-wanxiang-data) and is licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/legalcode), separately from the code license. The attribution is in the image at `/usr/share/licenses/pinshuo-mini-wanxiang-data/NOTICE`. The data is unmodified except that the images in the schema package were removed.
