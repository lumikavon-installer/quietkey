//! Preferences needed before the encrypted vault is unlocked.
use quietkey_core::error::{Result, VaultError};
use serde::{Deserialize, Serialize};
use std::{io::Write, path::Path};

pub const MAIN_SHORTCUT: &str = "Alt+K";
const LEGACY_MAIN_SHORTCUT: &str = "Alt+Shift+K";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Preferences {
    pub auto_start: bool,
    pub silent_start: bool,
    pub close_to_tray: bool,
    pub language: String,
    pub quick_search_shortcut: String,
    pub main_window_shortcut: String,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            auto_start: false,
            silent_start: false,
            close_to_tray: true,
            language: "en".into(),
            quick_search_shortcut: "Ctrl+Alt+K".into(),
            main_window_shortcut: MAIN_SHORTCUT.into(),
        }
    }
}
pub fn load(directory: &Path) -> Result<Preferences> {
    match std::fs::read(directory.join("preferences.json")) {
        Ok(bytes) => {
            let value: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| failure())?;
            let legacy = value.get("mainWindowShortcut").is_none();
            let mut preferences: Preferences =
                serde_json::from_value(value).map_err(|_| failure())?;
            if legacy
                && preferences
                    .quick_search_shortcut
                    .eq_ignore_ascii_case(MAIN_SHORTCUT)
            {
                preferences.main_window_shortcut = LEGACY_MAIN_SHORTCUT.into();
            }
            Ok(preferences)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(installation_defaults()),
        Err(_) => Err(failure()),
    }
}

pub fn installation_defaults() -> Preferences {
    Preferences {
        language: installation_language().into(),
        ..Preferences::default()
    }
}

pub fn product_name(language: &str) -> &'static str {
    if language == "zh-CN" {
        "密钥管家"
    } else {
        "quiet-key"
    }
}

fn installation_language() -> &'static str {
    let language = std::env::current_exe()
        .ok()
        .and_then(|exe| std::fs::read_to_string(exe.with_file_name("install-language.txt")).ok());
    #[cfg(target_os = "linux")]
    let language = language.or_else(|| std::fs::read_to_string("/etc/quiet-key/language").ok());
    match language.as_deref().map(str::trim) {
        Some("zh-CN") => "zh-CN",
        Some("en") => "en",
        _ if cfg!(target_os = "linux")
            && ["LC_ALL", "LC_MESSAGES", "LANG"]
                .iter()
                .find_map(|key| std::env::var(key).ok().filter(|value| !value.is_empty()))
                .is_some_and(|value| value.starts_with("zh")) =>
        {
            "zh-CN"
        }
        _ => "en",
    }
}
pub fn save(directory: &Path, preferences: &Preferences) -> Result<()> {
    if !["en", "zh-CN"].contains(&preferences.language.as_str()) {
        return Err(failure());
    }
    write_atomic(
        directory,
        "preferences.json",
        &serde_json::to_vec(preferences).map_err(|_| failure())?,
    )
}
pub(crate) fn write_atomic(directory: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(directory).map_err(|_| failure())?;
    file.write_all(bytes).map_err(|_| failure())?;
    file.as_file().sync_all().map_err(|_| failure())?;
    file.persist(directory.join(name)).map_err(|_| failure())?;
    Ok(())
}
fn failure() -> VaultError {
    VaultError::new(
        "PREFERENCES",
        "无法读取或保存桌面设置 / Cannot read or save desktop preferences",
    )
}

#[cfg(windows)]
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

#[cfg(windows)]
fn update_run_value(key: &winreg::RegKey, executable: Option<&Path>) -> std::io::Result<()> {
    use std::ffi::OsString;
    if let Some(executable) = executable {
        let mut command = OsString::from("\"");
        command.push(executable);
        command.push("\" --autostart");
        if key.get_value::<OsString, _>("QuietKey").ok().as_ref() != Some(&command) {
            key.set_value("QuietKey", &command)?;
        }
    } else if let Err(error) = key.delete_value("QuietKey") {
        if error.kind() != std::io::ErrorKind::NotFound {
            return Err(error);
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn autostart_file() -> Result<std::path::PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME").map(|path| std::path::PathBuf::from(path).join(".config"))
        })
        .ok_or_else(autostart_failure)?;
    Ok(base.join("autostart/quietkey.desktop"))
}

#[cfg(target_os = "linux")]
fn desktop_entry(executable: &Path) -> Result<String> {
    let executable = executable
        .to_str()
        .filter(|path| !path.chars().any(char::is_control))
        .ok_or_else(autostart_failure)?;
    // Quote reserved Exec characters, then escape the result as a desktop-entry string.
    let mut escaped = String::new();
    for character in executable.chars() {
        match character {
            '\\' => escaped.push_str("\\\\\\\\"),
            '"' | '`' | '$' => {
                escaped.push_str("\\\\");
                escaped.push(character);
            }
            '%' => escaped.push_str("%%"),
            _ => escaped.push(character),
        }
    }
    Ok(format!("[Desktop Entry]\nType=Application\nName=quiet-key\nName[zh_CN]=密钥管家\nExec=\"{escaped}\" --autostart\nTerminal=false\n"))
}

