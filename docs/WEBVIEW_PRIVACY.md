# 原生 WebView 隐私启动闸门

本实现针对 0.2 重建版重新编写，未继承旧版本测试结果。`src-tauri/src/privacy.rs` 检查实际原生对象，不以配置文件中的 `incognito: true` 或 HTML 的 `autocomplete="off"` 作为验收结果。

## 启动顺序与失败语义

1. Tauri 创建配置为 `incognito: true` 的主窗口。
2. 在 Tauri 主线程的 setup 中调用 `privacy::verify(&window)`。
3. 仅当检查返回 `Ok(())`，才在 `initialize_after_verification` 的闭包内解析保险库位置、创建 `AppService` 并调用 `VaultEngine::open`。不得在构造闭包前预先执行这些操作。
4. 检查失败时，保留 `service: None`，通过后端的 `PRIVACY_STARTUP` 错误向界面解释原因；所有保险库命令必须被阻断。失败后不可降级到普通配置、临时跳过检查或自动打开保险库。

`initialize_after_verification` 是共享的纯函数边界；它不自行解析路径或打开文件。实际 setup 的接线和命令路由仍需通过集成检查，纯函数测试不能替代集成验收。

### 回调不能阻塞主线程

`with_webview` 的调用成功，只说明原生访问请求被接受。实现将回调结果发到一个无界、单结果 channel，并在注册调用返回后仅执行一次 `try_recv`。注册失败、channel 为空、发送端断开或回调返回错误均关闭启动闸门。

Tauri runtime-wry 2.12.2 的 `Context::send_user_message` 在当前线程为其主线程时直接处理消息，其他线程会将其提交到事件循环。这解释了为何 setup 中通常可以立即获得回调结果，但本实现不假定所有后续版本都保留这一行为。若运行时延迟执行回调，本次启动立即失败，不使用 `recv`、`recv_timeout`、忙等、嵌套事件循环或“等待后再放行”。迟到的回调只产生一个被丢弃的结果，不能触发存储初始化。

## Windows：WebView2

检查顺序如下：

- 通过 Tauri `PlatformWebview::controller()` 获得当前窗口的 controller，然后读取 `CoreWebView2`。
- 使用绑定的 `Interface::cast` 获取 `ICoreWebView2_13`，读取该 WebView 的 `Profile`。
- 调用 `ICoreWebView2Profile::IsInPrivateModeEnabled`，要求读回 true。不是 InPrivate 时立即拒绝，不修改普通或共享 profile。
- 获取 `ICoreWebView2Settings4`，分别调用 `SetIsPasswordAutosaveEnabled(false)` 和 `SetIsGeneralAutofillEnabled(false)`。
- 再分别读取两个设置，要求均为 false。setter 成功本身不足以放行。
- 每个 COM 查询、接口转换、setter 或 getter 的失败均关闭闸门。BOOL 输出使用保守初始值；不允许未写入的输出被解释为成功。

使用 `webview2-com 0.39.1` 的生成绑定及 `windows 0.62.2` 的接口类型，无手写 vtable、接口 GUID 或 COM 指针布局。

Wry 0.57.0 的 `create_controller` 在存在 `ICoreWebView2Environment10` 时设置 InPrivate controller options；缺少该接口时仍有旧 controller 创建分支。因此只检查 `incognito` 配置不能排除运行时降级。这里读取实际 profile 状态，旧 runtime 的无私密模式分支将被拒绝。

