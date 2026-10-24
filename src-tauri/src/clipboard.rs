//! Session-agnostic, bounded ownership tracking for best-effort clipboard cleanup.
//!
//! The application service must validate the current unlocked session before every
//! `copy`. Call `clear_owned` on lock and orderly exit, and surface cleanup errors.
//! Read/clear are separate OS operations; this is not atomic compare-and-clear.

use quietkey_core::error::{Result, VaultError};
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

const MAX_COPY_BYTES: usize = 65_536;
const MIN_TTL: Duration = Duration::from_secs(5);
const MAX_TTL: Duration = Duration::from_secs(120);
const RETRY_DELAY: Duration = Duration::from_secs(1);

/// A write error may be reported after the clipboard has already been changed.
/// Implementations must not log text or include it in their errors.
pub trait ClipboardBackend: Send {
    fn write(&mut self, text: &str) -> Result<()>;
    fn read(&mut self) -> Result<String>;
    fn clear(&mut self) -> Result<()>;
}

impl<T: ClipboardBackend + ?Sized> ClipboardBackend for Box<T> {
    fn write(&mut self, text: &str) -> Result<()> {
        (**self).write(text)
    }
    fn read(&mut self) -> Result<String> {
        (**self).read()
    }
    fn clear(&mut self) -> Result<()> {
        (**self).clear()
    }
}

struct Lease {
    digest: [u8; 32],
    // A failed write may leave either the new value or the previous owned value.
    // No additional plaintext is retained by the ownership tracker.
    alternate_digest: Option<[u8; 32]>,
    uncertain_write: bool,
    deadline: Instant,
    generation: u64,
}

/// Owns one backend and at most two candidate hashes, regardless of retry count.
/// Serialize access in the application service; no background thread is spawned.
pub struct OwnedClipboard<B: ClipboardBackend> {
    backend: B,
    lease: Option<Lease>,
    generation: u64,
}

impl<B: ClipboardBackend> OwnedClipboard<B> {
    /// Construction never accesses the clipboard.
    pub fn new(backend: B) -> Self {
        Self {
            backend,
            lease: None,
            generation: 0,
        }
    }

    /// Takes ownership of the transient input so it is zeroized on every return.
    /// The caller must authenticate the current session before invoking this.
    pub fn copy(&mut self, text: Zeroizing<String>, ttl: Duration) -> Result<()> {
        if text.len() > MAX_COPY_BYTES || !(MIN_TTL..=MAX_TTL).contains(&ttl) {
            return Err(VaultError::new(
                "INVALID_INPUT",
                "复制内容或清除时间超出限制。",
            ));
        }
        if self
            .lease
            .as_ref()
            .is_some_and(|lease| lease.uncertain_write)
        {
            // One cleanup attempt, never a retry loop. An unresolved result
            // prevents another write and bounds the candidate set to two hashes.
            self.clear_owned()?;
        }
        let alternate_digest = self
            .lease
            .as_ref()
            .filter(|lease| lease.generation == self.generation)
            .map(|lease| lease.digest);
        self.generation = self.generation.wrapping_add(1);
        self.lease = Some(Lease {
            digest: digest(&text),
            alternate_digest,
            uncertain_write: true,
            deadline: Instant::now(),
            generation: self.generation,
        });
        if let Err(write_error) = self.backend.write(&text) {
            // In particular, history exclusion registration may fail after text
            // has been written. Preserve both possibilities until cleanup resolves.
            // Prefer reporting a cleanup failure over concealing it behind write_error.
            self.clear_owned()?;
            return Err(write_error);
        }
        let lease = self.lease.as_mut().expect("installed before backend write");
        lease.alternate_digest = None;
        lease.uncertain_write = false;
        lease.deadline = Instant::now() + ttl;
        Ok(())
    }

