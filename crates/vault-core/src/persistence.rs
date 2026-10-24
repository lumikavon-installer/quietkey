//! Encrypted-file storage. This module never decrypts or logs vault contents.
//!
//! The process lock coordinates QuietKey writers. Fingerprints detect observed
//! foreign changes; they are not a filesystem compare-and-swap against an active
//! same-permission adversary. A published-but-unflushed write is distinguishable
//! from both an unchanged target and an outcome that cannot be established.
use crate::error::{Result, VaultError};
use fs2::FileExt;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

#[cfg(any(windows, test))]
#[path = "backup_path.rs"]
mod backup_path;
#[cfg(any(windows, test))]
#[path = "windows_persist.rs"]
mod windows_persist;

pub const MAX_VAULT_BYTES: usize = 32 * 1024 * 1024;
pub type Fingerprint = [u8; 32];

/// A receipt is returned only when the candidate bytes were published or can
/// now be observed at the destination. False durability is an explicit warning.
#[derive(Clone, Debug)]
pub struct CommitOutcome {
    pub fingerprint: Fingerprint,
    pub durability_confirmed: bool,
    /// Normal commit: the previous live bytes reached recovery. Rekey: the
    /// independently encrypted replacement recovery reached recovery instead.
    pub recovery_updated: bool,
}

pub struct Store {
    directory: PathBuf,
    live: PathBuf,
    recovery: PathBuf,
    directory_identity: same_file::Handle,
    _lock: File,
}

