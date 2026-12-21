//! Fail-closed verification of the *actual* native WebView before vault storage opens.
//!
//! `incognito: true` is a creation-time request, not runtime evidence. Desktop setup
//! must call `verify` (available with the desktop feature) and put every storage initializer inside
//! [`initialize_after_verification`]. No platform error text or profile path escapes
//! this module. See `docs/WEBVIEW_PRIVACY.md` for the verified API versions and limits.

use std::sync::mpsc::TryRecvError;

/// Fixed, non-secret startup failures. Native error payloads are deliberately dropped.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PrivacyFailure {
    CallbackUnavailable,
    NativeApiUnavailable,
    NonPrivateProfile,
    AutofillControlUnavailable,
    AutofillStillEnabled,
    NonEphemeralWebKit,
    UnsupportedPlatform,
}

impl PrivacyFailure {
    pub const fn message(self) -> &'static str {
        match self {
            Self::CallbackUnavailable => "隐私检查未完成，保险库未打开。请完全退出后重新启动；若仍失败，请使用已验证的桌面版本。",
            Self::NativeApiUnavailable => "系统浏览器组件无法验证所需隐私功能，保险库未打开。请更新 WebView2 或 WebKitGTK 运行时后重试。",
            Self::NonPrivateProfile => "浏览器未启用私密配置，保险库未打开。请使用启用隐私模式的正式桌面版本。",
            Self::AutofillControlUnavailable => "无法关闭并验证浏览器密码保存及自动填充，保险库未打开。请更新 WebView2 运行时后重试。",
            Self::AutofillStillEnabled => "浏览器密码保存或自动填充仍开启，保险库未打开。请更新 WebView2 运行时并重新启动。",
            Self::NonEphemeralWebKit => "WebKitGTK 未使用完整的临时数据环境，保险库未打开。请使用启用隐私模式的正式桌面版本。",
            Self::UnsupportedPlatform => "此平台尚未实现并验证浏览器隐私保护，保险库未打开。当前仅提供 Windows 和 Linux 的隐私检查实现。",
        }
    }
}

impl std::fmt::Display for PrivacyFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.message())
    }
}

impl std::error::Error for PrivacyFailure {}

/// Pure decision boundary shared by the native callback and headless tests.
/// A successfully registered but deferred callback is *not* a successful check.
pub fn resolve_callback(
    registration: Result<(), PrivacyFailure>,
    callback: Result<Result<(), PrivacyFailure>, TryRecvError>,
) -> Result<(), PrivacyFailure> {
    registration?;
    callback.map_err(|_| PrivacyFailure::CallbackUnavailable)?
}

/// Run storage initialization only after an affirmative privacy result.
/// The closure must contain path resolution and `AppService` / `VaultEngine` setup;
/// evaluating those operations before passing the closure defeats the boundary.
pub fn initialize_after_verification<T, E>(
    verification: Result<(), E>,
    initialize: impl FnOnce() -> Result<T, E>,
) -> Result<T, E> {
    verification?;
    initialize()
}

/// Readback values, not the requested configuration or successful setter results.
pub fn require_windows_private_profile(
    in_private: bool,
    password_autosave: bool,
    general_autofill: bool,
) -> Result<(), PrivacyFailure> {
    if !in_private {
        return Err(PrivacyFailure::NonPrivateProfile);
    }
    if password_autosave || general_autofill {
        return Err(PrivacyFailure::AutofillStillEnabled);
    }
    Ok(())
}

/// Every relevant WebKit object must report an ephemeral data environment.
/// Absent contexts or managers are failures, never evidence of privacy.
pub fn require_linux_ephemeral(
    webview: bool,
    view_data_manager: Option<bool>,
    context: Option<bool>,
    context_data_manager: Option<bool>,
) -> Result<(), PrivacyFailure> {
    if !webview
        || view_data_manager != Some(true)
        || context != Some(true)
        || context_data_manager != Some(true)
    {
        return Err(PrivacyFailure::NonEphemeralWebKit);
    }
    Ok(())
}

