use super::{FileLock, LockError};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

static SERIAL: Mutex<()> = Mutex::new(());

/// Serializes unit tests that take file locks or spawn processes. A child forked by one
/// test briefly holds copies of every open descriptor until it execs, which would keep
/// another test's released lock busy.
pub(crate) fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

fn temp_dir() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let p = std::env::temp_dir().join(format!("rcjob-fl-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn second_holder_is_busy_until_release() {
    let _serial = serial();
    let root = temp_dir();
    let path = root.join("nested/config.json.lock");
    let first = FileLock::try_acquire(&path).unwrap();
    let mode = |p: &std::path::Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(path.parent().unwrap()), 0o700);
    assert_eq!(mode(&path), 0o600);
    assert!(matches!(FileLock::try_acquire(&path), Err(LockError::Busy)));
    drop(first);
    let again = FileLock::try_acquire(&path).unwrap();
    assert!(path.exists());
    drop(again);
    assert!(path.exists(), "the lock file is kept after release");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn reports_io_error_when_parent_is_a_file() {
    let _serial = serial();
    let root = temp_dir();
    let blocker = root.join("file");
    fs::write(&blocker, b"x").unwrap();
    match FileLock::try_acquire(&blocker.join("config.json.lock")) {
        Err(LockError::Io(_)) => {}
        other => panic!("expected an I/O error, got {:?}", other.map(|_| ())),
    }
    fs::remove_dir_all(root).unwrap();
}
