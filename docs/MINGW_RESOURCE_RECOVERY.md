# Linux 上的 Windows 资源编译器恢复

日期：2026-10-16 UTC。本次只恢复 Windows GNU 目标所需的真实资源编译器链。Windows 应用最终链接、启动及原生 GUI 验收不由资源烟测证明。

## 使用

在项目根目录的新 Bash shell 中执行：

```bash
source scripts/mingw-resource-env.sh
cargo check -p quietkey-desktop --features desktop --target x86_64-pc-windows-gnu --locked -j1
```

需要已经通过官方 Rust 工具链安装的 `x86_64-pc-windows-gnu` 标准库。脚本仅引入现有 Rust 环境和用户目录 MinGW `PATH`；不设置全局 `CC`、伪造资源输出或跳过 `build.rs`。不要把 Linux GTK sysroot 当成 Windows 库目录。

默认 SDK 是项目相邻的 `.quietkey-recovery-tools/mingw`。可在 source 前设置 `QUIETKEY_MINGW_ROOT` 改用另一已准备目录。

## 来源和重建

`scripts/prepare-mingw-resource.py` 使用保存在 `evidence/linux-sysroot` 中的官方 Debian trixie InRelease 和 Packages.xz，重新执行 GPG 验签，要求 Debian 13 的预期签名主密钥，并从签名 Release 中核对 Packages 的 SHA256 和大小。每个新 `.deb` 的 SHA256 和大小再与该索引核对，全部通过后才解包。信任锚为宿主已经安装的 `/usr/share/keyrings/debian-archive-keyring.gpg`；可用 `--keyring` 指定独立可信副本。

```bash
python3 scripts/prepare-mingw-resource.py --plan-only
# 显式获准下载/准备新 SDK 时：
python3 scripts/prepare-mingw-resource.py
```

此脚本只访问选定包在 `https://deb.debian.org/debian/` 下的官方地址。逐包下载，一旦失败即停止，没有网络重试、备用镜像或 APT 调用。不执行 maintainer scripts、不更改系统 alternatives 或系统文件。用户目录中的两个普通符号链接将 `x86_64-w64-mingw32-gcc` / `cpp` 指向同目录实际 Debian `*-posix` 编译器，替代系统安装时的命名选择；工具二进制未修改。

首次准备的包（共 54,407,980 字节归档）：

| 包 | 版本 |
| --- | --- |
| binutils-common | 2.44-3 |
| binutils-mingw-w64-x86-64 | 2.44-3+12+b1 |
| gcc-mingw-w64-base | 14.2.0-19+27+b1 |
| gcc-mingw-w64-x86-64-posix | 14.2.0-19+27+b1 |
| mingw-w64-common | 12.0.0-5 |
| mingw-w64-x86-64-dev | 12.0.0-5 |

这是面向资源预处理/编译的最小选取，不是完整 Debian 包依赖闭包。没有下载仅运行/链接 POSIX 程序所需的 `gcc-mingw-w64-x86-64-posix-runtime`。Linux 端工具使用宿主现有 libc、libm、zlib、zstd、isl、mpc、mpfr 和 gmp；实际 `ldd` 和文件散列已记录。因此它是匹配宿主的用户目录 SDK，不是可在任意发行版无依赖运行的独立工具包。

## 本次实际证据

`evidence/mingw-resource` 保存包清单、SHA256、重新验签结果、工具检查日志和资源编译结果。签名原文和压缩 Packages 原文保存在相邻的 `evidence/linux-sysroot`，文件散列由本目录 metadata.json 关联。

- 6 个 `.deb` 全部通过 signed-index SHA256/size 验证并解包。
- GNU windres 2.44 与 GCC 14-posix 的真实二进制可执行；相关 `ldd` 无缺失动态库。
- 交叉 GCC 自行找到用户目录下的 cc1 和 MinGW 头文件；未使用宿主 Linux 头文件冒充 Windows SDK。
- 包含 `<winres.h>` 的独立 VERSIONINFO 资源实际编译成功，objdump 确认为 `pe-x86-64` 和 `.rsrc` 段。
- 应用 build.rs 已生成的 `resource.rc`，含真实项目 ICO 和 manifest，实际经 windres 编译成功，objdump 同样确认为 x86-64 COFF `.rsrc`。
- 原生集成任务随后执行完整 Windows GNU 目标 `cargo check`，正常运行 build.rs 并通过，exit 0。已复核 `evidence/windows-cargo-check-with-mingw.log` 的实际日志。这只证明编译检查，不等于 Windows 可执行文件最终链接或实机运行。

此前 Linux sysroot 中 7 个未完成的 URL 均未重试，其未验证状态保持不变。Windows 工具链准备没有利用其他域名绕过该下载限制。
