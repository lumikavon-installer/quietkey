//! Authoritative local state. KDF jobs execute outside callers' engine mutex.
use crate::{
    crypto::{self, CryptoHeader, VaultKey},
    error::{Result, VaultError},
    model::*,
    password,
    persistence::{self, Fingerprint, Store},
};
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use zeroize::{Zeroize, Zeroizing};
fn err(code: &str, msg: &str) -> VaultError {
    VaultError::new(code, msg)
}
fn cancelled() -> VaultError {
    err("CANCELLED", "操作已被锁定或较新的会话取消")
}
fn completed() -> VaultError {
    err(
        "COMPLETED_SESSION_CHANGED",
        "操作已写入，但会话随后改变；请重新解锁核对，勿盲目重复提交",
    )
}
fn validate_password(s: &str) -> Result<()> {
    if s.chars().count() < 12 || s.len() > 4096 {
        Err(err("VALIDATION", "主密码需至少12个字符且不超过4096字节"))
    } else {
        Ok(())
    }
}
#[derive(Clone, Default)]
pub struct SessionControl(Arc<AtomicU64>);
impl SessionControl {
    pub fn generation(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
    fn advance_if_current(&self, expected: u64) -> Option<u64> {
        let next = expected.checked_add(1)?;
        self.0
            .compare_exchange(expected, next, Ordering::SeqCst, Ordering::SeqCst)
            .ok()
            .map(|_| next)
    }
    pub fn request_lock(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}
#[derive(Clone, Copy)]
pub struct Ticket {
    pub generation: u64,
    pub revision: u64,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub exists: bool,
    pub unlocked: bool,
    pub vault_path: String,
}
#[derive(Clone, Deserialize, Zeroize)]
#[serde(rename_all = "camelCase")]
pub struct EntryDraft {
    pub id: String,
    pub title: String,
    pub username: String,
    pub password: String,
    pub url: String,
    pub notes: String,
    pub group_id: Option<String>,
    pub favorite: bool,
    pub expires_at: Option<i64>,
}
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ChangePasswordReceipt {
    pub changed: bool,
    pub durability_confirmed: bool,
    pub recovery_rekeyed: bool,
    pub session_locked: bool,
    pub warning: Option<String>,
}
#[derive(Serialize)]
pub struct SecurityReport {
    pub weak: Vec<String>,
    pub reused: Vec<String>,
    pub expired: Vec<String>,
    pub old: Vec<String>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupReceipt {
    pub path: String,
    pub created_at: i64,
}
struct OpenVault {
    data: VaultData,
    header: CryptoHeader,
    key: VaultKey,
    fingerprint: Fingerprint,
    generation: u64,
    last_activity: Instant,
}
pub struct VaultEngine {
    #[cfg(test)]
    test_lock_before_install: bool,
    #[cfg(test)]
    test_lock_before_snapshot: bool,
    store: Store,
    control: SessionControl,
    open: Option<OpenVault>,
    pending: Option<String>,
    warning: Option<String>,
    pub(crate) preview: Option<crate::import_session::StagedImport>,
}
#[derive(Clone, Copy)]
enum JobKind {
    Create,
    Unlock,
    Restore,
}
pub struct OpenJob {
    kind: JobKind,
    id: String,
    generation: u64,
    expected: Option<Fingerprint>,
    password: Zeroizing<String>,
    name: Option<String>,
    bytes: Option<Vec<u8>>,
}
pub struct OpenResult {
    kind: JobKind,
    id: String,
    generation: u64,
    expected: Option<Fingerprint>,
    data: VaultData,
    header: CryptoHeader,
    key: VaultKey,
    bytes: Vec<u8>,
}
impl OpenJob {
    pub fn run(self) -> Result<OpenResult> {
        let (data, header, key, bytes) = match self.kind {
            JobKind::Create => {
                let data = VaultData::new(self.name.unwrap_or_default());
                data.validate()?;
                let (header, key) = crypto::create_key(&self.password)?;
                let bytes = crypto::encrypt(&data, &header, &key)?;
                (data, header, key, bytes)
            }
            _ => {
                let bytes = self
                    .bytes
                    .ok_or_else(|| err("INVALID_VAULT", "没有选中的加密文件"))?;
                let (data, header, key) = crypto::decrypt(&bytes, &self.password)?;
                data.validate()?;
                (data, header, key, bytes)
            }
        };
        Ok(OpenResult {
            kind: self.kind,
            id: self.id,
            generation: self.generation,
            expected: self.expected,
            data,
            header,
            key,
            bytes,
        })
    }
}
pub struct RekeyJob {
    id: String,
    generation: u64,
    expected: Fingerprint,
    current: Vec<u8>,
    old_password: Zeroizing<String>,
    new_password: Zeroizing<String>,
}
pub struct RekeyResult {
    id: String,
    generation: u64,
    expected: Fingerprint,
    data: VaultData,
    header: CryptoHeader,
    key: VaultKey,
    live: Vec<u8>,
    recovery: Vec<u8>,
}
impl RekeyJob {
    pub fn run(self) -> Result<RekeyResult> {
        let (mut data, _, _) = crypto::decrypt(&self.current, &self.old_password)?;
        data.validate()?;
        let (header, key) = crypto::create_key(&self.new_password)?;
        let recovery = crypto::encrypt(&data, &header, &key)?;
        bump(&mut data)?;
        let live = crypto::encrypt(&data, &header, &key)?;
        Ok(RekeyResult {
            id: self.id,
            generation: self.generation,
            expected: self.expected,
            data,
            header,
            key,
            live,
            recovery,
        })
    }
}
fn bump(data: &mut VaultData) -> Result<()> {
    if data.revision >= MAX_SAFE_REVISION {
        Err(err("RESOURCE_LIMIT", "修订号达到安全整数上限"))
    } else {
        data.revision += 1;
        Ok(())
    }
}
impl VaultEngine {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        Ok(Self {
            store: Store::open(path)?,
            #[cfg(test)]
            test_lock_before_install: false,
            #[cfg(test)]
            test_lock_before_snapshot: false,
            control: SessionControl::default(),
            open: None,
            pending: None,
            warning: None,
            preview: None,
        })
    }
    pub fn control(&self) -> SessionControl {
        self.control.clone()
    }
    pub fn generation(&self) -> u64 {
        self.control.generation()
    }
    pub fn has_session(&self) -> bool {
        self.open.is_some()
    }
    pub fn take_warning(&mut self) -> Option<String> {
        self.warning.take()
    }
    pub fn enforce_idle(&mut self) -> bool {
        let expired = self.open.as_ref().is_some_and(|o| {
            o.generation != self.generation()
                || o.last_activity.elapsed()
                    >= Duration::from_secs(o.data.settings.auto_lock_minutes as u64 * 60)
        });
        if expired {
            self.lock();
        }
        expired
    }
    pub fn lock(&mut self) {
        self.control.request_lock();
        self.open = None;
        self.pending = None;
        self.preview = None;
    }
    pub fn initialize(&mut self) -> Result<Status> {
        self.lock();
        self.status()
    }
    pub fn status(&mut self) -> Result<Status> {
        self.enforce_idle();
        Ok(Status {
            exists: self
                .store
                .path()
                .try_exists()
                .map_err(|_| err("IO", "无法检查密码库文件状态"))?,
            unlocked: self.open.is_some(),
            vault_path: self.store.path().to_string_lossy().into_owned(),
        })
    }
    pub fn is_unlocked(&mut self) -> bool {
        self.enforce_idle();
        self.open.is_some()
    }
    fn unlocked(&mut self) -> Result<&OpenVault> {
        self.enforce_idle();
        self.open
            .as_ref()
            .ok_or_else(|| err("LOCKED", "密码库已锁定"))
    }
    pub fn ticket(&mut self) -> Result<Ticket> {
        let o = self.unlocked()?;
        Ok(Ticket {
            generation: o.generation,
            revision: o.data.revision,
        })
    }
    pub fn check_ticket(&mut self, t: Ticket) -> Result<()> {
        self.enforce_idle();
        let o = self.open.as_ref().ok_or_else(cancelled)?;
        if o.generation != t.generation {
            return Err(cancelled());
        }
        if o.data.revision != t.revision {
            return Err(err("CONFLICT", "密码库已改变，请刷新后重试"));
        }
        Ok(())
    }
    pub fn activity(&mut self) -> Result<()> {
        self.unlocked()?;
        if let Some(o) = self.open.as_mut() {
            o.last_activity = Instant::now();
        }
        Ok(())
    }
    pub fn snapshot(&mut self) -> Result<Snapshot> {
        Ok(Snapshot::from(&self.unlocked()?.data))
    }
    pub fn entry(&mut self, id: &str) -> Result<Entry> {
        self.unlocked()?
            .data
            .entries
            .iter()
            .find(|x| x.id == id)
            .cloned()
            .ok_or_else(|| err("NOT_FOUND", "条目不存在"))
    }
    pub fn settings(&mut self) -> Result<Settings> {
        Ok(self.unlocked()?.data.settings.clone())
    }
    fn begin(
        &mut self,
        kind: JobKind,
        password: String,
        name: Option<String>,
        bytes: Option<Vec<u8>>,
    ) -> Result<OpenJob> {
        self.enforce_idle();
        if self.pending.is_some() {
            return Err(err("BUSY", "已有加密操作正在进行"));
        }
        let live = self.store.load()?;
        let expected = live.as_ref().map(|x| persistence::fingerprint(x));
        if matches!(kind, JobKind::Create) && live.is_some() {
            return Err(err("CONFLICT", "已存在密码库，不能覆盖创建"));
        }
        let id = uuid::Uuid::new_v4().to_string();
        self.pending = Some(id.clone());
        Ok(OpenJob {
            kind,
            id,
            generation: self.generation(),
            expected,
            password: Zeroizing::new(password),
            name,
            bytes,
        })
    }
    pub fn prepare_create(&mut self, name: String, password: String) -> Result<OpenJob> {
        required(&name, 128)?;
        validate_password(&password)?;
        self.begin(JobKind::Create, password, Some(name.trim().into()), None)
    }
    pub fn prepare_unlock(&mut self, password: String) -> Result<OpenJob> {
        if self.is_unlocked() {
            return Err(err("CONFLICT", "密码库已经解锁"));
        }
        let bytes = self
            .store
            .load()?
            .ok_or_else(|| err("NOT_FOUND", "密码库尚未创建"))?;
        self.begin(JobKind::Unlock, password, None, Some(bytes))
    }
    pub fn prepare_restore(&mut self, bytes: Vec<u8>, password: String) -> Result<OpenJob> {
        self.begin(JobKind::Restore, password, None, Some(bytes))
    }
    pub fn cancel_pending(&mut self) {
        self.pending = None;
    }
    pub fn finish_open(&mut self, r: OpenResult) -> Result<Snapshot> {
        if self.pending.as_deref() != Some(&r.id) || self.generation() != r.generation {
            return Err(cancelled());
        }
        self.pending = None;
        let live = self.store.load()?;
        if live.as_ref().map(|x| persistence::fingerprint(x)) != r.expected {
            return Err(err("CONFLICT", "密码库文件已由其他进程改变"));
        }
        let mut data = r.data;
        let mut bytes = r.bytes;
        if matches!(r.kind, JobKind::Restore) {
            bump(&mut data)?;
            bytes = crypto::encrypt(&data, &r.header, &r.key)?;
        }
        let fp = if matches!(r.kind, JobKind::Unlock) {
            persistence::fingerprint(&bytes)
        } else {
            let outcome = match self.store.commit(&bytes, r.expected) {
                Ok(o) => o,
                Err(e) => {
                    if e.code == "PERSISTENCE_UNKNOWN" {
                        self.lock();
                        self.warning = Some(
                            "恢复或创建写入状态未知，请保留主库与恢复文件，勿盲目重复提交".into(),
                        );
                    }
                    return Err(e);
                }
            };
            if !outcome.durability_confirmed {
                self.lock();
                self.warning = Some("主库已发布，但磁盘耐久性未确认；请保留文件并重新核对".into());
                return Err(err("PERSISTENCE_UNCERTAIN", "主库可能已更新，请勿盲目重试"));
            }
            outcome.fingerprint
        };
        if self.generation() != r.generation {
            self.lock();
            return Err(if matches!(r.kind, JobKind::Unlock) {
                cancelled()
            } else {
                self.completed_after_publish()
            });
        }
        #[cfg(test)]
        if self.test_lock_before_install {
            self.control.request_lock();
        }
        let Some(generation) = self.control.advance_if_current(r.generation) else {
            self.lock();
            return Err(if matches!(r.kind, JobKind::Unlock) {
                cancelled()
            } else {
                self.completed_after_publish()
            });
        };
        self.preview = None;
        self.open = Some(OpenVault {
            data,
            header: r.header,
            key: r.key,
            fingerprint: fp,
            generation,
            last_activity: Instant::now(),
        });
        #[cfg(test)]
        if self.test_lock_before_snapshot {
            self.control.request_lock();
        }
        if matches!(r.kind, JobKind::Unlock) {
            self.snapshot().map_err(|_| cancelled())
        } else {
            self.snapshot().map_err(|_| self.completed_after_publish())
        }
    }
    fn completed_after_publish(&mut self) -> VaultError {
        self.lock();
        self.warning = Some("操作已写入，但会话随后改变；请重新解锁核对，勿盲目重复提交".into());
        completed()
    }
    fn modify(
        &mut self,
        revision: u64,
        f: impl FnOnce(&mut VaultData) -> Result<()>,
    ) -> Result<Snapshot> {
        let t = self.ticket()?;
        if t.revision != revision {
            return Err(err("CONFLICT", "修订号已过期，请刷新"));
        }
        let mut next = self.unlocked()?.data.clone();
        f(&mut next)?;
        bump(&mut next)?;
        next.validate()?;
        self.persist(next, t)
    }
    pub(crate) fn current_data(&mut self) -> Result<&VaultData> {
        Ok(&self.unlocked()?.data)
    }
    pub(crate) fn persist(&mut self, next: VaultData, t: Ticket) -> Result<Snapshot> {
        self.check_ticket(t)?;
        let o = self.unlocked()?;
        let bytes = crypto::encrypt(&next, &o.header, &o.key)?;
        let expected = o.fingerprint;
        self.check_ticket(t)?;
        let outcome = match self.store.commit(&bytes, Some(expected)) {
            Ok(x) => x,
            Err(e) => {
                if e.code == "PERSISTENCE_UNKNOWN" {
                    self.lock();
                    self.warning =
                        Some("磁盘写入结果未知，请保留主库与恢复文件并核对，勿自动重试".into());
                }
                return Err(e);
            }
        };
        if !outcome.durability_confirmed {
            self.lock();
            self.warning = Some("密码库已发布，但磁盘同步未确认；请保留文件并核对".into());
            return Err(err("PERSISTENCE_UNCERTAIN", "保存已发布但耐久性未确认"));
        }
        if self.generation() != t.generation {
            self.lock();
            return Err(self.completed_after_publish());
        }
        if let Some(o) = self.open.as_mut() {
            o.data = next;
            o.fingerprint = outcome.fingerprint;
            o.last_activity = Instant::now();
        }
        self.preview = None;
        #[cfg(test)]
        if self.test_lock_before_snapshot {
            self.control.request_lock();
        }
        self.snapshot().map_err(|_| self.completed_after_publish())
    }
    pub fn save_entry(&mut self, d: EntryDraft, revision: u64) -> Result<Snapshot> {
        let mut d = Zeroizing::new(d);
        self.modify(revision, move |data| {
            let stamp = now();
            let old = if d.id.is_empty() {
                None
            } else {
                Some(
                    data.entries
                        .iter()
                        .find(|e| e.id == d.id)
                        .cloned()
                        .ok_or_else(|| err("NOT_FOUND", "待编辑条目不存在"))?,
                )
            };
            let password_changed_at = old.as_ref().map_or(stamp, |e| {
                if e.password == d.password {
                    e.password_changed_at
                } else {
                    stamp
                }
            });
            let e = Entry {
                id: old
                    .as_ref()
                    .map_or_else(|| uuid::Uuid::new_v4().to_string(), |e| e.id.clone()),
                title: d.title.trim().into(),
                username: std::mem::take(&mut d.username),
                password: std::mem::take(&mut d.password),
                url: d.url.trim().into(),
                notes: std::mem::take(&mut d.notes),
                group_id: d.group_id.take(),
                favorite: d.favorite,
                expires_at: d.expires_at,
                created_at: old.as_ref().map_or(stamp, |e| e.created_at),
                updated_at: stamp,
                password_changed_at,
            };
            validate_entry(&e)?;
            if let Some(i) = data.entries.iter().position(|x| x.id == e.id) {
                data.entries[i] = e
            } else {
                if data.entries.len() >= MAX_ENTRIES {
                    return Err(err("RESOURCE_LIMIT", "条目数量达到上限"));
                }
                data.entries.push(e)
            }
            Ok(())
        })
    }
    pub fn delete_entry(&mut self, id: String, revision: u64) -> Result<Snapshot> {
        self.modify(revision, move |d| {
            let i = d
                .entries
                .iter()
                .position(|e| e.id == id)
                .ok_or_else(|| err("NOT_FOUND", "条目不存在"))?;
            d.entries.remove(i);
            Ok(())
        })
    }
    pub fn delete_entries(&mut self, ids: Vec<String>, revision: u64) -> Result<Snapshot> {
        let wanted: std::collections::HashSet<_> = ids.iter().cloned().collect();
        if ids.is_empty() || ids.len() > MAX_ENTRIES || wanted.len() != ids.len() {
            return Err(err("VALIDATION", "请选择有效且不重复的条目"));
        }
        self.modify(revision, move |data| {
            if data
                .entries
                .iter()
                .filter(|e| wanted.contains(&e.id))
                .count()
                != wanted.len()
            {
                return Err(err("NOT_FOUND", "部分条目已不存在，请重新选择"));
            }
            data.entries.retain(|e| !wanted.contains(&e.id));
            Ok(())
        })
    }
    pub fn export_collection(&mut self, target: &Path, password: &str) -> Result<BackupReceipt> {
        let t = self.ticket()?;
        let expected = self.unlocked()?.fingerprint;
        let bytes = crate::import::quietkey::encode(&self.unlocked()?.data, password)?;
        self.check_ticket(t)?;
        self.store.export_encrypted(&bytes, target, expected)?;
        if self.generation() != t.generation {
            self.lock();
            return Err(completed());
        }
        Ok(BackupReceipt {
            path: target.to_string_lossy().into_owned(),
            created_at: now(),
        })
    }
    pub fn save_group(&mut self, g: Group, revision: u64) -> Result<Snapshot> {
        self.modify(revision, move |d| {
            required(&g.name, 512)?;
            let name = g.name.trim().to_owned();
            if d.groups
                .iter()
                .any(|x| x.id != g.id && x.name.to_lowercase() == name.to_lowercase())
            {
                return Err(err("VALIDATION", "分组名称已存在"));
            }
            if g.id.is_empty() {
                if d.groups.len() >= MAX_GROUPS {
                    return Err(err("RESOURCE_LIMIT", "分组数量达到上限"));
                }
                d.groups.push(Group {
                    id: uuid::Uuid::new_v4().to_string(),
                    name,
                });
            } else {
                let target = d
                    .groups
                    .iter_mut()
                    .find(|x| x.id == g.id)
                    .ok_or_else(|| err("NOT_FOUND", "分组不存在"))?;
                target.name = name;
            }
            Ok(())
        })
    }
    pub fn delete_group(&mut self, id: String, revision: u64) -> Result<Snapshot> {
        self.modify(revision, move |d| {
            let i = d
                .groups
                .iter()
                .position(|x| x.id == id)
                .ok_or_else(|| err("NOT_FOUND", "分组不存在"))?;
            d.groups.remove(i);
            for e in &mut d.entries {
                if e.group_id.as_deref() == Some(&id) {
                    e.group_id = None;
                    e.updated_at = now();
                }
            }
            Ok(())
        })
    }
    pub fn update_settings(&mut self, settings: Settings, revision: u64) -> Result<Snapshot> {
        settings.validate()?;
        self.modify(revision, move |d| {
            d.settings = settings;
            Ok(())
        })
    }
    pub fn generate(&mut self, options: &password::GeneratorOptions) -> Result<Zeroizing<String>> {
        self.unlocked()?;
        password::generate(options)
    }
    pub fn security(&mut self) -> Result<SecurityReport> {
        let d = &self.unlocked()?.data;
        let stamp = now();
        let mut counts = std::collections::HashMap::new();
        for e in &d.entries {
            *counts.entry(e.password.as_str()).or_insert(0usize) += 1;
        }
        Ok(SecurityReport {
            weak: d
                .entries
                .iter()
                .filter(|e| password::assess_strength(&e.password).score < 3)
                .map(|e| e.id.clone())
                .collect(),
            reused: d
                .entries
                .iter()
                .filter(|e| counts.get(e.password.as_str()).copied().unwrap_or(0) > 1)
                .map(|e| e.id.clone())
                .collect(),
            expired: d
                .entries
                .iter()
                .filter(|e| e.expires_at.is_some_and(|x| x <= stamp))
                .map(|e| e.id.clone())
                .collect(),
            old: d
                .entries
                .iter()
                .filter(|e| stamp.saturating_sub(e.password_changed_at) > 180 * 24 * 60 * 60 * 1000)
                .map(|e| e.id.clone())
                .collect(),
        })
    }
    pub fn backup(&mut self, target: &Path) -> Result<BackupReceipt> {
        let t = self.ticket()?;
        let expected = self.unlocked()?.fingerprint;
        let bytes = self
            .store
            .load()?
            .ok_or_else(|| err("CONFLICT", "主库文件缺失"))?;
        if persistence::fingerprint(&bytes) != expected {
            return Err(err("CONFLICT", "主库已被外部修改"));
        }
        self.check_ticket(t)?;
        self.store.backup(&bytes, target)?;
        if self.generation() != t.generation {
            self.lock();
            return Err(completed());
        }
        Ok(BackupReceipt {
            path: target.to_string_lossy().into_owned(),
            created_at: now(),
        })
    }
    pub fn prepare_rekey(
        &mut self,
        current_password: String,
        new_password: String,
    ) -> Result<RekeyJob> {
        validate_password(&new_password)?;
        let t = self.ticket()?;
        if self.pending.is_some() {
            return Err(err("BUSY", "已有加密操作正在进行"));
        }
        let expected = self.unlocked()?.fingerprint;
        let current = self
            .store
            .load()?
            .ok_or_else(|| err("CONFLICT", "主库文件缺失"))?;
        if persistence::fingerprint(&current) != expected {
            return Err(err("CONFLICT", "主库已被外部修改"));
        }
        let id = uuid::Uuid::new_v4().to_string();
        self.pending = Some(id.clone());
        Ok(RekeyJob {
            id,
            generation: t.generation,
            expected,
            current,
            old_password: Zeroizing::new(current_password),
            new_password: Zeroizing::new(new_password),
        })
    }
    pub fn finish_rekey(&mut self, r: RekeyResult) -> Result<ChangePasswordReceipt> {
        if self.pending.as_deref() != Some(&r.id) || self.generation() != r.generation {
            return Err(cancelled());
        }
        self.pending = None;
        let outcome = match self.store.commit_rekeyed(&r.live, &r.recovery, r.expected) {
            Ok(o) => o,
            Err(e) => {
                if e.code == "PERSISTENCE_UNKNOWN" {
                    self.lock();
                    self.warning =
                        Some("改密写入状态未知，请保留所有密文并分别核对新旧密码".into());
                }
                return Err(e);
            }
        };
        let eligible = self.generation() == r.generation && outcome.durability_confirmed;
        #[cfg(test)]
        if self.test_lock_before_install {
            self.control.request_lock();
        }
        let new_generation = eligible
            .then(|| self.control.advance_if_current(r.generation))
            .flatten();
        let mut locked = new_generation.is_none();
        if let Some(generation) = new_generation {
            self.open = Some(OpenVault {
                data: r.data,
                header: r.header,
                key: r.key,
                fingerprint: outcome.fingerprint,
                generation,
                last_activity: Instant::now(),
            });
            self.preview = None;
            self.enforce_idle();
            locked = self.open.is_none();
        } else {
            self.lock();
        }
        let warning = if !outcome.durability_confirmed {
            Some(
                "主库已改用新密码，但磁盘耐久性未确认；恢复副本可能仍需旧密码，请保留文件核对"
                    .into(),
            )
        } else if !outcome.recovery_updated {
            Some("主库已改用新密码，但恢复副本尚未更新，可能仍需旧密码；外部备份也不变".into())
        } else {
            None
        };
        Ok(ChangePasswordReceipt {
            changed: true,
            durability_confirmed: outcome.durability_confirmed,
            recovery_rekeyed: outcome.recovery_updated,
            session_locked: locked,
            warning,
        })
    }
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
