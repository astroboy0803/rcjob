use std::fs::{DirBuilder, File, OpenOptions, TryLockError};
use std::io;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;

/// An exclusive advisory lock, released when dropped (or when the process exits).
pub struct FileLock {
    _file: File,
}

#[derive(Debug)]
pub enum LockError {
    /// Another holder has the lock.
    Busy,
    Io(io::Error),
}

impl FileLock {
    /// Takes the lock without waiting. The lock file is created if needed and never deleted.
    pub fn try_acquire(path: &Path) -> Result<FileLock, LockError> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty())
            && !parent.is_dir()
        {
            DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(parent)
                .map_err(LockError::Io)?;
        }
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(path)
            .map_err(LockError::Io)?;
        match file.try_lock() {
            Ok(()) => Ok(FileLock { _file: file }),
            Err(TryLockError::WouldBlock) => Err(LockError::Busy),
            Err(TryLockError::Error(e)) => Err(LockError::Io(e)),
        }
    }
}

#[cfg(test)]
pub(crate) mod test;
