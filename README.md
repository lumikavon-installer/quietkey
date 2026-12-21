# 密钥管家 / quiet-key · 0.2.3

应用名为「密钥管家」，英文名为 `quiet-key`。应用、窗口、托盘和安装包共用 `KEY` 字母图标。命令名为 `quiet-key-cli`。

**Windows 优先、Linux 桌面目标；macOS 当前 fail-closed，不支持使用。** 这是全新重建版，不是已丢失的 0.1 ZIP；原包的测试结论没有沿用。源码包含真实本地加密引擎、桌面适配层和 13 个 React 界面，不需要远程服务。当前已完成下列源码分层验证，**请先用虚构数据测试，不要把候选当成已完成原生安全验收的正式产品**。准确状态见 [候选状态](CANDIDATE_STATUS.md) 和 [验证记录](docs/VERIFICATION.md)。Windows 实机、完整原生 GUI、系统剪贴板和睡眠/系统锁联动仍待目标环境验收；六小时实质开发要求尚未确认满足。

## 功能

- 单一加密库：创建、解锁、更换主密码、主动/退出/失焦锁定、可配置闲置锁；新 WebView/刷新强制锁定。
- 条目标题、用户名、密码、URL、备注、分组、收藏、到期日、创建/更新时间；CRUD、搜索、筛选、排序及批量选择删除；密码默认隐藏、限时显示；用户名/密码/URL 复制及尽力安全清除；详情与列表菜单可用系统默认浏览器打开 HTTP/HTTPS 网址，复制密码成功显示右下角提示。
- 分组增删改和计数，删除分组保留条目并移到“未分组”；密码生成器默认 12 个字符，支持长度、字符集、排除混淆字符；弱、重复、到期及长期未更换提示。
- CSV 字段映射/预览、KeePass 常见嵌套 XML、受限 KDBX 3.1/4.0/4.1 读取；重复跳过/覆盖/保留两份；预览绑定会话和库版本；空分组也可以导入。详见 [兼容性和资源限制](docs/IMPORT_COMPATIBILITY.md)。不支持 key file/Windows 用户账户复合密钥；不迁移附件、历史或自定义扩展，预览会给提示。
- 通过系统文件对话框创建加密备份及恢复，不提供明文导出。备份不能覆盖现有文件，也不能写进当前库目录。恢复需要备份当时的主密码。
- 专有 `.qkx` 格式加密导入导出：导出密码至少 12 个字符；导入预览后合并条目和分组，保留收藏与时间信息，支持空分组。导入覆盖重复项时沿用当前条目的身份、创建时间和收藏状态。
- 欢迎、创建、解锁、库、详情、编辑、生成器、分组、导入、备份、设置、安全概览、帮助共 13 视图；键盘导航、移动窄屏布局、加载/错误/空状态与并发操作保护。

## 环境与启动

包含无边框窗口、托盘、启动偏好、手势解锁、Ctrl+P 快速搜索、密码复制 30 秒清理和本地 Unix socket 自动化。使用说明及边界见 [桌面功能说明](docs/DESKTOP_FEATURES.md)，CLI 用法见 [quiet-key-cli](docs/quiet-key-cli.md)，完整操作 skill 见 [skills/quietkey](skills/quietkey/SKILL.md)。

主窗口内按 `Ctrl+P` 打开快速搜索。按 `Ctrl+Alt+K` 显示或隐藏独立快捷窗体。每次打开先用手势、PIN 或主密码认证。按 Enter 或点击条目右侧的查看按钮打开详情。Ctrl+Shift+Enter 复制密码，Shift+Enter 复制用户名，Alt+Enter 复制网址，Ctrl+Enter 打开网址。「打开主应用」切换到主窗口。全局快捷键可在「设置 → 常规」修改。

默认 `Alt+K` 显示主窗口，或锁定密码库并收起至托盘。可在「设置 → 常规」更改。关闭窗口默认收起至托盘，托盘菜单可以恢复窗口或退出。开机自启动和 `--silent` 静默进入托盘。再次正常启动会唤起已有窗口。窗口位置、尺寸、最大化状态和列表或网格视图保存在本机。

“设置 → 解锁方式”支持密码、手势和 PIN。PIN 为 4–12 位数字，设置时验证主密码并重复确认；错误后需要主密码，修改主密码和恢复密码库后清除 PIN。标题栏显示配置同步状态，自动同步由 AI Config Manager 的日程控制。Windows 安装包提供简体中文和 English 选择，并用选定名称创建桌面与开始菜单入口。

需要 Node.js **24.19+**、npm、Rust stable 和相邻目录 `../2-ai-config-manager` 中的 Rust 同步桥。版本以 `package-lock.json` / `Cargo.lock` 固定；不要手工删锁文件后把新依赖结果当成已验证版本。

配套更新两个工程后再打包。Windows 发布工作流可通过 `AI_CONFIG_MANAGER_REF` 指定已发布的管理器提交，默认读取管理器的 `main`。

