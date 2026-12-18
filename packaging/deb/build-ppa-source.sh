#!/bin/bash
# Generate the Debian source packages for uploading to the Launchpad PPA (one per Ubuntu series), unsigned. The host only needs podman; the container needs the network (cargo vendor).
#
#   packaging/deb/build-ppa-source.sh --version X.Y.Z --series "resolute ..." [--revision N] [--orig FILE]
#                                     [--changed-by "Name <email>"] [--outdir DIR]
#
#   --series      Codename of the target Ubuntu series, space-separated; one source package per series, version X.Y.Z-1~<series>N.
#   --revision    N; increment it when re-uploading the same version for the same series (Launchpad does not accept a second upload with the same name and version); default 1.
#   --orig FILE   Use an existing pinshuo-mini_X.Y.Z.orig.tar.xz instead of regenerating it.
#                 The orig for the same upstream version must be byte-identical, otherwise Launchpad rejects it; always pass it when re-uploading (--revision 2) or adding a series.
#   --changed-by  Maintainer on the last line of changelog; defaults to the Maintainer in debian/control.
#   --outdir DIR  Default packaging/dist/ppa.
#
# Output (all in DIR): pinshuo-mini_X.Y.Z.orig.tar.xz (source plus vendor/), and for each series
#   pinshuo-mini_X.Y.Z-1~<series>N.dsc, .debian.tar.xz, _source.changes, _source.buildinfo.
# Signing and upload use upload-ppa from the release tool (the ppa job of release.yml); to verify locally, use packaging/deb/test-ppa.sh.
#
# Why it is separate from build-deb.sh: the Launchpad builds have no network and cannot use rustup, so the dependencies must go in the source package (vendor/),
# Rust must use the Ubuntu cargo. The highest rust-version among the dependencies is 1.92 (glib), so Build-Depends adds cargo (>= 1.92):
# Ubuntu 26.04 (resolute) has cargo 1.93; earlier series (24.04, 25.04, 25.10) do not have a cargo this new, so do not pick them.
# debian/ is taken from packaging/deb/debian; Build-Depends and changelog are changed only in the generated copy, not in the files of the repository
# (build-deb.sh uses the rustup cargo on Debian 13, so it cannot depend on the cargo package).
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
version=""; series=""; revision=1; orig=""; outdir=$root/packaging/dist/ppa; changed_by=""
while [ $# -gt 0 ]; do
    case $1 in
        --version) version=${2:?}; shift 2 ;;
        --series) series=${2:?}; shift 2 ;;
        --revision) revision=${2:?}; shift 2 ;;
        --orig) orig=${2:?}; shift 2 ;;
        --changed-by) changed_by=${2:?}; shift 2 ;;
        --outdir) outdir=${2:?}; shift 2 ;;
        *) sed -n 2,5p "$0" >&2; exit 2 ;;
    esac
done
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "error: --version must be X.Y.Z, got '$version'" >&2; exit 2; }
[ -n "$series" ] || { echo "error: --series is required, e.g. --series resolute" >&2; exit 2; }
series_re='^[a-z][a-z0-9 ]*$'
[[ "$series" =~ $series_re ]] || { echo "error: bad --series '$series'" >&2; exit 2; }
[[ "$revision" =~ ^[0-9]+$ ]] || { echo "error: --revision must be a number" >&2; exit 2; }

mkdir -p "$outdir"
outdir=$(cd "$outdir" && pwd)
orig_name=pinshuo-mini_$version.orig.tar.xz
if [ -n "$orig" ]; then
    [ -f "$orig" ] || { echo "error: $orig not found" >&2; exit 2; }
    [ "$(basename "$orig")" = "$orig_name" ] || { echo "error: --orig must be named $orig_name" >&2; exit 2; }
    orig=$(cd "$(dirname "$orig")" && pwd)/$orig_name
    [ "$orig" = "$outdir/$orig_name" ] || cp "$orig" "$outdir/$orig_name"
