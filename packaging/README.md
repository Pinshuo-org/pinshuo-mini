# Distribution packaging (`packaging/`)

Publishes the fcitx5 frontend (package `pinshuo-mini-fcitx5`) and the IBus frontend (package `pinshuo-mini-ibus`) to Linux package managers. There are four channels, and each one ships both frontend packages. The two packages can be installed together; install the one that matches your input method framework. The Gateway and the Wanxiang backend currently run in containers and are not packaged as system packages; [`deploy/pinshuo-mini.sh`](../deploy/README.md) installs the containers and the frontend package here with one command.

| Channel | Users | Files | Triggered by |
| --- | --- | --- | --- |
| Fedora COPR | Fedora | [`rpm/pinshuo-mini.spec`](rpm/pinshuo-mini.spec), [`../.copr/Makefile`](../.copr/Makefile), [`rpm/copr-srpm.sh`](rpm/copr-srpm.sh) | The `copr` job of `release.yml`, after a release |
| Arch AUR | Arch, Manjaro | [`arch/PKGBUILD`](arch/PKGBUILD), [`arch/PKGBUILD-ibus`](arch/PKGBUILD-ibus) (release versions); [`arch/PKGBUILD-git`](arch/PKGBUILD-git), [`arch/PKGBUILD-ibus-git`](arch/PKGBUILD-ibus-git) (follow main) | The `aur` job of `release.yml`, after a release (updates only the release versions) |
| APT repository | Debian 13+, Ubuntu 26.04+ | [`deb/debian/`](deb/debian), [`deb/build-deb.sh`](deb/build-deb.sh), the release tool's `apt-repo` | The `fcitx5-deb` build at release time; then the `apt-repo` job rebuilds and signs the repository |
| Launchpad PPA | Ubuntu 26.04+ (from resolute) | [`deb/debian/`](deb/debian), [`deb/build-ppa-source.sh`](deb/build-ppa-source.sh), the release tool's `upload-ppa` | The `ppa` job of `release.yml`, after a release: uploads a source package, which Launchpad builds |

The IBus package layout (engine, component file, icon) is defined only once, in [`ibus/install.sh`](ibus/install.sh); the rpm `%install`, the PKGBUILD `package()` and `debian/rules` all call it. The engine goes to `/usr/libexec/` on Fedora and to `/usr/lib/ibus-pinshuo-mini/` on Debian and Arch. The icon file name differs from the fcitx5 package's, so the two packages can be installed together without conflict.

Version numbers always come from the release tag `vX.Y.Z`. The `0.1.0` in `Cargo.toml` and CMake is only a placeholder; do not change it for a release.

## How users install it

```bash
# Fedora (COPR)
sudo dnf copr enable <COPR account>/<project name>
sudo dnf install pinshuo-mini-fcitx5      # fcitx5
sudo dnf install pinshuo-mini-ibus        # IBus

# Arch (AUR)
yay -S pinshuo-mini-fcitx5          # or pinshuo-mini-fcitx5-git
yay -S pinshuo-mini-ibus            # or pinshuo-mini-ibus-git

# Ubuntu 26.04+ (Launchpad PPA)
sudo add-apt-repository ppa:newbe36524/pinshuo-mini
sudo apt install pinshuo-mini-fcitx5      # or pinshuo-mini-ibus

# Debian 13+ / Ubuntu 26.04+ (APT repository; the URL follows the actual Pages address, see index.html)
curl -fsSL https://pinshuo-org.github.io/pinshuo-mini/pinshuo-archive-keyring.gpg | sudo tee /usr/share/keyrings/pinshuo-archive-keyring.gpg >/dev/null
echo "deb [signed-by=/usr/share/keyrings/pinshuo-archive-keyring.gpg] https://pinshuo-org.github.io/pinshuo-mini stable main" | sudo tee /etc/apt/sources.list.d/pinshuo.list
sudo apt update && sudo apt install pinshuo-mini-fcitx5    # or pinshuo-mini-ibus
```

After installing:

- fcitx5: restart fcitx5 (`fcitx5 -r`), then add "Pinshuo mini" to the input method list in the fcitx5 configuration (see [`frontends/fcitx5/README.md`](../frontends/fcitx5/README.md)).
- IBus: run `ibus restart`, then add "Pinshuo mini" (shown as "拼说mini" in a Chinese UI) in the system input method settings (see [`frontends/ibus/README.md`](../frontends/ibus/README.md)).

Both need the Gateway running.

## One-time setup (needs accounts and keys; a job without its keys is skipped)

These steps are done outside the repository; the code cannot do them for you.

### COPR