Microsoft 对 [Profile::IsInPrivateModeEnabled](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2profile?view=webview2-1.0.3537.50#get_isinprivatemodeenabled) 和 [Settings4](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2settings4?view=webview2-1.0.4258.31) 的说明是 API 语义依据。特别是关闭 password autosave 并不清除既有密码，也不保证既有密码不会被自动填入。应用必须使用自己专用的应用数据环境，不能复用用户 Edge 或 Chrome 配置；本检查不读取、导入或清理用户已有凭据。

## Linux：WebKitGTK

使用 `webkit2gtk 2.0.2` 的正式扩展 trait，要求以下四项全部明确为 true：

1. `WebViewExt::is_ephemeral()`；
2. 当前 WebView 的 `WebsiteDataManagerExt::is_ephemeral()`；
3. 当前 `WebContextExt::is_ephemeral()`；
4. 该 WebContext 的 `WebsiteDataManagerExt::is_ephemeral()`。

WebContext 或任一 WebsiteDataManager 不存在也会拒绝启动。不存在只检查 view 的宽松分支，也不存在磁盘 profile fallback。

这些接口需要 crate feature `v2_16`；Tauri 2.12.4 本身启用 `v2_40`，因此最终构建的系统 WebKitGTK 最低版本要求还应以完整依赖树为准，不能将 `v2_16` 解释为整个应用只需 WebKitGTK 2.16。Wry 0.57.0 的 incognito 创建路径使用临时 WebContext，与四项检查一致。

官方 API 文档分别说明 [WebView 状态](https://webkitgtk.org/reference/webkit2gtk/stable/method.WebView.is_ephemeral.html)、[WebContext 状态](https://webkitgtk.org/reference/webkit2gtk/stable/method.WebContext.is_ephemeral.html)、[WebsiteDataManager 状态](https://webkitgtk.org/reference/webkit2gtk/stable/method.WebsiteDataManager.is_ephemeral.html)。[临时 WebsiteDataManager 属性](https://webkitgtk.org/reference/webkit2gtk/stable/property.WebsiteDataManager.is-ephemeral.html) 的契约是网站数据非持久化，数据目录构造参数被忽略；这不是针对整个操作系统的“完全不落盘”承诺。

## macOS 和其他平台

当前实现明确返回固定的“此平台尚未实现并验证浏览器隐私保护”错误。没有假定 WKWebView non-persistent store 已经创建，也没有把能编译等同于已保护。实现并验证专用原生检查之前，不允许打开保险库。

## 依赖和已检查的源码

本次检查读取了下载到 Cargo registry 的下列版本源码。链接指向对应版本的发布源码，而不是可变的 main 分支：

- [tauri 2.12.4](https://docs.rs/crate/tauri/2.12.4/source/src/webview/mod.rs)：`src/webview/mod.rs` 的 `PlatformWebview` / `with_webview`；`src/webview/webview_window.rs` 的转发接口；`src/manager/webview.rs` 的默认应用数据目录处理。
- [tauri-runtime-wry 2.12.2](https://docs.rs/crate/tauri-runtime-wry/2.12.2/source/src/lib.rs)：`src/lib.rs` 中 `Context::send_user_message`、`WryWebviewDispatcher::with_webview` 和 `WebviewMessage::WithWebview`。
- [wry 0.57.0 / WebView2](https://docs.rs/crate/wry/0.57.0/source/src/webview2/mod.rs)：`create_controller` 的 InPrivate options 与兼容分支。
- [wry 0.57.0 / WebKitGTK](https://docs.rs/crate/wry/0.57.0/source/src/webkitgtk/mod.rs)：incognito 选择 `WebContext::new_ephemeral`；`src/webkitgtk/web_context.rs` 的临时 context 创建。
- [webview2-com-sys 0.39.1](https://docs.rs/crate/webview2-com-sys/0.39.1/source/src/bindings.rs)：`ICoreWebView2_13::Profile`、`ICoreWebView2Profile::IsInPrivateModeEnabled`、`ICoreWebView2Settings4` 的 setter/getter。
- [windows 0.62.2](https://docs.rs/crate/windows/0.62.2/source/src/lib.rs)：重新导出的 `windows::core`；其 `Interface` 与 `BOOL` 类型与上述绑定一致。
- [webkit2gtk 2.0.2](https://docs.rs/crate/webkit2gtk/2.0.2/source/src/auto/web_view.rs)：`src/auto/web_view.rs`、`src/auto/web_context.rs`、`src/auto/website_data_manager.rs` 的 getter 和 `v2_16` feature gate。

对应 desktop feature 的直接依赖：

```toml
# 加入 desktop feature：dep:webview2-com、dep:windows、dep:webkit2gtk
[target.'cfg(windows)'.dependencies]
webview2-com = { version = "=0.39.1", optional = true }
windows = { version = "=0.62.2", features = ["Win32_Foundation"], optional = true }

[target.'cfg(target_os = "linux")'.dependencies]
webkit2gtk = { version = "=2.0.2", features = ["v2_16"], optional = true }
```

## 安全范围与不作出的保证

- 该闸门必须先于应用保险库路径解析和 `VaultEngine::open`，但 Tauri/WebView 自身可能在 setup 前创建应用数据目录或浏览器运行目录。Tauri 2.12.4 的 `manager/webview.rs` 明确包含这一行为。不能声称失败启动没有任何文件系统副作用。
- 错误字符串由固定枚举生成，不拼接 profile 路径、OS 原始错误、密码、密钥或用户内容。它们能说明修复方向，不能证明实际机器的安全状态。
- 不修改 sandbox、TLS、CSP、系统安全配置或普通浏览器配置。不使用忽略证书错误或禁用 sandbox 参数。
- 该模块不把 UI 存储、浏览器缓存、进程内存、交换分区、休眠镜像、崩溃转储、截图、输入法、辅助工具或剪贴板历史合并成一个保证。它只验证上述原生浏览器隐私属性；其他威胁仍需单独处理。
- 未加载真实密码、用户现有浏览器 profile 或真实保险库进行测试。

## 本次验证记录与待验收项

2026-10-16 UTC：直接使用 Rust 测试编译器执行 `privacy.rs` 中的无桌面依赖测试，7 项全部通过。覆盖：回调注册和结果必须双成功；deferred/断连；迟到的成功不能改变已拒绝启动；所有错误阻止初始化；成功初始化一次且保留底层结果；Windows 8 种布尔组合；Linux 54 种状态组合。

复现纯函数测试：

```sh
source scripts/env.sh
rustc --edition 2021 --test src-tauri/src/privacy.rs -o /tmp/quietkey-privacy-headless-tests
/tmp/quietkey-privacy-headless-tests
```

这组测试不执行 Windows COM 或 WebKitGTK，不代表真实 OS 原生验证通过。

随后已检查 `evidence/native-updated-lock-check.log`：Linux desktop feature 的完整 `cargo check` 成功，包含本模块与实际 setup 接线。另以官方 rustup 准备了 `x86_64-pc-windows-gnu` 标准库，第一次完整 Windows Cargo 检查在应用 build script 被缺失的 `x86_64-w64-mingw32-windres` 阻断，记录在 `evidence/windows-cargo-check.log`。没有伪造资源或修改 build script 来放行。

在此前已生成的真实 Tauri / WebView2 / windows 目标依赖 metadata 基础上，未改写的 `privacy.rs` 另行通过 Windows target + desktop feature 的 `rustc --emit metadata -D warnings` 检查，完整命令、源码散列和退出码见 `evidence/windows-privacy-module-check.log`。此结果只证明该模块的目标平台 API 类型可编译；不等同于完整 Windows 应用编译、链接或运行。

00:37 UTC：使用经 Debian 签名索引、包大小及 SHA-256 验证后解包至用户目录的真实 MinGW 工具链，资源编译阻断已解除。GNU windres 2.44 正常执行，以下完整命令退出码为 0，日志为 `evidence/windows-cargo-check-with-mingw.log`：

```sh
cargo check -p quietkey-desktop --features desktop --target x86_64-pc-windows-gnu --locked -j1
```

此后完整应用的 Windows 条件分支，包括 `privacy.rs`、`desktop.rs` 和正常 build script，均已通过交叉目标类型检查。该命令没有链接 Windows 可执行文件，也没有执行 Windows COM、WebView2 UI 或真实机器测试，不能据此声称 Windows 原生运行验收通过。

完整工作区编译和集成测试仍在总验收记录中单独标明。交付前还需要在各目标系统的受控、全新测试数据环境中验证：

- 原生运行时实际回调顺序和所有属性读回；
- 非私密、缺接口、getter/setter 失败和 deferred callback 时，保险库目录及文件保持未打开、未创建；
- 界面显示 `PRIVACY_STARTUP` 可操作错误，命令均无法绕过空 service；
- 正常启动、退出及再次启动的网站数据行为，不涉及真实凭据；
- macOS 明确拒绝打开保险库。

本记录没有把浏览器 UI 测试、纯函数测试、依赖源码审阅或成功编译表述为真实 Windows/Linux/macOS 原生运行结果。
