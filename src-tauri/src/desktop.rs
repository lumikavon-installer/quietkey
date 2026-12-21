//! Thin native adapter. Business logic is the same AppService used by real-disk tests.
use crate::{
    clipboard::ArboardBackend,
    privacy,
    service::{AppService, DialogBackend},
};
use quietkey_core::{
    error::{Result, VaultError},
    import::ImportFormat,
};
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};
use tauri::{Emitter, Manager};
use tauri_plugin_dialog::DialogExt;
#[path = "desktop_window.rs"]
mod desktop_window;
#[path = "quick_window.rs"]
mod quick_window;
#[cfg(all(debug_assertions, windows))]
#[path = "windows_devtools.rs"]
mod windows_devtools;

struct BackendState {
    service: Option<Arc<AppService>>,
    startup_error: Option<VaultError>,
}

#[derive(Default)]
struct LaunchState {
    ready: AtomicBool,
    show_requested: AtomicBool,
}

fn silent_launch(args: impl IntoIterator<Item = impl AsRef<std::ffi::OsStr>>) -> bool {
    args.into_iter()
        .any(|arg| arg.as_ref() == "--autostart" || arg.as_ref() == "--silent")
}

fn visible_preferences(directory: &std::path::Path) -> Result<crate::preferences::Preferences> {
    let mut preferences = crate::preferences::load(directory)?;
    if let Ok(registered) = crate::preferences::auto_start_registered() {
        preferences.auto_start = registered;
    }
    Ok(preferences)
}
struct ConfigSync(std::sync::Mutex<ai_config_sync::Result<ai_config_sync::SyncHandle>>);
impl ConfigSync {
    fn start(app: &tauri::AppHandle, directory: &std::path::Path) -> Self {
        #[cfg(debug_assertions)]
        if std::env::var_os("QUIETKEY_DEV_DATA_DIR").is_some() {
            return Self(std::sync::Mutex::new(Err("AGENT_UNAVAILABLE".into())));
        }
        Self(std::sync::Mutex::new(ai_config_sync::start(
            ai_config_sync::SyncOptions {
                app_id: "quietkey".into(),
                app_name: "quiet-key / 密钥管家".into(),
                config_id: "preferences".into(),
                label: "Desktop preferences".into(),
                state_dir: directory.join("config-sync"),
            },
            Arc::new(PreferencesAdapter(app.clone())),
        )))
    }

    fn handle(&self) -> ai_config_sync::Result<ai_config_sync::SyncHandle> {
        self.0.lock().map_err(|_| "SYNC_BUSY".to_string())?.clone()
    }
}
struct PreferencesAdapter(tauri::AppHandle);
impl ai_config_sync::ConfigAdapter for PreferencesAdapter {
    fn read(&self) -> ai_config_sync::Result<Value> {
        let state = self.0.state::<quick_window::ShortcutSettings>();
        let _guard = state.updating.lock().map_err(|_| "SYNC_BUSY")?;
        let directory = data_directory(&self.0).map_err(|_| "SYNC_CONFIG")?;
        let current = crate::preferences::load(&directory).map_err(|_| "SYNC_CONFIG")?;
        Ok(crate::config_sync::read(&current))
    }
    fn apply(&self, value: Value, expected: &str) -> ai_config_sync::Result<()> {
        let state = self.0.state::<quick_window::ShortcutSettings>();
        let _guard = state.updating.lock().map_err(|_| "SYNC_BUSY")?;
        let directory = data_directory(&self.0).map_err(|_| "SYNC_CONFIG")?;
        let current = crate::preferences::load(&directory).map_err(|_| "SYNC_CONFIG")?;
        let next = crate::config_sync::merge(&current, value, expected)?;
        commit_preferences(&self.0, &directory, next, false).map_err(|_| "SYNC_CONFIG")?;
        Ok(())
    }

