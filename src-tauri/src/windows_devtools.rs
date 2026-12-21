use quietkey_core::error::{Result, VaultError};
use std::{ptr, sync::mpsc, time::Duration};
use windows_sys::{
    core::BOOL,
    Win32::{
        Foundation::{HWND, LPARAM},
        UI::WindowsAndMessaging::{
            EnumWindows, GetWindowTextW, GetWindowThreadProcessId, PostMessageW, WM_CLOSE,
        },
    },
};

struct InspectorSearch<'a> {
    browser_pid: u32,
    page: &'a str,
    inspector: HWND,
}

fn is_inspector_title(title: &str, page: &str) -> bool {
    title
        .strip_prefix("DevTools - ")
        .is_some_and(|title| title.strip_suffix(" - [InPrivate]").unwrap_or(title) == page)
}

unsafe extern "system" fn find_inspector(window: HWND, context: LPARAM) -> BOOL {
    // EnumWindows calls synchronously, while the search and its page string are live.
    let search = unsafe { &mut *(context as *mut InspectorSearch<'_>) };
    let mut owner_pid = 0;
    unsafe { GetWindowThreadProcessId(window, &mut owner_pid) };
    if owner_pid != search.browser_pid {
        return 1;
    }
    let mut caption = [0; 512];
    let length = unsafe { GetWindowTextW(window, caption.as_mut_ptr(), caption.len() as i32) };
    if length > 0
        && is_inspector_title(
            &String::from_utf16_lossy(&caption[..length as usize]),
            search.page,
        )
    {
        search.inspector = window;
        return 0;
    }
    1
}

fn unavailable() -> VaultError {
    VaultError::new(
        "DEVTOOLS",
        "无法切换 Chrome 开发者工具 / Could not toggle Chrome DevTools",
    )
}

pub(super) fn toggle(window: &tauri::WebviewWindow) -> Result<()> {
    let url = window.url().map_err(|_| unavailable())?;
    let (reply, result) = mpsc::channel();
    window
        .with_webview(move |webview| {
            let toggle = || -> Result<()> {
                let displayed_url = url
                    .as_str()
                    .split_once("://")
                    .map_or(url.as_str(), |(_, page)| page);
                let mut search = InspectorSearch {
                    browser_pid: 0,
                    page: displayed_url,
                    inspector: ptr::null_mut(),
                };
                // WebView2 exposes opening DevTools. Close only the native inspector
                // whose caption names this exact page and whose PID is this browser's.
                unsafe {
                    let core = webview
                        .controller()
                        .CoreWebView2()
                        .map_err(|_| unavailable())?;
                    core.BrowserProcessId(&mut search.browser_pid)
                        .map_err(|_| unavailable())?;
                    EnumWindows(
                        Some(find_inspector),
                        (&mut search as *mut InspectorSearch<'_>) as LPARAM,
                    );
                    if search.inspector.is_null() {
                        core.OpenDevToolsWindow().map_err(|_| unavailable())?;
                    } else if PostMessageW(search.inspector, WM_CLOSE, 0, 0) == 0 {
                        return Err(unavailable());
                    }
                }
                Ok(())
            };
            let _ = reply.send(toggle());
        })
        .map_err(|_| unavailable())?;
    result
        .recv_timeout(Duration::from_secs(2))
        .map_err(|_| unavailable())?
}

#[cfg(test)]
mod tests {
    use super::is_inspector_title;

    #[test]
    fn matches_only_the_exact_inspected_page() {
        let main = "127.0.0.1:1420/";
        let quick = "127.0.0.1:1420/index.html?window=quick-search";
        let caption = format!("DevTools - {quick} - [InPrivate]");
        assert!(is_inspector_title(&caption, quick));
        assert!(!is_inspector_title(&caption, main));
        assert!(is_inspector_title(&format!("DevTools - {main}"), main));
        assert!(!is_inspector_title(&format!("Page - {main}"), main));
    }
}
