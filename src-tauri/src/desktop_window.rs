use super::*;
use serde::{Deserialize, Serialize};
use std::sync::Mutex;

#[derive(Clone, Copy, Deserialize, Serialize)]
struct Placement {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    maximized: bool,
}

pub(super) struct WindowPlacement(Mutex<Option<Placement>>);

pub(super) fn restore(app: &tauri::AppHandle, directory: &std::path::Path) {
    let placement = std::fs::read(directory.join("window-state.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Placement>(&bytes).ok());
    app.manage(WindowPlacement(Mutex::new(placement)));
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let Some(p) = placement else { return };
    let monitor = window
        .available_monitors()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|monitor| {
            let pos = monitor.position();
            let size = monitor.size();
            let width = (i64::from(p.x) + i64::from(p.width))
                .min(i64::from(pos.x) + i64::from(size.width))
                - i64::from(p.x).max(i64::from(pos.x));
            let height = (i64::from(p.y) + i64::from(p.height))
                .min(i64::from(pos.y) + i64::from(size.height))
                - i64::from(p.y).max(i64::from(pos.y));
            (width >= 100 && height >= 100).then_some((width * height, monitor))
        })
        .max_by_key(|(area, _)| *area)
        .map(|(_, monitor)| monitor);
    if let Some(monitor) = monitor.filter(|_| p.width >= 360 && p.height >= 560) {
        let size = monitor.size();
        let pos = monitor.position();
        let width = p.width.min(size.width);
        let height = p.height.min(size.height);
        let x = i64::from(p.x).clamp(
            i64::from(pos.x),
            i64::from(pos.x) + i64::from(size.width - width),
        ) as i32;
        let y = i64::from(p.y).clamp(
            i64::from(pos.y),
            i64::from(pos.y) + i64::from(size.height - height),
        ) as i32;
        let _ = window.set_size(tauri::PhysicalSize::new(width, height));
        let _ = window.set_position(tauri::PhysicalPosition::new(x, y));
    } else {
        let _ = window.center();
    }
    capture(app);
    if p.maximized {
        let _ = window.maximize();
    }
}

pub(super) fn capture(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let Some(state) = app.try_state::<WindowPlacement>() else {
        return;
    };
    if window.is_minimized().unwrap_or(true) {
        return;
    }
    let Ok(maximized) = window.is_maximized() else {
        return;
    };
    let Ok(mut placement) = state.0.lock() else {
        return;
    };
    if maximized {
        if let Some(p) = placement.as_mut() {
            p.maximized = true;
        }
    } else if let (Ok(position), Ok(size)) = (window.outer_position(), window.inner_size()) {
        *placement = Some(Placement {
            x: position.x,
            y: position.y,
            width: size.width,
            height: size.height,
            maximized: false,
        });
    }
}

pub(super) fn save(app: &tauri::AppHandle) {
    let Some(state) = app.try_state::<WindowPlacement>() else {
        return;
    };
    let Ok(placement) = state.0.lock() else {
        return;
    };
    if let (Some(placement), Ok(directory)) = (*placement, data_directory(app)) {
        if let Ok(bytes) = serde_json::to_vec(&placement) {
            let _ = crate::preferences::write_atomic(&directory, "window-state.json", &bytes);
        }
    }
}