impl Store {
    pub fn open(directory: impl AsRef<Path>) -> Result<Self> {
        let requested = directory.as_ref();
        if requested.as_os_str().is_empty()
            || requested.parent().is_none()
            || requested.file_name().is_none()
        {
            return Err(invalid("请选择独立的密码库数据目录。"));
        }
        reject_symlink(requested)?;
        fs::create_dir_all(requested).map_err(|_| io_error())?;
        reject_symlink(requested)?;
        if !fs::symlink_metadata(requested)
            .map_err(|_| io_error())?
            .is_dir()
        {
            return Err(invalid("密码库目录必须是普通目录。"));
        }
        set_private_directory(requested)?;
        let directory = fs::canonicalize(requested).map_err(|_| io_error())?;
        let directory_identity = directory_handle(&directory)?;
        let live = directory.join("vault.qkv");
        let recovery = directory.join("vault.qkv.recovery");
        let lock_path = directory.join("vault.qkv.lock");
        reject_symlink(&live)?;
        reject_symlink(&recovery)?;
        reject_symlink(&lock_path)?;
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
        }
        let lock = options.open(lock_path).map_err(|_| io_error())?;
        if !lock.metadata().map_err(|_| io_error())?.is_file() {
            return Err(invalid("进程锁必须是普通文件。"));
        }
        set_private_file(&lock)?;
        lock.try_lock_exclusive().map_err(|_| {
            VaultError::new("BUSY", "另一个 QuietKey 实例正在使用此密码库，请先关闭它。")
        })?;
        Ok(Self {
            directory,
            live,
            recovery,
            directory_identity,
            _lock: lock,
        })
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }
    pub fn path(&self) -> &Path {
        &self.live
    }
    pub fn load(&self) -> Result<Option<Vec<u8>>> {
        self.check_directory()?;
        read_optional(&self.live)
    }
    pub fn load_recovery(&self) -> Result<Option<Vec<u8>>> {
        self.check_directory()?;
        read_optional(&self.recovery)
    }

    /// Save previous encrypted live bytes to recovery before replacing live.
    /// Creation uses a final no-clobber operation, never an exists-then-replace.
    pub fn commit(&mut self, bytes: &[u8], expected: Option<Fingerprint>) -> Result<CommitOutcome> {
        check_size(bytes)?;
        self.check_directory()?;
        let previous = self.checked_previous(expected)?;
        // Prepare the candidate before changing even the recovery file. A full
        // disk or failed candidate sync must preserve the prior recovery too.
        let candidate = prepare_bytes(&self.live, bytes)?;
        let mut recovery_updated = false;
        if let Some(old) = &previous {
            // A failed or uncertain recovery preparation must not touch live.
            match publish_bytes(&self.recovery, old, true, None) {
                Ok(Published { durable: true }) => recovery_updated = true,
                _ => {
                    return Err(VaultError::new(
                        "IO",
                        "恢复副本未能确认保存，主密码库尚未执行本次替换。请保留已有文件后重试。",
                    ))
                }
            }
        }
        let published = publish_prepared(
            candidate,
            &self.live,
            bytes,
            previous.is_some(),
            Some(expected),
        )?;
        Ok(CommitOutcome {
            fingerprint: fingerprint(bytes),
            durability_confirmed: published.durable,
            recovery_updated,
        })
    }

    /// Rotate live first. Once live is published, recovery failure is reported
    /// in the receipt rather than pretending the password rotation rolled back.
    /// The caller encrypts both payloads independently with the new key.
    pub fn commit_rekeyed(
        &mut self,
        bytes: &[u8],
        recovery_bytes: &[u8],
        expected: Fingerprint,
    ) -> Result<CommitOutcome> {
        check_size(bytes)?;
        check_size(recovery_bytes)?;
        self.check_directory()?;
        self.checked_previous(Some(expected))?;
        let live = publish_bytes(&self.live, bytes, true, Some(Some(expected)))?;
        let recovery_updated = live.durable
            && matches!(
                publish_bytes(&self.recovery, recovery_bytes, true, None),
                Ok(Published { durable: true })
            );
        Ok(CommitOutcome {
            fingerprint: fingerprint(bytes),
            durability_confirmed: live.durable,
            recovery_updated,
        })
    }

    /// Back up exactly the current encrypted live bytes to a new external name.
    /// No existing destination, including a hard link, can be overwritten.
    pub fn backup(&self, bytes: &[u8], target: &Path) -> Result<()> {
        self.export_encrypted(bytes, target, fingerprint(bytes))
    }
    /// Publish a new encrypted export while checking the current vault fingerprint.
    pub fn export_encrypted(
        &self,
        bytes: &[u8],
        target: &Path,
        expected: Fingerprint,
    ) -> Result<()> {
        check_size(bytes)?;
        self.check_directory()?;
        self.checked_previous(Some(expected))?;
        #[cfg(windows)]
        backup_path::validate(target)?;
        reject_symlink(target)?;
        let name = target
            .file_name()
            .ok_or_else(|| invalid("请选择备份文件的新文件名。"))?;
        let parent = target
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let parent = fs::canonicalize(parent).map_err(|_| invalid("请选择现有的备份目录。"))?;
        let parent_identity = directory_handle(&parent)?;
        // Walking native identities catches vault descendants even when their
        // spelling differs (case, junction or other canonical aliases).
        for ancestor in parent.ancestors() {
            if directory_handle(ancestor)? == self.directory_identity {
                return Err(invalid("请将备份保存在密码库数据目录树之外。"));
            }
        }
        #[cfg(windows)]
        backup_path::validate_local_volume(&parent)?;
        let destination = parent.join(name);
        reject_symlink(&destination)?;
        if fs::symlink_metadata(&destination).is_ok() {
            return Err(backup_exists());
        }
        // Revalidate the live bytes after resolving and inspecting the target.
        self.checked_previous(Some(expected))?;
        let result = publish_bytes(&destination, bytes, false, None);
        // Retain this directory handle until publication has finished.
        drop(parent_identity);
        match result {
            Ok(Published { durable: true }) => Ok(()),
            Ok(_) => Err(backup_uncertain()),
            Err(error)
                if error.code == "PERSISTENCE_UNKNOWN" || error.code == "PERSISTENCE_UNCERTAIN" =>
            {
                Err(backup_uncertain())
            }
            Err(error) => Err(error),
        }
    }

    fn checked_previous(&self, expected: Option<Fingerprint>) -> Result<Option<Vec<u8>>> {
        let previous = self.load()?;
        match (&previous, expected) {
            (Some(bytes), Some(hash)) if fingerprint(bytes) == hash => Ok(previous),
            (None, None) => Ok(None),
            _ => Err(conflict()),
        }
    }
    fn check_directory(&self) -> Result<()> {
        reject_symlink(&self.directory)?;
        if directory_handle(&self.directory)? != self.directory_identity {
            return Err(conflict());
        }
        Ok(())
    }
}

pub fn fingerprint(bytes: &[u8]) -> Fingerprint {
    Sha256::digest(bytes).into()
}

pub fn read_encrypted_file(path: &Path) -> Result<Vec<u8>> {
    read_optional(path)?.ok_or_else(|| VaultError::new("NOT_FOUND", "找不到加密密码库文件。"))
}

