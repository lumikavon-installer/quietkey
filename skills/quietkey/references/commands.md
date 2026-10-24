# QuietKey 本地命令

单次连接一行 JSON，最大 1 MiB。客户端超时 120 秒；文件对话框请在超时前完成，超时后先核对状态。socket.json 在应用本地数据目录：Windows `%LOCALAPPDATA%/app.quietkey.recovered`；Linux `$XDG_DATA_HOME/app.quietkey.recovered`（默认 `~/.local/share`）。令牌每次启动轮换。所有后端命令沿用会话检查，独立客户端不建立独立密码库会话。

## 认证与会话

| 命令 | request | 结果 |
|---|---|---|
| get_status | null | exists, unlocked, vaultPath |
| initialize_session | null | 强制锁定后返回状态；自动化通常使用 get_status |
| create_vault | name, masterPassword | Snapshot |
| unlock_vault | masterPassword | Snapshot |
| lock_vault | null | null |
| record_activity | null | 更新闲置计时 |
| gesture_status | null | enabled |
| verify_master_password | masterPassword | null，已解锁会话内验证主密码，不改变会话 |
| set_unlock_method | method: password/gesture/pin | null，需已解锁；对应凭据需先配置，密码模式保留凭据 |
| set_gesture | masterPassword, pattern | null，需已解锁且验证主密码 |
| remove_gesture | null | null，需已解锁 |
| unlock_gesture | pattern | Snapshot，失败后需主密码 |
| set_pin | masterPassword, pin | null，需已解锁并验证主密码，PIN 为 6–12 位 ASCII 数字 |
| remove_pin | null | null，需已解锁 |
| unlock_pin | pin | Snapshot，失败后跨重启要求主密码 |

pattern 是 1–9 的不重复数字字符串，至少 4 个点，顺序按从左到右、从上到下编号。界面自动补全跨过的中点。

gesture_status 还返回 configured（是否已配置手势）和 method（默认解锁方式）。手势设置弹窗先调用 verify_master_password，再绘制和确认；set_gesture 保存时再次验证主密码，并启用手势方式。

## 条目、分组、安全

| 命令 | request | 结果 |
|---|---|---|
| get_snapshot | null | name, revision, entries（不含 password）, groups, settings |
| get_entry | id | 完整条目含 password；仅在明确需要时调用 |
| save_entry | entry, revision | Snapshot |
| delete_entry | id, revision | Snapshot |
| delete_entries | ids: string[], revision | Snapshot；整批原子删除，空列表、重复 ID 或不存在的条目会拒绝整批操作 |
| save_group | group: {id,name}, revision | Snapshot |
| delete_group | id, revision | Snapshot，条目保留并移入未分组 |
| generate_password | length, uppercase, lowercase, digits, symbols, excludeAmbiguous | 密码字符串 |
| copy_secret | entryId, field: username/password/url | null；密码固定 30 秒清除 |
| copy_generated | password | null；固定 30 秒清除 |
| open_entry_url | id | null；校验条目网址后通过系统默认浏览器打开，仅接受无内嵌凭据的 HTTP/HTTPS |
| security_report | null | weak, reused, expired, old（条目 ID 数组） |

entry 格式：`{id,title,username,password,url,notes,groupId,favorite,expiresAt}`。新 id 使用 UUID；未分组 groupId 为 null，expiresAt 为 Unix 毫秒或 null。

## 导入、备份、恢复

| 命令 | request | 结果 |
|---|---|---|
| choose_import_file | format: csv/xml/kdbx/quietkey | {selectionId,name} 或 null |
| preview_import | selectionId, format, mapping, sourcePassword | token、统计、问题及样本 |
| commit_import | token, policy: skip/keepBoth/overwrite, revision | snapshot、统计 |
| cancel_import | token 或 null | null |
| backup_vault | null | {path,createdAt} 或 null |
| choose_restore_file | null | {selectionId,name} 或 null |
| restore_vault | selectionId, masterPassword | Snapshot |
| export_collection | masterPassword（独立导出密码，至少 12 个字符） | {path,createdAt} 或 null；弹出保存对话框，写出 .qkx 加密文件，不覆盖已有文件 |

mapping 为 null 使用自动映射；CSV 显式映射是 `{title,username,password,url,notes,group,expiresAt}`，每个值为零基列号或 null。sourcePassword 用于 KDBX 或 QuietKey .qkx，其余为 null。备份和专有格式导出均不输出明文文件。KeePass 2 支持常见 KDBX 3.1/4.0/4.1、XML 与 CSV 导入，具体限制见项目 docs/IMPORT_COMPATIBILITY.md。

批量删除先核对明确的 ID 清单和用户授权，再读最新 revision 提交一次 delete_entries；不要循环单条删除模拟批处理。网址只在用户要求打开时调用，不自动打开导入数据里的网址。密码生成器、编辑器及后端生成选项默认长度均为 12；自动化建议传完整生成选项以明确所需策略。

## 设置与窗口

| 命令 | request | 结果 |
|---|---|---|
| update_settings | settings, revision | Snapshot |
| change_master_password | currentPassword, newPassword | changed, durabilityConfirmed, recoveryRekeyed, sessionLocked, warning |
| get_preferences | null | autoStart, silentStart, closeToTray, language |
| update_preferences | autoStart, silentStart, closeToTray, language: en/zh-CN, quickSearchShortcut（默认 Ctrl+Alt+K） | 保存后的偏好；快捷键冲突返回 SHORTCUT_UNAVAILABLE，保留原组合 |
| window_action | action | null |

settings：`{autoLockMinutes:1..120,clipboardSeconds:5..120,lockOnBlur:boolean,revealSeconds:5..60,theme:"light"/"dark"/"system"}`。clipboardSeconds 只控制用户名和 URL；密码始终 30 秒。

window action：`minimize`、`maximize`（切换还原）、`close`（遵循关闭到托盘）、`show`、`drag`（界面使用）、`quit`（锁定后退出）、`devtools`（仅 debug/dev 接受）。托盘右键提供显示、锁定、退出，双击显示窗口。静默启动启动时隐藏窗口，托盘可恢复。

## 独立快捷搜索

| 命令 | request | 结果 |
|---|---|---|
| quick_window | action: toggle/hide/drag | null；toggle 显示或隐藏独立搜索窗，显示前要求认证 |
| quick_shortcut_status | null | {registered:boolean}，确认本次进程是否注册了设置中的全局快捷键 |
| quick_status | null | {visible,authenticated,exists}，不返回库路径或内容 |
| quick_authenticate | masterPassword、pattern、pin 中仅一项非 null | null；只认证快捷搜索，不解锁主窗口 |
| quick_search | query | {entries:[{id,title,username,url,group}],total,theme}，最多 100 项，不含密码 |
| quick_copy | entryId, field: password/username/url | null；后端直接复制，密码仍固定 30 秒清除 |
| quick_open_url | id | null；独立认证会话内验证网址并使用默认浏览器打开 |
| quick_activity | null | null；有用户操作时更新快捷搜索闲置计时 |

隐藏后会清空快捷搜索认证和结果，再次显示需重新认证。不要通过 quick_authenticate 绕过用户在认证弹窗中的操作；用户明确提供并要求使用凭据时才调用。每次调用搜索/复制均验证独立会话、主库指纹和锁定世代。快捷窗口本身仅获准读取偏好、手势可用状态和上述检索/复制接口，不能调用 get_snapshot/get_entry 或编辑操作。Ctrl+P 仍用于主窗口内的搜索。
