# 重建版源码交付与完整性校验

## 这份包是什么

主交付格式为 `quietkey-recovered-source-0.2.0.zip`，解压顶层为 `quietkey/`。
它是重新实现、重新测试的源码候选，**不是丢失的 0.1.0 包，也不继承该包的测试或审查结论**。
准确产品状态以根目录 `CANDIDATE_STATUS.md`、`README.md` 和 `docs/VERIFICATION.md` 为准。
ZIP 完整性通过不等于 Windows/MSVC、原生 WebView、剪贴板、对话框、安全或许可验收通过。

包含：应用/核心/桌面源码，锁文件，开发配置，补丁依赖与原许可证，公开虚构样例，
文档、脚本及本次已有验证记录。第一方交付许可状态见根目录 `LICENSE`；第三方原许可不变。
不包含：`target`、`node_modules`、`dist`、工具链/sysroot、浏览器报告/缓存、真实密码库或凭据。
依赖仍需通过正常的 npm/Cargo 安装流程取得，因此源码包不是离线依赖安装镜像。
普通用户使用标准安装的 Node/Rust 和平台前置条件；不要把本次构建目录当成安装要求。

Windows 为优先目标，需要 Microsoft C++ Build Tools、Rust MSVC 和 WebView2。
Linux 需要正常安装的 GTK3/WebKitGTK 4.1 开发及运行依赖；可选 sysroot 工具只供开发。
macOS 当前原生隐私核验未支持，会拒绝初始化。具体步骤和版本见 README。

## 下载后校验

首先把整个 ZIP 的 SHA-256 与随交付消息发布的值核对。PowerShell 示例：

```powershell
Get-FileHash .\quietkey-recovered-source-0.2.0.zip -Algorithm SHA256
Expand-Archive .\quietkey-recovered-source-0.2.0.zip -DestinationPath .\quietkey-source
cd .\quietkey-source\quietkey
py -3 scripts/package-source.py --verify ..\..\quietkey-recovered-source-0.2.0.zip
```

工具需要 Python 3.11+，只读 ZIP 验证，不自行解压或执行包内程序。Linux 可使用 `python3`。
`SOURCE-MANIFEST.json` 列出每份交付文件的实际字节数及 SHA-256，涵盖路径转换清单；
清单自身不列自身哈希，整个 ZIP 的可信交付哈希负责覆盖它。
归档内自述清单不是发布者数字签名，不能单独证明身份或测试真实性。

如果解压后的源码和证据尚未改动，可进一步比较：

```powershell
py -3 scripts/package-source.py --verify ..\..\quietkey-recovered-source-0.2.0.zip --source-tree
```

校验器拒绝路径穿越、符号链接/非普通成员、重复及大小写冲突、Windows 设备名/数据流路径、
加密成员，以及超出文件数/文件体积/总量上限的包。校验失败不能当作通过。

## 路径转换与原始证据

只有 `evidence/`、`qa/` 下 UTF-8 文本及有界 `.json.gz` 文本在**交付副本**中做路径转换：

- `<PROJECT_ROOT>`：源码根目录
- `<BUILD_WORKSPACE>`：开发工作区
- `<BUILD_HOME>`：构建用户目录
- `<BUILD_TEMP>`：临时目录

工作树原日志不会改写。每个变换记录在 `SOURCE-TRANSFORMS.json` 中，包含原始与交付
SHA-256/字节数、变换类型及占位符；gzip 同时记录解压内容的两组哈希/大小。
测试失败、警告、退出码、计数和结论保持原样。若原日志引用检查点哈希，该哈希仍指原字节，
不应误用为脱敏交付副本的哈希。原始哈希不是对未交付原文件的独立认证，也不能证明测试已执行。

vendor/keepass 的两份生成测试日志原样复制到 `evidence/vendor-keepass/` 后交付，
原始 vendor 日志保留在开发目录但不重复打入 ZIP。该目录说明和原哈希记录对应来源。
真正第三方源码、上游 LICENSE/PATCHES 和根目录完整 notice 文本不会做路径重写。
许可证证据清单只存标识/哈希；完整原文在 `THIRD_PARTY_NOTICES.txt`。

打包器拒绝环境文件、常见密钥/凭据文件、意外数据库及未知压缩文件。只有经过说明并固定哈希的
九份公开 KeePass fixture 可放行（其中 key-file fixture 仅用于拒绝路径测试，没有密钥文件）。
另仅放行两份精确路径/哈希固定的公开 Debian Packages.xz 元数据，签名/索引证据保留不改。
这些是误打包防护，不能识别任意命名文本中的所有秘密。所有例子与测试密码均为公开虚构值，
不得保护实际账号。不要把真实导出、个人密码或日志秘密放进项目。

## 重跑独立脚本测试

```sh
python3 -m unittest discover -s scripts/tests -v
python3 scripts/license-inventory.test.py
```

这些 Python 测试不运行 Cargo、浏览器、真实用户密码库或依赖包代码。Linux 本次通过不等于
Windows 实机通过。若 Windows 不能创建符号链接 fixture，只允许 WinError 1、50、1314
明确跳过该 fixture；其它错误仍失败，不要求更改 Developer Mode、权限或安全设置。
ZIP 成员的符号链接拒绝测试无需系统符号链接权限，始终执行。跳过项不算平台验收通过。

本次应用、Rust/React stdio 与 GUI 各层命令和实际结果以 README/UI-QA/VERIFICATION 为准。
普通浏览器没有原生密码库后端；不能把测试专属 fixture 或 stdio 适配器当作真实 Tauri IPC。

## 许可证清单重现

`scripts/license-inventory.py` 不联网，不执行 Cargo/npm 或包代码。依次选择显式
`--cargo-registry`、`CARGO_HOME/registry`、用户主目录的 `.cargo/registry`；
没有本次工作区目录依赖。它检查锁定 Cargo 包归档的 checksum 与身份，并收集本机已安装
npm 包的独立 notice 文件。npm lock 的 tarball integrity 仅记录，未据此重新验证安装树。
缺少缓存、平台可选包或独立 notice 会明确报告，不会虚构补齐。详情见 `THIRD_PARTY.md`。

## 冻结后重新打包

停止所有源码与证据写入后运行：

```sh
python3 scripts/package-source.py --output artifacts/quietkey-recovered-source-0.2.0.zip
python3 scripts/package-source.py --verify artifacts/quietkey-recovered-source-0.2.0.zip --source-tree
```

固定 Python/zlib 环境、输入和规则时，重复输出字节相同；没有源时间戳或构建用户名元数据。
解压后重新打包会保留已声明的原始转换历史；已转换证据改变或发生第二轮未审核转换则拒绝。
最终核验的新日志写到排除范围 `artifacts/` 或临时目录，避免核验记录本身改动已冻结源树。
实际交付还须持久保存到用户可下载的文件存储并确认文件 ID；仅保存工作区路径不足以交付。
