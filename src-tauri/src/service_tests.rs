use super::*;
use std::sync::Mutex;
const PW: &str = "Fictional recovered master!2026";
#[derive(Default)]
struct MemoryClipboard(Arc<Mutex<String>>);
impl ClipboardBackend for MemoryClipboard {
    fn write(&mut self, v: &str) -> Result<()> {
        *self.0.lock().unwrap() = v.into();
        Ok(())
    }
    fn read(&mut self) -> Result<String> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn clear(&mut self) -> Result<()> {
        self.0.lock().unwrap().clear();
        Ok(())
    }
}
struct FixedDialogs {
    import: PathBuf,
    backup: PathBuf,
}
impl DialogBackend for FixedDialogs {
    fn import(&self, format: ImportFormat) -> Result<Option<PathBuf>> {
        Ok(Some(if format == ImportFormat::Quietkey {
            self.backup.clone()
        } else {
            self.import.clone()
        }))
    }
    fn backup(&self) -> Result<Option<PathBuf>> {
        Ok(Some(self.backup.clone()))
    }
    fn restore(&self) -> Result<Option<PathBuf>> {
        Ok(Some(self.backup.clone()))
    }
    fn open_url(&self, _url: &str) -> Result<()> {
        Ok(())
    }
}
struct Fixture {
    root: tempfile::TempDir,
    service: AppService,
    events: Arc<Mutex<Vec<(String, Value)>>>,
    clipboard: Arc<Mutex<String>>,
}
fn setup() -> Fixture {
    let root = tempfile::tempdir().unwrap();
    let csv = root.path().join("fictional.csv");
    std::fs::write(
        &csv,
        b"Title,Username,Password,Group\nImported,person,fictional-import-only,Personal\n",
    )
    .unwrap();
    let events = Arc::new(Mutex::new(vec![]));
    let output = events.clone();
    let clipboard = Arc::new(Mutex::new(String::new()));
    let service = AppService::new(
        root.path().join("vault"),
        Box::new(MemoryClipboard(clipboard.clone())),
        Arc::new(FixedDialogs {
            import: csv,
            backup: root.path().join("backup.qkv"),
        }),
        Arc::new(move |name, payload| output.lock().unwrap().push((name.into(), payload))),
    )
    .unwrap();
    Fixture {
        root,
        service,
        events,
        clipboard,
    }
}
fn create(s: &AppService) -> Value {
    s.dispatch(
        "create_vault",
        json!({"name":"Fictional","masterPassword":PW}),
    )
    .unwrap()
}
fn entry(revision: u64) -> Value {
    json!({"revision":revision,"entry":{"id":"","title":"Test","username":"fake-user","password":"fictional-secret-only","url":"https://example.invalid","notes":"notes","groupId":null,"favorite":false,"expiresAt":null}})
}
#[test]
fn quick_search_requires_separate_auth_and_does_not_unlock_main_vault() {
    let f = setup();
    let s = create(&f.service);
    let mut request = entry(s["revision"].as_u64().unwrap());
    request["entry"]["title"] = json!("邮箱 [work]+.* 中文");
    let s = f.service.dispatch("save_entry", request).unwrap();
    let id = s["entries"][0]["id"].clone();
    f.service.lock("test");
    f.service.quick_begin().unwrap();
    assert_eq!(
        f.service
            .dispatch("quick_entry_notes", json!({"id":id}))
            .unwrap_err()
            .code,
        "QUICK_AUTH_REQUIRED"
    );
    assert_eq!(
        f.service
            .dispatch("quick_search", json!({"query":"邮箱"}))
            .unwrap_err()
            .code,
        "QUICK_AUTH_REQUIRED"
    );
    assert!(f
        .service
        .dispatch(
            "quick_authenticate",
            json!({"masterPassword":"wrong", "pattern":null})
        )
        .is_err());
    assert_eq!(
        f.service.dispatch("quick_status", Value::Null).unwrap()["authenticated"],
        false
    );
    f.service
        .dispatch(
            "quick_authenticate",
            json!({"masterPassword":PW,"pattern":null}),
        )
        .unwrap();
    assert_eq!(
        f.service.dispatch("get_status", Value::Null).unwrap()["unlocked"],
        false
    );
    for query in ["邮箱", "[work]+.*", "FAKE-USER", "notes", "example.invalid"] {
        let result = f
            .service
            .dispatch("quick_search", json!({"query":query}))
            .unwrap();
        assert_eq!(result["total"], 1);
        assert!(result["entries"][0].get("password").is_none());
        assert!(!result.to_string().contains("fictional-secret-only"));
    }
    assert_eq!(
        f.service
            .dispatch("quick_entry_notes", json!({"id":id}))
            .unwrap(),
        "notes"
    );
    for (field, expected) in [
        ("password", "fictional-secret-only"),
        ("username", "fake-user"),
        ("url", "https://example.invalid"),
    ] {
        f.service
            .dispatch("quick_copy", json!({"entryId":id, "field":field}))
            .unwrap();
        assert_eq!(*f.clipboard.lock().unwrap(), expected);
    }
    f.service.quick_hide();
    assert_eq!(
        f.service
            .dispatch("quick_entry_notes", json!({"id":id}))
            .unwrap_err()
            .code,
        "QUICK_AUTH_REQUIRED"
    );
    assert_eq!(*f.clipboard.lock().unwrap(), "https://example.invalid");
    f.service.quick_begin().unwrap();
    assert_eq!(
        f.service
            .dispatch("quick_copy", json!({"entryId":id,"field":"password"}))
            .unwrap_err()
            .code,
        "QUICK_AUTH_REQUIRED"
    );
}
#[test]
fn quick_search_invalidates_after_file_change_lock_and_idle() {
    let f = setup();
    create(&f.service);
    f.service.quick_begin().unwrap();
    f.service
        .dispatch(
            "quick_authenticate",
            json!({"masterPassword":PW,"pattern":null}),
        )
        .unwrap();
    f.service.lock("test");
    assert_eq!(
        f.service
            .dispatch("quick_search", json!({"query":"a"}))
            .unwrap_err()
            .code,
        "QUICK_AUTH_REQUIRED"
    );
    f.service
        .dispatch(
            "quick_authenticate",
            json!({"masterPassword":PW,"pattern":null}),
        )
        .unwrap();
    {
        let mut quick = f.service.quick.lock().unwrap();
        // Exercise the same expiry check as the native half-second timer.
        quick.expire_for_test();
    }
    f.service.quick_expire();
    assert_eq!(
        f.service.dispatch("quick_status", Value::Null).unwrap()["authenticated"],
        false
    );
    f.service
        .dispatch(
            "quick_authenticate",
            json!({"masterPassword":PW,"pattern":null}),
        )
        .unwrap();
    let path = f.root.path().join("vault/vault.qkv");
    let mut bytes = std::fs::read(&path).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    std::fs::write(path, bytes).unwrap();
    assert_eq!(
        f.service
            .dispatch("quick_search", json!({"query":"a"}))
            .unwrap_err()
            .code,
        "QUICK_AUTH_REQUIRED"
    );
}
#[test]
fn quick_search_gesture_failure_requires_password_and_reopen_requires_auth() {
    let f = setup();
    create(&f.service);
    f.service
        .dispatch(
            "set_gesture",
            json!({"masterPassword":PW,"pattern":"12369"}),
        )
        .unwrap();
    f.service.lock("test");
    f.service.quick_begin().unwrap();
    assert!(f
        .service
        .dispatch(
            "quick_authenticate",
            json!({"masterPassword":null,"pattern":"14789"})
        )
        .is_err());
    assert!(f
        .service
        .dispatch(
            "quick_authenticate",
            json!({"masterPassword":null,"pattern":"12369"})
        )
        .is_err());
    f.service
        .dispatch(
            "quick_authenticate",
            json!({"masterPassword":PW,"pattern":null}),
        )
        .unwrap();
    f.service.quick_hide();
    f.service.quick_begin().unwrap();
    f.service
        .dispatch(
            "quick_authenticate",
            json!({"masterPassword":null,"pattern":"12369"}),
        )
        .unwrap();
    assert_eq!(
        f.service.dispatch("quick_status", Value::Null).unwrap()["authenticated"],
        true
    );
    assert_eq!(
        f.service.dispatch("get_status", Value::Null).unwrap()["unlocked"],
        false
    );
}
#[test]
fn website_open_rejects_non_web_schemes_and_locked_sessions() {
    let f = setup();
    let s = create(&f.service);
    let mut request = entry(s["revision"].as_u64().unwrap());
    request["entry"]["url"] = json!("javascript:alert(1)");
    let s = f.service.dispatch("save_entry", request).unwrap();
    let id = s["entries"][0]["id"].clone();
    assert_eq!(
        f.service
            .dispatch("open_entry_url", json!({"id":id}))
            .unwrap_err()
            .code,
        "VALIDATION"
    );
    let mut request = entry(s["revision"].as_u64().unwrap());
    request["entry"]["id"] = id.clone();
    f.service.dispatch("save_entry", request).unwrap();
    f.service
        .dispatch("open_entry_url", json!({"id":id}))
        .unwrap();
    f.service.lock("test");
    assert_eq!(
        f.service
            .dispatch("open_entry_url", json!({"id":id}))
            .unwrap_err()
            .code,
        "LOCKED"
    );
}
#[test]
fn pin_enrollment_unlock_and_persistent_failure_block() {
    let f = setup();
    create(&f.service);
    for pin in ["123", "1234567890123", "12abcd", "１２３４５６"] {
        assert!(f
            .service
            .dispatch("set_pin", json!({"masterPassword":PW,"pin":pin}))
            .is_err());
    }
    assert!(f
        .service
        .dispatch("set_pin", json!({"masterPassword":"wrong","pin":"123456"}))
        .is_err());
    f.service
        .dispatch("set_pin", json!({"masterPassword":PW,"pin":"1234"}))
        .unwrap();
    let bytes = std::fs::read(f.root.path().join("vault/pin.qkp")).unwrap();
    assert!(!bytes.windows(PW.len()).any(|w| w == PW.as_bytes()));
    assert_eq!(
        f.service.dispatch("gesture_status", Value::Null).unwrap()["pinEnabled"],
        true
    );
    f.service.lock("test");
    assert!(f
        .service
        .dispatch("unlock_pin", json!({"pin":"654321"}))
        .is_err());
    assert_eq!(
        f.service
            .dispatch("unlock_pin", json!({"pin":"1234"}))
            .unwrap_err()
            .code,
        "PIN_AUTH"
    );
    f.service.pin_blocked.store(false, Ordering::SeqCst);
    assert_eq!(
        f.service
            .dispatch("unlock_pin", json!({"pin":"1234"}))
            .unwrap_err()
            .code,
        "PIN_AUTH"
    );
    f.service
        .dispatch("unlock_vault", json!({"masterPassword":PW}))
        .unwrap();
    f.service.lock("test");
    f.service
        .dispatch("unlock_pin", json!({"pin":"1234"}))
        .unwrap();
    f.service
        .dispatch("set_unlock_method", json!({"method":"password"}))
        .unwrap();
    f.service.lock("test");
    assert!(f
        .service
        .dispatch("unlock_pin", json!({"pin":"1234"}))
        .is_err());
    assert_eq!(
        f.service
            .dispatch("remove_pin", Value::Null)
            .unwrap_err()
            .code,
        "LOCKED"
    );
    f.service
        .dispatch("unlock_vault", json!({"masterPassword":PW}))
        .unwrap();
    f.service.dispatch("remove_pin", Value::Null).unwrap();
    assert!(!crate::pin::enabled(&f.service.directory));
}
#[test]
fn credential_unlock_cannot_adopt_a_new_lock_generation() {
    let f = setup();
    create(&f.service);
    let generation = f.service.control.generation();
    f.service.lock("test-credential-boundary");
    assert_eq!(
        f.service.unlock_master(PW, generation).unwrap_err().code,
        "CANCELLED"
    );
    assert_eq!(
        f.service.dispatch("get_status", Value::Null).unwrap()["unlocked"],
        false
    );
}
#[test]
fn quick_pin_auth_and_url_open_preserve_the_main_lock() {
    let f = setup();
    let s = create(&f.service);
    let s = f
        .service
        .dispatch("save_entry", entry(s["revision"].as_u64().unwrap()))
        .unwrap();
    let id = s["entries"][0]["id"].clone();
    f.service
        .dispatch("set_pin", json!({"masterPassword":PW,"pin":"0123"}))
        .unwrap();
    f.service.lock("test");
    f.service.quick_begin().unwrap();
    assert!(f
        .service
        .dispatch("quick_open_url", json!({"id":id}))
        .is_err());
    assert!(f
        .service
        .dispatch(
            "quick_authenticate",
            json!({"masterPassword":PW,"pin":"0123"})
        )
        .is_err());
    f.service
        .dispatch("quick_authenticate", json!({"pin":"0123"}))
        .unwrap();
    f.service
        .dispatch("quick_open_url", json!({"id":id}))
        .unwrap();
    assert_eq!(
        f.service.dispatch("get_status", Value::Null).unwrap()["unlocked"],
        false
    );
    f.service.quick_hide();
    assert_eq!(
        f.service
            .dispatch("quick_open_url", json!({"id":id}))
            .unwrap_err()
            .code,
        "QUICK_AUTH_REQUIRED"
    );
    f.service.quick_begin().unwrap();
    assert!(f
        .service
        .dispatch("quick_authenticate", json!({"pin":"654321"}))
        .is_err());
    assert!(f
        .service
        .dispatch("unlock_pin", json!({"pin":"0123"}))
        .is_err());
}
#[test]
fn quick_url_open_rejects_unsafe_urls_and_pin_is_removed_on_rekey() {
    let f = setup();
    let mut s = create(&f.service);
    for url in [
        "javascript:alert(1)",
        "file:///C:/test",
        "https://user:secret@example.invalid",
        "invalid",
    ] {
        let mut request = entry(s["revision"].as_u64().unwrap());
        request["entry"]["url"] = json!(url);
        s = f.service.dispatch("save_entry", request).unwrap();
        let id = s["entries"].as_array().unwrap().last().unwrap()["id"].clone();
        f.service.quick_begin().unwrap();
        f.service
            .dispatch("quick_authenticate", json!({"masterPassword":PW}))
            .unwrap();
        assert_eq!(
            f.service
                .dispatch("quick_open_url", json!({"id":id}))
                .unwrap_err()
                .code,
            "VALIDATION"
        );
    }
    f.service
        .dispatch("set_pin", json!({"masterPassword":PW,"pin":"123456"}))
        .unwrap();
    f.service
        .dispatch(
            "change_master_password",
            json!({"currentPassword":PW,"newPassword":"New fictional master!2026"}),
        )
        .unwrap();
    assert!(!crate::pin::enabled(&f.service.directory));
    assert_eq!(
        f.service.dispatch("gesture_status", Value::Null).unwrap()["method"],
        "password"
    );
}
#[test]
fn native_export_preview_and_batch_delete_use_real_encrypted_files() {
    let f = setup();
    let s = create(&f.service);
    let s = f
        .service
        .dispatch("save_entry", entry(s["revision"].as_u64().unwrap()))
        .unwrap();
    let id = s["entries"][0]["id"].clone();
    assert!(f
        .service
        .dispatch("export_collection", json!({"masterPassword":"short"}))
        .is_err());
    let receipt = f
        .service
        .dispatch(
            "export_collection",
            json!({"masterPassword":"Fictional export password!"}),
        )
        .unwrap();
    assert!(Path::new(receipt["path"].as_str().unwrap()).exists());
    let selected = f
        .service
        .dispatch("choose_import_file", json!({"format":"quietkey"}))
        .unwrap();
    let preview=f.service.dispatch("preview_import",json!({"selectionId":selected["selectionId"],"format":"quietkey","mapping":null,"sourcePassword":"Fictional export password!"})).unwrap();
    assert_eq!(preview["valid"], 1);
    assert_eq!(preview["duplicates"], 1);
    assert!(!preview.to_string().contains("fictional-secret-only"));
    let imported = f
        .service
        .dispatch(
            "commit_import",
            json!({"token":preview["token"],"policy":"keepBoth","revision":s["revision"]}),
        )
        .unwrap();
    let entries = imported["snapshot"]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    let ids: Vec<_> = entries.iter().map(|e| e["id"].clone()).collect();
    assert!(f
        .service
        .dispatch(
            "delete_entries",
            json!({"ids":[id,"absent"],"revision":imported["snapshot"]["revision"]})
        )
        .is_err());
    let result = f
        .service
        .dispatch(
            "delete_entries",
            json!({"ids":ids,"revision":imported["snapshot"]["revision"]}),
        )
        .unwrap();
    assert!(result["entries"].as_array().unwrap().is_empty());
}
#[test]
fn gesture_requires_master_enrollment_and_falls_back_until_password_unlock() {
    let f = setup();
    create(&f.service);
    assert!(f
        .service
        .dispatch("verify_master_password", json!({"masterPassword":"wrong"}))
        .is_err());
    f.service
        .dispatch("verify_master_password", json!({"masterPassword":PW}))
        .unwrap();
    assert!(f
        .service
        .dispatch("set_unlock_method", json!({"method":"gesture"}))
        .is_err());
    assert!(f
        .service
        .dispatch(
            "set_gesture",
            json!({"masterPassword":"wrong", "pattern":"12369"})
        )
        .is_err());
    assert!(f
        .service
        .dispatch(
            "set_gesture",
            json!({"masterPassword":PW, "pattern":"1123"})
        )
        .is_err());
    f.service
        .dispatch(
            "set_gesture",
            json!({"masterPassword":PW, "pattern":"12369"}),
        )
        .unwrap();
    f.service.lock("test");
    // Password mode preserves enrollment but rejects direct gesture authentication.
    f.service
        .dispatch("unlock_vault", json!({"masterPassword":PW}))
        .unwrap();
    f.service
        .dispatch("set_unlock_method", json!({"method":"password"}))
        .unwrap();
    assert_eq!(
        f.service.dispatch("gesture_status", Value::Null).unwrap()["configured"],
        true
    );
    f.service.lock("test");
    assert!(f
        .service
        .dispatch("unlock_gesture", json!({"pattern":"12369"}))
        .is_err());
    f.service
        .dispatch("unlock_vault", json!({"masterPassword":PW}))
        .unwrap();
    f.service
        .dispatch("set_unlock_method", json!({"method":"gesture"}))
        .unwrap();
    f.service.lock("test");
    assert!(f
        .service
        .dispatch("unlock_gesture", json!({"pattern":"14789"}))
        .is_err());
    assert!(f
        .service
        .dispatch("unlock_gesture", json!({"pattern":"12369"}))
        .is_err());
    assert_eq!(
        f.service.dispatch("gesture_status", Value::Null).unwrap()["enabled"],
        false
    );
    f.service
        .dispatch("unlock_vault", json!({"masterPassword":PW}))
        .unwrap();
    f.service.lock("test");
    assert_eq!(
        f.service
            .dispatch("unlock_gesture", json!({"pattern":"12369"}))
            .unwrap()["name"],
        "Fictional"
    );
    f.service
        .dispatch(
            "change_master_password",
            json!({"currentPassword":PW,"newPassword":"Another fictional master!2026"}),
        )
        .unwrap();
    assert_eq!(
        f.service.dispatch("gesture_status", Value::Null).unwrap()["enabled"],
        false
    );
}
#[test]
fn real_json_route_crud_import_backup_restore_reopen() {
    let f = setup();
    assert!(!f
        .service
        .dispatch("initialize_session", Value::Null)
        .unwrap()["unlocked"]
        .as_bool()
        .unwrap());
    let s = create(&f.service);
    let s = f
        .service
        .dispatch("save_entry", entry(s["revision"].as_u64().unwrap()))
        .unwrap();
    let id = s["entries"][0]["id"].as_str().unwrap();
    assert!(s["entries"][0].get("password").is_none());
    assert_eq!(
        f.service.dispatch("get_entry", json!({"id":id})).unwrap()["password"],
        "fictional-secret-only"
    );
    f.service
        .dispatch("copy_secret", json!({"entryId":id,"field":"password"}))
        .unwrap();
    assert_eq!(*f.clipboard.lock().unwrap(), "fictional-secret-only");
    let selected = f
        .service
        .dispatch("choose_import_file", json!({"format":"csv"}))
        .unwrap();
    let p=f.service.dispatch("preview_import",json!({"selectionId":selected["selectionId"],"format":"csv","mapping":null,"sourcePassword":null})).unwrap();
    assert_eq!(p["valid"], 1);
    assert!(!p.to_string().contains("fictional-import-only"));
    let c = f
        .service
        .dispatch(
            "commit_import",
            json!({"token":p["token"],"policy":"skip","revision":s["revision"]}),
        )
        .unwrap();
    assert_eq!(c["added"], 1);
    assert_eq!(c["groupsAdded"], 1);
    f.service.dispatch("backup_vault", Value::Null).unwrap();
    assert!(f.root.path().join("backup.qkv").exists());
    f.service.dispatch("lock_vault", Value::Null).unwrap();
    assert!(f.clipboard.lock().unwrap().is_empty());
    assert_eq!(
        f.service
            .dispatch("get_snapshot", Value::Null)
            .unwrap_err()
            .code,
        "LOCKED"
    );
    let selected = f
        .service
        .dispatch("choose_restore_file", Value::Null)
        .unwrap();
    assert_eq!(
        f.service
            .dispatch(
                "restore_vault",
                json!({"selectionId":selected["selectionId"],"masterPassword":"wrong fictional"})
            )
            .unwrap_err()
            .code,
        "AUTH_FAILED"
    );
    let restored = f
        .service
        .dispatch(
            "restore_vault",
            json!({"selectionId":selected["selectionId"],"masterPassword":PW}),
        )
        .unwrap();
    assert_eq!(restored["entries"].as_array().unwrap().len(), 2);
    let bytes = std::fs::read(f.root.path().join("vault/vault.qkv")).unwrap();
    let (data, _, _) = quietkey_core::crypto::decrypt(&bytes, PW).unwrap();
    assert_eq!(data.entries.len(), 2);
    assert!(data
        .entries
        .iter()
        .any(|e| e.password == "fictional-import-only"));
    assert!(!bytes.windows(PW.len()).any(|w| w == PW.as_bytes()));
}
#[test]
fn refresh_force_locks_and_bad_commands_cannot_accept_paths() {
    let f = setup();
    create(&f.service);
    assert_eq!(
        f.service
            .dispatch("read_file", json!({"path":"/not-accessed"}))
            .unwrap_err()
            .code,
        "UNKNOWN_COMMAND"
    );
    assert_eq!(
        f.service
            .dispatch("get_entry", json!({"id":"missing","path":"/not-accessed"}))
            .unwrap_err()
            .code,
        "VALIDATION"
    );
    assert!(!f
        .service
        .dispatch("initialize_session", Value::Null)
        .unwrap()["unlocked"]
        .as_bool()
        .unwrap());
    assert_eq!(
        f.service
            .dispatch("generate_password", json!({}))
            .unwrap_err()
            .code,
        "LOCKED"
    );
    assert_eq!(
        f.service
            .dispatch("copy_generated", json!({"password":"fictional"}))
            .unwrap_err()
            .code,
        "LOCKED"
    );
    assert!(f
        .events
        .lock()
        .unwrap()
        .iter()
        .any(|(n, _)| n == "vault-locked"));
}
#[test]
fn lock_between_sensitive_result_and_final_observer_withholds_payload() {
    let f = setup();
    create(&f.service);
    let control = f.service.control.clone();
    let result = f.service.sensitive(false, |e| {
        let snapshot = e.snapshot()?;
        control.request_lock();
        Ok(snapshot)
    });
    assert_eq!(result.unwrap_err().code, "CANCELLED");
    assert!(
        !f.service.dispatch("get_status", Value::Null).unwrap()["unlocked"]
            .as_bool()
            .unwrap()
    );
}
#[test]
fn successful_write_then_lock_has_non_replayable_completion_error() {
    let f = setup();
    create(&f.service);
    let control = f.service.control.clone();
    let draft: SaveEntry = parse(entry(0)).unwrap();
    let result = f.service.sensitive(true, |e| {
        let snapshot = e.save_entry(draft.entry, draft.revision)?;
        control.request_lock();
        Ok(snapshot)
    });
    assert_eq!(result.unwrap_err().code, "COMPLETED_SESSION_CHANGED");
    let bytes = std::fs::read(f.root.path().join("vault/vault.qkv")).unwrap();
    let (d, _, _) = quietkey_core::crypto::decrypt(&bytes, PW).unwrap();
    assert_eq!(d.entries.len(), 1);
}
#[test]
fn clock_gap_lock_and_status_never_count_as_activity() {
    let f = setup();
    create(&f.service);
    *f.service.last_tick.lock().unwrap() = SystemTime::now() - Duration::from_secs(11);
    f.service.tick();
    assert!(
        !f.service.dispatch("get_status", Value::Null).unwrap()["unlocked"]
            .as_bool()
            .unwrap()
    );
    assert!(f
        .events
        .lock()
        .unwrap()
        .iter()
        .any(|(n, p)| n == "vault-locked" && p["reason"] == "clock-or-suspend"));
}
#[test]
fn rekey_receipt_events_and_real_password_boundary() {
    let f = setup();
    create(&f.service);
    let receipt = f
        .service
        .dispatch(
            "change_master_password",
            json!({"currentPassword":PW,"newPassword":"Different fictional only!2026"}),
        )
        .unwrap();
    assert_eq!(receipt["changed"], true);
    assert!(f
        .events
        .lock()
        .unwrap()
        .iter()
        .any(|(n, p)| n == "master-password-changed" && p["changed"] == true));
    f.service.lock("test");
    assert_eq!(
        f.service
            .dispatch("unlock_vault", json!({"masterPassword":PW}))
            .unwrap_err()
            .code,
        "AUTH_FAILED"
    );
    assert!(f
        .service
        .dispatch(
            "unlock_vault",
            json!({"masterPassword":"Different fictional only!2026"})
        )
        .is_ok());
}
#[test]
fn stale_cancel_cannot_clear_a_newer_unpreviewed_file_selection() {
    let f = setup();
    create(&f.service);
    let first = f
        .service
        .dispatch("choose_import_file", json!({"format":"csv"}))
        .unwrap();
    let preview = f.service.dispatch("preview_import", json!({"selectionId":first["selectionId"],"format":"csv","sourcePassword":null,"mapping":null})).unwrap();
    f.service
        .dispatch("cancel_import", json!({"token":preview["token"]}))
        .unwrap();
    let newer = f
        .service
        .dispatch("choose_import_file", json!({"format":"csv"}))
        .unwrap();
    f.service
        .dispatch("cancel_import", json!({"token":preview["token"]}))
        .unwrap();
    let new_preview = f.service.dispatch("preview_import", json!({"selectionId":newer["selectionId"],"format":"csv","sourcePassword":null,"mapping":null})).unwrap();
    assert_eq!(new_preview["valid"], 1);
    assert_ne!(new_preview["token"], preview["token"]);
}
#[test]
fn review_last_observer_lock_cannot_return_precomputed_valid_payload() {
    let f = setup();
    create(&f.service);
    f.service
        .test_lock_after_validation
        .store(true, Ordering::SeqCst);
    assert_eq!(
        f.service
            .dispatch("get_snapshot", Value::Null)
            .unwrap_err()
            .code,
        "CANCELLED"
    );
    assert_eq!(
        f.service.dispatch("get_status", Value::Null).unwrap()["unlocked"],
        false
    );
}
#[test]
fn review_lock_during_restore_read_cannot_rebind_to_a_new_generation() {
    let f = setup();
    create(&f.service);
    f.service.dispatch("backup_vault", Value::Null).unwrap();
    let before = std::fs::read(f.root.path().join("vault/vault.qkv")).unwrap();
    let choice = f
        .service
        .dispatch("choose_restore_file", Value::Null)
        .unwrap();
    f.service
        .test_lock_after_restore_read
        .store(true, Ordering::SeqCst);
    assert_eq!(
        f.service
            .dispatch(
                "restore_vault",
                json!({"selectionId":choice["selectionId"],"masterPassword":PW})
            )
            .unwrap_err()
            .code,
        "CANCELLED"
    );
    assert_eq!(
        std::fs::read(f.root.path().join("vault/vault.qkv")).unwrap(),
        before
    );
    assert_eq!(
        f.service.dispatch("get_status", Value::Null).unwrap()["unlocked"],
        false
    );
}
#[test]
fn review_last_observer_write_reports_committed_and_emits_global_warning() {
    let f = setup();
    create(&f.service);
    f.service
        .test_lock_after_validation
        .store(true, Ordering::SeqCst);
    assert_eq!(
        f.service.dispatch("save_entry", entry(0)).unwrap_err().code,
        "COMPLETED_SESSION_CHANGED"
    );
    assert!(f
        .events
        .lock()
        .unwrap()
        .iter()
        .any(|(name, _)| name == "vault-warning"));
    assert_eq!(
        quietkey_core::crypto::decrypt(
            &std::fs::read(f.root.path().join("vault/vault.qkv")).unwrap(),
            PW
        )
        .unwrap()
        .0
        .entries
        .len(),
        1
    );
}
#[test]
fn review_new_restore_selection_during_kdf_cancels_old_without_sticking_busy() {
    let f = setup();
    create(&f.service);
    f.service.dispatch("backup_vault", Value::Null).unwrap();
    let before = std::fs::read(f.root.path().join("vault/vault.qkv")).unwrap();
    let choice = f
        .service
        .dispatch("choose_restore_file", Value::Null)
        .unwrap();
    f.service
        .test_replace_restore_before_finish
        .store(true, Ordering::SeqCst);
    assert_eq!(
        f.service
            .dispatch(
                "restore_vault",
                json!({"selectionId":choice["selectionId"],"masterPassword":PW})
            )
            .unwrap_err()
            .code,
        "CANCELLED"
    );
    assert_eq!(
        std::fs::read(f.root.path().join("vault/vault.qkv")).unwrap(),
        before
    );
    let current = f
        .service
        .selections
        .lock()
        .unwrap()
        .restore
        .as_ref()
        .unwrap()
        .id
        .clone();
    assert!(f
        .service
        .dispatch(
            "restore_vault",
            json!({"selectionId":current,"masterPassword":PW})
        )
        .is_ok());
}
#[test]
fn review_completed_cleanup_preserves_a_new_generation_selection() {
    let f = setup();
    let old = f.service.control.generation();
    f.service.control.request_lock();
    let current = f.service.control.generation();
    {
        let mut choices = f.service.selections.lock().unwrap();
        choices.restore = Some(Selection {
            id: "new-choice".into(),
            path: f.root.path().join("backup.qkv"),
            generation: current,
            format: None,
            preview_token: None,
        });
        choices.import = Some(Selection {
            id: "old-choice".into(),
            path: f.root.path().join("fictional.csv"),
            generation: old,
            format: Some(ImportFormat::Csv),
            preview_token: None,
        });
    }
    f.service.prune_stale_selections().unwrap();
    let choices = f.service.selections.lock().unwrap();
    assert!(choices.import.is_none());
    assert_eq!(choices.restore.as_ref().unwrap().id, "new-choice");
}
#[test]
fn review_restore_selection_publication_waits_for_commit_engine_guard() {
    let f = setup();
    let service = Arc::new(f.service);
    let engine_guard = service.engine.lock().unwrap();
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    let (result_tx, result_rx) = std::sync::mpsc::channel();
    let worker = service.clone();
    let thread = std::thread::spawn(move || {
        ready_tx.send(()).unwrap();
        result_tx
            .send(worker.dispatch("choose_restore_file", Value::Null))
            .unwrap();
    });
    ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(matches!(
        result_rx.recv_timeout(Duration::from_millis(100)),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout)
    ));
    assert!(service.selections.lock().unwrap().restore.is_none());
    drop(engine_guard);
    assert!(result_rx
        .recv_timeout(Duration::from_secs(5))
        .unwrap()
        .is_ok());
    thread.join().unwrap();
    assert!(service.selections.lock().unwrap().restore.is_some());
}