/// Must run in Tauri setup, on its UI thread, before resolving/opening vault storage.
///
/// The pinned runtime can execute `with_webview` inline on that thread. A different
/// runtime or calling thread may defer it. `try_recv` deliberately rejects that
/// case immediately: waiting here could deadlock the very UI thread that must run
/// the callback. A late callback only drops its result; it cannot open storage.
#[cfg(all(feature = "desktop", any(target_os = "windows", target_os = "linux")))]
pub fn verify(window: &tauri::WebviewWindow) -> Result<(), String> {
    let (sender, receiver) = std::sync::mpsc::channel();
    let registration = window
        .with_webview(move |webview| {
            // The unbounded, single-result channel does not block the UI callback.
            let _ = sender.send(verify_platform(webview));
        })
        .map_err(|_| PrivacyFailure::CallbackUnavailable);
    resolve_callback(registration, receiver.try_recv()).map_err(|failure| failure.to_string())
}

/// There is intentionally no unverified macOS or other-platform fallback.
#[cfg(all(
    feature = "desktop",
    not(any(target_os = "windows", target_os = "linux"))
))]
pub fn verify(_window: &tauri::WebviewWindow) -> Result<(), String> {
    Err(PrivacyFailure::UnsupportedPlatform.to_string())
}

#[cfg(all(feature = "desktop", target_os = "windows"))]
fn verify_platform(webview: tauri::webview::PlatformWebview) -> Result<(), PrivacyFailure> {
    use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2Settings4, ICoreWebView2_13};
    use windows::core::{Interface, BOOL};

    // SAFETY: Tauri supplies its live native controller inside the UI-thread
    // callback. COM interface casts perform QueryInterface; all HRESULTs are
    // checked. Each BOOL points to an initialized stack value for the duration of
    // its synchronous call. No raw controller, interface, or pointer escapes.
    unsafe {
        let core = webview
            .controller()
            .CoreWebView2()
            .map_err(|_| PrivacyFailure::NativeApiUnavailable)?;
        let core13: ICoreWebView2_13 = core
            .cast()
            .map_err(|_| PrivacyFailure::NativeApiUnavailable)?;
        let profile = core13
            .Profile()
            .map_err(|_| PrivacyFailure::NativeApiUnavailable)?;
        let mut in_private = BOOL(0);
        profile
            .IsInPrivateModeEnabled(&mut in_private)
            .map_err(|_| PrivacyFailure::NativeApiUnavailable)?;
        if !in_private.as_bool() {
            // Never modify a persistent/shared profile's settings as a fallback.
            return Err(PrivacyFailure::NonPrivateProfile);
        }

        let settings = core
            .Settings()
            .map_err(|_| PrivacyFailure::NativeApiUnavailable)?;
        settings
            .SetAreDefaultContextMenusEnabled(false)
            .map_err(|_| PrivacyFailure::NativeApiUnavailable)?;
        let settings: ICoreWebView2Settings4 = settings
            .cast()
            .map_err(|_| PrivacyFailure::AutofillControlUnavailable)?;
        settings
            .SetIsPasswordAutosaveEnabled(false)
            .map_err(|_| PrivacyFailure::AutofillControlUnavailable)?;
        settings
            .SetIsGeneralAutofillEnabled(false)
            .map_err(|_| PrivacyFailure::AutofillControlUnavailable)?;

        // Conservative defaults also reject a broken API that leaves output
        // untouched while reporting success.
        let mut password_autosave = BOOL(1);
        let mut general_autofill = BOOL(1);
        settings
            .IsPasswordAutosaveEnabled(&mut password_autosave)
            .map_err(|_| PrivacyFailure::AutofillControlUnavailable)?;
        settings
            .IsGeneralAutofillEnabled(&mut general_autofill)
            .map_err(|_| PrivacyFailure::AutofillControlUnavailable)?;
        require_windows_private_profile(
            in_private.as_bool(),
            password_autosave.as_bool(),
            general_autofill.as_bool(),
        )
    }
}

