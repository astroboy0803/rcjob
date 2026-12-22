use super::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

fn temp_dir() -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "rcjob-cfg-{}-{}",
        std::process::id(),
        NEXT_DIR.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

fn job(name: &str, local: &str, remote: &str, mode: Mode) -> Job {
    Job {
        name: name.into(),
        local: PathBuf::from(local),
        remote: remote.into(),
        mode,
        conflict: Conflict::None,
        initialized: false,
        rclone_args: vec![],
    }
}

fn mode_of(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn input_message(result: Result<impl std::fmt::Debug, ConfigError>) -> String {
    match result {
        Err(ConfigError::Input(message)) => message,
        other => panic!("expected an input error, got {other:?}"),
    }
}

#[test]
fn load_missing_file_returns_empty_without_creating_it() {
    let root = temp_dir();
    let path = root.join("missing/config.json");
    let config = Config::load(&path).unwrap();
    assert_eq!(config.version, 1);
    assert!(config.jobs.is_empty());
    assert!(!root.join("missing").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn save_writes_canonical_json_with_private_permissions() {
    let root = temp_dir();
    let path = root.join("rcjob/config.json");
    let mut oneway = job("work", "/x/work", "gdrive:work", Mode::Oneway);
    oneway.rclone_args = vec!["--exclude".into(), "*.tmp".into()];
    let copy = job("pics", "/x/pics", "gdrive:pics", Mode::Copy);
    let mut twoway = job("notes", "/x/notes", "gdrive:notes", Mode::Twoway);
    twoway.conflict = Conflict::Newer;
    twoway.initialized = true;
    let fresh = job("fresh", "/x/fresh", "gdrive:fresh", Mode::Twoway);
    let config = Config {
        version: 1,
        jobs: vec![oneway, copy, twoway, fresh],
    };
    config.save(&path).unwrap();
    assert_eq!(mode_of(&path), 0o600);
    assert_eq!(mode_of(path.parent().unwrap()), 0o700);
    assert_eq!(Config::load(&path).unwrap(), config);
    let text = fs::read_to_string(&path).unwrap();
    assert_eq!(
        text,
        r#"{
  "version": 1,
  "jobs": [
    {
      "name": "work",
      "local": "/x/work",
      "remote": "gdrive:work",
      "mode": "oneway",
      "rclone_args": [
        "--exclude",
        "*.tmp"
      ]
    },
    {
      "name": "pics",
      "local": "/x/pics",
      "remote": "gdrive:pics",
      "mode": "copy"
    },
    {
      "name": "notes",
      "local": "/x/notes",
      "remote": "gdrive:notes",
      "mode": "twoway",
      "conflict": "newer",
      "initialized": true
    },
    {
      "name": "fresh",
      "local": "/x/fresh",
      "remote": "gdrive:fresh",
      "mode": "twoway"
    }
  ]
}
"#
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn load_rejects_invalid_contents() {
    let root = temp_dir();
    let path = root.join("config.json");
    let j = |extra: &str| {
        format!(
            r#"{{"version":1,"jobs":[{{"name":"a","local":"/x/a","remote":"r:a","mode":"oneway"{extra}}}]}}"#
        )
    };
    let cases: Vec<(String, &str)> = vec![
        ("{not json".into(), ""),
        (j(r#","color":"red""#), "color"),
        (r#"{"version":1}"#.into(), "jobs"),
        (r#"{"version":2,"jobs":[]}"#.into(), "newer"),
        (r#"{"version":0,"jobs":[]}"#.into(), "version"),
        (j("").replace("oneway", "sideways"), "sideways"),
        (j("").replace("oneway", "twoway").replace(r#""mode""#, r#""conflict":"loud","mode""#), "loud"),
        (j("").replace("/x/a", "x/a"), "absolute"),
        (j("").replace("r:a", ""), "remote"),
        (j("").replace(r#""name":"a""#, r#""name":"-a""#), "-a"),
        (
            r#"{"version":1,"jobs":[{"name":"a","local":"/x/a","remote":"r:a","mode":"copy"},{"name":"a","local":"/x/b","remote":"r:b","mode":"copy"}]}"#.into(),
            "duplicate",
        ),
        (
            r#"{"version":1,"jobs":[{"name":"a","local":"/x/a","remote":"r:a","mode":"copy"},{"name":"b","local":"/x/a","remote":"r:a","mode":"copy"}]}"#.into(),
            "same",
        ),
        (j(r#","conflict":"newer""#), "twoway"),
        (j(r#","initialized":true"#).replace("oneway", "copy"), "twoway"),
        (j(r#","rclone_args":["--dry-run"]"#), "--dry-run"),
    ];
    for (contents, needle) in cases {
        fs::write(&path, &contents).unwrap();
        match Config::load(&path) {
            Err(ConfigError::Format(message)) => {
                assert!(message.contains(&path.display().to_string()), "{message}");
                assert!(message.contains(needle), "{contents} -> {message}");
            }
            other => panic!("{contents} should be rejected, got {other:?}"),
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), contents);
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn load_reports_read_errors() {
    let root = temp_dir();
    match Config::load(&root) {
        Err(ConfigError::Io(message)) => assert!(message.contains(&root.display().to_string())),
        other => panic!("expected an I/O error, got {other:?}"),
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn save_failure_leaves_original_file() {
    let root = temp_dir();
    let path = root.join("config.json");
    let original = Config {
        version: 1,
        jobs: vec![job("a", "/x/a", "r:a", Mode::Copy)],
    };
    original.save(&path).unwrap();
    let before = fs::read_to_string(&path).unwrap();
    fs::set_permissions(&root, fs::Permissions::from_mode(0o500)).unwrap();
    let changed = Config {
        version: 1,
        jobs: vec![],
    };
    let result = changed.save(&path);
    fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(result.is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), before);
    assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn validate_name_enforces_rules() {
    let long_ok = "a".repeat(64);
    for name in ["work", "a", "My.Notes_2", "2fa-backup", long_ok.as_str()] {
        validate_name(name).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
    let long_bad = "a".repeat(65);
    for name in [
        "",
        long_bad.as_str(),
        "-x",
        ".x",
        "a b",
        "a/b",
        "123",
        "List",
        "rm",
    ] {
        input_message(validate_name(name));
    }
}

#[test]
fn unique_name_derives_and_deduplicates() {
    let config = Config {
        version: 1,
        jobs: vec![
            job("notes", "/y/notes", "r:1", Mode::Copy),
            job("notes-2", "/y/notes2", "r:2", Mode::Copy),
        ],
    };
    let long = format!("/x/{}", "d".repeat(80));
    let cases = [
        ("/x/My Docs", "My-Docs".to_string()),
        ("/x/2024", "job".into()),
        ("/x/.hidden", "hidden".into()),
        ("/x/list", "job".into()),
        ("/", "job".into()),
        (long.as_str(), "d".repeat(64)),
        ("/x/notes", "notes-3".into()),
    ];
    for (local, expected) in cases {
        let name = config.unique_name(Path::new(local));
        assert_eq!(name, expected, "{local}");
        validate_name(&name).unwrap();
    }
    let mut crowded = Config::default();
    crowded
        .jobs
        .push(job(&"d".repeat(64), "/z/1", "r:1", Mode::Copy));
    let name = crowded.unique_name(Path::new(&long));
    assert_eq!(name, format!("{}-2", "d".repeat(62)));
}

#[test]
fn add_rejects_duplicates_and_invalid_jobs() {
    let mut config = Config::default();
    config
        .add(job("work", "/x/work", "gdrive:work", Mode::Oneway))
        .unwrap();
    let mut bad_args = job("w2", "/x/w2", "gdrive:w2", Mode::Copy);
    bad_args.rclone_args = vec!["--resync".into()];
    let mut bad_conflict = job("w3", "/x/w3", "gdrive:w3", Mode::Oneway);
    bad_conflict.conflict = Conflict::Newer;
    for candidate in [
        job("work", "/x/other", "gdrive:other", Mode::Copy),
        job("again", "/x/work", "gdrive:work", Mode::Copy),
        job("bad name", "/x/w1", "gdrive:w1", Mode::Copy),
        bad_args,
        bad_conflict,
    ] {
        input_message(config.add(candidate));
        assert_eq!(config.jobs.len(), 1);
    }
    config
        .add(job("work-backup", "/x/work", "onedrive:work", Mode::Copy))
        .unwrap();
    assert_eq!(config.jobs[1].name, "work-backup");
}

fn select_fixture() -> Config {
    Config {
        version: 1,
        jobs: vec![
            job("work", "/x/work", "gdrive:a", Mode::Oneway),
            job("notes", "/x/notes", "gdrive:b", Mode::Twoway),
            job("notes-cloud", "/x/notes", "onedrive:b", Mode::Copy),
        ],
    }
}

#[test]
fn select_resolves_number_name_path_and_remote() {
    let config = select_fixture();
    let cwd = Path::new("/x");
    let home = Some(Path::new("/x"));
    assert_eq!(config.select("2", cwd, home).unwrap(), 1);
    assert_eq!(config.select("work", cwd, home).unwrap(), 0);
    assert_eq!(config.select("~/work", cwd, home).unwrap(), 0);
    assert_eq!(config.select("./work", cwd, home).unwrap(), 0);
    assert_eq!(config.select("gdrive:b/", cwd, home).unwrap(), 1);
}

#[test]
fn select_reports_out_of_range_ambiguous_and_missing() {
    let config = select_fixture();
    let cwd = Path::new("/x");
    let home = Some(Path::new("/x"));
    for number in ["0", "4"] {
        let message = input_message(config.select(number, cwd, home));
        assert!(message.contains("no job #"), "{message}");
    }
    let message = input_message(config.select("/x/notes", cwd, home));
    assert!(message.contains("notes, notes-cloud"), "{message}");
    let message = input_message(config.select("missing", cwd, home));
    assert!(message.contains("rcjob list"), "{message}");
}

#[test]
fn normalize_local_expands_and_cleans() {
    let cwd = Path::new("/work/dir");
    let home = Some(Path::new("/Users/me"));
    let n = |s: &str| normalize_local(s, cwd, home).unwrap();
    assert_eq!(n("~"), PathBuf::from("/Users/me"));
    assert_eq!(n("~/a/../b/"), PathBuf::from("/Users/me/b"));
    assert_eq!(n("a/./b"), PathBuf::from("/work/dir/a/b"));
    assert_eq!(n("/a/b/.."), PathBuf::from("/a"));
    assert_eq!(n("/../.."), PathBuf::from("/"));
    assert_eq!(n("/"), PathBuf::from("/"));
    assert_eq!(n("My Docs/x y"), PathBuf::from("/work/dir/My Docs/x y"));
    input_message(normalize_local("", cwd, home));
    input_message(normalize_local("~/a", cwd, None));
}

#[test]
fn remote_helpers_follow_rclone_syntax() {
    for remote in ["gdrive:a", "gdrive:", "my-drive:a/b:c"] {
        assert!(looks_like_remote(remote), "{remote}");
    }
    for local in ["/a:b", "./a:b", "~/a:b", "a/b:c", "plain"] {
        assert!(!looks_like_remote(local), "{local}");
    }
    assert_eq!(clean_remote("gdrive:a/b//"), "gdrive:a/b");
    assert_eq!(clean_remote("gdrive:"), "gdrive:");
    assert_eq!(clean_remote("gdrive:/"), "gdrive:/");
    assert_eq!(clean_remote("/backup/"), "/backup");
    assert_eq!(clean_remote("/"), "/");
}

#[test]
fn check_rclone_args_rejects_managed_flags() {
    let allowed: Vec<String> = ["--exclude", "*.tmp", "--bwlimit=1M", "-P"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    check_rclone_args(&allowed).unwrap();
    for flag in [
        "--dry-run",
        "-n",
        "-i",
        "--interactive",
        "--resync",
        "--resync-mode=newer",
        "--conflict-resolve",
        "--conflict-loser=delete",
        "--conflict-suffix",
        "--suffix-keep-extension",
    ] {
        let message = input_message(check_rclone_args(&[flag.to_string()]));
        assert!(message.contains(flag), "{message}");
    }
}

#[test]
fn display_and_lock_paths() {
    let home = Some(Path::new("/Users/me"));
    assert_eq!(display_path(Path::new("/Users/me"), home), "~");
    assert_eq!(display_path(Path::new("/Users/me/a b"), home), "~/a b");
    assert_eq!(display_path(Path::new("/Users/meow"), home), "/Users/meow");
    assert_eq!(display_path(Path::new("/Users/me/a"), None), "/Users/me/a");
    assert_eq!(
        lock_path(Path::new("/c/config.json")),
        PathBuf::from("/c/config.json.lock")
    );
}

#[test]
fn errors_display_their_message() {
    assert_eq!(ConfigError::Input("bad".into()).to_string(), "bad");
    assert_eq!(ConfigError::Io("io".into()).to_string(), "io");
    assert_eq!(ConfigError::Format("fmt".into()).to_string(), "fmt");
    assert_eq!(Mode::Twoway.to_string(), "twoway");
    assert_eq!(Conflict::Path2.to_string(), "path2");
}