fn read_optional(path: &Path) -> Result<Option<Vec<u8>>> {
    reject_symlink(path)?;
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = match options.open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(io_error()),
    };
    let metadata = file.metadata().map_err(|_| io_error())?;
    if !metadata.is_file() {
        return Err(invalid("密码库文件必须是普通文件。"));
    }
    if metadata.len() > MAX_VAULT_BYTES as u64 {
        return Err(limit_error());
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(MAX_VAULT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| io_error())?;
    check_size(&bytes)?;
    Ok(Some(bytes))
}

struct Published {
    durable: bool,
}

/// expected=None skips live fingerprint validation (recovery and backup).
/// expected=Some(None) requires absent live; Some(Some(hash)) requires that hash.
fn publish_bytes(
    path: &Path,
    bytes: &[u8],
    overwrite: bool,
    expected: Option<Option<Fingerprint>>,
) -> Result<Published> {
    let temporary = prepare_bytes(path, bytes)?;
    publish_prepared(temporary, path, bytes, overwrite, expected)
}

fn prepare_bytes(path: &Path, bytes: &[u8]) -> Result<NamedTempFile> {
    check_size(bytes)?;
    reject_symlink(path)?;
    let parent = path.parent().ok_or_else(io_error)?;
    let mut temporary = NamedTempFile::new_in(parent).map_err(|_| io_error())?;
    set_private_file(temporary.as_file())?;
    fault(Stage::BeforeWrite)?;
    temporary.write_all(bytes).map_err(|_| io_error())?;
    fault(Stage::BeforeSync)?;
    temporary.as_file().sync_all().map_err(|_| io_error())?;
    Ok(temporary)
}

fn publish_prepared(
    temporary: NamedTempFile,
    path: &Path,
    bytes: &[u8],
    overwrite: bool,
    expected: Option<Option<Fingerprint>>,
) -> Result<Published> {
    #[cfg(not(windows))]
    let _ = bytes;
    reject_symlink(path)?;
    #[cfg(unix)]
    let parent = path.parent().ok_or_else(io_error)?;
    fault(Stage::BeforePublish)?;
    if let Some(expected) = expected {
        let actual = read_optional(path)?.as_deref().map(fingerprint);
        if actual != expected {
            return Err(conflict());
        }
    }
    #[cfg(windows)]
    match windows_persist::publish(temporary, path, overwrite) {
        Ok(()) => {}
        Err(windows_persist::PublishError::AlreadyExists) => return Err(backup_exists()),
        Err(windows_persist::PublishError::BeforePublish) => return Err(io_error()),
        Err(windows_persist::PublishError::Unknown) => {
            return resolve_unknown_publication(path, bytes);
        }
    }
    #[cfg(not(windows))]
    {
        if overwrite {
            temporary.persist(path).map_err(|_| io_error())?;
        } else {
            temporary.persist_noclobber(path).map_err(|error| {
                if error.error.kind() == std::io::ErrorKind::AlreadyExists {
                    backup_exists()
                } else {
                    io_error()
                }
            })?;
        }
    }
    if fault(Stage::AfterPublish).is_err() {
        return Ok(Published { durable: false });
    }
    #[cfg(unix)]
    if File::open(parent)
        .and_then(|directory| directory.sync_all())
        .is_err()
    {
        return Ok(Published { durable: false });
    }
    Ok(Published { durable: true })
}

#[cfg(any(windows, test))]
fn resolve_unknown_publication(path: &Path, candidate: &[u8]) -> Result<Published> {
    match read_optional(path) {
        Ok(Some(observed)) if observed == candidate => Ok(Published { durable: false }),
        _ => Err(persistence_unknown()),
    }
}

