# 重建版验证记录（源码候选）

仅本版本 2026-10-16 重新执行的结果有效。旧 0.1 的报告不构成本版本证据。记录对应本次最终源；分层测试不能合并冒充真实原生GUI验收。

已完成的新检查：
- React StrictMode/JSDOM 65 项、严格 TypeScript、Vite 生产构建、Prettier：通过。`evidence/ui-contract-freeze-check.log`。
- 密码学 9、生成器 5：通过；独立 libsodium 密文兼容 fixture。
- 存储 28：通过（23 本机临时磁盘、5 Windows 纯策略模型）；真实 Windows API 测试未运行。
- 引擎最初10项通过，后续会话review新增4项，最终14/14。首轮5项因测试 fixture 临时目录过早销毁失败，修复测试生命周期后通过；首轮日志保留。
- 导入 30：通过，内含60组生成 KDBX 参数组合及9个官方虚构正/负fixture；不是每条组合独立测试数量。
- vendor keepass：78项 save-feature、64项 production-feature 通过，重叠套件不能合成142个独立行为。
- 完整 headless workspace：core 86/86、desktop 39/39（1个交互式stdio入口按设计ignored）通过；包含Service13、剪贴板18、隐私7和stdio隔离1。旧cancel不能清新chooser的回归已通过。
- WebView 隐私纯边界7项：通过。Linux与Windows原生API分支已完成目标编译检查，平台真实运行读回仍未验。

最终Service二进制 SHA256 `8338550c20dc3f2c3e5e8019af94e7faab58c12f996ad9ad6dcdc2be12a7345d` 的 React→Rust stdio跨层独立2/2通过（evidence/ui-real-rust-final-reviewed.log）；另31请求同Service真实文件闭环通过，含CSV/XML/空分组、备份、刷新锁与新Service解密重开。Linux原生cargo check和debug可执行链接通过。最终Tauri CLI嵌入前端debug构建、native导航1项与第一方strict clippy通过（vendor GLib有34条原有编译风格警告，未隐藏）。Windows GNU全应用目标cargo check通过，使用真实windres/build.rs；未链接Windows EXE。

独立新源会话review发现三类正常竞态，6个定序原例先真实复现失败，再修补并回归：最终observer后的原子校验、CAS安装代次、已提交snapshot固定回执及restore选择同engine互斥。补选择保留/串行与晚写警告回归均通过，初审/闭环报告和完整失败日志见evidence/session-boundary-review。

GLib0.18.5已回补官方2行VariantStrIter修复，11个官方迭代器release测试通过；RustSec严格--deny warnings不通过，proc-macro-error维护告警保留，原始glib告警与path扫描盲区明确记录。详见DEPENDENCY_AUDIT.md。

格式检查第一次使用 --all 也遍历第三方vendor，暴露其上游格式风格差异；没有批量重排vendor，改用第一方两个package的格式检查并通过。初次全命令日志保留。严格 headless clippy通过。

环境限制：
- Playwright 4项均在浏览器启动之前由 socket EPERM 阻塞，未观察界面；未降低 sandbox。
- Debian 用户目录开发环境为465个已核验包加明确记录的宿主已安装 zlib SDK，7个包下载未完成；C链接/运行仅 GTK/WebKit 非GUI版本探测通过。不是系统完整安装。
- 新debug原生程序在隔离空HOME启动，因 DISPLAY/WAYLAND_DISPLAY 均未设置，在GTK初始化退出101。已记录实际结果，没有通过禁sandbox、进程注入或修改系统绕过。
- Windows 原生运行、WebView2实际读回、剪贴板所有权/历史、原生对话框、系统锁/挂起、多实例用户体验、安装包签名未验。
- stdio/JSDOM、交叉编译、静态核对不能声称真实 Tauri IPC 或 GUI 验收通过。

当前任务的六小时实际工作要求仍未确认达成；不把并行各代理工时相加，也不计入等待过夜时间。

源码包装工具32项、许可证清单工具11项新测试通过；最终ZIP完整性另行复核记录，不是产品验收。

日期口径：本文使用 UTC。Vitest 等部分原始日志显示进程默认 America/New_York 本地时间（本轮 UTC 2026-10-16 对应其 2026-10-15 晚间），不是重用昨日测试。原始文本保留，完整新运行时间可与各命令 UTC 起止记录交叉核对。

交付解压复验发现并修复空顶层 fixtures 目录未入ZIP而被工具误判必需的缺陷；真实样例始终完整。新增仅文件解压→源树核对→字节一致重包回归通过，原失败保留在 evidence/source-delivery/empty-directory-fix/。
