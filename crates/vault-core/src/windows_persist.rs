//! Synchronous same-directory Windows publication, without copying or reboot
//! scheduling. API success is not empirical proof of power-loss persistence.
//! https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-movefileexw

#[derive(Debug, PartialEq, Eq)]
pub(super) enum PublishError {
    AlreadyExists,
    BeforePublish,
    Unknown,
}
const WRITE_THROUGH: u32 = 0x8;
const REPLACE_EXISTING: u32 = 0x1;
fn flags(overwrite: bool) -> u32 {
    WRITE_THROUGH | if overwrite { REPLACE_EXISTING } else { 0 }
}
fn classify(code: Option<i32>, overwrite: bool, source_retained: bool) -> PublishError {
    if !overwrite && source_retained && matches!(code, Some(80 | 183)) {
        PublishError::AlreadyExists
    } else {
        PublishError::Unknown
    }
}
fn wide(units: impl IntoIterator<Item = u16>) -> std::io::Result<Vec<u16>> {
    let mut result = Vec::new();
    for unit in units {
        if unit == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "embedded NUL",
            ));
        }
        result.push(unit);
    }
    result.push(0);
    Ok(result)
}

#[cfg(windows)]
pub(super) fn publish(
    mut temporary: tempfile::NamedTempFile,
    target: &std::path::Path,
    overwrite: bool,
) -> Result<(), PublishError> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, SetFileAttributesW, FILE_ATTRIBUTE_NORMAL,
    };
    const _: () =
        assert!(WRITE_THROUGH == windows_sys::Win32::Storage::FileSystem::MOVEFILE_WRITE_THROUGH);
    const _: () = assert!(
        REPLACE_EXISTING == windows_sys::Win32::Storage::FileSystem::MOVEFILE_REPLACE_EXISTING
    );
    let before = |_| PublishError::BeforePublish;
    // Preserve every OsStr code unit; never lossy-convert or invent a namespace.
    let source = wide(temporary.path().as_os_str().encode_wide()).map_err(before)?;
    let destination = wide(target.as_os_str().encode_wide()).map_err(before)?;
    if temporary.path() == target || target.file_name().is_none() {
        return Err(PublishError::BeforePublish);
    }
    let source_directory = same_file::Handle::from_path(
        temporary
            .path()
            .parent()
            .ok_or(PublishError::BeforePublish)?,
    )
    .map_err(before)?;
    let target_directory =
        same_file::Handle::from_path(target.parent().ok_or(PublishError::BeforePublish)?)
            .map_err(before)?;
    if source_directory != target_directory {
        return Err(PublishError::BeforePublish);
    }
    let original = same_file::Handle::from_file(temporary.as_file().try_clone().map_err(before)?)
        .map_err(before)?;
    // tempfile itself uses this operation to clear FILE_ATTRIBUTE_TEMPORARY.
    // It does not change the security descriptor. Buffers are owned and contain
    // exactly one trailing NUL; the Win32 call cannot outlive those buffers.
    if unsafe { SetFileAttributesW(source.as_ptr(), FILE_ATTRIBUTE_NORMAL) } == 0 {
        return Err(PublishError::BeforePublish);
    }
    temporary.as_file().sync_all().map_err(before)?;
    // SAFETY: the validated UTF-16 buffers remain live during the synchronous
    // call. Flags contain no COPY_ALLOWED or DELAY_UNTIL_REBOOT option.
    if unsafe { MoveFileExW(source.as_ptr(), destination.as_ptr(), flags(overwrite)) } != 0 {
        // Never delete a successor file that reused the old temporary name.
        temporary.disable_cleanup(true);
        return Ok(());
    }
    let error = std::io::Error::last_os_error();
    let retained = same_file::Handle::from_path(temporary.path())
        .map(|current| current == original)
        .unwrap_or(false);
    if !retained {
        temporary.disable_cleanup(true);
    }
    // Failure is not a rollback receipt. The caller must inspect target bytes
    // before returning a known-published receipt or an unknown-state error.
    Err(classify(error.raw_os_error(), overwrite, retained))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn flags_are_write_through_never_copy_or_delay() {
        assert_eq!(flags(false), 8);
        assert_eq!(flags(true), 9);
        for overwrite in [false, true] {
            assert_eq!(flags(overwrite) & 6, 0);
        }
    }
    #[test]
    fn nul_rejected_surrogates_preserved() {
        assert_eq!(
            wide([65, 0, 66]).map_err(|_| PublishError::BeforePublish),
            Err(PublishError::BeforePublish)
        );
        assert_eq!(wide([0xd800, 0x4e2d]).unwrap(), vec![0xd800, 0x4e2d, 0]);
    }
    #[test]
    fn failed_move_never_claims_rollback() {
        for code in [80, 183] {
            assert_eq!(
                classify(Some(code), false, true),
                PublishError::AlreadyExists
            );
            assert_eq!(classify(Some(code), false, false), PublishError::Unknown);
            assert_eq!(classify(Some(code), true, true), PublishError::Unknown);
        }
        for code in [2, 3, 5, 17, 32, 112, 1117] {
            assert_eq!(classify(Some(code), false, true), PublishError::Unknown);
        }
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;
    use std::{io::Write, os::windows::fs::MetadataExt};
    fn ready(directory: &std::path::Path) -> tempfile::NamedTempFile {
        let mut temporary = tempfile::NamedTempFile::new_in(directory).unwrap();
        temporary
            .write_all(b"synthetic Windows encrypted payload")
            .unwrap();
        temporary.as_file().sync_all().unwrap();
        temporary
    }
    #[test]
    fn native_success_removes_temporary_hint_and_source() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("中文-🔐.qkv");
        let temporary = ready(root.path());
        let source = temporary.path().to_owned();
        publish(temporary, &target, false).unwrap();
        assert!(!source.exists());
        assert_eq!(
            std::fs::read(&target).unwrap(),
            b"synthetic Windows encrypted payload"
        );
        assert_eq!(
            std::fs::metadata(&target).unwrap().file_attributes()
                & windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_TEMPORARY,
            0
        );
    }
    #[test]
    fn native_no_clobber_cleans_only_source() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("existing.qkv");
        std::fs::write(&target, b"keep existing bytes").unwrap();
        let temporary = ready(root.path());
        let source = temporary.path().to_owned();
        assert_eq!(
            publish(temporary, &target, false),
            Err(PublishError::AlreadyExists)
        );
        assert!(!source.exists());
        assert_eq!(std::fs::read(target).unwrap(), b"keep existing bytes");
    }
    #[test]
    fn native_cross_directory_refused_before_publish() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let temporary = ready(a.path());
        let source = temporary.path().to_owned();
        let target = b.path().join("candidate.qkv");
        assert_eq!(
            publish(temporary, &target, false),
            Err(PublishError::BeforePublish)
        );
        assert!(!source.exists());
        assert!(!target.exists());
    }
}
