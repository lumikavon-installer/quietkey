# 重建实施记录与故事清单

## 范围和顺序

0.2 是遗失工作区后的重新实现。先确立接口和版本化模型，恢复密码学/存储/导入纯核心，与 React 原型并行；随后将同一核心接到严格 Service、Tauri和测试专属stdio；最后重新回归、打包并持久保存。检查点00:07/00:16/00:28均保留准确内容，不称为已完成产品。

选择 Rust 核心 + Tauri 2 + React/TypeScript；不复制 KeePass 界面或产品代码。KeePass 读取使用 MIT keepass 0.15.2，保留来源和有限防资源耗尽补丁。视觉原型/信息架构见 UI-DESIGN.md 与 UI-ARCHITECTURE.md。

## Stories 与验收证据入口

| Story | 实现 | 本版本验证入口 |
|---|---|---|
| S01 首次创建/解锁/错误密码 | engine OpenJob、crypto、欢迎/认证视图 | crypto、engine_tests、service_tests |
| S02 会话主动/刷新/闲置/失焦/退出锁 | SessionControl原子代次、Service、desktop、前端epoch | Service锁后payload、clock-gap、UI StrictMode；OS实机待验 |
| S03 更换主密码与部分成功回执 | RekeyJob、commit_rekeyed、固定元回执 | engine+storage故障边界、Service真实新旧密码 |
| S04 条目 CRUD/搜索/收藏/排序/组移动 | EntryDraft、revision、库/详情/编辑视图 | engine真实文件、UI筛选与并发、stdio跨层 |
| S05 受控显示/复制和清除 | limit reveal、OwnedClipboard摘要/代次/有限重试 | UI定时清理、clipboard18；OS剪贴板待验 |
| S06 安全随机生成与安全概览 | uniform rejection generator、弱/重复/到期/旧密码 | password5、core/React报告 |
| S07 分组与删除保留条目 | groupCRUD/unassigned、计数 | engine组删除、UI组编辑revision |
| S08 CSV字段映射 | CSV别名、数字字段映射、隐藏密码预览 | importer、UI导入、真实Service/React CSV |
| S09 XML与KDBX兼容/限制 | bounded XML、vendorKDBX预检和补丁 | import30，60组合，官方虚构fixtures，vendor套件 |
| S10 导入事务和冲突 | token/revision/epoch、3策略、空组计数 | engine三策略/旧token/无效行，Service旧cancel，新React空XML |
| S11 加密备份恢复 | 原生选择、同字节校验、no-clobber、恢复密码认证 | persistence真实磁盘、Service/stdio重开 |
| S12 本地文件耐久和失败 | processlock/fingerprint/temp+fsync/平台发布 | storage28、真实磁盘状态与故障注入；断电/Win待验 |
| S13 桌面隐私与交付 | incognito实际核验、CSP、LocalAppData、文档/锁文件 | privacy7、native编译、源码包清单；实际GUI待验 |

测试具体数字以 VERIFICATION.md 和对应日志为准。覆盖一项Story不意味着全部平台或所有异常已经验收，尤其原生GUI和 Windows差异仍是候选门槛。
