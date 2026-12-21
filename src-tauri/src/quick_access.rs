//! Separate, read-only authentication for the shortcut window. Never unlocks the main engine.
use super::*;
use quietkey_core::{crypto, model::VaultData, persistence::Fingerprint};
use std::time::Instant;

#[derive(Default)]
pub(super) struct QuickAccess {
    visible: bool,
    epoch: u64,
    session: Option<QuickSession>,
}
struct QuickSession {
    data: VaultData,
    fingerprint: Fingerprint,
    generation: u64,
    activity: Instant,
}
#[cfg(test)]
impl QuickAccess {
    pub(super) fn expire_for_test(&mut self) {
        if let Some(session) = self.session.as_mut() {
            session.activity = Instant::now() - Duration::from_secs(121 * 60);
        }
    }
}
#[derive(Deserialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Authentication {
    master_password: Option<String>,
    pattern: Option<String>,
    pin: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Search {
    query: String,
}
fn auth_required() -> VaultError {
    error(
        "QUICK_AUTH_REQUIRED",
        "请先认证快捷搜索 / Authenticate quick search first",
    )
}
impl AppService {
    pub fn quick_begin(&self) -> Result<()> {
        let mut quick = mutex(&self.quick)?;
        quick.epoch = quick.epoch.wrapping_add(1);
        quick.visible = true;
        quick.session = None;
        Ok(())
    }
    pub fn quick_hide(&self) {
        if let Ok(mut quick) = self.quick.lock() {
            quick.epoch = quick.epoch.wrapping_add(1);
            quick.visible = false;
            quick.session = None;
        }
        // Keep the bounded clipboard lease so a copied password can be pasted after hiding.
        self.emit("quick-reset", Value::Null);
    }
    pub fn quick_revoke(&self) {
        if let Ok(mut quick) = self.quick.lock() {
            quick.epoch = quick.epoch.wrapping_add(1);
            quick.session = None;
        }
        self.emit("quick-reset", Value::Null);
    }
    pub(super) fn quick_expire(&self) {
        let expired = self
            .quick
            .lock()
            .map(|quick| {
                quick.session.as_ref().is_some_and(|s| {
                    s.generation != self.control.generation()
                        || s.activity.elapsed()
                            >= Duration::from_secs(s.data.settings.auto_lock_minutes as u64 * 60)
                })
            })
            .unwrap_or(true);
        if expired {
            self.quick_revoke();
        }
    }
    fn quick_check(&self, quick: &QuickAccess) -> Result<()> {
        let session = quick.session.as_ref().ok_or_else(auth_required)?;
        if !quick.visible
            || session.generation != self.control.generation()
            || session.activity.elapsed()
                >= Duration::from_secs(session.data.settings.auto_lock_minutes as u64 * 60)
        {
            return Err(auth_required());
        }
        let bytes = persistence::read_encrypted_file(&self.directory.join("vault.qkv"))?;
        if persistence::fingerprint(&bytes) != session.fingerprint {
            return Err(auth_required());
        }
        Ok(())
    }
    pub(super) fn quick_status(&self) -> Result<Value> {
        self.quick_expire();
        let quick = mutex(&self.quick)?;
        Ok(
            json!({"visible": quick.visible, "authenticated": self.quick_check(&quick).is_ok(), "exists": self.directory.join("vault.qkv").is_file()}),
        )
    }
    pub(super) fn quick_authenticate(&self, request: Value) -> Result<Value> {
        let r: Authentication = parse(request)?;
        let _busy = self.busy()?;
        let (epoch, generation) = {
            let mut quick = mutex(&self.quick)?;
            if !quick.visible {
                return Err(auth_required());
            }
            quick.session = None;
            (quick.epoch, self.control.generation())
        };
        let password = match (&r.master_password, &r.pattern, &r.pin) {
            (Some(password), None, None) if !password.is_empty() && password.len() <= 4096 => {
                Zeroizing::new(password.clone())
            }
            (None, Some(pattern), None) => {
                let enabled = self.dispatch("gesture_status", Value::Null)?["enabled"] == true;
                if !enabled || self.gesture_blocked.swap(true, Ordering::SeqCst) {
                    return Err(error("GESTURE_AUTH", "请使用主密码 / Use master password"));
                }
                crate::preferences::write_atomic(
                    &self.directory,
                    "gesture.blocked",
                    b"Use master password",
                )?;
                crate::gesture::credential(&self.directory, pattern)?
            }
            (None, None, Some(pin)) => {
                self.begin_pin_attempt()?;
                crate::pin::credential(&self.directory, pin)?
            }
            _ => {
                return Err(error(
                    "VALIDATION",
                    "请选择一种认证方式 / Choose one authentication method",
                ))
            }
        };
        let bytes = persistence::read_encrypted_file(&self.directory.join("vault.qkv"))?;
        let (data, _, _) = crypto::decrypt(&bytes, &password)?;
        let fingerprint = persistence::fingerprint(&bytes);
        let mut quick = mutex(&self.quick)?;
        if !quick.visible || quick.epoch != epoch || self.control.generation() != generation {
            return Err(auth_required());
        }
        let current = persistence::read_encrypted_file(&self.directory.join("vault.qkv"))?;
        if persistence::fingerprint(&current) != fingerprint {
            return Err(auth_required());
        }
        quick.session = Some(QuickSession {
            data,
            fingerprint,
            generation,
            activity: Instant::now(),
        });
        self.gesture_blocked.store(false, Ordering::SeqCst);
        let _ = std::fs::remove_file(self.directory.join("gesture.blocked"));
        self.pin_blocked.store(false, Ordering::SeqCst);
        let _ = std::fs::remove_file(self.directory.join("pin.blocked"));
        Ok(Value::Null)
    }
    pub(super) fn quick_search(&self, request: Value) -> Result<Value> {
        let r: Search = parse(request)?;
        if r.query.len() > 4096 {
            return Err(error("VALIDATION", "搜索内容过长 / Search is too long"));
        }
        let mut quick = mutex(&self.quick)?;
        self.quick_check(&quick)?;
        let session = quick.session.as_mut().ok_or_else(auth_required)?;
        session.activity = Instant::now();
        let query = r.query.to_lowercase();
        let mut total = 0;
        let mut entries = vec![];
        if !query.is_empty() {
            for entry in &session.data.entries {
                let group = entry
                    .group_id
                    .as_ref()
                    .and_then(|id| session.data.groups.iter().find(|g| &g.id == id))
                    .map_or("", |g| g.name.as_str());
                if [
                    &entry.title,
                    &entry.username,
                    &entry.url,
                    &entry.notes,
                    group,
                ]
                .iter()
                .any(|text| text.to_lowercase().contains(&query))
                {
                    total += 1;
                    if entries.len() < 100 {
                        entries.push(json!({"id":entry.id, "title":entry.title, "username":entry.username, "url":entry.url, "group":group}));
                    }
                }
            }
        }
        if session.generation != self.control.generation() {
            return Err(auth_required());
        }
        Ok(json!({"entries":entries, "total":total, "theme":session.data.settings.theme}))
    }
    pub(super) fn quick_copy(&self, request: Value) -> Result<Value> {
        let r: CopyField = parse(request)?;
        let mut quick = mutex(&self.quick)?;
        self.quick_check(&quick)?;
        let session = quick.session.as_mut().ok_or_else(auth_required)?;
        let entry = session
            .data
            .entries
            .iter()
            .find(|e| e.id == r.entry_id)
            .ok_or_else(|| error("NOT_FOUND", "条目不存在"))?;
        let content = match r.field.as_str() {
            "password" => &entry.password,
            "username" => &entry.username,
            "url" => &entry.url,
            _ => return Err(error("VALIDATION", "不支持复制此字段")),
        };
        let ttl = if r.field == "password" {
            30
        } else {
            session.data.settings.clipboard_seconds
        };
        let mut clipboard = mutex(&self.clipboard)?;
        let result = clipboard.copy(
            Zeroizing::new(content.clone()),
            Duration::from_secs(ttl as u64),
        );
        if session.generation != self.control.generation() {
            let _ = clipboard.clear_owned();
            return Err(auth_required());
        }
        session.activity = Instant::now();
        result?;
        Ok(Value::Null)
    }
    pub(super) fn quick_entry_notes(&self, request: Value) -> Result<Value> {
        let request: Id = parse(request)?;
        let mut quick = mutex(&self.quick)?;
        self.quick_check(&quick)?;
        let session = quick.session.as_mut().ok_or_else(auth_required)?;
        let entry = session
            .data
            .entries
            .iter()
            .find(|entry| entry.id == request.id)
            .ok_or_else(|| error("NOT_FOUND", "条目不存在 / Entry not found"))?;
        let notes = json!(entry.notes);
        if session.generation != self.control.generation() {
            return Err(auth_required());
        }
        session.activity = Instant::now();
        Ok(notes)
    }
    pub(super) fn quick_open_url(&self, request: Value) -> Result<Value> {
        let r: Id = parse(request)?;
        let mut quick = mutex(&self.quick)?;
        self.quick_check(&quick)?;
        let session = quick.session.as_mut().ok_or_else(auth_required)?;
        let entry = session
            .data
            .entries
            .iter()
            .find(|e| e.id == r.id)
            .ok_or_else(|| error("NOT_FOUND", "条目不存在"))?;
        let url = url::Url::parse(&entry.url)
            .map_err(|_| error("VALIDATION", "网址无效，请填写完整的 http 或 https 网址"))?;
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
        if session.generation != self.control.generation() {
            return Err(auth_required());
        }
        self.dialogs.open_url(url.as_str())?;
        session.activity = Instant::now();
        Ok(Value::Null)
    }
    pub(super) fn quick_activity(&self) -> Result<Value> {
        let mut quick = mutex(&self.quick)?;
        self.quick_check(&quick)?;
        if let Some(session) = quick.session.as_mut() {
            session.activity = Instant::now();
        }
        Ok(Value::Null)
    }
}
