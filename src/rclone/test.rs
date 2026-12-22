use super::*;
use crate::config::{Conflict, Job, Mode};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);
// Tests that spawn processes or raise signals run one at a time, so a SIGTERM raised by
// one test is never forwarded to another test's child.
use crate::tools::file_lock::test::serial;

fn temp_dir() -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "rcjob-rcl-{}-{}",
        std::process::id(),
        NEXT_DIR.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn job(mode: Mode) -> Job {
    Job {
        name: "j".into(),
        local: PathBuf::from("/Users/me/my docs"),
        remote: "gdrive:Backup/my docs".into(),
        mode,
        conflict: Conflict::None,
        initialized: false,
        rclone_args: vec![],
    }
}

fn strings(args: &[OsString]) -> Vec<String> {
    args.iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

const LOCAL: &str = "/Users/me/my docs";
const REMOTE: &str = "gdrive:Backup/my docs";

#[test]
fn build_args_for_each_mode() {
    let none = Flags::default();
    assert_eq!(
        strings(&build_args(&job(Mode::Oneway), none)),
        ["sync", LOCAL, REMOTE]
    );
    assert_eq!(
        strings(&build_args(&job(Mode::Copy), none)),
        ["copy", LOCAL, REMOTE]
    );
    assert_eq!(
        strings(&build_args(&job(Mode::Twoway), none)),
        [
            "bisync",
            LOCAL,
            REMOTE,
            "--conflict-resolve",
            "none",
            "--conflict-loser",
            "num",
            "--conflict-suffix",
            "conflict",
            "--resilient",
            "--recover",
            "--resync",
            "--resync-mode",
            "newer",
        ]
    );
    let mut ready = job(Mode::Twoway);
    ready.initialized = true;
    ready.conflict = Conflict::Newer;
    assert_eq!(
        strings(&build_args(&ready, none)),
        [
            "bisync",
            LOCAL,
            REMOTE,
            "--conflict-resolve",
            "newer",
            "--conflict-loser",
            "num",
            "--conflict-suffix",
            "conflict",
            "--resilient",
            "--recover",
        ]
    );
}

#[test]
fn build_args_appends_extra_args_then_run_flags() {
    let mut j = job(Mode::Oneway);
    j.rclone_args = vec!["--exclude".into(), "*.tmp".into()];
    let both = Flags {
        dry_run: true,
        verbose: true,
    };
    assert_eq!(
        strings(&build_args(&j, both)),
        [
            "sync",
            LOCAL,
            REMOTE,
            "--exclude",
            "*.tmp",
            "--dry-run",
            "-v"
        ]
    );
    let verbose = Flags {
        dry_run: false,
        verbose: true,
    };
    assert_eq!(
        strings(&build_args(&job(Mode::Copy), verbose)),
        ["copy", LOCAL, REMOTE, "-v"]
    );
}

#[test]
fn mkdir_args_keeps_remote_as_one_argument() {
    assert_eq!(
        strings(&mkdir_args("gdrive:Shared/my notes")),
        ["mkdir", "gdrive:Shared/my notes"]
    );
}

#[test]
fn parse_version_accepts_common_formats() {
    let v = |a, b, c| Version {
        major: a,
        minor: b,
        patch: c,
    };
    assert_eq!(
        parse_version("rclone v1.76.1\n- os/version: darwin 27.3"),
        Some(v(1, 76, 1))
    );
    assert_eq!(parse_version("rclone v1.66.0-beta.7890"), Some(v(1, 66, 0)));
    assert_eq!(parse_version("rclone v1.65"), Some(v(1, 65, 0)));
    assert_eq!(parse_version("rclone v2.0.0"), Some(v(2, 0, 0)));
    assert_eq!(parse_version("no version here"), None);
    assert_eq!(parse_version(""), None);
    assert_eq!(
        parse_version("rclone v1.x\nrclone v1.70.0"),
        None,
        "only the first line counts"
    );
    assert!(v(1, 65, 0) < MIN_BISYNC);
    assert!(v(1, 66, 0) >= MIN_BISYNC && v(1, 76, 1) >= MIN_BISYNC && v(2, 0, 0) >= MIN_BISYNC);
    assert_eq!(v(1, 76, 1).to_string(), "1.76.1");
}

#[test]
fn command_line_quotes_only_when_needed() {
    let args: Vec<OsString> = [
        "sync",
        "/a/my docs",
        "gdrive:Backup/work",
        "it's",
        "",
        "--bwlimit=1M",
        "*.tmp",
    ]
    .iter()
    .map(OsString::from)
    .collect();
    assert_eq!(
        command_line(Path::new("/opt/homebrew/bin/rclone"), &args),
        r"rclone sync '/a/my docs' gdrive:Backup/work 'it'\''s' '' --bwlimit=1M '*.tmp'"
    );
}

#[test]
fn system_rclone_reports_version_and_failures() {
    let _serial = serial();
    let dir = temp_dir();
    let good = script(&dir, "good", "echo 'rclone v1.76.1'\n");
    assert_eq!(
        SystemRclone::new(good).version().unwrap().trim(),
        "rclone v1.76.1"
    );
    let bad = script(&dir, "bad", "exit 1\n");
    let RcloneError::Spawn(message) = SystemRclone::new(bad.clone()).version().unwrap_err();
    assert!(message.contains(&bad.display().to_string()), "{message}");
    let missing = dir.join("missing");
    let RcloneError::Spawn(message) = SystemRclone::new(missing.clone()).version().unwrap_err();
    assert!(
        message.contains(&missing.display().to_string()),
        "{message}"
    );
    assert!(RcloneError::Spawn("x".into()).to_string().contains('x'));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn system_rclone_runs_with_exact_argv_and_reports_exit() {
    let _serial = serial();
    let dir = temp_dir();
    let log = dir.join("args.log");
    let program = script(
        &dir,
        "rclone",
        &format!(
            "for a in \"$@\"; do printf '%s\\n' \"$a\" >> '{}'; done\nexit 4\n",
            log.display()
        ),
    );
    let mut rclone = SystemRclone::new(program.clone());
    assert_eq!(rclone.program(), program.as_path());
    let args: Vec<OsString> = ["sync", "/a/my docs", "it's \"quoted\"", "$HOME"]
        .iter()
        .map(OsString::from)
        .collect();
    assert_eq!(rclone.run(&args).unwrap(), Some(4));
    assert_eq!(
        fs::read_to_string(&log).unwrap(),
        "sync\n/a/my docs\nit's \"quoted\"\n$HOME\n"
    );

    let killed = script(&dir, "killed", "kill -KILL $$\n");
    assert_eq!(SystemRclone::new(killed).run(&[]).unwrap(), None);

    let RcloneError::Spawn(message) = SystemRclone::new(dir.join("missing")).run(&[]).unwrap_err();
    assert!(message.contains("missing"), "{message}");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn sigterm_is_recorded_and_forwarded_to_running_child() {
    let _serial = serial();
    let dir = temp_dir();
    let started = dir.join("started");
    let marker = dir.join("term");
    let program = script(
        &dir,
        "rclone",
        &format!(
            "trap 'touch \"{}\"; exit 3' TERM\ntouch '{}'\nwhile :; do sleep 0.05; done\n",
            marker.display(),
            started.display()
        ),
    );
    install_signal_handlers();
    let mut rclone = SystemRclone::new(program);
    let waiter = std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !started.exists() {
            assert!(Instant::now() < deadline, "fake rclone did not start");
            std::thread::sleep(Duration::from_millis(10));
        }
        unsafe { libc::raise(libc::SIGTERM) };
    });
    let code = rclone.run(&[]).unwrap();
    waiter.join().unwrap();
    assert_eq!(code, Some(3));
    assert!(marker.exists(), "SIGTERM was not forwarded");
    assert!(rclone.interrupted());
    unsafe { libc::raise(libc::SIGINT) };
    assert!(rclone.interrupted(), "SIGINT is recorded, not fatal");
    fs::remove_dir_all(dir).unwrap();
}
