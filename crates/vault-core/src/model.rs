use crate::error::{Result, VaultError};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};
pub const MAX_ENTRIES: usize = 50_000;
pub const MAX_GROUPS: usize = 2_000;
pub const MAX_SAFE_REVISION: u64 = 9_007_199_254_740_991;
pub fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}
#[derive(Clone, Debug, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub auto_lock_minutes: u32,
    pub clipboard_seconds: u32,
    pub reveal_seconds: u32,
    pub lock_on_blur: bool,
    pub theme: String,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            auto_lock_minutes: 5,
            clipboard_seconds: 30,
            reveal_seconds: 15,
            lock_on_blur: true,
            theme: "system".into(),
        }
    }
}
impl Settings {
    pub fn validate(&self) -> Result<()> {
        if !(1..=120).contains(&self.auto_lock_minutes)
            || !(5..=120).contains(&self.clipboard_seconds)
            || !(5..=60).contains(&self.reveal_seconds)
            || !["system", "light", "dark"].contains(&self.theme.as_str())
        {
            Err(VaultError::new("VALIDATION", "设置值超出允许范围"))
        } else {
            Ok(())
        }
    }
}
#[derive(Clone, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: String,
    pub title: String,
    pub username: String,
    pub password: String,
    pub url: String,
    pub notes: String,
    pub group_id: Option<String>,
    pub favorite: bool,
    pub expires_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
    pub password_changed_at: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Group {
    pub id: String,
    pub name: String,
}
#[derive(Clone, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase")]
pub struct VaultData {
    pub schema_version: u32,
    pub revision: u64,
    pub name: String,
    pub entries: Vec<Entry>,
    pub groups: Vec<Group>,
    pub settings: Settings,
}
impl VaultData {
    pub fn new(name: String) -> Self {
        Self {
            schema_version: 1,
            revision: 0,
            name,
            entries: vec![],
            groups: vec![],
            settings: Settings::default(),
        }
    }
    pub fn validate(&self) -> Result<()> {
        if self.schema_version != 1 {
            return Err(VaultError::new(
                "FORMAT_UNSUPPORTED",
                "不支持此数据结构版本",
            ));
        }
        if self.revision > MAX_SAFE_REVISION
            || self.entries.len() > MAX_ENTRIES
            || self.groups.len() > MAX_GROUPS
        {
            return Err(VaultError::new(
                "RESOURCE_LIMIT",
                "密码库超出支持的资源上限",
            ));
        }
        required(&self.name, 128)?;
        self.settings.validate()?;
        let mut ids = std::collections::HashSet::new();
        let mut names = std::collections::HashSet::new();
        for g in &self.groups {
            required(&g.id, 128)?;
            required(&g.name, 512)?;
            if !ids.insert(g.id.as_str()) || !names.insert(g.name.to_lowercase()) {
                return Err(VaultError::new("INVALID_VAULT", "重复分组标识或名称"));
            }
        }
        let mut entry_ids = std::collections::HashSet::new();
        for e in &self.entries {
            validate_entry(e)?;
            if !entry_ids.insert(e.id.as_str())
                || e.group_id
                    .as_ref()
                    .is_some_and(|g| !ids.contains(g.as_str()))
            {
                return Err(VaultError::new("INVALID_VAULT", "条目标识重复或分组不存在"));
            }
        }
        Ok(())
    }
}
pub fn required(value: &str, max: usize) -> Result<()> {
    if value.trim().is_empty() || value.len() > max || value.contains('\0') {
        Err(VaultError::new("VALIDATION", "必填字段为空或长度无效"))
    } else {
        Ok(())
    }
}
pub fn validate_entry(e: &Entry) -> Result<()> {
    required(&e.id, 128)?;
    required(&e.title, 512)?;
    for (s, max) in [
        (&e.username, 4096),
        (&e.password, 16384),
        (&e.url, 8192),
        (&e.notes, 65536),
    ] {
        if s.len() > max || s.contains('\0') {
            return Err(VaultError::new("VALIDATION", "条目字段过长或含空字符"));
        }
    }
    if e.expires_at
        .is_some_and(|x| !(0..=8_640_000_000_000_000).contains(&x))
    {
        return Err(VaultError::new("VALIDATION", "到期日期无效"));
    }
    Ok(())
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntrySummary {
    pub id: String,
    pub title: String,
    pub username: String,
    pub url: String,
    pub notes: String,
    pub group_id: Option<String>,
    pub favorite: bool,
    pub expires_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
    pub password_changed_at: i64,
}
impl From<&Entry> for EntrySummary {
    fn from(e: &Entry) -> Self {
        Self {
            id: e.id.clone(),
            title: e.title.clone(),
            username: e.username.clone(),
            url: e.url.clone(),
            notes: e.notes.clone(),
            group_id: e.group_id.clone(),
            favorite: e.favorite,
            expires_at: e.expires_at,
            created_at: e.created_at,
            updated_at: e.updated_at,
            password_changed_at: e.password_changed_at,
        }
    }
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub name: String,
    pub revision: u64,
    pub entries: Vec<EntrySummary>,
    pub groups: Vec<Group>,
    pub settings: Settings,
}
impl From<&VaultData> for Snapshot {
    fn from(d: &VaultData) -> Self {
        Self {
            name: d.name.clone(),
            revision: d.revision,
            entries: d.entries.iter().map(Into::into).collect(),
            groups: d.groups.clone(),
            settings: d.settings.clone(),
        }
    }
}

impl std::fmt::Debug for Entry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Entry")
            .field("id", &self.id)
            .field("secret_fields", &"[redacted]")
            .finish()
    }
}
impl std::fmt::Debug for VaultData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VaultData")
            .field("revision", &self.revision)
            .field("entry_count", &self.entries.len())
            .field("group_count", &self.groups.len())
            .finish()
    }
}
