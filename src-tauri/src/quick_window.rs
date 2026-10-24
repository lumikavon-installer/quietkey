use super::*;
use std::sync::Mutex;
use tauri_plugin_global_shortcut::Modifiers;

#[derive(Default)]
pub(super) struct ShortcutSettings {
    pub registered: Mutex<Option<Shortcut>>,
    pub updating: Mutex<()>,
}
fn unavailable() -> VaultError {
    VaultError::new(
        "WINDOW",
        "快捷搜索窗口不可用 / Quick search window unavailable",
    )
}
pub(super) fn validate_shortcut(value: &str) -> Result<String> {
    if value.len() > 128 {
        return Err(VaultError::new(
            "VALIDATION",
            "快捷键格式无效 / Invalid shortcut",
        ));
    }
    let shortcut: Shortcut = value.parse().map_err(|_| {
        VaultError::new(
            "VALIDATION",
            "快捷键格式无效，例如 Ctrl+Alt+K / Invalid shortcut, e.g. Ctrl+Alt+K",
        )
    })?;
    if !shortcut
        .mods
        .intersects(Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER)
    {
        return Err(VaultError::new(
            "VALIDATION",
            "快捷键需包含 Ctrl、Alt 或 Super / Include Ctrl, Alt or Super",
        ));
    }
    let mut parts = vec![];
    for (modifier, name) in [
        (Modifiers::CONTROL, "Ctrl"),
        (Modifiers::ALT, "Alt"),
        (Modifiers::SHIFT, "Shift"),
        (Modifiers::SUPER, "Super"),
    ] {
        if shortcut.mods.contains(modifier) {
            parts.push(name.to_owned());
        }
    }
    let key = shortcut.key.to_string();
    parts.push(
        key.strip_prefix("Key")
            .or_else(|| key.strip_prefix("Digit"))
            .unwrap_or(&key)
            .to_owned(),
    );
    Ok(parts.join("+"))
}
pub(super) fn register(handle: &tauri::AppHandle, value: &str) -> Result<()> {
    let shortcut: Shortcut = validate_shortcut(value)?
        .parse()
        .map_err(|_| unavailable())?;
    let state = handle.state::<ShortcutSettings>();
    let mut current = state.registered.lock().map_err(|_| unavailable())?;
    if *current == Some(shortcut) {
        return Ok(());
    }
    handle.global_shortcut().on_shortcut(shortcut, |app, _, event| {
        if event.state == ShortcutState::Pressed && toggle(app).is_err() {
            let _ = app.emit("vault-warning", "无法显示快捷搜索 / Could not show quick search");
        }
    }).map_err(|_| VaultError::new("SHORTCUT_UNAVAILABLE", "快捷键已被占用或无法注册，请更换组合 / Shortcut unavailable; choose another combination"))?;
    if let Some(old) = *current {
        if handle.global_shortcut().unregister(old).is_err() {
            let _ = handle.global_shortcut().unregister(shortcut);
            return Err(VaultError::new(
                "SHORTCUT_UNAVAILABLE",
                "无法替换原快捷键 / Could not replace previous shortcut",
            ));
        }
    }
    *current = Some(shortcut);
    Ok(())
}
pub(super) fn hide(handle: &tauri::AppHandle) -> Result<()> {
    with_service(handle, |service| service.quick_hide());
    handle
        .get_webview_window("quick-search")
        .ok_or_else(unavailable)?
        .hide()
        .map_err(|_| unavailable())
}
pub(super) fn toggle(handle: &tauri::AppHandle) -> Result<()> {
    let window = handle
        .get_webview_window("quick-search")
        .ok_or_else(unavailable)?;
    if window.is_visible().map_err(|_| unavailable())? {
        return hide(handle);
    }
    let state = handle.state::<BackendState>();
    let service = state
        .service
        .as_ref()
        .ok_or_else(|| state.startup_error.clone().unwrap_or_else(unavailable))?;
    service.quick_begin()?;
    if let Err(error) = window
        .show()
        .and_then(|_| window.unminimize())
        .and_then(|_| window.set_focus())
    {
        service.quick_hide();
        return Err(VaultError::new("WINDOW", error.to_string()));
    }
    let _ = window.emit("quick-reset", Value::Null);
    Ok(())
}
pub(super) fn window_command(handle: &tauri::AppHandle, request: Value) -> Result<Value> {
    match request.get("action").and_then(Value::as_str) {
        Some("toggle") => toggle(handle)?,
        Some("hide") => hide(handle)?,
        Some("drag") => handle
            .get_webview_window("quick-search")
            .ok_or_else(unavailable)?
            .start_dragging()
            .map_err(|_| unavailable())?,
        _ => return Err(VaultError::new("VALIDATION", "无效快捷窗口操作")),
    }
    Ok(Value::Null)
}
pub(super) fn dispatch(handle: &tauri::AppHandle, command: &str, request: Value) -> Result<Value> {
    let state = handle.state::<BackendState>();
    let service = state
        .service
        .as_ref()
        .ok_or_else(|| state.startup_error.clone().unwrap_or_else(unavailable))?;
    match command {
        "quick_window" => window_command(handle, request),
        "get_preferences" => super::dispatch(handle, service, command, request),
        "quick_status" | "quick_authenticate" | "quick_search" | "quick_copy"
        | "quick_activity" | "quick_open_url" | "gesture_status" => {
            service.dispatch(command, request)
        }
        _ => Err(VaultError::new(
            "FORBIDDEN",
            "快捷搜索窗口不能执行此操作 / Command is not available in quick search",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shortcuts_require_modifiers_and_parse_before_registration() {
        for value in ["Ctrl+Alt+K", "Control+Shift+Space", "Alt+F9"] {
            assert!(validate_shortcut(value).is_ok());
        }
        assert_eq!(validate_shortcut("control+alt+KeyK").unwrap(), "Ctrl+Alt+K");
        for value in ["", "K", "Shift+K", "Ctrl+", "Ctrl+Alt+InvalidKey"] {
            assert!(validate_shortcut(value).is_err());
        }
    }
}
