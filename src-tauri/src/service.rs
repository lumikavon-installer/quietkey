//! Shared authoritative command route for real Tauri IPC and test-only stdio.
//! No file path supplied by the renderer is accepted.
use crate::clipboard::{ClipboardBackend, OwnedClipboard};
use quietkey_core::{
    engine::{EntryDraft, OpenJob, SessionControl, Ticket, VaultEngine},
    error::{Result, VaultError},
    import::{self, CsvMapping, ImportFormat},
    import_session::DuplicatePolicy,
    model::{Group, Settings},
    password::GeneratorOptions,
    persistence,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::{Duration, SystemTime},
};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};
#[path = "quick_access.rs"]
mod quick_access;
fn error(code: &str, msg: &str) -> VaultError {
    VaultError::new(code, msg)
}
fn mutex<T>(m: &Mutex<T>) -> Result<std::sync::MutexGuard<'_, T>> {
    m.lock()
        .map_err(|_| error("INTERNAL", "内部状态不可用，请退出后重新打开"))
}
fn parse<T: DeserializeOwned>(v: Value) -> Result<T> {
    serde_json::from_value(v).map_err(|_| error("VALIDATION", "请求字段不符合接口约束"))
}
fn value<T: Serialize>(v: T) -> Result<Value> {
    serde_json::to_value(v).map_err(|_| error("INTERNAL", "无法生成操作回执"))
}
pub trait DialogBackend: Send + Sync {
    fn import(&self, format: ImportFormat) -> Result<Option<PathBuf>>;
    fn restore(&self) -> Result<Option<PathBuf>>;
    fn backup(&self) -> Result<Option<PathBuf>>;
    fn export(&self) -> Result<Option<PathBuf>> {
        self.backup()
    }
    fn open_url(&self, _url: &str) -> Result<()> {
        Err(error("UNAVAILABLE", "无法打开系统浏览器"))
    }
}
pub type EventSink = Arc<dyn Fn(&str, Value) + Send + Sync>;
#[derive(Clone)]
struct Selection {
    id: String,
    path: PathBuf,
    generation: u64,
    format: Option<ImportFormat>,
    preview_token: Option<String>,
}
#[derive(Default)]
struct Selections {
    import: Option<Selection>,
    restore: Option<Selection>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SelectedFile {
    selection_id: String,
    name: String,
}
pub struct AppService {
    directory: PathBuf,
    gesture_blocked: AtomicBool,
    pin_blocked: AtomicBool,
    #[cfg(test)]
    test_lock_after_validation: AtomicBool,
    #[cfg(test)]
    test_lock_after_restore_read: AtomicBool,
    #[cfg(test)]
    test_replace_restore_before_finish: AtomicBool,
    engine: Mutex<VaultEngine>,
    control: SessionControl,
    clipboard: Mutex<OwnedClipboard<Box<dyn ClipboardBackend>>>,
    dialogs: Arc<dyn DialogBackend>,
    events: EventSink,
    selections: Mutex<Selections>,
    busy: AtomicBool,
    dialog_busy: AtomicBool,
    last_tick: Mutex<SystemTime>,
    quick: Mutex<quick_access::QuickAccess>,
}
struct BusyGuard<'a>(&'a AtomicBool);
impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}
impl AppService {
    pub fn new(
        directory: impl AsRef<Path>,
        clipboard: Box<dyn ClipboardBackend>,
        dialogs: Arc<dyn DialogBackend>,
        events: EventSink,
    ) -> Result<Self> {
        let engine = VaultEngine::open(directory.as_ref())?;
        let control = engine.control();
        Ok(Self {
            directory: directory.as_ref().to_path_buf(),
            gesture_blocked: AtomicBool::new(false),
            pin_blocked: AtomicBool::new(false),
            engine: Mutex::new(engine),
            #[cfg(test)]
            test_lock_after_validation: AtomicBool::new(false),
            #[cfg(test)]
            test_lock_after_restore_read: AtomicBool::new(false),
            #[cfg(test)]
            test_replace_restore_before_finish: AtomicBool::new(false),
            control,
            clipboard: Mutex::new(OwnedClipboard::new(clipboard)),
            dialogs,
            events,
            selections: Mutex::default(),
            busy: AtomicBool::new(false),
            dialog_busy: AtomicBool::new(false),
            last_tick: Mutex::new(SystemTime::now()),
            quick: Mutex::default(),
        })
    }
    fn emit(&self, name: &str, payload: Value) {
        (self.events)(name, payload)
    }
    fn busy(&self) -> Result<BusyGuard<'_>> {
        self.busy
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .map_err(|_| error("BUSY", "已有密码或导入操作正在进行"))?;
        Ok(BusyGuard(&self.busy))
    }
    fn dialog(&self) -> Result<BusyGuard<'_>> {
        self.dialog_busy
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .map_err(|_| error("BUSY", "已有文件对话框正在打开"))?;
        Ok(BusyGuard(&self.dialog_busy))
    }
    pub fn dialog_active(&self) -> bool {
        self.dialog_busy.load(Ordering::SeqCst)
    }
    fn cleanup(&self) {
        self.quick_revoke();
        if let Ok(mut selections) = self.selections.lock() {
            *selections = Selections::default();
        }
        if let Ok(mut clip) = self.clipboard.lock() {
            if clip.clear_owned().is_err() {
                self.emit(
                    "clipboard-warning",
                    json!("无法清除仍归本应用拥有的剪贴板内容；请手动检查。系统历史副本无法撤回。"),
                );
            }
        }
    }
    pub fn lock(&self, reason: &str) {
        self.control.request_lock();
        if let Ok(mut engine) = self.engine.lock() {
            engine.lock();
        }
        self.cleanup();
        self.emit("vault-locked", json!({"reason":reason}));
    }
    fn with_engine<T>(&self, f: impl FnOnce(&mut VaultEngine) -> Result<T>) -> Result<T> {
        let (result, locked, warning) = {
            let mut e = mutex(&self.engine)?;
            let before = e.has_session();
            let r = f(&mut e);
            e.enforce_idle();
            let locked = before && !e.has_session();
            (r, locked, e.take_warning())
        };
        if locked {
            self.cleanup();
            self.emit("vault-locked", json!({"reason":"session"}));
        }
        if let Some(w) = warning {
            self.emit("vault-warning", json!(w));
        }
        result
    }
    fn sensitive<T>(
        &self,
        writes: bool,
        f: impl FnOnce(&mut VaultEngine) -> Result<T>,
    ) -> Result<T> {
        let (out, generation) = self.with_engine(|e| {
            let out = f(e)?;
            Ok((out, e.generation()))
        })?;
        let valid = self.with_engine(|e| {
            let valid = e.is_unlocked() && e.generation() == generation;
            #[cfg(test)]
            if self
                .test_lock_after_validation
                .swap(false, Ordering::SeqCst)
            {
                self.control.request_lock();
            }
            Ok(valid)
        })?;
        if !valid || self.control.generation() != generation {
            if writes {
                self.emit(
                    "vault-warning",
                    json!("操作已经提交，但会话随后改变；请重新解锁核对，勿盲目重试"),
                );
            }
            return Err(if writes {
                error(
                    "COMPLETED_SESSION_CHANGED",
                    "操作已经提交，但会话随后改变；请重新解锁核对，勿盲目重试",
                )
            } else {
                error("CANCELLED", "操作已被锁定或较新的会话取消")
            });
        }
        Ok(out)
    }
    fn ticket(&self) -> Result<Ticket> {
        self.with_engine(|e| e.ticket())
    }
    fn check(&self, t: Ticket) -> Result<()> {
        self.with_engine(|e| e.check_ticket(t))
    }
    fn failed_job(&self, generation: u64) {
        let _ = self.with_engine(|e| {
            if e.generation() == generation {
                e.cancel_pending();
            }
            Ok(())
        });
    }
    pub fn tick(&self) {
        let now = SystemTime::now();
        let gap = if let Ok(mut last) = self.last_tick.lock() {
            let gap = now
                .duration_since(*last)
                .map_or(true, |d| d > Duration::from_secs(10));
            *last = now;
            gap
        } else {
            true
        };
        if gap {
            self.lock("clock-or-suspend");
        }
        let _ = self.with_engine(|e| {
            e.enforce_idle();
            Ok(())
        });
        self.quick_expire();
        if let Ok(mut clip) = self.clipboard.lock() {
            if clip.tick().is_err() {
                self.emit(
                    "clipboard-warning",
                    json!("剪贴板清除失败，将进行有界重试；请手动检查系统剪贴板。"),
                );
            }
        }
    }
    pub fn blur(&self) {
        if self.dialog_active() {
            return;
        }
        let should = self
            .with_engine(|e| Ok(e.is_unlocked() && e.settings()?.lock_on_blur))
            .unwrap_or(false);
        if should {
            self.lock("blur");
        }
    }
    pub fn dispatch(&self, command: &str, request: Value) -> Result<Value> {
        let output = self.dispatch_inner(command, request)?;
        if matches!(
            command,
            "save_entry"
                | "delete_entry"
                | "delete_entries"
                | "save_group"
                | "delete_group"
                | "update_settings"
                | "commit_import"
                | "restore_vault"
                | "change_master_password"
                | "set_gesture"
                | "remove_gesture"
                | "set_pin"
                | "remove_pin"
                | "set_unlock_method"
        ) {
            self.quick_revoke();
        }
        Ok(output)
    }
    fn dispatch_inner(&self, command: &str, request: Value) -> Result<Value> {
        match command {
            "quick_status" => self.quick_status(),
            "quick_authenticate" => self.quick_authenticate(request),
            "quick_search" => self.quick_search(request),
            "quick_entry_notes" => self.quick_entry_notes(request),
            "quick_copy" => self.quick_copy(request),
            "quick_open_url" => self.quick_open_url(request),
            "quick_activity" => self.quick_activity(),
            "gesture_status" => {
                let configured = crate::gesture::enabled(&self.directory);
                let pin_configured = crate::pin::enabled(&self.directory);
                let method = self.unlock_method();
                Ok(
                    json!({"configured":configured,"method":method,"enabled":method == "gesture" && !self.gesture_blocked.load(Ordering::SeqCst) && !self.directory.join("gesture.blocked").exists(),"pinConfigured":pin_configured,"pinEnabled":method == "pin" && !self.pin_blocked.load(Ordering::SeqCst) && !self.directory.join("pin.blocked").exists()}),
                )
            }
            "verify_master_password" => {
                let r: Password = parse(request)?;
                if r.master_password.len() > 4096 {
                    return Err(error("VALIDATION", "主密码输入过长"));
                }
                let _busy = self.busy()?;
                let t = self.ticket()?;
                let bytes = persistence::read_encrypted_file(&self.directory.join("vault.qkv"))?;
                let _verified = quietkey_core::crypto::decrypt(&bytes, &r.master_password)?;
                self.check(t)?;
                Ok(Value::Null)
            }
            "set_unlock_method" => {
                let r: UnlockMethod = parse(request)?;
                let _busy = self.busy()?;
                let t = self.ticket()?;
                if !["password", "gesture", "pin"].contains(&r.method.as_str())
                    || (r.method == "gesture" && !crate::gesture::enabled(&self.directory))
                    || (r.method == "pin" && !crate::pin::enabled(&self.directory))
                {
                    return Err(error(
                        "VALIDATION",
                        "请先设置对应解锁凭据 / Configure the unlock credential first",
                    ));
                }
                self.check(t)?;
                crate::preferences::write_atomic(
                    &self.directory,
                    "unlock-method",
                    r.method.as_bytes(),
                )?;
                Ok(Value::Null)
            }
            "set_gesture" => {
                let r: Gesture = parse(request)?;
                let _busy = self.busy()?;
                let t = self.ticket()?;
                crate::gesture::enroll(&self.directory, &r.master_password, &r.pattern)?;
                crate::preferences::write_atomic(&self.directory, "unlock-method", b"gesture")?;
                if let Err(error) = self.check(t) {
                    let _ = crate::gesture::remove(&self.directory);
                    return Err(error);
                }
                let _ = std::fs::remove_file(self.directory.join("gesture.blocked"));
                self.gesture_blocked.store(false, Ordering::SeqCst);
                Ok(Value::Null)
            }
            "remove_gesture" => {
                let _busy = self.busy()?;
                self.ticket()?;
                crate::gesture::remove(&self.directory)?;
                Ok(Value::Null)
            }
            "set_pin" => {
                let r: SetPin = parse(request)?;
                if r.master_password.len() > 4096 {
                    return Err(error("VALIDATION", "主密码输入过长"));
                }
                let _busy = self.busy()?;
                let t = self.ticket()?;
                crate::pin::enroll(&self.directory, &r.master_password, &r.pin)?;
                crate::preferences::write_atomic(&self.directory, "unlock-method", b"pin")?;
                if let Err(error) = self.check(t) {
                    let _ = crate::pin::remove(&self.directory);
                    return Err(error);
                }
                self.pin_blocked.store(false, Ordering::SeqCst);
                let _ = std::fs::remove_file(self.directory.join("pin.blocked"));
                Ok(Value::Null)
            }
            "remove_pin" => {
                let _busy = self.busy()?;
                self.ticket()?;
                crate::pin::remove(&self.directory)?;
                Ok(Value::Null)
            }
            "unlock_pin" => {
                let r: Pin = parse(request)?;
                let _busy = self.busy()?;
                let generation = self.control.generation();
                self.begin_pin_attempt()?;
                let credential = crate::pin::credential(&self.directory, &r.pin)?;
                if self.control.generation() != generation {
                    return Err(error(
                        "CANCELLED",
                        "会话已改变，请使用主密码 / Session changed; use master password",
                    ));
                }
                self.unlock_master(&credential, generation)
            }
            "unlock_gesture" => {
                let r: Pattern = parse(request)?;
                let _busy = self.busy()?;
                if self.unlock_method() != "gesture" {
                    return Err(error("GESTURE_AUTH", "请使用主密码 / Use master password"));
                }
                let generation = self.control.generation();
                if self.directory.join("gesture.blocked").exists()
                    || self.gesture_blocked.swap(true, Ordering::SeqCst)
                {
                    return Err(error("GESTURE_AUTH", "请使用主密码 / Use master password"));
                }
                crate::preferences::write_atomic(
                    &self.directory,
                    "gesture.blocked",
                    b"Use master password",
                )?;
                let credential = crate::gesture::credential(&self.directory, &r.pattern)?;
                if self.control.generation() != generation {
                    return Err(error(
                        "CANCELLED",
                        "会话已改变，请使用主密码 / Session changed; use master password",
                    ));
                }
                self.unlock_master(&credential, generation)
            }
            "initialize_session" => {
                self.lock("initialize");
                self.with_engine(|e| e.status()).and_then(value)
            }
            "get_status" => self.with_engine(|e| e.status()).and_then(value),
            "lock_vault" => {
                self.lock("manual");
                Ok(Value::Null)
            }
            "record_activity" => self.with_engine(|e| e.activity()).map(|_| Value::Null),
            "get_snapshot" => self.sensitive(false, |e| e.snapshot()).and_then(value),
            "get_entry" => {
                let r: Id = parse(request)?;
                self.sensitive(false, |e| e.entry(&r.id)).and_then(value)
            }
            "create_vault" => {
                let r: Create = parse(request)?;
                let _busy = self.busy()?;
                let generation = self.control.generation();
                let job = self.prepare_open(generation, |e| {
                    e.prepare_create(r.name.clone(), r.master_password.to_string())
                })?;
                match job.run() {
                    Ok(done) => self
                        .sensitive(true, |e| e.finish_open(done))
                        .and_then(value),
                    Err(e) => {
                        self.failed_job(generation);
                        Err(e)
                    }
                }
            }
            "unlock_vault" => {
                let r: Password = parse(request)?;
                if r.master_password.len() > 4096 {
                    return Err(error("VALIDATION", "主密码输入过长"));
                }
                let _busy = self.busy()?;
                self.unlock_master(&r.master_password, self.control.generation())
            }
            "save_entry" => {
                let r: SaveEntry = parse(request)?;
                self.sensitive(true, |e| e.save_entry(r.entry, r.revision))
                    .and_then(value)
            }
            "delete_entry" => {
                let r: Delete = parse(request)?;
                self.sensitive(true, |e| e.delete_entry(r.id, r.revision))
                    .and_then(value)
            }
            "delete_entries" => {
                let r: DeleteMany = parse(request)?;
                self.sensitive(true, |e| e.delete_entries(r.ids, r.revision))
                    .and_then(value)
            }
            "open_entry_url" => {
                let r: Id = parse(request)?;
                let t = self.ticket()?;
                let entry = self.sensitive(false, |e| e.entry(&r.id))?;
                let url = url::Url::parse(&entry.url).map_err(|_| {
                    error("VALIDATION", "网址无效，请填写完整的 http 或 https 网址")
                })?;
                if !["http", "https"].contains(&url.scheme())
                    || url.host_str().is_none()
                    || !url.username().is_empty()
                    || url.password().is_some()
                {
                    return Err(error(
                        "VALIDATION",
                        "只支持不含登录凭据的 http 或 https 网址",
                    ));
                }
                self.check(t)?;
                self.dialogs.open_url(url.as_str())?;
                Ok(Value::Null)
            }
            "export_collection" => {
                let r: Password = parse(request)?;
                if r.master_password.chars().count() < 12 || r.master_password.len() > 4096 {
                    return Err(error(
                        "VALIDATION",
                        "导出密码至少 12 个字符，且不超过 4096 字节",
                    ));
                }
                let t = self.ticket()?;
                let _busy = self.busy()?;
                let _dialog = self.dialog()?;
                let target = self.dialogs.export()?;
                self.check(t)?;
                match target {
                    Some(path) => self
                        .sensitive(true, |e| e.export_collection(&path, &r.master_password))
                        .and_then(value),
                    None => Ok(Value::Null),
                }
            }
            "save_group" => {
                let r: SaveGroup = parse(request)?;
                self.sensitive(true, |e| e.save_group(r.group, r.revision))
                    .and_then(value)
            }
            "delete_group" => {
                let r: Delete = parse(request)?;
                self.sensitive(true, |e| e.delete_group(r.id, r.revision))
                    .and_then(value)
            }
            "update_settings" => {
                let r: SaveSettings = parse(request)?;
                self.sensitive(true, |e| e.update_settings(r.settings, r.revision))
                    .and_then(value)
            }
            "generate_password" => {
                let r: GeneratorOptions = parse(request)?;
                let secret = self.sensitive(false, |e| e.generate(&r))?;
                value(secret.as_str())
            }
            "security_report" => self.sensitive(false, |e| e.security()).and_then(value),
            "copy_secret" => {
                let r: CopyField = parse(request)?;
                let t = self.ticket()?;
                let (entry, ttl) = self.sensitive(false, |e| {
                    Ok((e.entry(&r.entry_id)?, e.settings()?.clipboard_seconds))
                })?;
                let content = match r.field.as_str() {
                    "username" => &entry.username,
                    "password" => &entry.password,
                    "url" => &entry.url,
                    _ => return Err(error("VALIDATION", "不支持复制此字段")),
                };
                self.copy(
                    Zeroizing::new(content.clone()),
                    if r.field == "password" { 30 } else { ttl },
                    t,
                )?;
                Ok(Value::Null)
            }
            "copy_generated" => {
                let r: Generated = parse(request)?;
                let t = self.ticket()?;
                let ttl = 30;
                self.copy(Zeroizing::new(r.password.to_string()), ttl, t)?;
                Ok(Value::Null)
            }
            "choose_import_file" => {
                let r: ChooseImport = parse(request)?;
                let t = self.ticket()?;
                let _dialog = self.dialog()?;
                let selected = self.dialogs.import(r.format)?;
                self.check(t)?;
                if let Some(path) = selected {
                    let s = Selection {
                        id: uuid::Uuid::new_v4().to_string(),
                        path,
                        generation: t.generation,
                        format: Some(r.format),
                        preview_token: None,
                    };
                    let output = selected_file(&s);
                    mutex(&self.selections)?.import = Some(s);
                    value(output)
                } else {
                    Ok(Value::Null)
                }
            }
            "preview_import" => {
                let r: Preview = parse(request)?;
                let t = self.ticket()?;
                let _busy = self.busy()?;
                let selected = mutex(&self.selections)?
                    .import
                    .clone()
                    .ok_or_else(|| error("CANCELLED", "未选择导入文件或选择已失效"))?;
                if selected.id != r.selection_id
                    || selected.generation != t.generation
                    || selected.format != Some(r.format)
                {
                    return Err(error("CANCELLED", "导入文件选择已失效"));
                }
                let bytes = Zeroizing::new(persistence::read_encrypted_file(&selected.path)?);
                let parsed = import::parse_import(
                    &bytes,
                    r.format,
                    r.source_password.as_deref(),
                    r.mapping.as_ref(),
                )
                .map_err(|e| error(e.code(), &e.to_string()))?;
                self.check(t)?;
                let preview = self.sensitive(false, |e| e.stage_import(parsed, t))?;
                if let Some(current) = mutex(&self.selections)?.import.as_mut() {
                    if current.id == selected.id {
                        current.preview_token = Some(preview.token.clone());
                    }
                }
                value(preview)
            }
            "commit_import" => {
                let r: Commit = parse(request)?;
                let out =
                    self.sensitive(true, |e| e.commit_import(&r.token, r.policy, r.revision))?;
                self.clear_import_selection(&r.token)?;
                value(out)
            }
            "cancel_import" => {
                let r: Cancel = parse(request)?;
                self.with_engine(|e| e.cancel_import(r.token.as_deref()))?;
                if let Some(token) = r.token.as_deref() {
                    self.clear_import_selection(token)?;
                }
                Ok(Value::Null)
            }
            "backup_vault" => {
                let t = self.ticket()?;
                let _dialog = self.dialog()?;
                let target = self.dialogs.backup()?;
                self.check(t)?;
                match target {
                    None => Ok(Value::Null),
                    Some(path) => match self.sensitive(true, |e| e.backup(&path)) {
                        Ok(out) => value(out),
                        Err(e) => {
                            if e.code == "BACKUP_UNCERTAIN" {
                                self.emit("vault-warning",json!("备份目标可能已生成，但耐久性未确认；请保留并核对，主库未因此改写。"));
                            }
                            Err(e)
                        }
                    },
                }
            }
            "choose_restore_file" => {
                let generation = self.control.generation();
                let _dialog = self.dialog()?;
                let selected = self.dialogs.restore()?;
                if self.control.generation() != generation {
                    return Err(error("CANCELLED", "恢复文件选择已被会话变化取消"));
                }
                if let Some(path) = selected {
                    let s = Selection {
                        id: uuid::Uuid::new_v4().to_string(),
                        path,
                        generation,
                        format: None,
                        preview_token: None,
                    };
                    let out = selected_file(&s);
                    self.with_engine(|e| {
                        if e.generation() != generation {
                            return Err(error("CANCELLED", "恢复文件选择已被会话变化取消"));
                        }
                        mutex(&self.selections)?.restore = Some(s);
                        value(out)
                    })
                } else {
                    Ok(Value::Null)
                }
            }
            "restore_vault" => {
                let r: Restore = parse(request)?;
                if r.master_password.len() > 4096 {
                    return Err(error("VALIDATION", "主密码输入过长"));
                }
                let _busy = self.busy()?;
                let generation = self.control.generation();
                let selected = mutex(&self.selections)?
                    .restore
                    .clone()
                    .ok_or_else(|| error("CANCELLED", "恢复文件选择已失效"))?;
                if selected.id != r.selection_id || selected.generation != generation {
                    return Err(error("CANCELLED", "恢复文件选择已失效"));
                }
                let bytes = persistence::read_encrypted_file(&selected.path)?;
                #[cfg(test)]
                if self
                    .test_lock_after_restore_read
                    .swap(false, Ordering::SeqCst)
                {
                    self.lock("test-read-boundary");
                }
                let job = self.prepare_open(generation, |e| {
                    self.check_restore_selection(&selected)?;
                    e.prepare_restore(bytes, r.master_password.to_string())
                })?;
                match job.run() {
                    Ok(done) => {
                        #[cfg(test)]
                        if self
                            .test_replace_restore_before_finish
                            .swap(false, Ordering::SeqCst)
                        {
                            if let Some(current) = mutex(&self.selections)?.restore.as_mut() {
                                current.id = uuid::Uuid::new_v4().to_string();
                            }
                        }
                        crate::gesture::remove(&self.directory)?;
                        crate::pin::remove(&self.directory)?;
                        let out = self.sensitive(true, |e| {
                            if let Err(error) = self.check_restore_selection(&selected) {
                                e.cancel_pending();
                                return Err(error);
                            }
                            e.finish_open(done)
                        })?;
                        self.prune_stale_selections()?;
                        value(out)
                    }
                    Err(e) => {
                        self.failed_job(generation);
                        Err(e)
                    }
                }
            }
            "change_master_password" => {
                let r: Rekey = parse(request)?;
                if r.current_password.len() > 4096 {
                    return Err(error("VALIDATION", "主密码输入过长"));
                }
                let _busy = self.busy()?;
                let generation = self.control.generation();
                let job = self.with_engine(|e| {
                    e.prepare_rekey(r.current_password.to_string(), r.new_password.to_string())
                })?;
                match job.run() {
                    Ok(done) => {
                        crate::gesture::remove(&self.directory)?;
                        crate::pin::remove(&self.directory)?;
                        let mut receipt = self.with_engine(|e| e.finish_rekey(done))?;
                        receipt.session_locked |= self.with_engine(|e| Ok(!e.is_unlocked()))?;
                        self.prune_stale_selections()?;
                        let receipt = value(receipt)?;
                        self.emit("master-password-changed", receipt.clone());
                        Ok(receipt)
                    }
                    Err(e) => {
                        self.failed_job(generation);
                        Err(e)
                    }
                }
            }
            _ => Err(error("UNKNOWN_COMMAND", "不支持此请求")),
        }
    }
    fn unlock_master(&self, master: &str, generation: u64) -> Result<Value> {
        let job = self.prepare_open(generation, |e| e.prepare_unlock(master.to_owned()))?;
        match job.run() {
            Ok(done) => {
                let snapshot = self
                    .sensitive(false, |e| e.finish_open(done))
                    .and_then(value)?;
                self.gesture_blocked.store(false, Ordering::SeqCst);
                let _ = std::fs::remove_file(self.directory.join("gesture.blocked"));
                self.pin_blocked.store(false, Ordering::SeqCst);
                let _ = std::fs::remove_file(self.directory.join("pin.blocked"));
                Ok(snapshot)
            }
            Err(e) => {
                self.failed_job(generation);
                Err(e)
            }
        }
    }
    fn unlock_method(&self) -> &'static str {
        match std::fs::read(self.directory.join("unlock-method"))
            .ok()
            .as_deref()
        {
            Some(b"pin") if crate::pin::enabled(&self.directory) => "pin",
            Some(b"password") | Some(b"pin") => "password",
            _ if crate::gesture::enabled(&self.directory) => "gesture",
            _ => "password",
        }
    }
    fn begin_pin_attempt(&self) -> Result<()> {
        if self.unlock_method() != "pin"
            || self.directory.join("pin.blocked").exists()
            || self.pin_blocked.swap(true, Ordering::SeqCst)
        {
            return Err(crate::pin::failure());
        }
        crate::preferences::write_atomic(&self.directory, "pin.blocked", b"Use master password")
    }
    fn prune_stale_selections(&self) -> Result<()> {
        let mut selected = mutex(&self.selections)?;
        let generation = self.control.generation();
        if selected
            .import
            .as_ref()
            .is_some_and(|s| s.generation != generation)
        {
            selected.import = None;
        }
        if selected
            .restore
            .as_ref()
            .is_some_and(|s| s.generation != generation)
        {
            selected.restore = None;
        }
        Ok(())
    }
    fn prepare_open(
        &self,
        generation: u64,
        prepare: impl FnOnce(&mut VaultEngine) -> Result<OpenJob>,
    ) -> Result<OpenJob> {
        self.with_engine(|e| {
            if e.generation() != generation {
                return Err(error("CANCELLED", "会话已改变，操作已取消"));
            }
            let job = prepare(e)?;
            if e.generation() != generation {
                e.cancel_pending();
                return Err(error("CANCELLED", "会话已改变，操作已取消"));
            }
            Ok(job)
        })
    }
    fn check_restore_selection(&self, selected: &Selection) -> Result<()> {
        let valid = mutex(&self.selections)?
            .restore
            .as_ref()
            .is_some_and(|current| {
                current.id == selected.id
                    && current.generation == selected.generation
                    && current.path == selected.path
            });
        if !valid || self.control.generation() != selected.generation {
            return Err(error("CANCELLED", "恢复文件选择已被锁定或新的选择取消"));
        }
        Ok(())
    }
    fn clear_import_selection(&self, token: &str) -> Result<()> {
        let mut selections = mutex(&self.selections)?;
        if selections
            .import
            .as_ref()
            .is_some_and(|s| s.preview_token.as_deref() == Some(token))
        {
            selections.import = None;
        }
        Ok(())
    }
    fn copy(&self, content: Zeroizing<String>, ttl: u32, t: Ticket) -> Result<()> {
        self.check(t)?;
        let result = mutex(&self.clipboard)?.copy(content, Duration::from_secs(ttl as u64));
        if result.is_err() {
            self.emit(
                "clipboard-warning",
                json!("无法确认复制成功；可能已写入的本应用内容将尝试安全清除。"),
            );
        }
        if self.check(t).is_err() {
            self.cleanup();
            return Err(error("CANCELLED", "会话已改变，复制结果已取消"));
        }
        result
    }
}
fn selected_file(s: &Selection) -> SelectedFile {
    SelectedFile {
        selection_id: s.id.clone(),
        name: s
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "selected file".into()),
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Id {
    id: String,
}
#[derive(Deserialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Gesture {
    master_password: String,
    pattern: String,
}
#[derive(Deserialize, Zeroize, ZeroizeOnDrop)]
#[serde(deny_unknown_fields)]
struct Pattern {
    pattern: String,
}
#[derive(Deserialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SetPin {
    master_password: String,
    pin: String,
}
#[derive(Deserialize, Zeroize, ZeroizeOnDrop)]
#[serde(deny_unknown_fields)]
struct Pin {
    pin: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UnlockMethod {
    method: String,
}
#[derive(Deserialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Password {
    master_password: String,
}
#[derive(Deserialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Create {
    name: String,
    master_password: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct SaveEntry {
    entry: EntryDraft,
    revision: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Delete {
    id: String,
    revision: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeleteMany {
    ids: Vec<String>,
    revision: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SaveGroup {
    group: Group,
    revision: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SaveSettings {
    settings: Settings,
    revision: u64,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CopyField {
    entry_id: String,
    field: String,
}
#[derive(Deserialize, Zeroize, ZeroizeOnDrop)]
#[serde(deny_unknown_fields)]
struct Generated {
    password: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChooseImport {
    format: ImportFormat,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Preview {
    selection_id: String,
    format: ImportFormat,
    mapping: Option<CsvMapping>,
    source_password: Option<String>,
}
impl Drop for Preview {
    fn drop(&mut self) {
        self.source_password.zeroize();
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Commit {
    token: String,
    policy: DuplicatePolicy,
    revision: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Cancel {
    token: Option<String>,
}
#[derive(Deserialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Restore {
    selection_id: String,
    master_password: String,
}
#[derive(Deserialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Rekey {
    current_password: String,
    new_password: String,
}

#[cfg(test)]
#[path = "service_tests.rs"]
mod tests;
