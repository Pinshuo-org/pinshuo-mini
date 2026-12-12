# COPR 的 "make srpm" 构建方式:COPR 克隆仓库后在仓库根执行
#   make -f .copr/Makefile srpm outdir=<输出目录> spec=<COPR 项目里填的 spec 路径>
# 这一步有网络(要 cargo vendor),之后的 rpm 构建没有网络。
# COPR 项目的 "SRPM 构建依赖"里要加:git cargo rust tar xz rpm-build(见 packaging/README.md)。
.PHONY: srpm
srpm:
	packaging/rpm/copr-srpm.sh --outdir "$(outdir)"