    /// Checks the current lease, not a deadline captured by an older timer.
    /// At most one read/clear attempt occurs per due tick. Failed automatic
    /// cleanup is retried no sooner than one second later, without giving up
    /// ownership merely because the OS remains temporarily unavailable.
    pub fn tick(&mut self) -> Result<()> {
        if self
            .lease
            .as_ref()
            .is_some_and(|lease| Instant::now() >= lease.deadline)
        {
            self.clear_owned()?;
        }
        Ok(())
    }

    /// Explicit cleanup for lock/exit, independent of the expiration deadline.
    /// Never invokes clear when the observed value matches neither candidate.
    /// OS changes between read and clear remain an unavoidable backend race.
    pub fn clear_owned(&mut self) -> Result<()> {
        let Some(mut lease) = self.lease.take() else {
            return Ok(());
        };
        if lease.generation != self.generation {
            return Ok(());
        }
        let text = match self.backend.read() {
            Ok(text) => Zeroizing::new(text),
            Err(error) => {
                lease.deadline = Instant::now() + RETRY_DELAY;
                self.lease = Some(lease);
                return Err(error);
            }
        };
        let observed = digest(&text);
        let matches_candidate = observed == lease.digest;
        let matches_previous = lease
            .alternate_digest
            .as_ref()
            .is_some_and(|previous| observed == *previous);
        if matches_candidate | matches_previous {
            if let Err(error) = self.backend.clear() {
                lease.deadline = Instant::now() + RETRY_DELAY;
                self.lease = Some(lease);
                return Err(error);
            }
        }
        Ok(())
    }
}

impl<B: ClipboardBackend + Default> Default for OwnedClipboard<B> {
    fn default() -> Self {
        Self::new(B::default())
    }
}

fn digest(text: &str) -> [u8; 32] {
    Sha256::digest(text.as_bytes()).into()
}

/// The production backend is excluded entirely from headless test builds.
/// Lazy initialization keeps construction from reading or changing the OS clipboard.
#[cfg(feature = "desktop")]
#[derive(Default)]
pub struct ArboardBackend {
    clipboard: Option<arboard::Clipboard>,
}

#[cfg(feature = "desktop")]
impl ArboardBackend {
    pub fn new() -> Self {
        Self::default()
    }

    fn clipboard(&mut self) -> Result<&mut arboard::Clipboard> {
        if self.clipboard.is_none() {
            self.clipboard = Some(arboard::Clipboard::new().map_err(|_| native_error())?);
        }
        Ok(self.clipboard.as_mut().expect("initialized above"))
    }
}

#[cfg(feature = "desktop")]
impl ClipboardBackend for ArboardBackend {
    fn write(&mut self, text: &str) -> Result<()> {
        #[cfg(target_os = "linux")]
        use arboard::SetExtLinux;
        #[cfg(windows)]
        use arboard::SetExtWindows;

        // Advisory hints only: third-party clipboard managers may ignore them.
        let set = self.clipboard()?.set();
        #[cfg(target_os = "linux")]
        let set = set.exclude_from_history();
        #[cfg(windows)]
        let set = set.exclude_from_monitoring();
        set.text(text).map_err(|_| native_error())
    }

    fn read(&mut self) -> Result<String> {
        self.clipboard()?.get_text().map_err(|_| native_error())
    }

    fn clear(&mut self) -> Result<()> {
        self.clipboard()?.clear().map_err(|_| native_error())
    }
}

