# QuietKey 0.2 重建源码候选状态

此包是2026-10-16重新实现的可构建源码候选，不是遗失的0.1包，也不复用其通过记录。第一方代码按委托交付本人使用/维护，尚未选择对外开源许可。第三方许可另见各自文件。

## 已完成的新证据

- 完整13视图React UI、真实Rust加密核心、白名单AppService及Tauri原生适配，无生产mock fallback。
- headless：core86/86、desktop39/39；另一个ignored测试仅为显式启动的stdio驱动入口。
- 前端StrictMode/JSDOM65/65，严格TypeScript、Vite生产构建、格式检查通过。
- React通过stdio调用生产Service的独立真实文件旅程2/2；31条JSON请求的Service磁盘旅程通过；临时根目录退出清理验证通过。
- 新导入30个测试包含60个参数组合，公开虚构KDBX fixtures及受限兼容声明；vendor save78/production64套件通过，不能相加当独立功能数。
- Linux原生cargo check、debug可执行链接与标准Tauri CLI嵌入前端debug构建通过；Windows GNU全应用目标cargo check（真正windres/build.rs）通过。

依赖审计不是全绿：原始版本扫描含GLib迭代器不健全告警（已同版本回补官方精确两行，并保留原始告警与11项release回归）和proc-macro-error未维护警告。path依赖被扫描器跳过不能用来证明安全，见docs/DEPENDENCY_AUDIT.md。

## 尚未完成的发布门槛

- Windows EXE链接/实机、系统WebView、真实Tauri IPC、系统剪贴板/对话框/锁屏/休眠恢复和安装包签名。
- Linux实际GUI：当前exec环境无DISPLAY/Wayland，隔离启动在GTK初始化退出101；Playwright浏览器在启动前socket EPERM。没有关闭sandbox或修改系统安全设置绕过。
- 独立专业密码学安全审计、断电耐久性、内存取证、大规模长期使用等；测试通过不替代这些。
- 用户要求的六小时实质工作量尚未确认满足，未把等待或并行时间累加为单线工作量。
- 旧0.1源码和fixture不可恢复，不能宣称与其密码库格式兼容。请保留任何原始备份，勿用候选覆盖唯一副本。

源码下载交付完整性与产品原生验收是不同门槛。当前可用于审阅、构建及虚构数据验证；正式保管真实密码前，应完成目标环境验收和相关安全复核。精确命令、日志与后续平台进展见 docs/VERIFICATION.md。
