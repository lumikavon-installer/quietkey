---
name: quietkey
description: 通过本地 Unix socket 操作 QuietKey 静钥密码管理器，包括状态、创建和解锁密码库、手势设置、条目与分组增删改查、批量删除、搜索、独立认证快捷搜索窗和全局快捷键、密码生成与复制、网址打开、专有格式导入导出、KeePass 导入、备份恢复、设置、窗口和托盘。用户提到 QuietKey、静钥或要求操作其中的密码库时使用。
compatibility: Python 3.9+，运行中的 QuietKey 桌面应用；Windows 10/11 AF_UNIX 或 Linux Unix domain socket。
---

使用本技能目录下的 `scripts/quietkey.py`，读取 `references/commands.md` 后执行对应命令。所有数据来自运行中的真实应用，不使用模拟响应。

1. 先执行 `python <skill-dir>/scripts/quietkey.py get_status`，确认连接和锁定状态。
2. 参数通过标准输入传入 JSON，添加 `--request`。主密码、条目密码和手势不要出现在命令行参数、日志或临时文件中。不要读取或打印 socket.json 中的令牌。
3. 已锁定时，优先让用户在应用内解锁；只有用户明确提供并要求使用凭据时才调用解锁接口。手势失败后改用主密码。
4. 修改前读取 `get_snapshot` 获取最新 revision，使用该 revision 提交写操作。冲突时重新读取并核对，避免盲目覆盖。收到 COMPLETED_SESSION_CHANGED 时核对保存结果，不自动重试。
5. 搜索基于 `get_snapshot` 的标题、用户名、网址、备注、分组，响应不含密码。只有明确需要查看密码时才读取 `get_entry`；复制优先用 `copy_secret`，该接口不返回明文，密码 30 秒后自动清理。
6. 调用导入、导出、备份或恢复的文件选择命令会打开本机对话框，用户需在应用内选文件。导入用返回的 selectionId 继续，先预览再按用户指定重复策略提交；专有格式导出使用独立导出密码。恢复会替换当前密码库，执行前明确目标和用户授权。
7. 直接报告命令回执，失败时保留 code/message，不把未完成操作说成成功。自动化写入会同步应用界面。

请求格式：一行 `{"token":"…","command":"get_status","request":null}`；响应 `{"ok":true,"result":…}` 或 `{"ok":false,"error":{"code":"…","message":"…"}}`。客户端自动发现端点和本次进程令牌。无需网络端口。

示例：

```sh
python <skill-dir>/scripts/quietkey.py get_snapshot
python <skill-dir>/scripts/quietkey.py security_report
```

有参数时通过工具的 stdin 能力传入 JSON；无 stdin 能力时可用 Python 导入该脚本的 `call(command, request)`，避免把秘密拼进 shell 命令。非秘密参数可通过管道传入。