fn reject_symlink(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            Err(invalid("密码库和备份文件不能是符号链接。"))
        }
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(io_error()),
    }
}
fn directory_handle(path: &Path) -> Result<same_file::Handle> {
    let handle = same_file::Handle::from_path(path).map_err(|_| io_error())?;
    if !handle
        .as_file()
        .metadata()
        .map_err(|_| io_error())?
        .is_dir()
    {
        return Err(invalid("请选择现有的普通目录。"));
    }
    Ok(handle)
}
fn set_private_directory(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).map_err(|_| io_error())?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}
fn set_private_file(file: &File) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(0o600))
            .map_err(|_| io_error())?;
    }
    #[cfg(not(unix))]
    let _ = file;
    Ok(())
}
fn check_size(bytes: &[u8]) -> Result<()> {
    if bytes.len() > MAX_VAULT_BYTES {
        Err(limit_error())
    } else {
        Ok(())
    }
}
fn io_error() -> VaultError {
    VaultError::new(
        "IO",
        "无法完成本地文件操作，请保留已有文件并检查目录权限和磁盘空间。",
    )
}
fn invalid(message: &str) -> VaultError {
    VaultError::new("INVALID_PATH", message)
}
fn conflict() -> VaultError {
    VaultError::new(
        "CONFLICT",
        "密码库已被其他操作更改，请锁定后重新打开核对，当前更改未覆盖该文件。",
    )
}
fn limit_error() -> VaultError {
    VaultError::new("RESOURCE_LIMIT", "文件超过 32 MiB 限制。")
}
fn backup_exists() -> VaultError {
    VaultError::new(
        "ALREADY_EXISTS",
        "目标文件已存在；为保护已有文件，请选择新的文件名。",
    )
}
#[cfg(any(windows, test))]
fn persistence_unknown() -> VaultError {
    VaultError::new(
        "PERSISTENCE_UNKNOWN",
        "无法确认密码库是否已完成本次替换。请锁定后重新打开核对，并保留已有恢复副本。",
    )
}
fn backup_uncertain() -> VaultError {
    VaultError::new(
        "BACKUP_UNCERTAIN",
        "备份可能已创建，但系统未确认完整保存。请保留现有文件，核对后另选新文件名备份。",
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    BeforeWrite,
    BeforeSync,
    BeforePublish,
    AfterPublish,
}
#[cfg(not(test))]
fn fault(_: Stage) -> Result<()> {
    Ok(())
}
#[cfg(test)]
thread_local! { static FAILURE: std::cell::RefCell<Option<(Stage, usize)>> = const { std::cell::RefCell::new(None) }; }
#[cfg(test)]
fn fault(stage: Stage) -> Result<()> {
    FAILURE.with(|failure| {
        let mut failure = failure.borrow_mut();
        if let Some((wanted, skip)) = failure.as_mut() {
            if stage == *wanted {
                if *skip == 0 {
                    *failure = None;
                    return Err(io_error());
                }
                *skip -= 1;
            }
        }
        Ok(())
    })
}
#[cfg(test)]
fn fail_at(stage: Stage, skip: usize) {
    FAILURE.with(|failure| *failure.borrow_mut() = Some((stage, skip)));
}

#[cfg(test)]
mod tests {
    use super::*;
    fn setup() -> (tempfile::TempDir, Store) {
        let root = tempfile::tempdir().unwrap();
        let store = Store::open(root.path().join("private-vault")).unwrap();
        (root, store)
    }
    fn seed(store: &mut Store) -> Fingerprint {
        store
            .commit(b"synthetic-encrypted-version-one", None)
            .unwrap()
            .fingerprint
    }
    fn temp_names(directory: &Path) -> Vec<PathBuf> {
        fs::read_dir(directory)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.file_name().unwrap().to_string_lossy().starts_with(".tmp"))
            .collect()
    }

    #[test]
    fn create_update_and_recovery_have_exact_bytes() {
        let (_root, mut store) = setup();
        assert_eq!(store.load().unwrap(), None);
        let old = seed(&mut store);
        let receipt = store
            .commit(b"synthetic-encrypted-version-two", Some(old))
            .unwrap();
        assert!(receipt.durability_confirmed);
        assert!(receipt.recovery_updated);
        assert_eq!(
            store.load().unwrap().unwrap(),
            b"synthetic-encrypted-version-two"
        );
        assert_eq!(
            store.load_recovery().unwrap().unwrap(),
            b"synthetic-encrypted-version-one"
        );
    }
    #[test]
    fn process_lock_blocks_second_store_until_drop() {
        let (_root, store) = setup();
        let directory = store.directory().to_owned();
        assert_eq!(Store::open(&directory).err().unwrap().code, "BUSY");
        drop(store);
        assert!(Store::open(directory).is_ok());
    }
    #[test]
    fn unexpected_existing_live_is_never_initialized_over() {
        let (_root, mut store) = setup();
        fs::write(store.path(), b"foreign encrypted bytes").unwrap();
        assert_eq!(store.commit(b"new", None).unwrap_err().code, "CONFLICT");
        assert_eq!(fs::read(store.path()).unwrap(), b"foreign encrypted bytes");
        assert!(!store.recovery.exists());
    }
    #[test]
    fn foreign_change_blocks_commit_without_mutating_recovery() {
        let (_root, mut store) = setup();
        let hash = seed(&mut store);
        fs::write(&store.recovery, b"recovery sentinel").unwrap();
        fs::write(store.path(), b"foreign bytes").unwrap();
        assert_eq!(
            store.commit(b"candidate", Some(hash)).unwrap_err().code,
            "CONFLICT"
        );
        assert_eq!(fs::read(store.path()).unwrap(), b"foreign bytes");
        assert_eq!(fs::read(&store.recovery).unwrap(), b"recovery sentinel");
    }
    #[test]
    fn prepublication_failures_preserve_live_and_clean_temporary_files() {
        for stage in [Stage::BeforeWrite, Stage::BeforeSync, Stage::BeforePublish] {
            let (_root, mut store) = setup();
            let hash = seed(&mut store);
            // Candidate preparation occurs first. Publication occurs after
            // recovery, so skip only the recovery's publication hook.
            fail_at(stage, usize::from(stage == Stage::BeforePublish));
            assert_eq!(
                store.commit(b"candidate", Some(hash)).unwrap_err().code,
                "IO"
            );
            assert_eq!(
                store.load().unwrap().unwrap(),
                b"synthetic-encrypted-version-one"
            );
            assert!(temp_names(store.directory()).is_empty());
        }
    }
    #[test]
    fn failed_candidate_preparation_preserves_previous_recovery() {
        for stage in [Stage::BeforeWrite, Stage::BeforeSync] {
            let (_root, mut store) = setup();
            let hash = seed(&mut store);
            fs::write(&store.recovery, b"previous recovery sentinel").unwrap();
            fail_at(stage, 0);
            assert_eq!(
                store.commit(b"candidate", Some(hash)).unwrap_err().code,
                "IO"
            );
            assert_eq!(
                store.load().unwrap().unwrap(),
                b"synthetic-encrypted-version-one"
            );
            assert_eq!(
                store.load_recovery().unwrap().unwrap(),
                b"previous recovery sentinel"
            );
            assert!(temp_names(store.directory()).is_empty());
        }
    }
    #[test]
    fn failed_recovery_never_starts_live_publication() {
        let (_root, mut store) = setup();
        let hash = seed(&mut store);
        fail_at(Stage::BeforePublish, 0);
        assert_eq!(
            store.commit(b"candidate", Some(hash)).unwrap_err().code,
            "IO"
        );
        assert_eq!(
            store.load().unwrap().unwrap(),
            b"synthetic-encrypted-version-one"
        );
        assert!(!store.recovery.exists());
    }
    #[test]
    fn uncertain_recovery_stops_before_live() {
        let (_root, mut store) = setup();
        let hash = seed(&mut store);
        fail_at(Stage::AfterPublish, 0);
        assert_eq!(
            store.commit(b"candidate", Some(hash)).unwrap_err().code,
            "IO"
        );
        assert_eq!(
            store.load().unwrap().unwrap(),
            b"synthetic-encrypted-version-one"
        );
        assert_eq!(
            store.load_recovery().unwrap().unwrap(),
            b"synthetic-encrypted-version-one"
        );
    }
    #[test]
    fn postpublication_failure_returns_changed_but_uncertain_receipt() {
        let (_root, mut store) = setup();
        let hash = seed(&mut store);
        fail_at(Stage::AfterPublish, 1);
        let receipt = store.commit(b"published candidate", Some(hash)).unwrap();
        assert!(!receipt.durability_confirmed);
        assert_eq!(receipt.fingerprint, fingerprint(b"published candidate"));
        assert_eq!(store.load().unwrap().unwrap(), b"published candidate");
        assert!(temp_names(store.directory()).is_empty());
    }
    #[test]
    fn rekey_live_failure_preserves_old_live_and_recovery() {
        let (_root, mut store) = setup();
        let hash = seed(&mut store);
        fs::write(&store.recovery, b"old encrypted recovery").unwrap();
        fail_at(Stage::BeforePublish, 0);
        assert!(store
            .commit_rekeyed(b"new live", b"new recovery", hash)
            .is_err());
        assert_eq!(
            store.load().unwrap().unwrap(),
            b"synthetic-encrypted-version-one"
        );
        assert_eq!(
            store.load_recovery().unwrap().unwrap(),
            b"old encrypted recovery"
        );
    }
    #[test]
    fn rekey_recovery_failure_returns_live_success_with_warning() {
        let (_root, mut store) = setup();
        let hash = seed(&mut store);
        fs::write(&store.recovery, b"old encrypted recovery").unwrap();
        fail_at(Stage::BeforePublish, 1);
        let receipt = store
            .commit_rekeyed(b"new live", b"new recovery", hash)
            .unwrap();
        assert!(receipt.durability_confirmed);
        assert!(!receipt.recovery_updated);
        assert_eq!(store.load().unwrap().unwrap(), b"new live");
        assert_eq!(
            store.load_recovery().unwrap().unwrap(),
            b"old encrypted recovery"
        );
    }
    #[test]
    fn uncertain_rekey_live_does_not_update_recovery() {
        let (_root, mut store) = setup();
        let hash = seed(&mut store);
        fs::write(&store.recovery, b"old encrypted recovery").unwrap();
        fail_at(Stage::AfterPublish, 0);
        let receipt = store
            .commit_rekeyed(b"new live", b"new recovery", hash)
            .unwrap();
        assert!(!receipt.durability_confirmed);
        assert!(!receipt.recovery_updated);
        assert_eq!(store.load().unwrap().unwrap(), b"new live");
        assert_eq!(
            store.load_recovery().unwrap().unwrap(),
            b"old encrypted recovery"
        );
    }
    #[test]
    fn successful_rekey_changes_both_owned_files_and_leaves_external_backup() {
        let (root, mut store) = setup();
        let hash = seed(&mut store);
        let external = root.path().join("external.qkv");
        store
            .backup(b"synthetic-encrypted-version-one", &external)
            .unwrap();
        let receipt = store
            .commit_rekeyed(b"new live", b"new recovery", hash)
            .unwrap();
        assert!(receipt.durability_confirmed);
        assert!(receipt.recovery_updated);
        assert_eq!(store.load().unwrap().unwrap(), b"new live");
        assert_eq!(store.load_recovery().unwrap().unwrap(), b"new recovery");
        assert_eq!(
            fs::read(external).unwrap(),
            b"synthetic-encrypted-version-one"
        );
    }
    #[test]
    fn backup_refuses_vault_directory_and_its_descendants() {
        let (_root, mut store) = setup();
        seed(&mut store);
        let nested = store.directory().join("nested");
        fs::create_dir(&nested).unwrap();
        for target in [store.directory().join("copy.qkv"), nested.join("copy.qkv")] {
            assert_eq!(
                store
                    .backup(b"synthetic-encrypted-version-one", &target)
                    .unwrap_err()
                    .code,
                "INVALID_PATH"
            );
            assert!(!target.exists());
        }
    }
    #[test]
    fn backup_is_exact_ciphertext_and_never_overwrites() {
        let (root, mut store) = setup();
        seed(&mut store);
        let target = root.path().join("external.qkv");
        store
            .backup(b"synthetic-encrypted-version-one", &target)
            .unwrap();
        assert_eq!(
            fs::read(&target).unwrap(),
            b"synthetic-encrypted-version-one"
        );
        assert_eq!(
            store
                .backup(b"synthetic-encrypted-version-one", &target)
                .unwrap_err()
                .code,
            "ALREADY_EXISTS"
        );
        assert_eq!(
            fs::read(target).unwrap(),
            b"synthetic-encrypted-version-one"
        );
    }
    #[test]
    fn final_no_clobber_operation_handles_late_existing_target() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("late-target.qkv");
        fs::write(&target, b"unexpected existing content").unwrap();
        let error = publish_bytes(&target, b"candidate", false, None)
            .err()
            .unwrap();
        assert_eq!(error.code, "ALREADY_EXISTS");
        assert_eq!(fs::read(&target).unwrap(), b"unexpected existing content");
        assert!(temp_names(root.path()).is_empty());
    }
    #[test]
    fn backup_foreign_change_is_a_conflict() {
        let (root, mut store) = setup();
        seed(&mut store);
        fs::write(store.path(), b"foreign").unwrap();
        let target = root.path().join("copy.qkv");
        assert_eq!(
            store
                .backup(b"synthetic-encrypted-version-one", &target)
                .unwrap_err()
                .code,
            "CONFLICT"
        );
        assert!(!target.exists());
    }
    #[test]
    fn backup_after_publish_failure_is_explicit_and_keeps_file() {
        let (root, mut store) = setup();
        seed(&mut store);
        let target = root.path().join("copy.qkv");
        fail_at(Stage::AfterPublish, 0);
        assert_eq!(
            store
                .backup(b"synthetic-encrypted-version-one", &target)
                .unwrap_err()
                .code,
            "BACKUP_UNCERTAIN"
        );
        assert_eq!(
            fs::read(target).unwrap(),
            b"synthetic-encrypted-version-one"
        );
    }
    #[test]
    fn unknown_publication_requires_exact_observed_candidate_bytes() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("candidate.qkv");
        assert_eq!(
            resolve_unknown_publication(&path, b"candidate")
                .err()
                .unwrap()
                .code,
            "PERSISTENCE_UNKNOWN"
        );
        fs::write(&path, b"different content").unwrap();
        assert_eq!(
            resolve_unknown_publication(&path, b"candidate")
                .err()
                .unwrap()
                .code,
            "PERSISTENCE_UNKNOWN"
        );
        fs::write(&path, b"candidate").unwrap();
        assert!(
            !resolve_unknown_publication(&path, b"candidate")
                .unwrap()
                .durable
        );
        assert_eq!(
            resolve_unknown_publication(root.path(), b"candidate")
                .err()
                .unwrap()
                .code,
            "PERSISTENCE_UNKNOWN"
        );
    }
    #[test]
    fn bounded_reader_refuses_oversized_sparse_file() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("oversized.qkv");
        File::create(&path)
            .unwrap()
            .set_len(MAX_VAULT_BYTES as u64 + 1)
            .unwrap();
        assert_eq!(
            read_encrypted_file(&path).unwrap_err().code,
            "RESOURCE_LIMIT"
        );
        assert_eq!(
            read_encrypted_file(&root.path().join("missing"))
                .unwrap_err()
                .code,
            "NOT_FOUND"
        );
    }
    #[test]
    fn reader_refuses_directory_instead_of_reading_it() {
        let root = tempfile::tempdir().unwrap();
        assert!(read_encrypted_file(root.path()).is_err());
    }
    #[cfg(unix)]
    #[test]
    fn unix_private_modes_and_symlink_backup_aliases() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let (root, mut store) = setup();
        seed(&mut store);
        assert_eq!(
            fs::metadata(store.directory())
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
        assert_eq!(
            fs::metadata(store.path()).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let alias = root.path().join("alias");
        symlink(store.directory(), &alias).unwrap();
        assert_eq!(
            store
                .backup(b"synthetic-encrypted-version-one", &alias.join("copy.qkv"))
                .unwrap_err()
                .code,
            "INVALID_PATH"
        );
        let target = root.path().join("hardlink.qkv");
        fs::hard_link(store.path(), &target).unwrap();
        assert_eq!(
            store
                .backup(b"synthetic-encrypted-version-one", &target)
                .unwrap_err()
                .code,
            "ALREADY_EXISTS"
        );
        assert_eq!(
            store.load().unwrap().unwrap(),
            b"synthetic-encrypted-version-one"
        );
    }
    #[cfg(unix)]
    #[test]
    fn unix_reader_refuses_symlinks_and_fifo_without_blocking() {
        use std::os::unix::fs::symlink;
        let root = tempfile::tempdir().unwrap();
        let plain = root.path().join("plain.qkv");
        fs::write(&plain, b"synthetic").unwrap();
        let link = root.path().join("link.qkv");
        symlink(&plain, &link).unwrap();
        assert_eq!(read_encrypted_file(&link).unwrap_err().code, "INVALID_PATH");
        use std::os::unix::ffi::OsStrExt;
        let fifo = root.path().join("fifo.qkv");
        let fifo_c = std::ffi::CString::new(fifo.as_os_str().as_bytes()).unwrap();
        // SAFETY: a valid NUL-terminated path in this test's own fresh directory.
        assert_eq!(unsafe { libc::mkfifo(fifo_c.as_ptr(), 0o600) }, 0);
        assert_eq!(read_encrypted_file(&fifo).unwrap_err().code, "INVALID_PATH");
    }
}
