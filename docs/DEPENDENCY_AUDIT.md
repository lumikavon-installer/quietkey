# QuietKey 0.2 Rust 依赖安全审计

日期：2026-10-16 UTC。本报告在重建源码上重新执行，不复用旧版本审计结果。

## 结论

**严格依赖审计未通过，不能称为“零漏洞全绿”。**

- 原始 registry 锁文件的 495 个包项，RustSec `vulnerabilities` 为 0，但有 2 条安全相关告警：GLib 0.18.5 的已知不健全实现，以及 proc-macro-error 1.0.4 停止维护。`--deny warnings` 实际退出码为 1。
- 经授权，只对 GLib 0.18.5 回补官方两行修复，并保留原始版本、源码、许可和变更记录。没有把 GTK/GLib 整体升级到不兼容的大版本。
- 回补后的 cargo-audit 仍退出 1，报告 proc-macro-error 告警。GLib 告警消失是因为 cargo-audit 跳过了该本地 path 依赖，**不等于扫描证明修复**。本报告保留原始告警，并依赖确切补丁及优化回归核验处置。
- 官方 GLib iterator **release 优化回归 11/11 通过**（0 失败、215 项被过滤、退出 0），包括字符串迭代与双向/跳步/末项路径。保留上游 41 条编译提示，未静音或扩大改动。原生应用重新链接由构建验证记录单独覆盖。

完整原始记录在 [evidence/rust-dependency-audit](../evidence/rust-dependency-audit/)。未使用 `--ignore`、严重度过滤、平台过滤、`--stale` 或 `--no-yanked`。

## 审计身份与范围

| 项目 | 本次记录 |
| --- | --- |
| 工具链 | cargo 1.99.1 / rustc 1.99.1 |
| 审计工具 | cargo-audit 0.22.2，官方 crates.io，使用 `cargo install --locked` 构建 |
| 原始 Cargo.lock SHA-256 | `11ab232e55d66412628d11d9b345e688d8292b92a3b9dbbde271c984076cf624` |
| 回补后 Cargo.lock SHA-256 | `581dd453c2568e4b14aca17fa4be535cd6426b08ec26097ee1c04927fa91b356` |
| RustSec 数据库 | `https://github.com/RustSec/advisory-db` |
| 数据库提交 | `edb58f5974b83eb8302332821cb6d389777aa351` |
| 数据库提交时间 | 2026-10-14 20:18:32 UTC |
| 数据库公告数 | 1329 |
| 锁文件包项 | 495；回补前 492 registry + 3 本地，回补后 491 registry + 4 本地 |
| 严格原始扫描 | 0 vulnerability、1 unsound、1 unmaintained；exit 1 |
| 严格回补后扫描 | 0 vulnerability、1 unmaintained；exit 1；本地 GLib 不在 registry 告警匹配范围 |

检查了项目 `.cargo/audit.toml` 和当前 CARGO_HOME 下的审计配置，均不存在；原始 JSON 的 `ignore` 为空、`severity` 为空、OS/架构过滤为空，并开启 unmaintained、unsound、notice 类提示。扫描未报告 yanked 包。

这属于锁文件与已公开公告匹配，不是对 495 个包的逐行安全证明。它不替代本项目业务代码审计、密码学评审、真实桌面测试、npm 审计或 GTK/WebKitGTK/系统 GLib 等原生库的发行版安全更新。对本地 `keepass`、本地 `glib` 和第一方代码，必须另行保留来源及补丁/测试证据；本地库没有出现在 cargo-audit 告警中不能作为安全结论。许可清单不能替代漏洞审计。

## 发现及准确的使用边界

### 1. GLib 0.18.5：RUSTSEC-2024-0429

