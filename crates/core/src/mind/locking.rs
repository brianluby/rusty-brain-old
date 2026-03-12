//! Cross-process file locking for Mind mutations.

use std::cell::Cell;
use std::path::{Path, PathBuf};

use types::{RustyBrainError, error_codes};

use super::Mind;

thread_local! {
    static IN_FILE_LOCK: Cell<bool> = const { Cell::new(false) };
}

/// Derive the lock file path from a memory file path.
fn lock_path_for(memory_path: &Path) -> PathBuf {
    let mut lock_os = memory_path.as_os_str().to_os_string();
    lock_os.push(".lock");
    PathBuf::from(lock_os)
}

/// Acquire an exclusive file lock with exponential backoff.
///
/// 100ms base, 5 retries, 2x multiplier. Returns the locked file on success.
fn acquire_exclusive(lock_file: &std::fs::File, lock_path: &Path) -> Result<(), RustyBrainError> {
    use fs2::FileExt;

    let max_retries: u32 = 5;
    for attempt in 0..=max_retries {
        match lock_file.try_lock_exclusive() {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && attempt < max_retries => {
                let delay = std::time::Duration::from_millis(100) * 2u32.pow(attempt);
                std::thread::sleep(delay);
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                return Err(RustyBrainError::LockTimeout {
                    code: error_codes::E_LOCK_TIMEOUT,
                    message: format!(
                        "failed to acquire lock after {max_retries} retries: {}",
                        lock_path.display()
                    ),
                });
            }
            Err(e) => {
                return Err(RustyBrainError::FileSystem {
                    code: error_codes::E_FS_IO_ERROR,
                    message: format!("failed to acquire lock: {}", lock_path.display()),
                    source: Some(e),
                });
            }
        }
    }

    unreachable!()
}

/// Open (or create) the lock file, returning the file handle and path.
fn open_lock_file(memory_path: &Path) -> Result<(std::fs::File, PathBuf), RustyBrainError> {
    let lock_path = lock_path_for(memory_path);
    let lock_file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)
        .map_err(|e| RustyBrainError::FileSystem {
            code: error_codes::E_FS_IO_ERROR,
            message: format!("failed to open lock file: {}", lock_path.display()),
            source: Some(e),
        })?;
    Ok((lock_file, lock_path))
}

impl Mind {
    /// Execute a closure while holding a startup lock, before a Mind instance exists.
    ///
    /// This is used during `Mind::open()` to serialize create/open/recovery
    /// decisions across concurrent processes, preventing races on first-create
    /// or corruption recovery.
    pub(crate) fn with_startup_lock<F, T>(memory_path: &Path, f: F) -> Result<T, RustyBrainError>
    where
        F: FnOnce() -> Result<T, RustyBrainError>,
    {
        let lock_path = lock_path_for(memory_path);

        // Ensure parent directory exists for the lock file.
        // create_dir_all is idempotent — no need for a preceding exists() check.
        if let Some(parent) = lock_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| RustyBrainError::FileSystem {
                code: error_codes::E_FS_IO_ERROR,
                message: format!(
                    "failed to create parent for lock file: {}",
                    parent.display()
                ),
                source: Some(e),
            })?;
        }

        let (lock_file, lock_path) = open_lock_file(memory_path)?;
        acquire_exclusive(&lock_file, &lock_path)?;
        let result = f();
        drop(lock_file);
        result
    }

    /// Execute a closure while holding an exclusive file lock on the `.mv2` file.
    ///
    /// Uses `fs2::FileExt::try_lock_exclusive` with exponential backoff
    /// (100ms base, 5 retries, 2x multiplier). The lock file is created
    /// adjacent to the memory file with `.lock` extension and 0600 permissions.
    ///
    /// # Errors
    ///
    /// Returns `RustyBrainError::LockTimeout` if the lock cannot be acquired
    /// after all retries. Propagates any error from the closure.
    pub fn with_lock<F, T>(&self, f: F) -> Result<T, RustyBrainError>
    where
        F: FnOnce(&Self) -> Result<T, RustyBrainError>,
    {
        if IN_FILE_LOCK.with(Cell::get) {
            return f(self);
        }

        let (lock_file, lock_path) = open_lock_file(&self.memory_path)?;

        // Set lock file permissions to 0600.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let perms = std::fs::Permissions::from_mode(0o600);
            std::fs::set_permissions(&lock_path, perms).map_err(|e| {
                RustyBrainError::FileSystem {
                    code: error_codes::E_FS_IO_ERROR,
                    message: format!(
                        "failed to set lock file permissions: {}",
                        lock_path.display()
                    ),
                    source: Some(e),
                }
            })?;
        }

        acquire_exclusive(&lock_file, &lock_path)?;
        let _reentrant_guard = ReentrantLockGuard::enter();
        let result = f(self);
        // Dropping the file closes the fd, releasing the flock.
        drop(lock_file);
        result
    }
}

struct ReentrantLockGuard {
    previous: bool,
}

impl ReentrantLockGuard {
    fn enter() -> Self {
        let previous = IN_FILE_LOCK.with(|locked| {
            let prev = locked.get();
            locked.set(true);
            prev
        });
        Self { previous }
    }
}

impl Drop for ReentrantLockGuard {
    fn drop(&mut self) {
        IN_FILE_LOCK.with(|locked| locked.set(self.previous));
    }
}
