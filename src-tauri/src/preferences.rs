//! Preferences needed before the encrypted vault is unlocked.
use quietkey_core::error::{Result, VaultError};
use serde::{Deserialize, Serialize};
use std::{io::Write, path::Path};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Preferences {
    pub auto_start: bool,
    pub silent_start: bool,
    pub close_to_tray: bool,
    pub language: String,
    pub quick_search_shortcut: String,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            auto_start: false,
            silent_start: false,
            close_to_tray: true,
            language: "en".into(),
            quick_search_shortcut: "Ctrl+Alt+K".into(),
        }
    }
}
pub fn load(directory: &Path) -> Result<Preferences> {
    match std::fs::read(directory.join("preferences.json")) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| failure()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Preferences::default()),
        Err(_) => Err(failure()),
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

pub fn configure_auto_start(enabled: bool) -> Result<()> {
    #[cfg(windows)]
    {
        let key = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run";
        let mut command = std::process::Command::new("reg.exe");
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
        if enabled {
            let exe = std::env::current_exe().map_err(|_| failure())?;
            command.args([
                "add",
                key,
                "/v",
                "QuietKey",
                "/t",
                "REG_SZ",
                "/d",
                &format!("\"{}\" --autostart", exe.display()),
                "/f",
            ]);
        } else {
            // A missing value already means autostart is disabled.
            let exists = std::process::Command::new("reg.exe")
                .creation_flags(0x08000000)
                .args(["query", key, "/v", "QuietKey"])
                .output()
                .map_err(|_| failure())?
                .status
                .success();
            if !exists {
                return Ok(());
            }
            command.args(["delete", key, "/v", "QuietKey", "/f"]);
        }
        if !command.output().map_err(|_| failure())?.status.success() {
            return Err(failure());
        }
    }
    #[cfg(target_os = "linux")]
    {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(std::path::PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|p| std::path::PathBuf::from(p).join(".config"))
            })
            .ok_or_else(failure)?;
        let target = base.join("autostart");
        std::fs::create_dir_all(&target).map_err(|_| failure())?;
        if enabled {
            let exe = std::env::current_exe().map_err(|_| failure())?;
            let escaped = exe
                .to_string_lossy()
                .replace('\\', "\\\\")
                .replace('"', "\\\"")
                .replace('`', "\\`")
                .replace('$', "\\$")
                .replace('%', "%%");
            write_atomic(&target, "quietkey.desktop", format!("[Desktop Entry]\nType=Application\nName=quiet-key · 提示词\nExec=\"{escaped}\" --autostart\n").as_bytes())?;
        } else if target.join("quietkey.desktop").exists() {
            std::fs::remove_file(target.join("quietkey.desktop")).map_err(|_| failure())?;
        }
    }
    Ok(())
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
        let directory = tempfile::tempdir().unwrap();
        preferences.quick_search_shortcut = "Ctrl+Shift+Space".into();
        save(directory.path(), &preferences).unwrap();
        let loaded = load(directory.path()).unwrap();
        assert_eq!(loaded.quick_search_shortcut, "Ctrl+Shift+Space");
        assert!(loaded.silent_start);
    }
}
