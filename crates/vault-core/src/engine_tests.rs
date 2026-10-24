use super::*;
use crate::{
    import::{parse_import, ImportFormat},
    import_session::DuplicatePolicy,
};
const PW: &str = "Fictional only password!2026";
fn setup() -> (tempfile::TempDir, VaultEngine) {
    let tmp = tempfile::tempdir().unwrap();
    let e = VaultEngine::open(tmp.path().join("vault")).unwrap();
    (tmp, e)
}
fn create(e: &mut VaultEngine) -> Snapshot {
    let job = e.prepare_create("Fictional".into(), PW.into()).unwrap();
    e.finish_open(job.run().unwrap()).unwrap()
}
fn draft(title: &str, password: &str) -> EntryDraft {
    EntryDraft {
        id: String::new(),
        title: title.into(),
        username: "fictional-user".into(),
        password: password.into(),
        url: "https://example.invalid".into(),
        notes: "note\n中".into(),
        group_id: None,
        favorite: false,
        expires_at: None,
    }
}
#[test]
fn bulk_delete_is_atomic_and_revision_checked() {
    let (_tmp, mut e) = setup();
    let s = create(&mut e);
    let s = e
        .save_entry(draft("One", "one secret"), s.revision)
        .unwrap();
    let s = e
        .save_entry(draft("Two", "two secret"), s.revision)
        .unwrap();
    let ids: Vec<_> = s.entries.iter().map(|e| e.id.clone()).collect();
    assert!(e
        .delete_entries(vec![ids[0].clone(), "missing".into()], s.revision)
        .is_err());
    assert_eq!(e.snapshot().unwrap().entries.len(), 2);
    assert_eq!(
        e.delete_entries(vec![ids[0].clone(), ids[0].clone()], s.revision)
            .unwrap_err()
            .code,
        "VALIDATION"
    );
    assert_eq!(e.snapshot().unwrap().entries.len(), 2);
    assert!(e.delete_entries(ids.clone(), s.revision - 1).is_err());
    let deleted = e.delete_entries(ids, s.revision).unwrap();
    assert!(deleted.entries.is_empty());
    assert_eq!(deleted.revision, s.revision + 1);
}
#[test]
fn proprietary_export_roundtrips_fields_groups_and_rejects_wrong_password() {
    let (tmp, mut e) = setup();
    let s = create(&mut e);
    let s = e
        .save_group(
            Group {
                id: "".into(),
                name: "Personal / Travel\\literal".into(),
            },
            s.revision,
        )
        .unwrap();
    let mut row = draft("Roundtrip", "Fictional roundtrip secret!");
    row.favorite = true;
    row.group_id = Some(s.groups[0].id.clone());
    row.expires_at = Some(2000000000000);
    let s = e.save_entry(row, s.revision).unwrap();
    let source = e.entry(&s.entries[0].id).unwrap();
    let s = e
        .save_group(
            Group {
                id: "".into(),
                name: "Empty / Archive\\literal".into(),
            },
            s.revision,
        )
        .unwrap();
    let path = tmp.path().join("transfer.qkx");
    e.export_collection(&path, "Independent export password!")
        .unwrap();
    assert!(e
        .export_collection(&path, "Independent export password!")
        .is_err());
    let bytes = std::fs::read(path).unwrap();
    assert!(!bytes
        .windows(source.password.len())
        .any(|w| w == source.password.as_bytes()));
    assert!(parse_import(&bytes, ImportFormat::Quietkey, Some("wrong"), None).is_err());
    let parsed = parse_import(
        &bytes,
        ImportFormat::Quietkey,
        Some("Independent export password!"),
        None,
    )
    .unwrap();
    let other = tmp.path().join("other");
    let mut target = VaultEngine::open(other).unwrap();
    let initial = create(&mut target);
    let ticket = target.ticket().unwrap();
    let preview = target.stage_import(parsed, ticket).unwrap();
    assert_eq!(preview.valid, 1);
    assert_eq!(preview.new_groups, 2);
    let receipt = target
        .commit_import(&preview.token, DuplicatePolicy::KeepBoth, initial.revision)
        .unwrap();
    let imported = target.entry(&receipt.snapshot.entries[0].id).unwrap();
    assert_eq!(imported.title, source.title);
    assert_eq!(imported.username, source.username);
    assert_eq!(imported.password, source.password);
    assert_eq!(imported.url, source.url);
    assert_eq!(imported.notes, source.notes);
    assert_eq!(imported.favorite, source.favorite);
    assert_eq!(imported.created_at, source.created_at);
    assert_eq!(imported.updated_at, source.updated_at);
    assert_eq!(imported.password_changed_at, source.password_changed_at);
    assert_eq!(imported.expires_at, source.expires_at);
    let mut imported_group_names: Vec<_> =
        receipt.snapshot.groups.iter().map(|g| &g.name).collect();
    let mut source_group_names: Vec<_> = s.groups.iter().map(|g| &g.name).collect();
    imported_group_names.sort();
    source_group_names.sort();
    assert_eq!(imported_group_names, source_group_names);
    assert_eq!(
        receipt
            .snapshot
            .groups
            .iter()
            .find(|g| Some(&g.id) == imported.group_id.as_ref())
            .unwrap()
            .name,
        "Personal / Travel\\literal"
    );
    let mut corrupt = bytes;
    let last = corrupt.len() - 1;
    corrupt[last] ^= 1;
    assert!(parse_import(
        &corrupt,
        ImportFormat::Quietkey,
        Some("Independent export password!"),
        None
    )
    .is_err());
}
#[test]
fn actual_crud_group_reopen_and_redacted_summary() {
    let (tmp, mut e) = setup();
    let s = create(&mut e);
    let s = e
        .save_group(
            Group {
                id: "".into(),
                name: "Fictional Group".into(),
            },
            s.revision,
        )
        .unwrap();
    let mut row = draft("First", "fictional-entry-only");
    row.group_id = Some(s.groups[0].id.clone());
    let s = e.save_entry(row, s.revision).unwrap();
    let id = s.entries[0].id.clone();
    assert!(!serde_json::to_string(&s)
        .unwrap()
        .contains("fictional-entry-only"));
    assert!(!format!("{:?}", e.entry(&id).unwrap()).contains("fictional-entry-only"));
    let s = e.delete_group(s.groups[0].id.clone(), s.revision).unwrap();
    assert!(s.entries[0].group_id.is_none());
    drop(e);
    let mut e = VaultEngine::open(tmp.path().join("vault")).unwrap();
    let job = e.prepare_unlock(PW.into()).unwrap();
    let s = e.finish_open(job.run().unwrap()).unwrap();
    assert_eq!(e.entry(&id).unwrap().password, "fictional-entry-only");
    assert_eq!(e.delete_entry(id, s.revision).unwrap().entries.len(), 0);
}
#[test]
fn stale_unlock_cannot_resurrect_after_atomic_lock() {
    let (_tmp, mut e) = setup();
    create(&mut e);
    e.lock();
    let job = e.prepare_unlock(PW.into()).unwrap();
    let result = job.run().unwrap();
    e.control().request_lock();
    assert_eq!(e.finish_open(result).unwrap_err().code, "CANCELLED");
    assert!(!e.is_unlocked());
}
#[test]
fn wrong_password_and_format_errors_do_not_modify_file() {
    let (tmp, mut e) = setup();
    create(&mut e);
    e.lock();
    let before = std::fs::read(tmp.path().join("vault/vault.qkv")).unwrap();
    let job = e.prepare_unlock("wrong fictional password".into()).unwrap();
    assert!(matches!(job.run(),Err(ref x) if x.code=="AUTH_FAILED"));
    e.cancel_pending();
    assert_eq!(
        before,
        std::fs::read(tmp.path().join("vault/vault.qkv")).unwrap()
    );
    assert!(!e.is_unlocked());
}
#[test]
fn rekey_and_old_backup_restore_are_real_encrypted_files() {
    let (tmp, mut e) = setup();
    create(&mut e);
    let target = tmp.path().join("original.qkv");
    e.backup(&target).unwrap();
    let job = e
        .prepare_rekey(PW.into(), "A different fictional password!".into())
        .unwrap();
    let receipt = e.finish_rekey(job.run().unwrap()).unwrap();
    assert!(receipt.changed && receipt.recovery_rekeyed && receipt.durability_confirmed);
    e.lock();
    let wrong = e.prepare_unlock(PW.into()).unwrap().run();
    assert!(matches!(wrong,Err(ref x) if x.code=="AUTH_FAILED"));
    e.cancel_pending();
    let job = e
        .prepare_unlock("A different fictional password!".into())
        .unwrap();
    e.finish_open(job.run().unwrap()).unwrap();
    let backup = std::fs::read(target).unwrap();
    let job = e.prepare_restore(backup, PW.into()).unwrap();
    e.finish_open(job.run().unwrap()).unwrap();
    e.lock();
    let job = e.prepare_unlock(PW.into()).unwrap();
    e.finish_open(job.run().unwrap()).unwrap();
}
#[test]
fn revision_and_foreign_file_conflicts_leave_memory_unchanged() {
    let (tmp, mut e) = setup();
    let s = create(&mut e);
    let s = e.save_entry(draft("A", "x"), s.revision).unwrap();
    assert_eq!(
        e.save_entry(draft("B", "y"), 0).unwrap_err().code,
        "CONFLICT"
    );
    let path = tmp.path().join("vault/vault.qkv");
    std::fs::write(path, b"external fictional bytes").unwrap();
    assert_eq!(
        e.save_entry(draft("B", "y"), s.revision).unwrap_err().code,
        "CONFLICT"
    );
    assert_eq!(e.snapshot().unwrap().entries.len(), 1);
}
#[test]
fn preview_tokens_are_non_consuming_when_stale_and_commit_is_atomic() {
    let (_tmp, mut e) = setup();
    let s = create(&mut e);
    let csv = b"Title,Username,Password,Group\nA,u,fictional1,G\nA,u,fictional2,G\n";
    let t = e.ticket().unwrap();
    let a = e
        .stage_import(parse_import(csv, ImportFormat::Csv, None, None).unwrap(), t)
        .unwrap();
    let b = e
        .stage_import(parse_import(csv, ImportFormat::Csv, None, None).unwrap(), t)
        .unwrap();
    assert_eq!(b.valid, 2);
    assert_eq!(b.duplicates, 1);
    assert_eq!(
        e.commit_import(&a.token, DuplicatePolicy::Skip, s.revision)
            .err()
            .unwrap()
            .code,
        "CANCELLED"
    );
    assert!(e.cancel_import(Some(&a.token)).is_err());
    let done = e
        .commit_import(&b.token, DuplicatePolicy::Skip, s.revision)
        .unwrap();
    assert_eq!((done.added, done.skipped, done.groups_added), (1, 1, 1));
    assert_eq!(
        e.entry(&done.snapshot.entries[0].id).unwrap().password,
        "fictional1"
    );
}
#[test]
fn overwrite_and_keep_both_have_correct_counts() {
    let (_tmp, mut e) = setup();
    create(&mut e);
    let csv = b"Title,Username,Password\nA,u,fictional1\nA,u,fictional2\n";
    for (policy, count, updated) in [
        (DuplicatePolicy::Overwrite, 1, 1),
        (DuplicatePolicy::KeepBoth, 3, 0),
    ] {
        let t = e.ticket().unwrap();
        let p = e
            .stage_import(parse_import(csv, ImportFormat::Csv, None, None).unwrap(), t)
            .unwrap();
        let c = e.commit_import(&p.token, policy, t.revision).unwrap();
        assert_eq!(c.snapshot.entries.len(), count);
        assert_eq!(c.updated, updated);
    }
}
#[test]
fn named_empty_groups_persist_and_blank_group_is_not_valid() {
    let (tmp, mut e) = setup();
    create(&mut e);
    let p = crate::import::ParsedImport {
        groups: vec![
            vec!["Outer".into()],
            vec!["Outer".into(), "Empty".into()],
            vec![" ".into()],
        ],
        ..Default::default()
    };
    let t = e.ticket().unwrap();
    let p = e.stage_import(p, t).unwrap();
    assert_eq!((p.group_count, p.valid_groups, p.new_groups), (3, 2, 2));
    assert_eq!(p.valid, 0);
    let c = e
        .commit_import(&p.token, DuplicatePolicy::Skip, t.revision)
        .unwrap();
    assert_eq!(c.groups_added, 2);
    let ids: Vec<_> = c.snapshot.groups.iter().map(|g| g.id.clone()).collect();
    drop(e);
    let mut e = VaultEngine::open(tmp.path().join("vault")).unwrap();
    let j = e.prepare_unlock(PW.into()).unwrap();
    let s = e.finish_open(j.run().unwrap()).unwrap();
    assert_eq!(
        s.groups.iter().map(|g| g.id.clone()).collect::<Vec<_>>(),
        ids
    );
}
#[test]
fn invalid_row_does_not_poison_duplicate_preview() {
    let (_tmp, mut e) = setup();
    create(&mut e);
    let mut p = crate::import::ParsedImport::default();
    for path in [vec!["a".repeat(300), "b".repeat(300)], vec!["valid".into()]] {
        p.entries.push(crate::import::ImportEntry {
            metadata: None,
            row: p.entries.len() + 1,
            title: "A".into(),
            username: "u".into(),
            password: Zeroizing::new("fictional".into()),
            url: "".into(),
            notes: "".into(),
            group_path: path,
            expires_at: None,
        });
    }
    p.total = 2;
    let t = e.ticket().unwrap();
    let p = e.stage_import(p, t).unwrap();
    assert_eq!((p.valid, p.duplicates), (1, 0));
    let c = e
        .commit_import(&p.token, DuplicatePolicy::Skip, t.revision)
        .unwrap();
    assert_eq!((c.added, c.skipped), (1, 0));
}
#[test]
fn idle_and_initialize_drop_session() {
    let (_tmp, mut e) = setup();
    create(&mut e);
    e.open.as_mut().unwrap().last_activity = Instant::now() - Duration::from_secs(301);
    assert!(e.enforce_idle());
    assert!(!e.is_unlocked());
    let j = e.prepare_unlock(PW.into()).unwrap();
    e.finish_open(j.run().unwrap()).unwrap();
    assert!(!e.initialize().unwrap().unlocked);
    assert_eq!(e.snapshot().unwrap_err().code, "LOCKED");
}
#[test]
fn review_persist_after_publish_returns_completed_when_final_snapshot_locks() {
    let (tmp, mut e) = setup();
    create(&mut e);
    e.test_lock_before_snapshot = true;
    assert_eq!(
        e.save_entry(draft("Published", "fictional"), 0)
            .unwrap_err()
            .code,
        "COMPLETED_SESSION_CHANGED"
    );
    let bytes = std::fs::read(tmp.path().join("vault/vault.qkv")).unwrap();
    assert_eq!(crypto::decrypt(&bytes, PW).unwrap().0.entries.len(), 1);
    assert!(!e.is_unlocked());
    assert!(e.take_warning().is_some());
}
#[test]
fn review_create_after_publish_returns_completed_when_final_snapshot_locks() {
    let (tmp, mut e) = setup();
    let job = e.prepare_create("Fictional".into(), PW.into()).unwrap();
    e.test_lock_before_snapshot = true;
    assert_eq!(
        e.finish_open(job.run().unwrap()).unwrap_err().code,
        "COMPLETED_SESSION_CHANGED"
    );
    assert!(crypto::decrypt(
        &std::fs::read(tmp.path().join("vault/vault.qkv")).unwrap(),
        PW
    )
    .is_ok());
    assert!(!e.is_unlocked());
}
#[test]
fn review_install_cannot_adopt_an_intervening_lock_generation() {
    let (_tmp, mut e) = setup();
    let job = e.prepare_create("Fictional".into(), PW.into()).unwrap();
    e.test_lock_before_install = true;
    assert_eq!(
        e.finish_open(job.run().unwrap()).unwrap_err().code,
        "COMPLETED_SESSION_CHANGED"
    );
    assert!(!e.is_unlocked());
}
#[test]
fn review_rekey_cannot_adopt_an_intervening_lock_generation() {
    let (tmp, mut e) = setup();
    create(&mut e);
    let job = e
        .prepare_rekey(PW.into(), "Different fictional only!2026".into())
        .unwrap();
    e.test_lock_before_install = true;
    let r = e.finish_rekey(job.run().unwrap()).unwrap();
    assert!(r.changed && r.session_locked);
    assert!(!e.is_unlocked());
    assert!(crypto::decrypt(
        &std::fs::read(tmp.path().join("vault/vault.qkv")).unwrap(),
        "Different fictional only!2026"
    )
    .is_ok());
}