#[cfg(all(feature = "desktop", target_os = "linux"))]
fn verify_platform(webview: tauri::webview::PlatformWebview) -> Result<(), PrivacyFailure> {
    use webkit2gtk::{WebContextExt, WebViewExt, WebsiteDataManagerExt};

    let view = webview.inner();
    view.connect_context_menu(|_, _, _, _| true);
    let view_manager = view.website_data_manager();
    let context = view.context();
    let context_manager = context
        .as_ref()
        .and_then(|value| value.website_data_manager());
    require_linux_ephemeral(
        view.is_ephemeral(),
        view_manager.as_ref().map(|value| value.is_ephemeral()),
        context.as_ref().map(|value| value.is_ephemeral()),
        context_manager.as_ref().map(|value| value.is_ephemeral()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, sync::mpsc};

    #[test]
    fn callback_requires_both_registration_and_positive_result() {
        assert_eq!(resolve_callback(Ok(()), Ok(Ok(()))), Ok(()));
        assert_eq!(
            resolve_callback(Ok(()), Ok(Err(PrivacyFailure::NonPrivateProfile))),
            Err(PrivacyFailure::NonPrivateProfile)
        );
        assert_eq!(
            resolve_callback(Err(PrivacyFailure::CallbackUnavailable), Ok(Ok(()))),
            Err(PrivacyFailure::CallbackUnavailable)
        );
    }

    #[test]
    fn deferred_and_disconnected_callbacks_fail_closed() {
        let (sender, receiver) = mpsc::channel::<Result<(), PrivacyFailure>>();
        assert_eq!(
            resolve_callback(Ok(()), receiver.try_recv()),
            Err(PrivacyFailure::CallbackUnavailable)
        );
        drop(sender);
        assert_eq!(
            resolve_callback(Ok(()), receiver.try_recv()),
            Err(PrivacyFailure::CallbackUnavailable)
        );
    }

    #[test]
    fn late_callback_cannot_change_already_denied_startup() {
        let (sender, receiver) = mpsc::channel::<Result<(), PrivacyFailure>>();
        let verification = resolve_callback(Ok(()), receiver.try_recv());
        sender.send(Ok(())).unwrap();
        let initialized = Cell::new(false);
        let result = initialize_after_verification(verification, || {
            initialized.set(true);
            Ok(())
        });
        assert_eq!(result, Err(PrivacyFailure::CallbackUnavailable));
        assert!(!initialized.get());
    }

    #[test]
    fn every_failed_privacy_check_prevents_initialization() {
        let failures = [
            PrivacyFailure::CallbackUnavailable,
            PrivacyFailure::NativeApiUnavailable,
            PrivacyFailure::NonPrivateProfile,
            PrivacyFailure::AutofillControlUnavailable,
            PrivacyFailure::AutofillStillEnabled,
            PrivacyFailure::NonEphemeralWebKit,
            PrivacyFailure::UnsupportedPlatform,
        ];
        for failure in failures {
            let initialized = Cell::new(false);
            let result = initialize_after_verification(Err(failure), || {
                initialized.set(true);
                Ok(())
            });
            assert_eq!(result, Err(failure));
            assert!(!initialized.get());
        }
    }

    #[test]
    fn successful_check_initializes_exactly_once_and_preserves_result() {
        let count = Cell::new(0);
        let value = initialize_after_verification::<_, PrivacyFailure>(Ok(()), || {
            count.set(count.get() + 1);
            Ok(42)
        });
        assert_eq!(value, Ok(42));
        assert_eq!(count.get(), 1);
        let result: Result<(), &str> =
            initialize_after_verification(Ok(()), || Err("storage could not open"));
        assert_eq!(result, Err("storage could not open"));
    }

    #[test]
    fn windows_requires_private_mode_and_both_disabled_readbacks() {
        for in_private in [false, true] {
            for password_autosave in [false, true] {
                for general_autofill in [false, true] {
                    let result = require_windows_private_profile(
                        in_private,
                        password_autosave,
                        general_autofill,
                    );
                    assert_eq!(
                        result.is_ok(),
                        in_private && !password_autosave && !general_autofill
                    );
                }
            }
        }
    }

    #[test]
    fn linux_requires_all_four_affirmative_reports() {
        for view in [false, true] {
            for manager in [None, Some(false), Some(true)] {
                for context in [None, Some(false), Some(true)] {
                    for context_manager in [None, Some(false), Some(true)] {
                        let result =
                            require_linux_ephemeral(view, manager, context, context_manager);
                        assert_eq!(
                            result.is_ok(),
                            view && manager == Some(true)
                                && context == Some(true)
                                && context_manager == Some(true)
                        );
                    }
                }
            }
        }
    }
}