1. Log in at <https://copr.fedorainfracloud.org> with a Fedora account and create a project (for example `pinshuo/pinshuo-mini`). For Chroots, choose x86_64 for Fedora rawhide and the current and previous Fedora versions (aarch64 as needed).
2. Do not set "SRPM build dependencies" in the project (COPR's project and package settings have no such field): `.copr/Makefile` runs `dnf -y install git cargo rust tar xz rpm-build` itself. The `make_srpm` step needs the network to run `cargo vendor`; the later rpm build has no network and takes its dependencies from the vendor package. Keep "Other options" at their defaults (in particular, do not set Delete after days, and do not enable Enable internet access during builds).
3. Get the API configuration at <https://copr.fedorainfracloud.org/api/>, store the whole file content as the repository secret `COPR_CONFIG`, and store `owner/project` as the repository variable `COPR_PROJECT`.
4. Instead of `release.yml`, you can add an SCM package in COPR that points to this repository (type `git`, build method `make_srpm`, spec path `packaging/rpm/pinshuo-mini.spec`), and use its webhook to build automatically on push. This produces snapshot versions (release number `1.<commit count>.git<hash>`).

### AUR

1. Register an account at <https://aur.archlinux.org> and add an SSH public key to it.
2. Create the packages by hand the first time: `git clone ssh://aur@aur.archlinux.org/pinshuo-mini-fcitx5.git`, put `arch/PKGBUILD` (with the version and checksums generated by the release tool's `publish-aur --dry-run`) and `.SRCINFO` in it, then commit and push. The IBus package is the same (AUR package `pinshuo-mini-ibus`, also generated with `publish-aur --dry-run`). The `-git` packages are the same (rename `PKGBUILD-git` and `PKGBUILD-ibus-git` to `PKGBUILD`); they do not need updating for each version.
3. Store the private key as the repository secret `AUR_SSH_PRIVATE_KEY`. From then on, `release.yml` updates the packages at each release.

### APT repository

1. Generate a dedicated signing key (do not use a personal key). A passphrase-less key is recommended, or store the passphrase as a secret:

   ```bash
   gpg --batch --passphrase '' --quick-generate-key 'Pinshuo APT <noreply@pinshuo.hagicode.com>' rsa4096 sign never
   gpg --armor --export-secret-keys <fingerprint>      # store as the repository secret APT_GPG_PRIVATE_KEY
   ```

   If the key has a passphrase, store it separately as `APT_GPG_PASSPHRASE`. The public key is published by `apt-repo` together with the repository (`pinshuo-archive-keyring.gpg`). Changing the key makes every user re-import it, so keep the key safe for the long term.
2. In the repository settings → Pages, set Source to **GitHub Actions**.
3. The repository URL defaults to `https://pinshuo-org.github.io/pinshuo-mini`. To use your own domain, change `--base-url` in `release.yml` (this only affects the install instructions on the home page) and set the custom domain in Pages.

### Launchpad PPA

The PPA accepts **source packages**. Launchpad builds them on its own build machines for each Ubuntu series and signs the binary packages; users add it with `add-apt-repository`.

1. Register at <https://launchpad.net> and create a PPA (account page → Create a new PPA). On the account's OpenPGP keys page, enter the fingerprint of the signing key (Launchpad fetches the public key from the Ubuntu keyserver, then sends an encrypted email to confirm).
2. Generate and register a dedicated signing key (it can be different from the APT repository's key, but keep it safe for the long term):

   ```bash
   # Launchpad confirms keys by sending an encrypted email, so an encryption subkey is required (a signing-only key cannot be registered)
   gpg --batch --passphrase '' --quick-generate-key 'Pinshuo PPA <email registered on Launchpad>' rsa4096 cert never
   gpg --batch --passphrase '' --quick-add-key <fingerprint> rsa4096 sign never
   gpg --batch --passphrase '' --quick-add-key <fingerprint> rsa4096 encr never
   gpg --keyserver hkps://keyserver.ubuntu.com --send-keys <fingerprint>   # upload the public key to the Ubuntu keyserver first; Launchpad only takes the fingerprint and fetches the public key from there
   gpg --armor --export-secret-keys <fingerprint>      # store as the repository secret PPA_GPG_PRIVATE_KEY
   ```

   If the key has a passphrase, store it separately as the secret `PPA_GPG_PASSPHRASE`.
3. Sign Launchpad's Code of Conduct, otherwise uploads are rejected.
4. Repository variables (Settings → Variables): `PPA_TARGET` (for example `ppa:<your account>/pinshuo-mini`) and `PPA_SERIES` (series codenames, space-separated, for example `resolute`). If any of the three items (two variables and a secret) is missing, the `ppa` job is skipped.
5. The PPA's Change details page only lets you choose build architectures (the default amd64 is enough; arm64 has not been verified). You do not choose the series; the distribution name in the source package's changelog decides it.

Only choose series with Rust 1.92 or newer: the PPA source package adds `cargo (>= 1.92)` to `debian/control`. Older series (24.04, 25.04, 25.10) do not have a cargo this new, so the build fails on unmet dependencies; do not choose them either. fcitx5 needs 5.1.9 or newer; 26.04 has 5.1.19.

The source package version is `X.Y.Z-1~<series>N` (N is the revision number, default 1). The orig archive `pinshuo-mini_X.Y.Z.orig.tar.xz` contains `vendor/` (the result of `cargo vendor --locked`, because Launchpad's builds have no network). The orig for the same upstream version must be byte-identical, so after the first `ppa` job generates it, it is attached to the release, and re-uploads download the same file. To re-upload the same series and version, run `release.yml` manually, set `tag`, and increase `ppa_revision` by one.

## Verify locally (needs only podman; the builds need the network)

```bash
packaging/rpm/build-rpm.sh --version 0.1.0     # Fedora 45 container, two packages from one spec; the rpm build step has no network; checks the file list, installs both packages together, removes them
packaging/arch/test-in-container.sh release    # Arch container: makepkg, namcap, install, remove (git: PKGBUILD-git; ibus, ibus-git: the two IBus versions)
packaging/deb/build-deb.sh --version 0.1.0     # Debian 13 container: dpkg-buildpackage produces two debs, checks them, installs them together, removes them
packaging/apt/test-in-container.sh             # builds a repository from the debs of the previous step, then apt install in a clean container, following the instructions; a repository with an unknown key must be rejected
packaging/deb/build-ppa-source.sh --version 0.1.0 --series resolute   # Ubuntu 26.04 container: generates the PPA source package (orig includes vendor/), unsigned
packaging/deb/test-ppa.sh                      # the way Launchpad does it: unpacks the previous step's source package, installs build dependencies, builds without network, installs, smoke-tests, removes
# The next two commands use the release tool (repository Pinshuo-org/pinshuo-release-kit, cloned next to this repository; referred to below as $KIT)
$KIT/bin/release upload-ppa --ppa ppa:<account>/<name> --key <fingerprint> --dir packaging/dist/ppa --source pinshuo-mini --dry-run   # signs and has dput simulate the upload (remove --dry-run to really upload)
$KIT/bin/release publish-aur --version 0.1.0 --tarball packaging/dist/pinshuo-mini-0.1.0.tar.gz --work packaging/dist/aur \
    --package pinshuo-mini-ibus=packaging/arch/PKGBUILD-ibus --dry-run   # only generates PKGBUILD and .SRCINFO, does not push
```

All outputs are in `packaging/dist/` (ignored by `.gitignore`).

## Known limitations

- **Frontend packages only.** The Gateway and the Wanxiang backend have no system packages, so installing only the frontend package does not allow typing: you also need to start the containers from `deploy/`. For users to install everything with one command, the Gateway (pure Rust) and the backend (which needs librime and the Wanxiang data) would also have to be packaged, with a systemd user service. That is a separate piece of work.
- **Cannot enter the distributions' official repositories.** The build relies on `cargo vendor` or downloads dependencies over the network, and the protocol crate's `build.rs` uses the `protoc` binary bundled by `protoc-bin-vendored`. Fedora's and Debian's official repositories require the distribution's own Rust crates and the system `protoc`. COPR, AUR and the self-hosted APT repository are not subject to these limits.
- The redistribution license of the Wanxiang dictionary has not been checked; the packages do not contain the dictionary (it is in the backend container).
- **The PPA is verified only up to installation.** Version 0.4.0 on `ppa:newbe36524/pinshuo-mini` (resolute, amd64) was uploaded by `release.yml`; Launchpad built it successfully; and in a clean Ubuntu 26.04 container, installing with the commands from the README, checking files and libraries, the IBus smoke test and removal all passed. 26.10 (`stonking`) was built offline, installed and smoke-tested in an Ubuntu 26.10 container using the same method; `PPA_SERIES` already includes `stonking`, and uploads will happen from the next release. Typing has not been tested on an Ubuntu desktop with a GUI; arm64 has not been tested. Only series with Rust 1.92 or newer are supported, that is, 26.04 and later.
- **fcitx5 needs 5.1.9 or newer** (the interfaces the source uses; CMake checks this). Ubuntu 24.04 LTS only has 5.1.7, which neither builds nor installs, so the deb does not support it. The deb is built and tested on Debian 13. Ubuntu is supported from 26.04; usage of the APT repository on Ubuntu has not been tested in practice; arm64 is not built.
- **The IBus package has only been verified in containers.** The file list, install and removal, and library resolution all work; the component file points to the installed engine; and the engine starts under a real `ibus-daemon` and keeps running (Fedora 45's ibus 1.5.35-beta2, Arch's 1.5.35-rc1, Debian 13's 1.5.32; see `ibus/smoke.sh`). Switching input methods or typing has not been tested in a real desktop session. The key-scenario end-to-end test (`frontends/ibus/tests/run-in-container.sh`) uses the engine in the build directory, not the installed package.
- RPMs are built and tested only on Fedora 45. Fedora rawhide, other versions and EPEL on COPR have not been tested.
- The packages carry no embedded signatures: the rpm and deb files themselves are unsigned (the APT repository metadata is signed, COPR signs with its own key, and AUR relies on checksums).
- Typing has not been tested in a real desktop session, as stated in `frontends/fcitx5/README.md`.