[RustSec 公告](https://rustsec.org/advisories/RUSTSEC-2024-0429.html) 将问题标为 `unsound`，受影响为 0.15.0 至 0.20.0 之前的版本，公告修复线为 `>=0.20.0`。`VariantStrIter::impl_get` 将不可变指针引用交给会写入该位置的 C 变参函数，违反 Rust 可变性约束；优化构建中可能触发未定义行为和空指针崩溃。不能因为它位于 warning 而将其当作普通维护提示。

实际依赖路径包括：

- `quietkey-desktop 0.2.0 → webkit2gtk 2.0.2 → glib 0.18.5`
- `quietkey-desktop → tauri 2.12.4 → tauri-runtime-wry 2.12.2 → wry 0.57.0 → webkit2gtk → glib`
- GTK/GDK、GIO、Pango、Cairo 等组件也共享此版本，完整反向路径见 [glib-inverse-tree.txt](../evidence/rust-dependency-audit/glib-inverse-tree.txt)。

GLib 是 Linux desktop 路径的运行时依赖，不属于密码库核心的算法实现。公开入口 `Variant::array_iter_str()` 返回受影响的迭代器，其 `next`、`next_back`、`nth`、`nth_back`、`last` 调用问题实现。对实际 Linux 生产树中 332 个包的 9009 个 `.rs` 文件做词法检索，只有 GLib 自身实现、文档和测试出现 `VariantStrIter` / `array_iter_str`，没有发现本项目或其他已解析包的直接调用。证据：[glib-callsite-search.json](../evidence/rust-dependency-audit/glib-callsite-search.json)。这不覆盖宏展开/动态调用，也不是不可达或不会被利用的证明。

**处置：已实施官方同版本最小回补，官方 iterator 优化回归 11/11 通过。**

- 官方修复：[gtk-rs/gtk-rs-core PR #1343](https://github.com/gtk-rs/gtk-rs-core/pull/1343)，commit `b5a4071e439bef2b5eea76c3aa25e5ae84839e34`。
- `vendor/glib/src/variant_iter.rs` 只改两行：`let p` 改为 `let mut p`；传给 `g_variant_get_child` 的 `&p` 改为 `&mut p`。
- 官方 registry 原包 SHA-256：`233daaf6e83ae6a12a52055f568f9d7cf4671dabb78ff9560ab6da230ce00ee5`。上游原文件 122 个全部保留，仅上述文件不同；没有修改上游 Cargo.toml 或 Cargo.toml.orig。MIT LICENSE、COPYRIGHT、原上游 VCS 信息均保留。
- 根 Cargo.toml 以 `[patch.crates-io]` 选择该路径，并将 `vendor/glib` 从工作区成员排除。根 Cargo.lock 差异仅为同一个 GLib 0.18.5 项删除 registry source/checksum；没有升级其他项目依赖。
- 官方补丁先对 0.18.5 原源码 `patch --dry-run` 成功。原补丁 SHA-256 为 `a742bf59f1b00af0f434623b34e2fd969dc8697d37c796efdf909dd9eb19b854`；应用后的源码文件 SHA-256 为 `a0f5ee8acb8faa089bcdfbc9a57372609fce7654026ccef7d9a224d05a654ccc`。
- [PATCHES.md](../vendor/glib/PATCHES.md)、[原始补丁/实际 diff](../evidence/rust-dependency-audit/upstream-patches/)、[完整原文件比对](../evidence/rust-dependency-audit/glib-vendor-provenance.json) 保留证明链。

直接新增 `glib = "0.20"` 并不能替换 GTK 0.18 依赖树，可能只会增加第二个 GLib 版本并引入类型/链接冲突。官方 sparse registry 的当前 0.18 系列仍以 0.18.5 为最新；因此此次采用 API 不变的官方修复回补，而非伪造版本号或强行越级升级。

### 2. proc-macro-error 1.0.4：RUSTSEC-2024-0370

[RustSec 公告](https://rustsec.org/advisories/RUSTSEC-2024-0370.html) 为 `unmaintained`，无已修复版本。实际由两个编译期过程宏库引入：

- `quietkey-desktop → webkit2gtk/GTK → glib 0.18.5 → glib-macros 0.18.5 → proc-macro-error 1.0.4`
- `quietkey-desktop → tauri/GTK → gtk 0.18.2 → gtk3-macros 0.18.2 → proc-macro-error 1.0.4`

完整路径见 [proc-macro-error-inverse-tree.txt](../evidence/rust-dependency-audit/proc-macro-error-inverse-tree.txt)。它随 Linux GTK 绑定在构建期间运行，不是密码导入解析器的运行时入口；仍存在未维护编译依赖及供应链维护风险。

**处置：未修复，明确保留。** 官方 registry 当前 `glib-macros 0.18.5` 和 `gtk3-macros 0.18.2` 已是各自 0.18 系列最新，均要求 proc-macro-error 1.x，无法仅靠兼容锁文件升级消除。替代需要上游过程宏实现迁移及回归；RustSec 提及 manyhow / proc-macro2-diagnostics，并非无修改的直接替换。不能建议迁移到 proc-macro-error2 来消除此类风险：[RUSTSEC-2026-0173](https://rustsec.org/advisories/RUSTSEC-2026-0173.html) 已将该 fork 同样标为 unmaintained。此次不扩大到宏库重构。

### 平台与功能范围

| 生产依赖树（normal + build，不含 dev） | 包项 | GLib/上述过程宏风险 |
| --- | ---: | --- |
| 无 desktop 功能的 Linux workspace | 101 | 未包含 |
| x86_64-unknown-linux-gnu + desktop | 332 | 包含 |
| x86_64-pc-windows-msvc + desktop | 291 | 未包含 |

计数是已解析生产依赖图，不是已证明进入最终二进制的包数。文件见 `production-*-tree.txt` 和 `platform-summary.json`；GLib 回补不改变这些版本/边。Windows/headless 不包含这两条链，不代表其所有安全属性已通过验证。

## 已核实的历史提示与未命中项目

- GTK3 绑定的 RUSTSEC-2024-0411 至 0420 共 10 条历史 unmaintained 公告，对本锁中的相关包均已撤回。数据库 `withdrawn` 为 **2026-08-14**；网页所示 2026-09-08 是最后修改日期，不是撤回日。理由是上游恢复维护。此次没有人为 ignore，不能继续将这些撤回公告计为现行 10 个问题。原公告快照保留在 `advisories/`；例如 [gtk 公告](https://rustsec.org/advisories/RUSTSEC-2024-0415.html)。这也不撤销另一个仍有效的 GLib 0429 问题。
- 当前 `quick-xml 0.42.0` 高于 [RUSTSEC-2026-0194](https://rustsec.org/advisories/RUSTSEC-2026-0194.html) 和 [0195](https://rustsec.org/advisories/RUSTSEC-2026-0195.html) 的 0.41.0 修复线；没有保留旧受影响版本。核心与 vendored KeePass 使用它，仍须保留项目的 XML/KDF/解压资源限制和恶意输入测试。
- `keepass 0.15.2` 为本地 bounded-import 修改版，生产 `save_kdbx4` 未开启；不能将 registry 公告匹配代替本地补丁审查。相关来源和限制见 [vendor/keepass/PATCHES.md](../vendor/keepass/PATCHES.md)。

## 复现与证据索引

工具安装使用隔离 toolcache，单线程编译，没有占用项目 target：

```sh
source scripts/env.sh
CARGO_BUILD_JOBS=1 cargo install cargo-audit --version 0.22.2 --locked \
  --root ../.quietkey-recovery-tools/audit \
  --target-dir ../.quietkey-recovery-tools/audit-build
AUDIT=../.quietkey-recovery-tools/audit/bin/cargo-audit
DB=../.quietkey-recovery-tools/rustsec-advisory-db
# 第一次抓取当前官方数据库；实际原始运行在回补前完成
"$AUDIT" audit --file Cargo.lock --db "$DB" --deny warnings --json
# 要复核本次确切registry基线，用保留的原始锁和同一数据库提交
"$AUDIT" audit --file evidence/rust-dependency-audit/audited-Cargo.lock \
  --db "$DB" --no-fetch --deny warnings --json
# 当前path回补锁；应保留严格非零退出，不能把path跳过视为修复证据
"$AUDIT" audit --file Cargo.lock --db "$DB" --no-fetch --deny warnings --json
```

`--no-fetch` 只用于刚抓取并记下提交的同一次复核，未允许过期库。以后重审应重新抓取当前数据库。

官方 iterator 优化回归：

```sh
source scripts/linux-env.sh
CARGO_BUILD_JOBS=1 \
CARGO_TARGET_DIR="$PWD/../.quietkey-recovery-tools/glib-regression-target" \
  cargo test --locked --release --manifest-path vendor/glib/Cargo.toml \
  --lib variant_iter::tests -- --test-threads=1
```

只运行上游 iterator 单测，不运行全 GUI。独立 vendor Cargo.lock 用于复现实测测试依赖；它不改变应用根锁。首次 `--offline` 因缓存缺 criterion 未能开始测试，原失败日志保留；随后只从官方 crates.io 获取开发依赖，未更换镜像或放宽 TLS/沙箱。

关键证据：

- `baseline.log`、`tool-install.log`、`run.log`、`database.log`：时间、工具、命令退出码、数据库来源。
- `audit.json` / `audit.txt`：回补前完整严格扫描；`audited-Cargo.lock` 是对应原始锁。
- `audit-post-backport.json`：回补后完整严格扫描；`audited-Cargo-post-backport.lock` 是对应当前锁。
- `glib-lock.diff`、`glib-vendor-provenance.json`、`upstream-patches/`：最小变更、来源和哈希。
- `glib-release-offline-attempt.log`、`glib-release-regression.log`：官方优化单测的实际过程。
- `registry/*.jsonl`：从官方 sparse index 当次读取的修复可用性材料。
- `advisories/*.md`、`advisory-sources.json`：本次数据库中的有效及撤回公告快照。
- `workspace-metadata*.json`、各生产/全功能/反向依赖树、`usage-boundaries.log`、`glib-callsite-search.json`：使用边界材料。

范围中未读取真实密码库、真实凭据或用户已有数据。所有修复均保持 TLS、WebView 安全设置和系统沙箱约束不变。
