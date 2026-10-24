# 重建版第三方来源与 notice 清单

本记录针对新 `quietkey-recovered` 源码。没有沿用丢失 0.1.0 包的来源核验或许可证处理结论。
第一方源码的个人交付/维护状态见根目录 LICENSE；这里不替用户选择对外开源许可。

## 实际保留

- `vendor/keepass/LICENSE`：MIT 原文，版权为 Stefan Seemayer，保留不改。
- `vendor/glib/LICENSE` / `COPYRIGHT` / `PATCHES.md`：GLib Rust 绑定 0.18.5 的原 MIT 许可及官方两行补丁出处；原告警不会因 path patch 从清单中隐去。
- `vendor/keepass/PATCHES.md`：上游版本、归档 SHA-256、资源限制/敏感缓冲区补丁和新测试边界。
- `crates/vault-core/tests/imports/fixtures/LICENSE.keepass-rs`：公开虚构 fixture 的上游许可。
- `THIRD_PARTY_NOTICES.txt`：当前本地缓存/安装包可收集到的独立许可、版权、NOTICE/AUTHORS 文件原文。
- `evidence/licenses/inventory.json`：每个锁定项的来源、声明许可、notice 哈希/大小与明确缺口。

keepass 0.15.2 的声明官方归档为
https://crates.io/api/v1/crates/keepass/0.15.2/download ，固定 SHA-256 为
`83630a8882d1f2a8c03ee00911b67904c1b878daf1d51efe3fed133d20fc9b87`。
本次对已存在的该归档独立核对上述哈希，并确认 vendor LICENSE 与归档内 LICENSE 字节完全一致。
这只验证许可证来源；本 helper 不验证每一行补丁正确性，不代表所有上游源码保持不变。
补丁文件、公开 fixture、真实测试结果有各自范围和来源说明。

GLib 0.18.5 的 registry 归档 SHA-256 为
`233daaf6e83ae6a12a52055f568f9d7cf4671dabb78ff9560ab6da230ce00ee5`。
collector 将本地 LICENSE 与该精确归档比较；同版本补丁来源为 gtk-rs 官方提交
`b5a4071e439bef2b5eea76c3aa25e5ae84839e34`。依赖审计的已知告警、path dependency
扫描盲区及补丁回归另见 `docs/DEPENDENCY_AUDIT.md`和 `evidence/rust-dependency-audit/`。
这里的许可字节匹配不代表漏洞/安全验收通过。

## 收集范围与缺口

收集覆盖整个 Cargo.lock 与 npm lock，包括开发/构建依赖及其它平台的包；不是指定平台的
normal/build 闭包，也不声称每一项被装入最终程序。Cargo 归档 checksum 与 lock 一致并核对
包名/版本；npm 部分仅从已安装树读取，其文件哈希不能替代 npm tarball 的独立来源认证。

没有独立 notice、未安装的平台可选项、未缓存归档分别列出。即便声明为 MIT 等许可，
也不能把 metadata 许可证表达式当成已找到所需版权/许可原文。此处不下载不确定来源补丁，
不使用相邻版本文本来假装精确版本已核实。源文件中的嵌入版权头并未穷尽扫描。

该源码包不附 registry/node_modules 依赖树、编译工具链或 sysroot。实际分发二进制时，还需按
目标平台检查 GTK/WebKit/系统库、安装包内真实文件和相应源代码/notice 义务。
运行 inventory 成功只表示清单生成完成，不是法律意见或发行许可确认。

## 可移植复现

先按项目正常安装依赖以建立缓存，再运行（Python 3.11+）：

```sh
python3 scripts/license-inventory.py
python3 scripts/license-inventory.test.py
```

默认 Cargo registry 是 `CARGO_HOME/registry`，未设置 CARGO_HOME 时是 `~/.cargo/registry`。
也可明确指定一个已存在的 registry：

```sh
python3 scripts/license-inventory.py --cargo-registry /your/cargo/registry
```

如持有上述精确 upstream keepass crate 归档，显式加 `--vendor-archive /your/keepass-0.15.2.crate`
即可重做 LICENSE 对比。没有该参数会如实记为未重新对比上游归档，不静默依赖私有 /tmp 文件。
没有联网、执行 package code、修改系统设置或调用 Cargo；归档校验失败返回非零。

运行会更新 evidence/licenses/inventory.json 与 THIRD_PARTY_NOTICES.txt。审阅冻结包时应使用
`--output`、`--notices` 把新结果写到包外，避免把新收集结果覆盖成历史证据。
当前 hash 表示相应那次运行输入；依赖、helper 或安装平台变化后，新清单可能不同。
