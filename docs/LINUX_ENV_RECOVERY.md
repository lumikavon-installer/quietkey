# Debian 13 原生编译环境恢复

本记录仅覆盖 2026-10-16 UTC 的全新 `quietkey-recovered` 工作区，不继承已丢失版本的编译、测试或 GUI 结论。

## 范围与限制

- 主机为 Debian 13 amd64，GCC 14.2.0-19，glibc 2.41-12+deb13u4。
- 原主机缺少 GTK 3 / WebKitGTK 4.1 的 pkg-config 开发元数据；本次从官方 Debian HTTPS 仓库建立用户目录 sysroot。
- 未调用 APT，未读取受限的 APT 配置，未安装系统包、运行包维护脚本、修改系统目录或关闭任何沙箱。
- sysroot 是匹配当前主机的编译覆盖层，不是完整可移植运行时，也不是严格隔离的交叉编译 SDK。ELF 加载器、编译器和部分绝对路径链接脚本仍依赖主机。

## 普通用户可重复步骤

前提：可信的 Debian 13 amd64 主机，已有 `python3`（含 lzma）、`curl`、`gpg`、`dpkg`、`dpkg-deb`、C 编译器、`pkg-config`，以及 Debian 官方 archive keyring。Rust 工具链由项目 `scripts/env.sh` 选择。若这些基础工具缺失，应由机器管理员按官方方式提供；本脚本不会以未验证的工具自举信任链。

在项目根目录运行：

```bash
python3 scripts/prepare-linux-sysroot.py
source scripts/linux-env.sh
pkg-config --modversion gtk+-3.0 webkit2gtk-4.1
cargo check -p quietkey-desktop --locked
```

默认输出目录为项目相邻的 `.quietkey-recovery-tools/sysroot`，路径不含固定用户目录。可显式指定：

```bash
python3 scripts/prepare-linux-sysroot.py --root /your/writable/debian-sysroot
export QUIETKEY_LINUX_SYSROOT=/your/writable/debian-sysroot
source scripts/linux-env.sh
```

`--plan-only` 只验证公开元数据、计算依赖并保存清单，不下载或解包 deb。重新运行会重新验证发行元数据与有效期，已下载 deb 只有在大小和 SHA-256 都匹配时才复用。仓库会更新，清单记录每次解析的精确版本；本流程不承诺将来仍能下载已从镜像移除的历史版本。建议保留已验证的归档和清单。

## 信任链与来源证据

`prepare-linux-sysroot.py` 的流程：

1. 通过 HTTPS 获取 `deb.debian.org/debian` 的 trixie 和 `security.debian.org/debian-security` 的 trixie-security `InRelease`。
2. 使用主机已有的 GnuPG 2.4.7、显式 Debian archive keyring、独立用户目录验证签名。不使用个人默认密钥环；要求已知 Debian 13 主密钥指纹之一实际通过验证。
3. 核对发行代号、日期和存在时的 `Valid-Until`。从已签名的 SHA-256 清单验证 amd64 `Packages.xz` 的大小和散列。
4. 解析 `Depends` 和 `Pre-Depends`，处理版本限制、候选替代依赖和虚拟提供者。仅使用 amd64/all 官方二进制包，不解析推荐包，也不充当通用系统包管理器。
5. 根据已验证 Packages 元数据逐个核对 deb 的大小和 SHA-256，再使用 `dpkg-deb --extract` 解包数据。不会安装包或执行维护脚本。

本次入口包为 `libgtk-3-dev`、`libwebkit2gtk-4.1-dev`、`libssl-dev`、`librsvg2-dev`、`libxdo-dev`、`libayatana-appindicator3-dev`。解析得到 472 个包，约 231 MiB 压缩归档。其中 GTK 为 3.24.49-3，WebKitGTK 为 2.54.0-1~deb13u2，libsoup 为 3.6.5-3；sysroot glibc 2.41-12+deb13u4 与主机一致。

sysroot 下 `provenance/` 保存：

- 原始 InRelease、已验签 Release 和 GnuPG 状态日志
- 经 Release 验证的 Packages.xz
- `repositories.json`、`packages.json`、`packages.tsv`、`dependency-edges.json`
- `trust-anchor.sha256`、`archive-sha256.txt`、准备日志，以及仅完整流程成功时产生的 `completed.json`
- 主机基线和后续编译/动态链接探针日志

GnuPG 输出的“未通过个人信任网认证”提示不等于签名无效；这里以已有 Debian 官方 keyring 和显式 Debian 13 主密钥指纹作为信任锚，检查 `VALIDSIG`。任何签名、有效期或散列失败都会终止准备流程。

## 环境脚本行为

`linux-env.sh` 先加载原项目 Rust 环境，然后把 pkg-config 元数据、链接器库搜索和运行时库搜索明确指向用户 sysroot。它不设置 RPATH、显示服务器、TLS 例外或 WebKit 沙箱例外，也不修改系统环境配置文件。`CARGO_BUILD_JOBS` 默认 2，增量编译默认关闭，可通过已有环境变量调整。

