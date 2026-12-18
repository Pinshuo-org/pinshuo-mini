# Pinshuo mini input method frontends: one source package produces two RPMs, pinshuo-mini-fcitx5 and pinshuo-mini-ibus (for Fedora COPR).
# The version and release numbers are passed with --define by .copr/Makefile or packaging/rpm/build-rpm.sh; the defaults below are used only when running rpmbuild directly.
%{!?pkgversion: %global pkgversion 0.1.0}
%{!?pkgrelease: %global pkgrelease 1}

Name:           pinshuo-mini
Version:        %{pkgversion}
Release:        %{pkgrelease}%{?dist}
Summary:        Pinshuo mini pinyin input method frontends
License:        Apache-2.0
URL:            https://github.com/Pinshuo-org/pinshuo-mini
Source0:        pinshuo-mini-%{version}.tar.gz
# Result of cargo vendor --locked. COPR's rpm build environment has no network, so dependencies can only come from here.
Source1:        pinshuo-mini-%{version}-vendor.tar.xz

ExclusiveArch:  x86_64 aarch64
BuildRequires:  cmake
BuildRequires:  ninja-build
BuildRequires:  gcc-c++
BuildRequires:  cargo
BuildRequires:  rust
BuildRequires:  pkgconfig(Fcitx5Core) >= 5.1.9
BuildRequires:  pkgconfig(ibus-1.0)
BuildRequires:  pkgconfig(glib-2.0)

%description
Pinshuo mini pinyin input method. The frontends talk to the Pinshuo mini
Gateway; the Gateway and the pinyin backend run separately (see deploy/ in
the source repository). This source package builds the fcitx5 and IBus
frontends; install the one that matches your input method framework.

%package -n pinshuo-mini-fcitx5
Summary:        Pinshuo mini pinyin input method for fcitx5
Requires:       fcitx5

%description -n pinshuo-mini-fcitx5
Pinshuo mini pinyin input method for fcitx5. It talks to the Pinshuo mini
Gateway; candidates are shown in fcitx5's own candidate window.

This package contains only the fcitx5 frontend. The Gateway and the pinyin
backend run separately (see deploy/ in the source repository).

%package -n pinshuo-mini-ibus
Summary:        Pinshuo mini pinyin input method for IBus
Requires:       ibus

%description -n pinshuo-mini-ibus
Pinshuo mini pinyin input method for IBus. It talks to the Pinshuo mini
Gateway; candidates are shown in IBus's own candidate window. After
installing, restart IBus (ibus restart) and add "Pinshuo mini" (shown as
"拼说mini" in a Chinese UI) in the input method settings.

This package contains only the IBus engine. The Gateway and the pinyin
backend run separately (see deploy/ in the source repository).

%prep
%autosetup -n pinshuo-mini-%{version}
tar -xJf %{SOURCE1}
mkdir -p .cargo
cat > .cargo/config.toml <<'CARGO'
[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor"
CARGO

%build
# The cargo step is in CMake (--locked), and the version comes from Cargo.lock; test programs and test hooks are not included.
%cmake -S frontends/fcitx5 -G Ninja \
    -DCMAKE_BUILD_TYPE=Release \
    -DPINSHUO_BUILD_TESTS=OFF \
    -DPINSHUO_TEST_HOOKS=OFF \
    -DPINSHUO_RELEASE_VERSION=%{version}
%cmake_build
# The IBus engine is pure Rust (glib-rs plus a hand-written libibus FFI) and does not go through CMake; it is not in the workspace default-members, so it must be given with -p explicitly.
cargo build --release --locked -p pinshuo-ibus --bin ibus-engine-pinshuo-mini

%install
%cmake_install
packaging/ibus/install.sh --binary target/release/ibus-engine-pinshuo-mini \
    --destdir %{buildroot} --prefix %{_prefix} --libexecdir %{_libexecdir}

# The main package has no files and is not generated; each frontend is its own package.
%files -n pinshuo-mini-fcitx5
%license LICENSE
%license NOTICE
%{_libdir}/fcitx5/libpinshuo-mini.so
%{_libdir}/fcitx5/libpinshuo_mini_fcitx5_core.so
%{_datadir}/fcitx5/addon/pinshuo-mini.conf
%{_datadir}/fcitx5/inputmethod/pinshuo-mini.conf
%{_datadir}/icons/hicolor/scalable/apps/pinshuo-mini.svg

%files -n pinshuo-mini-ibus
%license LICENSE
%license NOTICE
%{_libexecdir}/ibus-engine-pinshuo-mini
%{_datadir}/ibus/component/pinshuo-mini.xml
%{_datadir}/icons/hicolor/scalable/apps/ibus-pinshuo-mini.svg

%changelog
* Fri Dec 11 2026 Pinshuo-org <noreply@pinshuo.hagicode.com> - 0.1.0-1
- Initial package for the COPR build; releases follow the git tags.
- Add the pinshuo-mini-ibus subpackage next to pinshuo-mini-fcitx5.
