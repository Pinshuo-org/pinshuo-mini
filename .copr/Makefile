# COPR "make srpm" build method: run from the repository root after COPR clones the repository
#   make -f .copr/Makefile srpm outdir=<output directory> spec=<spec path filled in the COPR project>
# This step has network access (it needs cargo vendor); the rpm build afterwards has no network.
# COPR's project and package settings have no "SRPM build dependencies" field: the tools needed are installed here (only the missing ones).
.PHONY: srpm
srpm:
	command -v git >/dev/null && command -v cargo >/dev/null && command -v tar >/dev/null && command -v xz >/dev/null && command -v rpmbuild >/dev/null \
		|| dnf -y install git cargo rust tar xz rpm-build
	packaging/rpm/copr-srpm.sh --outdir "$(outdir)"