    fn initial_modified_at(
        &self,
        value: &Value,
    ) -> ai_config_sync::Result<Option<std::time::SystemTime>> {
        if *value == crate::config_sync::read(&crate::preferences::installation_defaults()) {
            return Ok(None);
        }
        let state = self.0.state::<quick_window::ShortcutSettings>();
        let _guard = state.updating.lock().map_err(|_| "SYNC_BUSY")?;
        let directory = data_directory(&self.0).map_err(|_| "SYNC_CONFIG")?;
        let current = crate::preferences::load(&directory).map_err(|_| "SYNC_CONFIG")?;
        if crate::config_sync::read(&current) != *value {
            return Err("SYNC_LOCAL_CHANGED".into());
        }
        Ok(std::fs::metadata(directory.join("preferences.json"))
            .and_then(|metadata| metadata.modified())
            .ok())
    }

    fn imported_digest(&self, value: &Value) -> ai_config_sync::Result<Option<String>> {
        let shortcut = value["quickSearchShortcut"].as_str().ok_or("SYNC_CONFIG")?;
        let mut normalized = value.clone();
        normalized["quickSearchShortcut"] =
            json!(quick_window::validate_shortcut(shortcut).map_err(|_| "SYNC_CONFIG")?);
        ai_config_sync::digest(&normalized).map(Some)
    }
}