fi
rm -f "$outdir"/pinshuo-mini_"$version"-*

# The container uses Ubuntu 26.04: new enough to run cargo vendor with cargo 1.93, and it can unpack the way Launchpad does.
podman run --rm --network=host --security-opt label=disable \
    -v "$root:/src:ro" -v "$outdir:/out" \
    -e VERSION="$version" -e SERIES="$series" -e REVISION="$revision" -e HAVE_ORIG="${orig:+1}" -e CHANGED_BY="$changed_by" -e DEBIAN_FRONTEND=noninteractive \
    docker.io/library/ubuntu:26.04 bash -euc '
        apt-get update -qq
        apt-get install -y -qq --no-install-recommends ca-certificates git cargo rustc dpkg-dev debhelper cmake ninja-build xz-utils >/dev/null
        # The source directory is mounted read-only and its owner differs from the user in the container: allow the git safe.directory check for this process only.
        export GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=safe.directory GIT_CONFIG_VALUE_0=/src
        work=$(mktemp -d)
        name=pinshuo-mini-$VERSION

        if [ -z "$HAVE_ORIG" ]; then
            # Source (git-tracked files) plus the cargo vendor output, made into the orig together; sorted, timestamps 0, so the same input gives the same tar.
            /src/packaging/make-source.sh --version "$VERSION" --outdir "$work/mk" >/dev/null
            tar -xzf "$work/mk/$name.tar.gz" -C "$work"
            tar -xJf "$work/mk/$name-vendor.tar.xz" -C "$work/$name"
            tar -C "$work" --owner=0 --group=0 --numeric-owner --sort=name --mtime=@0 -cf - "$name" | xz -9e -T1 >"/out/pinshuo-mini_$VERSION.orig.tar.xz"
            rm -rf "$work/$name" "$work/mk"
        fi
        ls -l "/out/pinshuo-mini_$VERSION.orig.tar.xz"

        maint=${CHANGED_BY:-$(sed -n "s/^Maintainer: //p" /src/packaging/deb/debian/control)}
        for s in $SERIES; do
            ver=$VERSION-1~$s$REVISION
            rm -rf "$work/$name"
            tar -xJf "/out/pinshuo-mini_$VERSION.orig.tar.xz" -C "$work"
            # dpkg-source looks for the orig one level above the source directory.
            cp "/out/pinshuo-mini_$VERSION.orig.tar.xz" "$work/"
            cp -r /src/packaging/deb/debian "$work/$name/debian"
            cd "$work/$name"
            # The Launchpad build must use the Ubuntu cargo: add it to Build-Depends only in this copy.
            sed -i "s/^Build-Depends: /Build-Depends: cargo (>= 1.92),\n               /" debian/control
            grep -q "cargo (>= 1.92)" debian/control
            # Keep only the entry of this upload in changelog; the target series goes in the distribution field.
            {
                echo "pinshuo-mini ($ver) $s; urgency=medium"
                echo
                echo "  * Pinshuo mini $VERSION, built for Ubuntu $s from the upstream release."
                echo "  * The source package carries the cargo dependencies (vendor/) because the"
                echo "    build has no network access."
                echo
                echo " -- $maint  $(date -R -u)"
            } >debian/changelog
            # -d: do not check build dependencies (only the source package is made here); -sa: always include the orig; -us -uc: unsigned, signed later by upload-ppa.
            dpkg-buildpackage -S -d -sa -us -uc >"$work/build-$s.log" 2>&1 || { tail -40 "$work/build-$s.log"; exit 1; }
            cd "$work"
            cp pinshuo-mini_"$ver".dsc pinshuo-mini_"$ver".debian.tar.xz pinshuo-mini_"$ver"_source.changes pinshuo-mini_"$ver"_source.buildinfo /out/
            echo "built source package for $s: pinshuo-mini_$ver"
        done
    '
ls -l "$outdir"