Windows 建议受支持的 Windows 10/11 x64，安装 Microsoft C++ Build Tools 的桌面 C++ 工作负载和 WebView2 Runtime；Linux 需要 GTK 3、WebKitGTK 4.1 开发/运行时、编译器等。按 [Tauri 官方系统前置条件](https://v2.tauri.app/start/prerequisites/) 安装。私密 WebView 的实际读回检查不通过时，应用拒绝打开库。macOS 即使可编译也会拒绝初始化。

在项目根目录运行：

```sh
npm ci
npm run tauri -- dev
```

`npm run dev` 仅启动 127.0.0.1:1420 的前端开发服务器；普通浏览器没有本地后端，不能操作真实密码库。生产没有模拟数据回退。测试专属 demo 不在正式入口启用。

构建可执行程序（不打安装包）：

```sh
npm run tauri -- build --no-bundle
```

构建本机平台安装包：Windows `npm run tauri -- build --bundles nsis --config src-tauri/tauri.package.windows.json`；Linux `npm run tauri -- build --bundles deb --config src-tauri/tauri.package.linux.json`。打包前会构建 CLI；Windows 安装需要管理员权限并将 CLI 放入 System32，Linux deb 将其放入 `/usr/local/bin`。源码包不是签名安装程序。

`source scripts/env.sh` 只是 Bash 环境便利入口，优先使用标准已安装 Rust。云端可选用户目录 Linux 开发 sysroot 见 [环境记录](docs/LINUX_ENV_RECOVERY.md)，不是可分发运行时，也不替代系统完整依赖。

## 测试

```sh
npm run check
npm run format:check
cargo test -p quietkey-core --locked -- --test-threads=1
cargo test -p quietkey-desktop --lib --locked -- --test-threads=1
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo fmt -p quietkey-core -p quietkey-desktop -- --check
# 安装了本机桌面依赖后：
cargo check -p quietkey-desktop --features desktop --locked
```

真实 Rust Service 与 React 测试桥接入口见 [UI 验证说明](docs/UI-QA.md)。stdio/JSDOM 实链路并不等于真实 Tauri IPC、WebView 或系统剪贴板验收。所有 fixtures 为虚构数据；不要把个人密码放入测试或截图。测试失败/环境阻塞保留在 `evidence/`。

## 数据与恢复

Tauri `app_local_data_dir()`：Windows 通常为 `%LOCALAPPDATA%\app.quietkey.recovered`；Linux 通常为 `$XDG_DATA_HOME/app.quietkey.recovered`，未配置时为 `~/.local/share/app.quietkey.recovered`。目录内有 `vault.qkv`、`vault.qkv.recovery`、`vault.qkv.lock`。锁文件不含主密码。首次成功创建即初始化版本化格式，无外部数据库迁移命令；未知格式版本会明确拒绝。

主密码不写入磁盘，遗忘后无法找回。恢复副本是上一轮加密库，可通过“恢复备份”选择；恢复前请保留现有加密文件，选择并核对正确密码。程序不自动扫描或读取其他密码管理器目录。

更换主密码不能撤销旧备份、系统快照或崩溃遗留的旧密文：外部备份仍使用备份时密码。主库已更换但恢复副本更新失败时会给部分成功提示，不把已改密报告成完全未执行。原子发布、故障回执、Windows 路径限制见 [存储和恢复协议](docs/STORAGE_RECOVERY.md)。

## 安全边界与项目结构

- Argon2id + XChaCha20-Poly1305，随机盐/nonce、完整格式头认证、输入资源上限；详见 [密码学](docs/CRYPTOGRAPHY.md)。不要将此实现称为独立专业密码学审计。
- 主密码/密钥/核心明文采用尽力清零。JavaScript 字符串、序列化、操作系统和第三方库中不能保证抹去每份副本。系统剪贴板历史/同步可能保留复制内容；详见 [剪贴板边界](docs/CLIPBOARD.md)。
- 无云、遥测、远程 AI 或账号系统；操作系统备份、云盘、恶意本机进程仍可能复制文件或截取输入。本地离线不等于系统没有同步。
- `crates/vault-core/`：密码学、模型、文件事务、会话、导入、生成器。
- `src-tauri/`：严格命令路由、原生对话框、剪贴板、WebView 隐私检查。
- `src/`：React 13 视图；`vendor/keepass/`：MIT 上游库及小范围资源限制补丁；`vendor/glib/`：原许可与官方迭代器两行回补。
- `docs/`：架构、协议、平台/兼容边界；`evidence/`：本重建版本的实际检查记录；`crates/vault-core/tests/imports/fixtures/` 及 `crates/vault-core/tests/fixtures/`：虚构兼容样例。

第一方源码交付委托用户本人使用和维护，尚未选择对外公开许可证，见 LICENSE；第三方依赖仍适用各自许可证。上游许可证和补丁来源随源码保留；发布安装程序前还需完整确认目标平台动态库/打包许可证义务。

源码包内容、清单核验及复现说明见 [源码交付](docs/SOURCE_DELIVERY.md)，第三方许可清单与尚待补齐项目见 [第三方声明](docs/THIRD_PARTY.md)。