fn commit_preferences(
    handle: &tauri::AppHandle,
    directory: &std::path::Path,
    mut preferences: crate::preferences::Preferences,
    update_autostart: bool,
) -> Result<crate::preferences::Preferences> {
    if !["en", "zh-CN"].contains(&preferences.language.as_str()) {
        return Err(VaultError::new("VALIDATION", "无效语言"));
    }
    let previous = crate::preferences::load(directory)?;
    preferences.quick_search_shortcut =
        quick_window::validate_shortcut(&preferences.quick_search_shortcut)?;
    preferences.main_window_shortcut =
        quick_window::validate_shortcut(&preferences.main_window_shortcut)?;
    let main = quick_window::parse(&preferences.main_window_shortcut)?;
    let search = quick_window::parse(&preferences.quick_search_shortcut)?;
    if main == search {
        return Err(VaultError::new(
            "SHORTCUT_UNAVAILABLE",
            "此快捷键用于显示或隐藏主窗口 / This shortcut is reserved for the main window",
        ));
    }
    let shortcuts = handle.state::<quick_window::ShortcutSettings>();
    let old_main = shortcuts.main.lock().ok().and_then(|value| *value);
    let old_search = shortcuts.registered.lock().ok().and_then(|value| *value);
    let old_autostart = update_autostart
        .then(crate::preferences::auto_start_registered)
        .transpose()?;
    let mut changed_autostart = false;
    let result = (|| {
        if preferences.main_window_shortcut != previous.main_window_shortcut {
            quick_window::register(handle, &shortcuts.main, Some(main), toggle_main)?;
        }
        if preferences.quick_search_shortcut != previous.quick_search_shortcut {
            quick_window::register(
                handle,
                &shortcuts.registered,
                Some(search),
                quick_window::toggle,
            )?;
        }
        if old_autostart.is_some_and(|registered| registered != preferences.auto_start) {
            crate::preferences::configure_auto_start(preferences.auto_start)?;
            changed_autostart = true;
        }
        crate::preferences::save(directory, &preferences)
    })();
    if let Err(error) = result {
        let _ = quick_window::register(
            handle,
            &shortcuts.registered,
            old_search,
            quick_window::toggle,
        );
        let _ = quick_window::register(handle, &shortcuts.main, old_main, toggle_main);
        if changed_autostart {
            let _ = crate::preferences::configure_auto_start(old_autostart.unwrap_or(false));
        }
        return Err(error);
    }
    apply_product_name(handle, &preferences.language);
    let visible = visible_preferences(directory)?;
    let _ = handle.emit("preferences-updated", &visible);
    Ok(visible)
}
fn data_directory(handle: &tauri::AppHandle) -> std::result::Result<PathBuf, tauri::Error> {
    if cfg!(debug_assertions) {
        if let Some(path) = std::env::var_os("QUIETKEY_DEV_DATA_DIR") {
            return Ok(PathBuf::from(path));
        }
    }
    handle.path().app_local_data_dir()
}
struct NativeDialogs(tauri::AppHandle);
fn selected(file: Option<tauri_plugin_dialog::FilePath>) -> Result<Option<PathBuf>> {
    file.map(|file| {
        file.into_path()
            .map_err(|_| VaultError::new("UNSUPPORTED_PATH", "请选择本机普通文件"))
    })
    .transpose()
}
impl DialogBackend for NativeDialogs {
    fn import(&self, format: ImportFormat) -> Result<Option<PathBuf>> {
        let extension = match format {
            ImportFormat::Csv => "csv",
            ImportFormat::Xml => "xml",
            ImportFormat::Kdbx => "kdbx",
            ImportFormat::Quietkey => "qkx",
        };
        selected(
            self.0
                .dialog()
                .file()
                .set_title("选择要导入的本地文件")
                .add_filter("Import", &[extension])
                .blocking_pick_file(),
        )
    }
    fn restore(&self) -> Result<Option<PathBuf>> {
        selected(
            self.0
                .dialog()
                .file()
                .set_title("选择 QuietKey 加密备份")
                .add_filter("QuietKey", &["qkv", "recovery"])
                .blocking_pick_file(),
        )
    }
    fn backup(&self) -> Result<Option<PathBuf>> {
        selected(
            self.0
                .dialog()
                .file()
                .set_title("保存加密备份（请选择库目录之外的新文件）")
                .set_file_name("QuietKey-backup.qkv")
                .add_filter("QuietKey", &["qkv"])
                .blocking_save_file(),
        )
    }
    fn export(&self) -> Result<Option<PathBuf>> {
        selected(
            self.0
                .dialog()
                .file()
                .set_title("导出 QuietKey 加密文件")
                .set_file_name("QuietKey-export.qkx")
                .add_filter("QuietKey", &["qkx"])
                .blocking_save_file(),
        )
    }
    fn open_url(&self, url: &str) -> Result<()> {
        open::that(url).map_err(|_| VaultError::new("OPEN_URL", "无法打开默认浏览器"))
    }
}
#[tauri::command]
async fn invoke_backend(
    window: tauri::WebviewWindow,
    state: tauri::State<'_, BackendState>,
    command: String,
    request: Value,
) -> Result<Value> {
    if window.label() == "quick-search" {
        let handle = window.app_handle().clone();
        return tauri::async_runtime::spawn_blocking(move || {
            quick_window::dispatch(&handle, &command, request)
        })
        .await
        .map_err(|_| VaultError::new("INTERNAL", "快捷搜索操作未完成"))?;
    }
    if window.label() != "main" {
        return Err(VaultError::new("FORBIDDEN", "此窗口不能访问保险库"));
    }
    let service = state.service.clone().ok_or_else(|| {
        state
            .startup_error
            .clone()
            .unwrap_or_else(|| VaultError::new("STARTUP", "保险库服务未启动"))
    })?;
    let handle = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || dispatch(&handle, &service, &command, request))
        .await
        .map_err(|_| VaultError::new("INTERNAL", "后台操作未完成，请锁定后重新核对"))?
}
pub(crate) fn dispatch(
    handle: &tauri::AppHandle,
    service: &AppService,
    command: &str,
    request: Value,
) -> Result<Value> {
    let directory = data_directory(handle)
        .map_err(|_| VaultError::new("DATA_DIRECTORY", "无法确定数据目录"))?;
    match command {
        "config_sync" => {
            let state = handle.state::<ConfigSync>();
            let sync = state
                .handle()
                .map_err(|code| VaultError::new(&code, &code))?;
            let result = match request["action"].as_str() {
                Some("status") => sync.status(),
                Some("run") => sync.sync_now(),
                Some("enable") => request["enabled"]
                    .as_bool()
                    .ok_or_else(|| "SYNC_CONFIG".to_string())
                    .and_then(|v| sync.set_enabled(v)),
                Some("auto") => request["enabled"]
                    .as_bool()
                    .ok_or_else(|| "SYNC_CONFIG".to_string())
                    .and_then(|v| sync.set_auto_sync(v)),
                _ => Err("SYNC_CONFIG".into()),
            };
            result.map_err(|code| VaultError::new(&code, &code))
        }
        "quick_window" => quick_window::window_command(handle, request),
        "quick_shortcut_status" => Ok(json!({
            "registered": handle.state::<quick_window::ShortcutSettings>().registered.lock().is_ok_and(|value| value.is_some()),
            "mainRegistered": handle.state::<quick_window::ShortcutSettings>().main.lock().is_ok_and(|value| value.is_some()),
        })),
        "get_preferences" => serde_json::to_value(visible_preferences(&directory)?)
            .map_err(|_| VaultError::new("INTERNAL", "序列化失败")),
        "entry_view" => {
            if let Some(view) = request.get("view").and_then(Value::as_str) {
                let view = entry_view(view)
                    .ok_or_else(|| VaultError::new("VALIDATION", "无效视图模式"))?;
                let bytes = serde_json::to_vec(view)
                    .map_err(|_| VaultError::new("INTERNAL", "序列化失败"))?;
                crate::preferences::write_atomic(&directory, "entry-view.json", &bytes)?;
                Ok(json!(view))
            } else {
                let view = std::fs::read(directory.join("entry-view.json"))
                    .ok()
                    .and_then(|bytes| serde_json::from_slice::<String>(&bytes).ok())
                    .unwrap_or_default();
                Ok(json!(entry_view(&view).unwrap_or("table")))
            }
        }
        "update_preferences" => {
            let _update = handle.state::<quick_window::ShortcutSettings>();
            let _guard = _update
                .updating
                .lock()
                .map_err(|_| VaultError::new("INTERNAL", "设置正在更新"))?;
            let changes = request
                .get("changes")
                .unwrap_or(&request)
                .as_object()
                .ok_or_else(|| VaultError::new("VALIDATION", "无效桌面设置"))?;
            let mut latest = json!(crate::preferences::load(&directory)?);
            for (name, value) in changes {
                latest[name] = value.clone();
            }
            let preferences: crate::preferences::Preferences = serde_json::from_value(latest)
                .map_err(|_| VaultError::new("VALIDATION", "无效桌面设置"))?;
            let preferences = commit_preferences(
                handle,
                &directory,
                preferences,
                changes.contains_key("autoStart"),
            )?;
            drop(_guard);
            if let Ok(sync) = handle.state::<ConfigSync>().handle() {
                if let Err(code) = sync.local_changed() {
                    let _ = handle.emit("vault-warning", code);
                }
            }
            Ok(json!(preferences))
        }
        "window_action" => {
            let window = handle
                .get_webview_window("main")
                .ok_or_else(|| VaultError::new("WINDOW", "窗口不可用"))?;
            let action = request
                .get("action")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let result = match action {
                "minimize" => window.minimize(),
                "maximize" => {
                    if window.is_maximized().unwrap_or(false) {
                        window.unmaximize()
                    } else {
                        window.maximize()
                    }
                }
                "close" => window.close(),
                "show" => desktop_window::show(handle),
                "state" => Ok(()),
                "drag" => window.start_dragging(),
                #[cfg(debug_assertions)]
                "devtools" => {
                    toggle_devtools(&window)?;
                    Ok(())
                }
                "quit" => {
                    service.lock("exit");
                    handle.exit(0);
                    Ok(())
                }
                _ => return Err(VaultError::new("VALIDATION", "不支持此窗口操作")),
            };
            result.map_err(|_| VaultError::new("WINDOW", "窗口操作失败"))?;
            Ok(if action == "state" || action == "maximize" {
                json!(window.is_maximized().unwrap_or(false))
            } else {
                Value::Null
            })
        }
        _ => {
            let out = service.dispatch(command, request)?;
            if matches!(
                command,
                "create_vault"
                    | "unlock_vault"
                    | "unlock_gesture"
                    | "unlock_pin"
                    | "restore_vault"
                    | "save_entry"
                    | "delete_entry"
                    | "delete_entries"
                    | "save_group"
                    | "delete_group"
                    | "update_settings"
                    | "commit_import"
            ) {
                let _ = handle.emit("vault-updated", Value::Null);
            }
            Ok(out)
        }
    }
}