#[cfg(feature = "desktop")]
fn native_error() -> VaultError {
    VaultError::new(
        "CLIPBOARD",
        "无法访问系统剪贴板。复制或清理未完成，请检查系统剪贴板。",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    enum WriteBehavior {
        #[default]
        Success,
        FailBeforeWrite,
        FailAfterWrite,
    }

    #[derive(Default)]
    struct FakeState {
        value: String,
        write_behavior: WriteBehavior,
        fail_read: bool,
        fail_clear: bool,
        fail_after_clear: bool,
        writes: usize,
        reads: usize,
        clears: usize,
    }

    struct Fake(Arc<Mutex<FakeState>>);

    fn error(operation: &str) -> VaultError {
        VaultError::new("CLIPBOARD", format!("fictional {operation} failure"))
    }

    impl ClipboardBackend for Fake {
        fn write(&mut self, text: &str) -> Result<()> {
            let mut state = self.0.lock().unwrap();
            state.writes += 1;
            if matches!(state.write_behavior, WriteBehavior::FailBeforeWrite) {
                return Err(error("write"));
            }
            state.value = text.into();
            if matches!(state.write_behavior, WriteBehavior::FailAfterWrite) {
                Err(error("write"))
            } else {
                Ok(())
            }
        }

        fn read(&mut self) -> Result<String> {
            let mut state = self.0.lock().unwrap();
            state.reads += 1;
            if state.fail_read {
                Err(error("read"))
            } else {
                Ok(state.value.clone())
            }
        }

        fn clear(&mut self) -> Result<()> {
            let mut state = self.0.lock().unwrap();
            state.clears += 1;
            if state.fail_clear {
                return Err(error("clear"));
            }
            state.value.clear();
            if state.fail_after_clear {
                Err(error("clear"))
            } else {
                Ok(())
            }
        }
    }

    fn setup() -> (OwnedClipboard<Fake>, Arc<Mutex<FakeState>>) {
        let state = Arc::new(Mutex::new(FakeState::default()));
        (OwnedClipboard::new(Fake(state.clone())), state)
    }

    fn text(value: &str) -> Zeroizing<String> {
        Zeroizing::new(value.into())
    }

    fn due<B: ClipboardBackend>(clipboard: &mut OwnedClipboard<B>) {
        clipboard.lease.as_mut().unwrap().deadline = Instant::now();
    }

    #[test]
    fn construction_and_no_lease_cleanup_do_not_touch_backend() {
        let (mut clipboard, state) = setup();
        clipboard.tick().unwrap();
        clipboard.clear_owned().unwrap();
        let state = state.lock().unwrap();
        assert_eq!((state.writes, state.reads, state.clears), (0, 0, 0));
    }

    #[test]
    fn invalid_input_does_not_touch_backend_or_replace_existing_lease() {
        let (mut clipboard, state) = setup();
        clipboard.copy(text("fictional-owned"), MIN_TTL).unwrap();
        let generation = clipboard.generation;
        for ttl in [
            Duration::ZERO,
            MIN_TTL - Duration::from_nanos(1),
            MAX_TTL + Duration::from_nanos(1),
        ] {
            assert_eq!(
                clipboard
                    .copy(text("fictional-rejected"), ttl)
                    .unwrap_err()
                    .code,
                "INVALID_INPUT"
            );
        }
        assert_eq!(
            clipboard
                .copy(Zeroizing::new("x".repeat(MAX_COPY_BYTES + 1)), MIN_TTL)
                .unwrap_err()
                .code,
            "INVALID_INPUT"
        );
        assert_eq!(clipboard.generation, generation);
        assert_eq!(state.lock().unwrap().value, "fictional-owned");
        assert_eq!(state.lock().unwrap().writes, 1);
        assert_eq!(state.lock().unwrap().reads, 0);
    }

    #[test]
    fn explicit_lock_cleanup_clears_owned_value_before_expiry() {
        let (mut clipboard, state) = setup();
        clipboard.copy(text("fictional-owned"), MAX_TTL).unwrap();
        clipboard.clear_owned().unwrap();
        assert!(state.lock().unwrap().value.is_empty());
        assert!(clipboard.lease.is_none());
    }

    #[test]
    fn timer_clears_only_current_expired_lease() {
        let (mut clipboard, state) = setup();
        clipboard.copy(text("fictional-first"), MIN_TTL).unwrap();
        due(&mut clipboard);
        clipboard.copy(text("fictional-second"), MAX_TTL).unwrap();
        clipboard.tick().unwrap();
        assert_eq!(state.lock().unwrap().value, "fictional-second");
        assert_eq!(state.lock().unwrap().reads, 0);
        due(&mut clipboard);
        clipboard.tick().unwrap();
        assert!(state.lock().unwrap().value.is_empty());
    }

    #[test]
    fn foreign_overwrite_is_preserved() {
        let (mut clipboard, state) = setup();
        clipboard.copy(text("fictional-owned"), MIN_TTL).unwrap();
        state.lock().unwrap().value = "fictional-foreign".into();
        clipboard.clear_owned().unwrap();
        assert_eq!(state.lock().unwrap().value, "fictional-foreign");
        assert_eq!(state.lock().unwrap().clears, 0);
        assert!(clipboard.lease.is_none());
    }

    #[test]
    fn partial_write_is_immediately_cleaned_and_still_reports_failure() {
        let (mut clipboard, state) = setup();
        state.lock().unwrap().write_behavior = WriteBehavior::FailAfterWrite;
        assert_eq!(
            clipboard.copy(text("fictional-candidate"), MIN_TTL),
            Err(error("write"))
        );
        assert!(state.lock().unwrap().value.is_empty());
        assert_eq!(state.lock().unwrap().clears, 1);
        assert!(clipboard.lease.is_none());
    }

    #[test]
    fn failure_before_write_clears_previous_owned_value() {
        let (mut clipboard, state) = setup();
        clipboard.copy(text("fictional-previous"), MIN_TTL).unwrap();
        state.lock().unwrap().write_behavior = WriteBehavior::FailBeforeWrite;
        assert_eq!(
            clipboard.copy(text("fictional-candidate"), MIN_TTL),
            Err(error("write"))
        );
        assert!(state.lock().unwrap().value.is_empty());
        assert!(clipboard.lease.is_none());
    }

    #[test]
    fn failure_before_write_preserves_foreign_value() {
        let (mut clipboard, state) = setup();
        clipboard.copy(text("fictional-previous"), MIN_TTL).unwrap();
        {
            let mut state = state.lock().unwrap();
            state.write_behavior = WriteBehavior::FailBeforeWrite;
            state.value = "fictional-foreign".into();
        }
        assert_eq!(
            clipboard.copy(text("fictional-candidate"), MIN_TTL),
            Err(error("write"))
        );
        assert_eq!(state.lock().unwrap().value, "fictional-foreign");
        assert_eq!(state.lock().unwrap().clears, 0);
        assert!(clipboard.lease.is_none());
    }

    #[test]
    fn read_failure_retains_both_candidates_for_either_write_outcome() {
        for behavior in [
            WriteBehavior::FailBeforeWrite,
            WriteBehavior::FailAfterWrite,
        ] {
            let (mut clipboard, state) = setup();
            clipboard.copy(text("fictional-previous"), MIN_TTL).unwrap();
            {
                let mut state = state.lock().unwrap();
                state.write_behavior = behavior;
                state.fail_read = true;
            }
            assert_eq!(
                clipboard.copy(text("fictional-candidate"), MIN_TTL),
                Err(error("read"))
            );
            let lease = clipboard.lease.as_ref().unwrap();
            assert_eq!(lease.digest, digest("fictional-candidate"));
            assert_eq!(lease.alternate_digest, Some(digest("fictional-previous")));
            assert!(lease.uncertain_write);
            state.lock().unwrap().fail_read = false;
            due(&mut clipboard);
            clipboard.tick().unwrap();
            assert!(state.lock().unwrap().value.is_empty());
            assert!(clipboard.lease.is_none());
        }
    }

    #[test]
    fn partial_write_clear_failure_is_visible_and_retried() {
        let (mut clipboard, state) = setup();
        {
            let mut state = state.lock().unwrap();
            state.write_behavior = WriteBehavior::FailAfterWrite;
            state.fail_clear = true;
        }
        assert_eq!(
            clipboard.copy(text("fictional-candidate"), MIN_TTL),
            Err(error("clear"))
        );
        assert_eq!(state.lock().unwrap().value, "fictional-candidate");
        let lease = clipboard.lease.as_ref().unwrap();
        assert!(lease.uncertain_write);
        assert!(lease.alternate_digest.is_none());
        state.lock().unwrap().fail_clear = false;
        due(&mut clipboard);
        clipboard.tick().unwrap();
        assert!(state.lock().unwrap().value.is_empty());
        assert_eq!(state.lock().unwrap().clears, 2);
    }

    #[test]
    fn foreign_value_replacing_uncertain_write_is_preserved() {
        let (mut clipboard, state) = setup();
        {
            let mut state = state.lock().unwrap();
            state.write_behavior = WriteBehavior::FailAfterWrite;
            state.fail_read = true;
        }
        assert!(clipboard
            .copy(text("fictional-candidate"), MIN_TTL)
            .is_err());
        {
            let mut state = state.lock().unwrap();
            state.fail_read = false;
            state.value = "fictional-foreign".into();
        }
        clipboard.clear_owned().unwrap();
        assert_eq!(state.lock().unwrap().value, "fictional-foreign");
        assert_eq!(state.lock().unwrap().clears, 0);
        assert!(clipboard.lease.is_none());
    }

    #[test]
    fn unresolved_failures_block_writes_and_keep_only_two_candidates() {
        for fail_read in [true, false] {
            let (mut clipboard, state) = setup();
            clipboard.copy(text("fictional-previous"), MIN_TTL).unwrap();
            {
                let mut state = state.lock().unwrap();
                state.write_behavior = WriteBehavior::FailAfterWrite;
                state.fail_read = fail_read;
                state.fail_clear = !fail_read;
            }
            assert!(clipboard
                .copy(text("fictional-candidate"), MIN_TTL)
                .is_err());
            let generation = clipboard.generation;
            for attempt in 0..32 {
                assert!(clipboard
                    .copy(text(&format!("fictional-refused-{attempt}")), MIN_TTL)
                    .is_err());
                due(&mut clipboard);
                assert!(clipboard.tick().is_err());
                let lease = clipboard.lease.as_ref().unwrap();
                assert_eq!(lease.digest, digest("fictional-candidate"));
                assert_eq!(lease.alternate_digest, Some(digest("fictional-previous")));
                assert_eq!(lease.generation, generation);
                assert_eq!(clipboard.generation, generation);
                assert!(lease.uncertain_write);
                assert_eq!(state.lock().unwrap().writes, 2);
                assert_eq!(state.lock().unwrap().value, "fictional-candidate");
            }
        }
    }

    #[test]
    fn retry_tick_is_rate_limited_and_each_due_tick_attempts_only_once() {
        let (mut clipboard, state) = setup();
        clipboard.copy(text("fictional-owned"), MIN_TTL).unwrap();
        state.lock().unwrap().fail_read = true;
        due(&mut clipboard);
        let attempt_started = Instant::now();
        assert_eq!(clipboard.tick(), Err(error("read")));
        assert!(clipboard.lease.as_ref().unwrap().deadline >= attempt_started + RETRY_DELAY);
        assert_eq!(state.lock().unwrap().reads, 1);
        // Use a generous deterministic future deadline; no sleeps or OS access.
        clipboard.lease.as_mut().unwrap().deadline = Instant::now() + MAX_TTL;
        for _ in 0..32 {
            clipboard.tick().unwrap();
        }
        assert_eq!(state.lock().unwrap().reads, 1);
        due(&mut clipboard);
        assert_eq!(clipboard.tick(), Err(error("read")));
        assert_eq!(state.lock().unwrap().reads, 2);
    }

    #[test]
    fn new_copy_resumes_after_uncertain_value_is_safely_cleared() {
        let (mut clipboard, state) = setup();
        {
            let mut state = state.lock().unwrap();
            state.write_behavior = WriteBehavior::FailAfterWrite;
            state.fail_clear = true;
        }
        assert!(clipboard
            .copy(text("fictional-candidate"), MIN_TTL)
            .is_err());
        let failed_generation = clipboard.generation;
        {
            let mut state = state.lock().unwrap();
            state.write_behavior = WriteBehavior::Success;
            state.fail_clear = false;
        }
        clipboard.copy(text("fictional-new"), MAX_TTL).unwrap();
        let lease = clipboard.lease.as_ref().unwrap();
        assert!(!lease.uncertain_write);
        assert!(lease.alternate_digest.is_none());
        assert_ne!(lease.generation, failed_generation);
        clipboard.tick().unwrap();
        assert_eq!(state.lock().unwrap().value, "fictional-new");
        assert_eq!(state.lock().unwrap().writes, 2);
        assert_eq!(state.lock().unwrap().clears, 2);
    }

    #[test]
    fn successful_copy_discards_previous_digest() {
        let (mut clipboard, state) = setup();
        clipboard.copy(text("fictional-previous"), MIN_TTL).unwrap();
        clipboard.copy(text("fictional-new"), MIN_TTL).unwrap();
        assert!(clipboard.lease.as_ref().unwrap().alternate_digest.is_none());
        state.lock().unwrap().value = "fictional-previous".into();
        clipboard.clear_owned().unwrap();
        assert_eq!(state.lock().unwrap().value, "fictional-previous");
        assert_eq!(state.lock().unwrap().clears, 0);
    }

    #[test]
    fn stale_generation_cannot_clear_current_value() {
        let (mut clipboard, state) = setup();
        clipboard.copy(text("fictional-previous"), MIN_TTL).unwrap();
        let mut stale = clipboard.lease.take().unwrap();
        clipboard.copy(text("fictional-new"), MIN_TTL).unwrap();
        stale.alternate_digest = Some(digest("fictional-new"));
        let current = clipboard.lease.replace(stale).unwrap();
        clipboard.clear_owned().unwrap();
        assert_eq!(state.lock().unwrap().value, "fictional-new");
        assert_eq!(state.lock().unwrap().reads, 0);
        clipboard.lease = Some(current);
        clipboard.clear_owned().unwrap();
        assert!(state.lock().unwrap().value.is_empty());
    }

    #[test]
    fn clear_error_after_mutation_resolves_without_clearing_foreign_value() {
        let (mut clipboard, state) = setup();
        clipboard.copy(text("fictional-owned"), MIN_TTL).unwrap();
        state.lock().unwrap().fail_after_clear = true;
        assert_eq!(clipboard.clear_owned(), Err(error("clear")));
        assert!(state.lock().unwrap().value.is_empty());
        assert!(clipboard.lease.is_some());
        state.lock().unwrap().value = "fictional-foreign".into();
        clipboard.clear_owned().unwrap();
        assert_eq!(state.lock().unwrap().value, "fictional-foreign");
        assert_eq!(state.lock().unwrap().clears, 1);
        assert!(clipboard.lease.is_none());
    }

    #[test]
    fn boxed_backend_uses_the_same_ownership_path() {
        let state = Arc::new(Mutex::new(FakeState::default()));
        let backend: Box<dyn ClipboardBackend> = Box::new(Fake(state.clone()));
        let mut clipboard = OwnedClipboard::new(backend);
        clipboard.copy(text("fictional-boxed"), MIN_TTL).unwrap();
        clipboard.clear_owned().unwrap();
        assert!(state.lock().unwrap().value.is_empty());
        assert_eq!(state.lock().unwrap().writes, 1);
        assert_eq!(state.lock().unwrap().clears, 1);
    }
}
