# 拼说mini 的 fcitx5 前端(Fedora COPR 用)。
# 版本号和发布号由 .copr/Makefile 或 packaging/rpm/build-rpm.sh 经 --define 传入;下面的默认值只在直接 rpmbuild 时用。
%{!?pkgversion: %global pkgversion 0.1.0}
%{!?pkgrelease: %global pkgrelease 1}

Name:           pinshuo-mini-fcitx5
Version:        %{pkgversion}
Release:        %{pkgrelease}%{?dist}
Summary:        Pinshuo mini pinyin input method for fcitx5
License:        Apache-2.0
URL:            https://github.com/Pinshuo-org/pinshuo-mini
Source0:        pinshuo-mini-%{version}.tar.gz
# cargo vendor --locked 的结果。COPR 的 rpm 构建环境没有网络,依赖只能从这里来。
Source1:        pinshuo-mini-%{version}-vendor.tar.xz

ExclusiveArch:  x86_64 aarch64
BuildRequires:  cmake
BuildRequires:  ninja-build
BuildRequires:  gcc-c++
BuildRequires:  cargo
BuildRequires:  rust
BuildRequires:  pkgconfig(Fcitx5Core) >= 5.1.9

%description
Pinshuo mini pinyin input method for fcitx5. It talks to the Pinshuo mini
Gateway; candidates are shown in fcitx5's own candidate window.

This package contains only the fcitx5 frontend. The Gateway and the pinyin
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
# cargo 步骤在 CMake 里(--locked),版本来自 Cargo.lock;不带测试程序和测试钩子。
%cmake -S frontends/fcitx5 -G Ninja \
    -DCMAKE_BUILD_TYPE=Release \
    -DPINSHUO_BUILD_TESTS=OFF \
    -DPINSHUO_TEST_HOOKS=OFF \
    -DPINSHUO_RELEASE_VERSION=%{version}
%cmake_build

%install
%cmake_install

%files
%license LICENSE
%license NOTICE
%{_libdir}/fcitx5/libpinshuo-mini.so
%{_libdir}/fcitx5/libpinshuo_mini_fcitx5_core.so
%{_datadir}/fcitx5/addon/pinshuo-mini.conf
%{_datadir}/fcitx5/inputmethod/pinshuo-mini.conf
%{_datadir}/icons/hicolor/scalable/apps/pinshuo-mini.svg

%changelog
* Fri Dec 11 2026 Pinshuo-org <noreply@pinshuo.hagicode.com> - 0.1.0-1
- Initial package for the COPR build; releases follow the git tags.