#[cfg(debug_assertions)]
fn toggle_devtools(window: &tauri::WebviewWindow) -> Result<()> {
    if !tauri::is_dev() {
        return Err(VaultError::new(
            "FORBIDDEN",
            "开发者工具仅在开发模式下可用 / DevTools are available only in development mode",
        ));
    }
    #[cfg(windows)]
    {
        windows_devtools::toggle(window)
    }
    #[cfg(not(windows))]
    {
        if window.is_devtools_open() {
            window.close_devtools();
        } else {
            window.open_devtools();
        }
        Ok(())
    }
}

fn entry_view(view: &str) -> Option<&'static str> {
    match view {
        "table" | "list" | "ListView" => Some("table"),
        "grid" | "GridView" => Some("grid"),
        _ => None,
    }
}
fn with_service(manager: &impl Manager<tauri::Wry>, action: impl FnOnce(&AppService)) {
    if let Some(state) = manager.try_state::<BackendState>() {
        if let Some(service) = &state.service {
            action(service);
        }
    }
}

fn apply_product_name(app: &tauri::AppHandle, language: &str) {
    let name = crate::preferences::product_name(language);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_title(name);
    }
    if let Some(window) = app.get_webview_window("quick-search") {
        let suffix = if language == "zh-CN" {
            "快捷搜索"
        } else {
            "Quick search"
        };
        let _ = window.set_title(&format!("{name} · {suffix}"));
    }
    if let Some(tray) = app.tray_by_id("quietkey") {
        let _ = tray.set_tooltip(Some(name));
    }
}

