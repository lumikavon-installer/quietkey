//! The vault and OS launch registration never enter the portable snapshot.
use crate::preferences::Preferences;
use ai_config_sync::{digest, Result};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Portable {
    language: String,
    silent_start: bool,
    close_to_tray: bool,
    quick_search_shortcut: String,
}
pub fn read(p: &Preferences) -> Value {
    json!({"language": p.language, "silentStart": p.silent_start,
        "closeToTray": p.close_to_tray, "quickSearchShortcut": p.quick_search_shortcut})
}
// The caller holds ShortcutSettings::updating through CAS, native effects and save.
pub fn merge(current: &Preferences, value: Value, expected: &str) -> Result<Preferences> {
    if digest(&read(current))? != expected {
        return Err("SYNC_LOCAL_CHANGED".into());
    }
    let p: Portable = serde_json::from_value(value).map_err(|_| "SYNC_CONFIG")?;
    if !["en", "zh-CN"].contains(&p.language.as_str())
        || p.quick_search_shortcut.is_empty()
        || p.quick_search_shortcut.len() > 128
    {
        return Err("SYNC_CONFIG".into());
    }
    Ok(Preferences {
        language: p.language,
        silent_start: p.silent_start,
        close_to_tray: p.close_to_tray,
        quick_search_shortcut: p.quick_search_shortcut,
        ..current.clone()
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn portable_roundtrip_preserves_launch_and_vault_and_rejects_stale_writes() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("vault.bin"), b"synthetic encrypted vault").unwrap();
        let local = Preferences {
            auto_start: true,
            ..Preferences::default()
        };
        crate::preferences::save(dir.path(), &local).unwrap();
        let expected = digest(&read(&local)).unwrap();
        let mut incoming = read(&local);
        incoming["language"] = json!("zh-CN");
        let merged = merge(&local, incoming.clone(), &expected).unwrap();
        crate::preferences::save(dir.path(), &merged).unwrap();
        let saved = crate::preferences::load(dir.path()).unwrap();
        assert!(saved.auto_start);
        assert_eq!(saved.language, "zh-CN");
        assert_eq!(
            std::fs::read(dir.path().join("vault.bin")).unwrap(),
            b"synthetic encrypted vault"
        );
        assert_eq!(
            merge(&saved, incoming.clone(), &expected).unwrap_err(),
            "SYNC_LOCAL_CHANGED"
        );
        incoming["autoStart"] = json!(false);
        assert_eq!(
            merge(&local, incoming, &expected).unwrap_err(),
            "SYNC_CONFIG"
        );
        assert!(read(&local).get("autoStart").is_none());
    }
}
