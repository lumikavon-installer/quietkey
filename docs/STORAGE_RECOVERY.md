# QuietKey 存储、恢复与备份边界

本文件说明重新构建源码中的存储协议。测试状态以当前版本实际运行记录为准，不继承此前丢失版本的测试结论。

## 文件与锁

单个数据目录包含 `vault.qkv`、`vault.qkv.recovery` 和 `vault.qkv.lock`。Store 在整个生命周期持有 fs2 独占锁；第二个遵守此协议的进程不能同时写入。锁文件不是密码库，不保存密码、密钥或明文条目。

Unix 数据目录为 0700，新密码库、恢复副本、备份及锁文件为 0600。读取使用 O_NOFOLLOW 与 O_NONBLOCK，随后检查打开句柄指向普通文件，避免符号链接替换和 FIFO 阻塞。单个加密文件上限 32 MiB，读取同时检查元数据长度和实际读到的字节数。存储层不会解密或记录文件内容。

目录身份由保持打开的原生文件句柄核对。所有运行时错误使用固定中文消息，不包含本机路径、文件内容或底层凭据。

## 普通保存

1. 对当前加密文件计算 SHA-256，与调用方上次读取的指纹比较；新建要求目标不存在。
2. 先在主库同目录随机创建新候选 tempfile，写入完整加密字节并同步文件；此阶段失败连旧恢复副本也不改动。恢复副本自身的发布也使用独立的同目录 tempfile。
3. 对已有密码库，先将旧的完整加密字节发布到恢复副本。恢复副本无法确认保存时，不开始替换主库。
4. 主库发布前再次核对预期指纹。新建使用最终的 no-clobber 文件系统操作，已有意外同名文件不会被初始化覆盖。
5. Unix 发布后同步父目录。Windows 使用下述窄 Win32 路径。

指纹检测是对已观察到的外部修改的防护，并非操作系统级比较交换。主动使用相同系统权限篡改目录或恰好在最后核对后并发替换文件的进程，不属于该协议能完全隔离的威胁范围。

## 发布回执

`CommitOutcome.fingerprint` 指向本次候选加密字节。仅当发布成功或目标内容可观察为完整候选时返回该回执。

- `durability_confirmed=true`：本平台要求的同步与发布调用返回成功；不代表已经进行掉电验证。
- `durability_confirmed=false`：候选字节已发布或可观察，但后续同步未确认。调用方必须发出警告、锁定会话，并要求重新打开核对，不能显示普通保存成功。
- `PERSISTENCE_UNKNOWN`：Windows 发布调用失败，且无法读回完整候选。调用方必须锁定会话，不得声称保存或密码轮换已完成，也不得继续按旧状态写入。
- 发布前失败：不开始本次主库替换。恢复副本可能已成功更新，仍应保留已有文件。

低层失败不会触发静默删除、回滚覆盖或自动重试另一份明文。清理只针对当前随机临时文件；无法确认临时源身份时宁可遗留加密临时文件，也不删除可能复用旧文件名的后继文件。

## 主密码轮换

引擎必须独立加密新主库和新恢复副本，使用各自正确的随机盐/nonce。存储层先发布新主库，确认该阶段后才更新恢复副本。

- 主库发布前失败：旧主库及旧恢复副本保持不变。
- 主库已发布但未确认同步：返回已发布回执和耐久警告，不触碰恢复副本。
- 主库成功、恢复副本失败：返回主库成功回执，`recovery_updated=false`。旧恢复副本可能仍需旧主密码；界面必须解释这个部分成功结果。
- 外部备份完全不改写，历史备份继续使用备份时对应的主密码。

本协议的故障注入只在测试构建中编译。真实临时磁盘测试模拟不同阶段的返回错误，并检查确切文件字节；它们不是断电测试。

## 加密备份

备份必须与当前主库的完整加密字节一致。解析目标后再次核对主库内容，避免把已变化的主库误报成所选版本。

目标父目录先由操作系统 canonicalize，再逐级比较原生目录身份，拒绝密码库目录及其整个子目录树，包括映射到该目录树的别名。目标使用最终 create-new/no-clobber 发布；已有普通文件、符号链接或硬链接都不能被覆盖。备份同步不确定统一为 `BACKUP_UNCERTAIN`，保留可能创建的文件，提示核对并使用新文件名重试，不将其当成主库会话状态已改变。

Windows 备份只接受普通盘符限定的绝对路径。拒绝 UNC、设备/调用方 verbatim 命名空间、ADS、相对路径、点路径组件、保留设备名、尾点/尾空格和其他模糊输入。对已 canonicalize 的父目录使用 GetVolumePathNameW 和 GetDriveTypeW，仅允许固定或可移动本地卷。此限制是产品输入策略，不是自行重写 Windows 路径规范化。

## Windows 发布与验证限制

临时文件保持 tempfile 的随机创建和安全权限行为。路径通过 OsStr 的 UTF-16 编码传入 Win32，显式拒绝嵌入 NUL，不做有损 UTF-8 转换，不自行拼接 `\\?\` 前缀。

helper 清除 FILE_ATTRIBUTE_TEMPORARY、再次同步文件，再调用 MoveFileExW。标志始终包含 MOVEFILE_WRITE_THROUGH；只有明确允许覆盖时增加 MOVEFILE_REPLACE_EXISTING。绝不允许 COPY_ALLOWED 或 DELAY_UNTIL_REBOOT。成功立即禁用旧临时路径的清理。

调用失败不是回滚凭证。仅当 no-clobber 返回 ERROR_FILE_EXISTS / ERROR_ALREADY_EXISTS，且原临时文件仍可确认位于原源名时，将其视为同名冲突；其余情况进入目标内容核对或状态未知处理。

MOVEFILE_WRITE_THROUGH 的官方显式 flush 说明针对 copy/delete move，本 helper 不启用该模式。因此，不以 API 成功推导 Windows 掉电、所有文件系统、同步盘、存储控制器或驱动均已验证。Windows 原生 MSVC 构建、NTFS/可移动卷行为、真实文件锁和崩溃/掉电验收仍须独立执行并记录。

官方 API：
- https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-movefileexw
- https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-setfileattributesw
- https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getvolumepathnamew
- https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getdrivetypew