fn tray_available(app: &tauri::AppHandle) -> bool {
    app.tray_by_id("quietkey").is_some() && tray_host_available()
}

#[cfg(not(target_os = "linux"))]
fn tray_host_available() -> bool {
    true
}

#[cfg(target_os = "linux")]
fn tray_host_available() -> bool {
    use webkit2gtk::{
        gio,
        glib::{variant::ToVariant, Variant},
    };
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return false;
    };
    // AppIndicator needs a registered host even when creating its icon succeeds.
    let property = (
        "org.kde.StatusNotifierWatcher",
        "IsStatusNotifierHostRegistered",
    )
        .to_variant();
    bus.call_sync(
        Some("org.kde.StatusNotifierWatcher"),
        "/StatusNotifierWatcher",
        "org.freedesktop.DBus.Properties",
        "Get",
        Some(&property),
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        250,
        gio::Cancellable::NONE,
    )
    .ok()
    .and_then(|reply| reply.get::<(Variant,)>())
    .and_then(|(host,)| host.get::<bool>())
    .unwrap_or(false)
}

fn toggle_main(app: &tauri::AppHandle) -> Result<()> {
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };
    let result = if window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false)
    {
        with_service(app, |service| service.lock("shortcut"));
        let _ = quick_window::hide(app);
        desktop_window::capture(app);
        desktop_window::save(app);
        if tray_available(app) {
            window.hide()
        } else {
            window.minimize()
        }
    } else {
        desktop_window::show(app)
    };
    result.map_err(|_| VaultError::new("WINDOW", "无法切换主窗口 / Could not toggle main window"))
}

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    use tauri::{
        menu::{Menu, MenuItem},
        tray::{TrayIconBuilder, TrayIconEvent},
    };
    let show = MenuItem::with_id(app, "show", "显示 / Show", true, None::<&str>)?;
    let lock = MenuItem::with_id(app, "lock", "锁定 / Lock", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出 / Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &lock, &quit])?;
    let mut tray = TrayIconBuilder::with_id("quietkey")
        .menu(&menu)
        .show_menu_on_left_click(false);
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.on_menu_event(|app, event| match event.id.as_ref() {
        "show" => {
            let _ = desktop_window::show(app);
        }
        "lock" => with_service(app, |service| service.lock("tray")),
        "quit" => app.exit(0),
        _ => {}
    })
    .on_tray_icon_event(|tray, event| {
        use tauri::tray::{MouseButton, MouseButtonState};
        if matches!(
            event,
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }
        ) {
            let _ = desktop_window::show(tray.app_handle());
        }
    })
    .build(app)?;
    Ok(())
}