构建产物依然需要目标机器上正常安装的 GTK/WebKit 运行库及其依赖，不应把本 sysroot 当作应用发行包。若要支持较旧的 Linux 发行版，应在最旧支持基线上重新构建并实际测试。

## 原生运行边界

本次主机检查未发现标准 WebKitGTK 4.1 helper 目录或 WebKit 库；只有部分既有 GTK 运行库。`DISPLAY` 与 `WAYLAND_DISPLAY` 均未设置，未发现 Xvfb。本次没有尝试 GUI 启动、创建显示服务器或规避环境限制。

WebKit 的官方 helper 查找源码在 `ENABLE(DEVELOPER_MODE)` 条件内才读取 `WEBKIT_EXEC_PATH`，通常发行构建使用编译时 helper 路径。不能将设置此变量当作 Debian 发行库的可靠重定位办法。[官方源码](https://github.com/WebKit/WebKit/blob/main/Source/WebKit/Shared/glib/ProcessExecutablePathGLib.cpp)

动态库能够加载、C 探针能够链接、Rust 能够编译，均不代表真实 GUI、剪贴板、文件选择器或 WebKit 子进程已经运行验证。必须在获准的图形环境中另行测试。


## 本次最终编译覆盖层检查点（00:28 UTC）

465/472 个 deb 已通过大小和 SHA-256 校验并解包。准备进程的等待调用返回“automatic approval review was cancelled”，本地下载日志另有 HTTP 403 / Proxy CONNECT aborted。由于日志未逐条标明 URL，不能把全部七个缺失包都称为明确被拒；完整未验证 URL、版本和预期散列保存在 `incomplete-downloads.json`。没有重试网络或更换镜像，`extraction-status.json` 始终保留 `complete: false`。

经确认，本机已经安装真正的 zlib 1.3.1 SDK。本次仅把以下已有公开文件复制到用户 sysroot，并在 `host-zlib-overlay.json` 分别记录原始路径、解析后的路径、符号链接目标、字节数和 SHA-256：

- `/usr/include/zlib.h`、`/usr/include/zconf.h`
- `/usr/lib/x86_64-linux-gnu/pkgconfig/zlib.pc`
- `/usr/lib/x86_64-linux-gnu/libz.so`、`libz.so.1`、`libz.so.1.3.1`

这些文件的来源是可信主机上的既有 SDK，不冒充已经下载或验证的 Debian deb。未改造 pkg-config 元数据，未改变系统文件或权限。两个库符号链接在目标中指向同目录的真实 `libz.so.1.3.1`。在另一台机器复现此覆盖层时，必须先确认这些实际已安装的文件、架构、版本和 ABI，另行记录该机器文件的散列；不能照抄本机散列当作验证结果。

实际新增验证结果：

| 检查 | 本次结果 |
| --- | --- |
| Rust/Cargo 版本查询 | 1.99.1 / 1.99.1 |
| 严格 pkg-config 依赖与编译参数 | 通过；元数据搜索只指向用户 sysroot |
| GTK / WebKit / JavaScriptCore / libsoup / zlib | 3.24.49 / 2.54.0 / 2.54.0 / 3.6.5 / 1.3.1 |
| C 探针编译和链接 | 通过 |
| C 探针实际执行 | 通过，仅调用库版本函数，无显示窗口或 WebView |
| C 探针动态依赖 | ldd 未发现缺失库；无 RPATH/RUNPATH，ELF interpreter 仍为主机路径 |
| 三个提取出的 WebKit helper | 文件存在，ldd 未发现缺失动态库；没有启动 helper |
| 标准系统 WebKit helper 目录 | 不存在 |
| WebKit 库中的固定 helper 路径 | `/usr/lib/x86_64-linux-gnu/webkit2gtk-4.1` |
| WebKit 库中的 `WEBKIT_EXEC_PATH` 字符串 | 未发现，不能把它作为已验证的发行库路径覆盖方式 |
| xdg-dbus-proxy | 主机和本 sysroot 都不存在，仍在七个未验证包中 |
| Native Cargo | 本环境任务未执行，由项目主线程串行编译并单独记录 |
| 原生 GUI、剪贴板、文件选择器 | 本次未执行，不能声称通过 |

本次得到的是“465 个已验证包加已安装主机 zlib SDK”的可编译覆盖层，不是完整 472 包安装，不是可发行的独立运行时。C 探针代码、实际日志和状态记录保存在项目 `evidence/linux-sysroot/`；项目证据副本也包含原始签名、Packages.xz 和公开 Debian archive keyring，避免工作区工具目录丢失后无法核对信任链；约 11 MiB。下载的 deb 归档仍在工具 sysroot 的 `archives/`。`compile-overlay-status.json` 明确区分这些结论。
