use super::*;
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::{PhysicalPosition, PhysicalSize};

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
struct Placement {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    maximized: bool,
}

impl Placement {
    fn overlap(self, other: Self) -> (i64, i64) {
        fn extent(start: i32, size: u32, other_start: i32, other_size: u32) -> i64 {
            let (start, other_start) = (i64::from(start), i64::from(other_start));
            ((start + i64::from(size)).min(other_start + i64::from(other_size))
                - start.max(other_start))
            .max(0)
        }
        (
            extent(self.x, self.width, other.x, other.width),
            extent(self.y, self.height, other.y, other.height),
        )
    }

    fn fit(self, work_area: Self) -> Self {
        fn position(start: i32, width: u32, origin: i32, span: u32, centered: bool) -> i32 {
            let origin = i64::from(origin);
            let available = i64::from(span - width);
            if centered {
                (origin + available / 2) as i32
            } else {
                i64::from(start).clamp(origin, origin + available) as i32
            }
        }
        let width = self.width.min(work_area.width);
        let height = self.height.min(work_area.height);
        let (visible_width, visible_height) = self.overlap(work_area);
        let centered = visible_width < 100 || visible_height < 100;
        Self {
            x: position(self.x, width, work_area.x, work_area.width, centered),
            y: position(self.y, height, work_area.y, work_area.height, centered),
            width,
            height,
            ..self
        }
    }
}

#[derive(Default)]
struct PlacementState {
    normal: Option<Placement>,
    restore_maximized: bool,
}

#[derive(Default)]
pub(super) struct WindowPlacement(Mutex<PlacementState>);

fn measure(window: &tauri::WebviewWindow) -> Option<Placement> {
    let position = window.outer_position().ok()?;
    let size = window.inner_size().ok()?;
    Some(Placement {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
        maximized: false,
    })
}

fn fit_window(window: &tauri::WebviewWindow, placement: Placement, restoring: bool) {
    fn work_area(monitor: tauri::Monitor) -> Placement {
        let area = monitor.work_area();
        Placement {
            x: area.position.x,
            y: area.position.y,
            width: area.size.width,
            height: area.size.height,
            maximized: false,
        }
    }
    let best = window
        .available_monitors()
        .unwrap_or_default()
        .into_iter()
        .map(work_area)
        .filter_map(|area| {
            let (width, height) = placement.overlap(area);
            (width >= 100 && height >= 100).then_some((width * height, area))
        })
        .max_by_key(|(overlap, _)| *overlap);
    if !restoring && best.is_some() {
        return;
    }
    if let Some(area) = best
        .map(|(_, area)| area)
        .or_else(|| window.primary_monitor().ok().flatten().map(work_area))
    {
        let fit = placement.fit(area);
        let _ = window.set_size(PhysicalSize::new(fit.width, fit.height));
        let _ = window.set_position(PhysicalPosition::new(fit.x, fit.y));
    }
}

pub(super) fn restore(window: &tauri::WebviewWindow, directory: &std::path::Path) {
    let placement = std::fs::read(directory.join("window-state.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Placement>(&bytes).ok())
        .filter(|placement| placement.width >= 360 && placement.height >= 560);
    if let Some(placement) = placement {
        fit_window(window, placement, true);
    }
    let state = window.state::<WindowPlacement>();
    if let Ok(mut state) = state.0.lock() {
        state.restore_maximized = placement.is_some_and(|placement| placement.maximized);
        state.normal = measure(window).or(placement).map(|mut normal| {
            normal.maximized = state.restore_maximized;
            normal
        });
    };
}

pub(super) fn show(app: &tauri::AppHandle) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };
    if window.is_minimized().unwrap_or(false) {
        window.unminimize()?;
    }
    ensure_visible(&window);
    window.show()?;
    let state = app.state::<WindowPlacement>();
    let restore_maximized = state
        .0
        .lock()
        .ok()
        .is_some_and(|state| state.restore_maximized);
    if restore_maximized {
        window.maximize()?;
        if let Ok(mut state) = state.0.lock() {
            state.restore_maximized = false;
        }
    }
    let _ = window.set_focus();
    Ok(())
}

pub(super) fn ensure_visible(window: &tauri::WebviewWindow) {
    if !window.is_minimized().unwrap_or(true) && !window.is_maximized().unwrap_or(true) {
        if let Some(placement) = measure(window) {
            fit_window(window, placement, false);
        }
    }
}

pub(super) fn capture(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if window.is_minimized().unwrap_or(true) {
        return;
    }
    let Ok(maximized) = window.is_maximized() else {
        return;
    };
    let state = app.state::<WindowPlacement>();
    if let Ok(mut state) = state.0.lock() {
        if state.restore_maximized {
            return;
        }
        if maximized {
            if let Some(normal) = state.normal.as_mut() {
                normal.maximized = true;
            }
        } else if let Some(normal) = measure(&window) {
            state.normal = Some(normal);
        }
    };
}

pub(super) fn save(app: &tauri::AppHandle) {
    let state = app.state::<WindowPlacement>();
    let placement = state.0.lock().ok().and_then(|state| state.normal);
    if let (Some(placement), Ok(directory)) = (placement, data_directory(app)) {
        if let Ok(bytes) = serde_json::to_vec(&placement) {
            let _ = crate::preferences::write_atomic(&directory, "window-state.json", &bytes);
        }
    }
}

pub(super) fn maximized(window: &tauri::WebviewWindow) {
    let _ = window.emit("window-maximized", window.is_maximized().unwrap_or(false));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removed_monitor_recovers_on_work_area_and_keeps_maximized_state() {
        let area = Placement {
            x: -1600,
            y: 30,
            width: 1600,
            height: 870,
            maximized: false,
        };
        let saved = Placement {
            x: 2200,
            y: -400,
            width: 1000,
            height: 700,
            maximized: true,
        };
        assert_eq!(
            saved.fit(area),
            Placement {
                x: -1300,
                y: 115,
                ..saved
            }
        );
        let overlapping = Placement {
            x: -800,
            y: 110,
            width: 1000,
            height: 700,
            ..saved
        };
        assert_eq!(
            overlapping.fit(area),
            Placement {
                x: -1000,
                ..overlapping
            }
        );
    }
}