pub fn auto_start_registered() -> Result<bool> {
    #[cfg(windows)]
    {
        use winreg::{enums::HKEY_CURRENT_USER, RegKey};
        let registration = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(RUN_KEY)
            .and_then(|key| key.get_value::<std::ffi::OsString, _>("QuietKey"));
        match registration {
            Ok(command) => Ok(!command.is_empty()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(_) => Err(autostart_failure()),
        }
    }
    #[cfg(target_os = "linux")]
    {
        match std::fs::read_to_string(autostart_file()?) {
            Ok(entry) => Ok(!entry.lines().any(|line| line == "Hidden=true")
                && entry.lines().any(|line| line.starts_with("Exec="))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(_) => Err(autostart_failure()),
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    Ok(false)
}

pub fn configure_auto_start(enabled: bool) -> Result<()> {
    #[cfg(windows)]
    {
        use winreg::{enums::HKEY_CURRENT_USER, RegKey};
        let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey(RUN_KEY)
            .map_err(|_| autostart_failure())?;
        let executable = enabled
            .then(std::env::current_exe)
            .transpose()
            .map_err(|_| autostart_failure())?;
        update_run_value(&key, executable.as_deref()).map_err(|_| autostart_failure())?;
    }
    #[cfg(target_os = "linux")]
    {
        let target = autostart_file()?;
        if enabled {
            let executable = std::env::var_os("APPIMAGE")
                .map(std::path::PathBuf::from)
                .filter(|path| path.is_absolute())
                .map_or_else(std::env::current_exe, Ok)
                .map_err(|_| autostart_failure())?;
            let entry = desktop_entry(&executable)?;
            if std::fs::read_to_string(&target).ok().as_ref() != Some(&entry) {
                let parent = target.parent().ok_or_else(autostart_failure)?;
                std::fs::create_dir_all(parent).map_err(|_| autostart_failure())?;
                write_atomic(parent, "quietkey.desktop", entry.as_bytes())
                    .map_err(|_| autostart_failure())?;
            }
        } else if let Err(error) = std::fs::remove_file(target) {
            if error.kind() != std::io::ErrorKind::NotFound {
                return Err(autostart_failure());
            }
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    if enabled {
        return Err(autostart_failure());
    }
    Ok(())
}

fn autostart_failure() -> VaultError {
    VaultError::new(
        "AUTOSTART",
        "无法更新系统启动项 / Could not update login startup registration",
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_preferences_get_default_shortcut_and_new_value_roundtrips() {
        let mut preferences: Preferences = serde_json::from_str(
            r#"{"autoStart":false,"silentStart":true,"closeToTray":true,"language":"zh-CN"}"#,
        )
        .unwrap();
        assert_eq!(preferences.quick_search_shortcut, "Ctrl+Alt+K");
        assert_eq!(preferences.main_window_shortcut, MAIN_SHORTCUT);
        let directory = tempfile::tempdir().unwrap();
        preferences.quick_search_shortcut = "Ctrl+Shift+Space".into();
        save(directory.path(), &preferences).unwrap();
        let loaded = load(directory.path()).unwrap();
        assert_eq!(loaded.quick_search_shortcut, "Ctrl+Shift+Space");
        assert!(loaded.silent_start);
    }

    #[test]
    fn legacy_alt_k_search_keeps_its_shortcut() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(
            directory.path().join("preferences.json"),
            r#"{"quickSearchShortcut":"Alt+K"}"#,
        )
        .unwrap();
        let previous = load(directory.path()).unwrap();
        assert_eq!(previous.quick_search_shortcut, "Alt+K");
        assert_eq!(previous.main_window_shortcut, "Alt+Shift+K");
    }

    #[cfg(windows)]
    #[test]
    fn windows_autostart_writes_a_quoted_unicode_executable_and_removes_it() {
        use winreg::{enums::HKEY_CURRENT_USER, RegKey};
        let root = RegKey::predef(HKEY_CURRENT_USER);
        let path = format!("Software\\QuietKeyAutostartTest-{}", uuid::Uuid::new_v4());
        let (key, _) = root.create_subkey(&path).unwrap();
        let result = (|| -> std::io::Result<_> {
            update_run_value(
                &key,
                Some(Path::new(r"C:\Program Files\密钥管家\quiet-key.exe")),
            )?;
            let command = key.get_value::<String, _>("QuietKey")?;
            update_run_value(&key, None)?;
            let removed = key.get_value::<String, _>("QuietKey").unwrap_err().kind();
            update_run_value(&key, None)?;
            Ok((command, removed))
        })();
        drop(key);
        root.delete_subkey(&path).unwrap();
        let (command, removed) = result.unwrap();
        assert_eq!(
            command,
            "\"C:\\Program Files\\密钥管家\\quiet-key.exe\" --autostart"
        );
        assert_eq!(removed, std::io::ErrorKind::NotFound);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn xdg_autostart_preserves_exec_metacharacters_and_adds_silent_flag() {
        let entry = desktop_entry(Path::new(r#"/home/me/$Folder/quiet"key%\next"#)).unwrap();
        assert!(entry.contains(r#"Exec="/home/me/\\$Folder/quiet\\"key%%\\\\next" --autostart"#));
        assert!(entry.contains("Name[zh_CN]=密钥管家"));
    }
}
