# QuietKey 0.2.1 验证记录

验证日期：2026-10-24，Windows x64。

发布源码：`d170f154b14d82ee8dd38e06de6972e902668ccf`，标签 `v0.2.1`。

## 自动检查

- 前端：25 个测试文件、185 项测试通过，TypeScript 与 Vite 生产构建成功。
- Rust 核心：89 项测试通过。
- Rust 桌面服务：GitHub Actions 中 50 项测试通过、1 项显式忽略。
- 会话世代边界修正后，本地服务相关 23 项测试通过，包括旧世代认证不能恢复锁定状态。
- `cargo clippy -p quietkey-desktop --lib --locked -- -D warnings` 通过。
- 修改的前端文件、安装配置与工作流通过 Prettier 检查，Rust 格式检查通过。
- Playwright：680×520 与 420×400 两项通过。20 条结果时列表内部滚动，四个操作按钮保留在视口内。
- 原生隔离虚构数据：11 项检查通过，详见 `release-0.2.1-native-results.json`。

PIN 检查覆盖设置时主密码验证、6–12 位数字限制、确认一致性、错误后持久锁定、主密码恢复、主窗口解锁、快捷窗口独立认证、移除与主密码修改后清理。快捷搜索检查覆盖四类操作快捷键、无网址时禁用、只允许无内嵌凭据的 HTTP/HTTPS 地址及认证失效。

## Windows 安装

本机构建 NSIS 安装包成功。安装前实际打开语言选择框，读取到 English 与“中文（简体）”；选择简体中文后，欢迎、升级、目录及完成页面均为中文。

通过中文向导保留旧版数据升级，再用最终包完成更新。随后下载 GitHub Release 的安装包与 SHA256SUMS.txt，校验 SHA-256 后使用该发布包再次安装，退出码为 0。

发布包 SHA-256：

`fe0a2d165ea2da024202f63ee273c6198f9e081223c9593509a2d38815734ba4`

安装后的 `quietkey-desktop.exe` 与从 GitHub 安装包提取的程序逐字节哈希一致，产品版本为 0.2.1。安装版正常启动并退出；主密码库保持锁定，手动打开快捷搜索正常，未认证检索被拒绝。

本机同时运行的 QuietKey 开发实例占用 Ctrl+Alt+K，安装版如实返回快捷键未注册。临时使用 Ctrl+Alt+F11 验证安装版可注册全局快捷键后退出，原设置文件已恢复为安装前的完全相同字节。没有终止该开发实例。

安装前后对原有 `vault.qkv`、`vault.qkv.recovery`、`gesture.qkg`、`preferences.json`、`unlock-method` 共 5 个文件核对 SHA-256，全部保持一致。测试未解锁或修改原有密码库。

安装包未做代码签名。Linux 安装和系统睡眠/锁屏联动不在本次验证范围内。

## 发布

私有仓库：<https://github.com/lumikavon/quietkey>

Release：<https://github.com/lumikavon/quietkey/releases/tag/v0.2.1>

工作流：<https://github.com/lumikavon/quietkey/actions/runs/40102730469>，结果 success。

附件：`QuietKey_0.2.1_x64-setup.exe`、`SHA256SUMS.txt`。

本记录为发布完成后的证据补充，版本标签仍指向经 CI 构建的源码提交。