fn local_navigation(url: &tauri::Url) -> bool {
    let local = (url.scheme() == "tauri" && url.host_str() == Some("localhost"))
        || (matches!(url.scheme(), "http" | "https")
            && url.host_str() == Some("tauri.localhost")
            && url.port().is_none());
    local
        || (cfg!(debug_assertions)
            && url.scheme() == "http"
            && url.host_str() == Some("127.0.0.1")
            && url.port() == Some(development_port()))
}
fn development_port() -> u16 {
    if cfg!(debug_assertions) {
        if let Some(port) = std::env::var("QUIETKEY_DEV_PORT")
            .ok()
            .and_then(|value| value.parse::<u16>().ok())
            .filter(|port| *port != 0)
        {
            return port;
        }
    }
    1420
}
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if silent_launch(args.into_iter().skip(1)) {
                return;
            }
            let launch = app.state::<LaunchState>();
            launch.show_requested.store(true, Ordering::SeqCst);
            if launch.ready.load(Ordering::SeqCst)
                && launch.show_requested.swap(false, Ordering::SeqCst)
            {
                let _ = desktop_window::show(app);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(quick_window::ShortcutSettings::default())
        .manage(LaunchState::default())
        .manage(desktop_window::WindowPlacement::default())
        .plugin(
            tauri::plugin::Builder::<tauri::Wry>::new("local-boundary")
                .on_event(|app, event| {
                    if matches!(event, tauri::RunEvent::Exit) {
                        if let Some(sync) = app.try_state::<ConfigSync>() {
                            if let Ok(mut handle) = sync.0.lock() {
                                *handle = Err("AGENT_UNAVAILABLE".into());
                            }
                        }
                    }
                })
                .on_navigation(|_, url| local_navigation(url))
                .on_page_load(|webview, payload| {
                    if payload.event() == tauri::webview::PageLoadEvent::Started {
                        if webview.label() == "main" {
                            with_service(webview, |s| s.lock("navigation"));
                        } else {
                            with_service(webview, |s| s.quick_revoke());
                        }
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![invoke_backend])
        .setup(|app| {
            let window = app
                .get_webview_window("main")
                .ok_or("Main window unavailable")?;
            let quick = app
                .get_webview_window("quick-search")
                .ok_or("Quick search window unavailable")?;
            let handle = app.handle().clone();
            let emit_handle = handle.clone();
            let initialized = privacy::initialize_after_verification(
                privacy::verify(&window)
                    .and_then(|_| privacy::verify(&quick))
                    .map_err(|m| VaultError::new("PRIVACY_STARTUP", m)),
                || {
                    // Windows LocalAppData, not roaming AppData. Resolve only after privacy verification.
                    let directory = data_directory(&handle)
                        .map_err(|_| VaultError::new("DATA_DIRECTORY", "无法确定本地数据目录"))?;
                    AppService::new(
                        directory,
                        Box::new(ArboardBackend::new()),
                        Arc::new(NativeDialogs(handle.clone())),
                        Arc::new(move |name, payload| {
                            let _ = emit_handle.emit(name, payload);
                        }),
                    )
                    .map(Arc::new)
                },
            );
            let state = match initialized {
                Ok(service) => {
                    let weak = Arc::downgrade(&service);
                    std::thread::spawn(move || loop {
                        std::thread::sleep(Duration::from_millis(500));
                        let Some(service) = weak.upgrade() else {
                            break;
                        };
                        service.tick();
                    });
                    BackendState {
                        service: Some(service),
                        startup_error: None,
                    }
                }
                Err(error) => BackendState {
                    service: None,
                    startup_error: Some(error),
                },
            };
            app.manage(state);
            let directory = data_directory(&handle)?;
            let preferences = crate::preferences::load(&directory).unwrap_or_default();
            desktop_window::restore(&window, &directory);
            if preferences.auto_start && crate::preferences::configure_auto_start(true).is_err() {
                let _ = handle.emit(
                    "vault-warning",
                    "无法更新开机启动路径 / Could not update autostart registration",
                );
            }
            let shortcuts = handle.state::<quick_window::ShortcutSettings>();
            if let Ok(shortcut) = quick_window::parse(&preferences.quick_search_shortcut) {
                let _ = quick_window::register(
                    &handle,
                    &shortcuts.registered,
                    Some(shortcut),
                    quick_window::toggle,
                );
            }
            if let Ok(shortcut) = quick_window::parse(&preferences.main_window_shortcut) {
                let _ =
                    quick_window::register(&handle, &shortcuts.main, Some(shortcut), toggle_main);
            }
            let tray_ready = setup_tray(app).is_ok() && tray_available(&handle);
            apply_product_name(&handle, &preferences.language);
            app.manage(ConfigSync::start(&handle, &directory));
            if let Some(service) = &app.state::<BackendState>().service {
                if crate::socket::start(handle.clone(), service.clone(), &directory).is_err() {
                    let _ = handle.emit(
                        "vault-warning",
                        "本地 socket 启动失败 / Local socket unavailable",
                    );
                }
            }
            let launch = handle.state::<LaunchState>();
            launch.ready.store(true, Ordering::SeqCst);
            if launch.show_requested.swap(false, Ordering::SeqCst)
                || !tray_ready
                || !(preferences.silent_start || silent_launch(std::env::args_os().skip(1)))
            {
                desktop_window::show(&handle)?;
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::Moved(_) | tauri::WindowEvent::Resized(_)
                if window.label() == "main" =>
            {
                desktop_window::capture(window.app_handle());
                if let Some(window) = window.app_handle().get_webview_window("main") {
                    desktop_window::maximized(&window);
                }
            }
            tauri::WindowEvent::Focused(true) | tauri::WindowEvent::ScaleFactorChanged { .. }
                if window.label() == "main" =>
            {
                if let Some(window) = window.app_handle().get_webview_window("main") {
                    desktop_window::ensure_visible(&window);
                }
            }
            tauri::WindowEvent::Focused(false) if window.label() == "main" => {
                let handle = window.app_handle().clone();
                let _ = window.run_on_main_thread(move || {
                    if !handle
                        .get_webview_window("quick-search")
                        .is_some_and(|w| w.is_focused().unwrap_or(false))
                    {
                        with_service(&handle, AppService::blur);
                    }
                });
            }
            tauri::WindowEvent::CloseRequested { api, .. } if window.label() == "quick-search" => {
                api.prevent_close();
                let _ = quick_window::hide(window.app_handle());
            }
            tauri::WindowEvent::Focused(false) if window.label() == "quick-search" => {
                let handle = window.app_handle().clone();
                let _ = window.run_on_main_thread(move || {
                    if !handle
                        .get_webview_window("main")
                        .is_some_and(|w| w.is_focused().unwrap_or(false))
                    {
                        with_service(&handle, AppService::blur);
                    }
                });
            }
            tauri::WindowEvent::CloseRequested { api, .. } if window.label() == "main" => {
                with_service(window, |s| s.lock("close"));
                let _ = quick_window::hide(window.app_handle());
                desktop_window::capture(window.app_handle());
                desktop_window::save(window.app_handle());
                api.prevent_close();
                if tray_available(window.app_handle())
                    && data_directory(window.app_handle())
                        .ok()
                        .and_then(|p| crate::preferences::load(&p).ok())
                        .is_some_and(|p| p.close_to_tray)
                {
                    let _ = window.hide();
                } else {
                    window.app_handle().exit(0);
                }
            }
            _ => {}
        });
    match builder.build(tauri::generate_context!()) {
        Ok(app) => app.run(|handle,event| {
            if matches!(event,tauri::RunEvent::ExitRequested{..}|tauri::RunEvent::Exit) { desktop_window::save(handle); with_service(handle,|s|s.lock("exit")); }
            if matches!(event, tauri::RunEvent::Exit) { with_service(handle, |_| { if let Ok(directory) = data_directory(handle) { crate::socket::cleanup(&directory); } }); }
        }),
        Err(_) => eprintln!("QuietKey could not start its native window. Check the documented platform runtime requirements."),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn launch_flags_and_legacy_views_keep_their_meaning() {
        assert!(!silent_launch(["--show"]));
        assert!(silent_launch(["--silent"]));
        assert!(silent_launch(["--autostart"]));
        assert_eq!(entry_view("ListView"), Some("table"));
        assert_eq!(entry_view("GridView"), Some("grid"));
    }
    #[test]
    fn navigation_boundary_is_exact() {
        for url in [
            "https://example.com",
            "http://tauri.localhost.evil",
            "file:///etc/passwd",
            "http://127.0.0.1:9999",
            "https://tauri.localhost:9999",
        ] {
            assert!(!local_navigation(&url.parse().unwrap()));
        }
        assert!(local_navigation(&"tauri://localhost/".parse().unwrap()));
        assert!(local_navigation(
            &"http://tauri.localhost/".parse().unwrap()
        ));
    }
}
