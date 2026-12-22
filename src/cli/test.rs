use super::*;
use crate::config::{Config, Conflict, Job, Mode};
use crate::rclone::{Rclone, RcloneError};
use crate::tools::file_lock::FileLock;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

type Calls = Rc<RefCell<Vec<Vec<String>>>>;

struct FakeRclone {
    program: PathBuf,
    calls: Calls,
    version: Result<String, String>,
    results: HashMap<&'static str, i32>,
    interrupt_after: Option<usize>,
}

impl Rclone for FakeRclone {
    fn program(&self) -> &Path {
        &self.program
    }
    fn version(&mut self) -> Result<String, RcloneError> {
        self.version.clone().map_err(RcloneError::Spawn)
    }
    fn run(&mut self, args: &[OsString]) -> Result<Option<i32>, RcloneError> {
        let args: Vec<String> = args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let code = *self.results.get(args[0].as_str()).unwrap_or(&0);
        self.calls.borrow_mut().push(args);
        Ok(Some(code))
    }
    fn interrupted(&self) -> bool {
        self.interrupt_after
            .is_some_and(|n| self.calls.borrow().len() >= n)
    }
}

struct FakeBackend {
    programs: Vec<PathBuf>,
    calls: Calls,
    version: Result<String, String>,
    results: HashMap<&'static str, i32>,
    interrupt_after: Option<usize>,
}

impl Backend for FakeBackend {
    fn rclone(&mut self, program: PathBuf) -> Box<dyn Rclone> {
        self.programs.push(program.clone());
        Box::new(FakeRclone {
            program,
            calls: self.calls.clone(),
            version: self.version.clone(),
            results: self.results.clone(),
            interrupt_after: self.interrupt_after,
        })
    }
}

struct T {
    _serial: std::sync::MutexGuard<'static, ()>,
    root: PathBuf,
    home: PathBuf,
    env: Env,
    backend: FakeBackend,
}

impl T {
    fn new() -> T {
        let root = std::env::temp_dir().join(format!(
            "rcjob-cli-{}-{}",
            std::process::id(),
            NEXT_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        let home = root.join("home");
        fs::create_dir_all(&home).unwrap();
        let bin = root.join("bin");
        fs::create_dir_all(&bin).unwrap();
        executable(&bin.join("rclone"));
        T {
            _serial: crate::tools::file_lock::test::serial(),
            env: Env {
                home: Some(home.clone()),
                xdg_config_home: None,
                rcjob_config: None,
                rcjob_rclone: None,
                path: Some(bin.into_os_string()),
                cwd: home.clone(),
            },
            root,
            home,
            backend: FakeBackend {
                programs: vec![],
                calls: Rc::new(RefCell::new(vec![])),
                version: Ok("rclone v1.76.1\n- os/version: test\n".into()),
                results: HashMap::new(),
                interrupt_after: None,
            },
        }
    }

    fn run(&mut self, args: &[&str]) -> (i32, String, String) {
        let mut argv = vec![OsString::from("rcjob")];
        argv.extend(args.iter().map(OsString::from));
        let mut out = Vec::new();
        let mut err = Vec::new();
        let code = run(argv, &self.env, &mut self.backend, &mut out, &mut err);
        (
            code,
            String::from_utf8(out).unwrap(),
            String::from_utf8(err).unwrap(),
        )
    }

    fn config_path(&self) -> PathBuf {
        self.home.join(".config/rcjob/config.json")
    }

    fn load(&self) -> Config {
        Config::load(&self.config_path()).unwrap()
    }

    /// A non-empty directory under home.
    fn dir(&self, rel: &str) -> PathBuf {
        let p = self.home.join(rel);
        fs::create_dir_all(&p).unwrap();
        fs::write(p.join("file.txt"), b"x").unwrap();
        p
    }

    fn with_jobs(&self, jobs: &[(&str, Mode)]) {
        let mut config = Config::default();
        for (name, mode) in jobs {
            config.jobs.push(Job {
                name: (*name).into(),
                local: self.dir(name),
                remote: format!("gdrive:{name}"),
                mode: *mode,
                conflict: Conflict::None,
                initialized: false,
                rclone_args: vec![],
            });
        }
        config.save(&self.config_path()).unwrap();
    }

    fn calls(&self) -> Vec<Vec<String>> {
        self.backend.calls.borrow().clone()
    }
}

impl Drop for T {
    fn drop(&mut self) {
        let _ = fs::set_permissions(
            self.home.join(".config/rcjob"),
            fs::Permissions::from_mode(0o700),
        );
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn executable(path: &Path) {
    fs::write(path, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn run_executes_all_jobs_and_maps_summary_to_exit_code() {
    let mut t = T::new();
    t.with_jobs(&[("work", Mode::Oneway), ("pics", Mode::Copy)]);
    let (code, out, _) = t.run(&[]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        t.calls().iter().map(|c| c[0].as_str()).collect::<Vec<_>>(),
        ["sync", "copy"]
    );
    assert!(out.contains("Done: 2 ok, 0 failed, 0 skipped"));

    t.backend.calls.borrow_mut().clear();
    let (code, _, _) = t.run(&["run", "-n", "-v"]);
    assert_eq!(code, 0);
    for call in t.calls() {
        assert!(
            call.ends_with(&["--dry-run".into(), "-v".into()]),
            "{call:?}"
        );
    }

    t.backend.results.insert("copy", 1);
    let (code, _, err) = t.run(&[]);
    assert_eq!(code, 1);
    assert!(err.contains("FAILED: rclone exited with code 1."));
}

#[test]
fn run_without_jobs_prints_hint_and_skips_rclone() {
    let mut t = T::new();
    t.env.path = None;
    let (code, out, _) = t.run(&[]);
    assert_eq!(code, 0);
    assert_eq!(
        out,
        "No jobs yet. Add one with: rcjob add LOCAL REMOTE --oneway|--copy|--twoway\n"
    );
    assert!(!t.home.join(".config").exists());
    assert!(t.backend.programs.is_empty());
}

#[test]
fn run_selects_and_deduplicates_jobs() {
    let mut t = T::new();
    t.with_jobs(&[("a", Mode::Copy), ("b", Mode::Copy), ("c", Mode::Copy)]);
    let (code, _, _) = t.run(&["run", "c", "a", "c"]);
    assert_eq!(code, 0);
    let remotes: Vec<String> = t.calls().iter().map(|c| c[2].clone()).collect();
    assert_eq!(remotes, ["gdrive:c", "gdrive:a"]);

    t.backend.calls.borrow_mut().clear();
    let (code, _, err) = t.run(&["run", "missing"]);
    assert_eq!(code, 2);
    assert!(
        err.starts_with("rcjob: no job matches \"missing\""),
        "{err}"
    );
    assert!(t.calls().is_empty());
}

#[test]
fn run_reports_missing_or_broken_rclone_with_code_3() {
    let mut t = T::new();
    t.with_jobs(&[("a", Mode::Copy)]);
    let empty = t.root.join("empty-bin");
    fs::create_dir_all(&empty).unwrap();
    t.env.path = Some(empty.into_os_string());
    let (code, _, err) = t.run(&[]);
    assert_eq!(code, 3);
    assert_eq!(
        err,
        "rcjob: rclone not found; install it (brew install rclone) or set RCJOB_RCLONE\n"
    );

    t.env.path = Some(t.root.join("bin").into_os_string());
    t.backend.version = Err("cannot run rclone: broken".into());
    let (code, _, err) = t.run(&[]);
    assert_eq!(code, 3);
    assert_eq!(err, "rcjob: cannot run rclone: broken\n");
    assert!(t.calls().is_empty());
}

#[test]
fn interrupted_run_exits_with_130() {
    let mut t = T::new();
    t.with_jobs(&[("a", Mode::Copy), ("b", Mode::Copy)]);
    t.backend.interrupt_after = Some(1);
    let (code, out, _) = t.run(&[]);
    assert_eq!(code, 130);
    assert_eq!(t.calls().len(), 1);
    assert!(out.contains("(interrupted)"));
}

#[test]
fn add_saves_jobs_and_prints_mode_notes() {
    let mut t = T::new();
    let docs = t.dir("my docs");
    let notes = t.dir("notes");
    let pics = t.dir("pics");

    let (code, out, err) = t.run(&["add", "~/my docs", "gdrive:Backup/docs/", "--oneway"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        out,
        "added my-docs  oneway  ~/my docs -> gdrive:Backup/docs\n\
         Files in gdrive:Backup/docs that are not in ~/my docs will be deleted on each run. \
         Preview with: rcjob run --dry-run my-docs\n"
    );
    assert_eq!(err, "");

    let (code, out, _) = t.run(&[
        "add",
        "notes",
        "gdrive:notes",
        "--twoway",
        "--conflict",
        "newer",
        "--name",
        "n1",
    ]);
    assert_eq!(code, 0);
    assert!(out.ends_with(
        "The first run builds a baseline with bisync --resync (the newer copy wins where both sides differ). \
         Preview with: rcjob run --dry-run n1\n"
    ));

    let (code, out, err) = t.run(&[
        "add",
        "~/pics",
        "/Volumes/Backup/pics",
        "--copy",
        "--",
        "--exclude",
        "*.tmp",
    ]);
    assert_eq!(code, 0);
    assert_eq!(out, "added pics  copy  ~/pics -> /Volumes/Backup/pics\n");
    assert_eq!(
        err,
        "warning: /Volumes/Backup/pics has no \"name:\" prefix, so rclone treats it as a local path.\n"
    );

    let jobs = t.load().jobs;
    assert_eq!(jobs.len(), 3);
    assert_eq!(
        (
            jobs[0].name.as_str(),
            &jobs[0].local,
            jobs[0].remote.as_str()
        ),
        ("my-docs", &docs, "gdrive:Backup/docs")
    );
    assert_eq!(
        (jobs[1].name.as_str(), &jobs[1].local, jobs[1].mode),
        ("n1", &notes, Mode::Twoway)
    );
    assert_eq!(
        (jobs[1].conflict, jobs[1].initialized),
        (Conflict::Newer, false)
    );
    assert_eq!(
        (&jobs[2].local, &jobs[2].rclone_args),
        (&pics, &vec!["--exclude".to_string(), "*.tmp".into()])
    );
}

#[test]
fn add_rejects_invalid_input_with_code_2() {
    let mut t = T::new();
    t.with_jobs(&[("work", Mode::Copy)]);
    t.dir("other");
    fs::write(t.home.join("plain.txt"), b"x").unwrap();
    let before = fs::read_to_string(t.config_path()).unwrap();
    let cases: Vec<(Vec<&str>, &str)> = vec![
        (vec!["add", "other", "gdrive:o"], "--oneway"),
        (
            vec!["add", "other", "gdrive:o", "--oneway", "--copy"],
            "cannot be used with",
        ),
        (
            vec![
                "add",
                "other",
                "gdrive:o",
                "--oneway",
                "--conflict",
                "newer",
            ],
            "--twoway",
        ),
        (
            vec!["add", "gdrive:o", "other", "--copy"],
            "rcjob: LOCAL comes first: gdrive:o looks like a remote",
        ),
        (
            vec!["add", "nope", "gdrive:o", "--copy"],
            "not an existing directory",
        ),
        (
            vec!["add", "plain.txt", "gdrive:o", "--copy"],
            "not an existing directory",
        ),
        (vec!["add", "other", "", "--copy"], "REMOTE is empty"),
        (
            vec!["add", "other", "gdrive:o", "--copy", "--", "--dry-run"],
            "--dry-run",
        ),
        (
            vec!["add", "other", "gdrive:o", "--copy", "--name", "bad name"],
            "invalid job name",
        ),
        (
            vec!["add", "other", "gdrive:o", "--copy", "--name", "work"],
            "duplicate job name",
        ),
        (
            vec!["add", "work", "gdrive:work", "--oneway"],
            "same local directory and remote",
        ),
    ];
    for (args, needle) in cases {
        let (code, _, err) = t.run(&args);
        assert_eq!(code, 2, "{args:?}: {err}");
        assert!(err.contains(needle), "{args:?}: {err}");
        assert_eq!(fs::read_to_string(t.config_path()).unwrap(), before);
    }
}

#[test]
fn list_prints_aligned_table_and_json() {
    let mut t = T::new();
    let mut config = Config::default();
    let mut add = |name: &str, mode, conflict, initialized, args: &[&str]| {
        config.jobs.push(Job {
            name: name.into(),
            local: t.home.join(name),
            remote: format!("gdrive:{name}"),
            mode,
            conflict,
            initialized,
            rclone_args: args.iter().map(|s| s.to_string()).collect(),
        })
    };
    add(
        "work",
        Mode::Oneway,
        Conflict::None,
        false,
        &["--exclude", "*.tmp"],
    );
    add("notes", Mode::Twoway, Conflict::Newer, false, &[]);
    add("pics", Mode::Twoway, Conflict::None, true, &[]);
    config.save(&t.config_path()).unwrap();

    let (code, out, _) = t.run(&["list"]);
    assert_eq!(code, 0);
    assert_eq!(
        out,
        "#  NAME   MODE    LOCAL    REMOTE        STATE\n\
         1  work   oneway  ~/work   gdrive:work   args: --exclude '*.tmp'\n\
         2  notes  twoway  ~/notes  gdrive:notes  needs resync, conflict=newer\n\
         3  pics   twoway  ~/pics   gdrive:pics   ready\n\
         \n\
         config: ~/.config/rcjob/config.json\n"
    );

    let (code, out, _) = t.run(&["ls", "--format", "json"]);
    assert_eq!(code, 0);
    assert!(out.ends_with("}\n"));
    let value: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(value["config"], t.config_path().display().to_string());
    let jobs = value["jobs"].as_array().unwrap();
    assert_eq!(jobs[0]["number"], 1);
    assert_eq!(jobs[0]["name"], "work");
    assert_eq!(jobs[0]["mode"], "oneway");
    assert_eq!(jobs[0]["local"], t.home.join("work").display().to_string());
    assert_eq!(jobs[0]["remote"], "gdrive:work");
    assert_eq!(
        jobs[0]["rclone_args"],
        serde_json::json!(["--exclude", "*.tmp"])
    );
    assert!(jobs[0].get("conflict").is_none() && jobs[0].get("initialized").is_none());
    assert_eq!(jobs[1]["conflict"], "newer");
    assert_eq!(jobs[1]["initialized"], false);
    assert_eq!(jobs[2]["conflict"], "none");
    assert_eq!(jobs[2]["initialized"], true);
    assert_eq!(jobs[2]["rclone_args"], serde_json::json!([]));

    fs::remove_file(t.config_path()).unwrap();
    let (code, out, _) = t.run(&["list"]);
    assert_eq!(code, 0);
    assert!(out.starts_with("No jobs yet."));
    let (_, out, _) = t.run(&["list", "--format", "json"]);
    let value: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(value["jobs"], serde_json::json!([]));
}

#[test]
fn remove_and_reset_update_the_config() {
    let mut t = T::new();
    t.with_jobs(&[("notes", Mode::Twoway), ("work", Mode::Oneway)]);
    let mut config = t.load();
    config.jobs[0].initialized = true;
    config.save(&t.config_path()).unwrap();

    let (code, out, _) = t.run(&["reset", "notes"]);
    assert_eq!(code, 0);
    assert_eq!(
        out,
        "notes will rebuild its baseline with --resync on the next run.\n"
    );
    assert!(!t.load().jobs[0].initialized);

    let (code, _, err) = t.run(&["reset", "work"]);
    assert_eq!(code, 2);
    assert_eq!(
        err,
        "rcjob: work is a oneway job; reset only applies to twoway jobs.\n"
    );

    let (code, out, _) = t.run(&["remove", "notes"]);
    assert_eq!(code, 0);
    assert_eq!(
        out,
        "removed notes  twoway  ~/notes -> gdrive:notes\n\
         No files were changed on either side.\n\
         bisync state for this pair remains in rclone's cache directory and can be deleted manually.\n"
    );
    let names: Vec<String> = t.load().jobs.into_iter().map(|j| j.name).collect();
    assert_eq!(names, ["work"]);
    assert!(t.home.join("notes/file.txt").exists());

    let (code, out, _) = t.run(&["rm", "1"]);
    assert_eq!(code, 0);
    assert!(!out.contains("bisync state"));
    let (code, _, _) = t.run(&["remove", "missing"]);
    assert_eq!(code, 2);
}

#[test]
fn config_and_rclone_locations_follow_precedence() {
    let mut t = T::new();
    let config_of = |t: &mut T| -> String {
        let (code, out, err) = t.run(&["list", "--format", "json"]);
        assert_eq!(code, 0, "{err}");
        serde_json::from_str::<serde_json::Value>(&out).unwrap()["config"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert_eq!(config_of(&mut t), t.config_path().display().to_string());
    t.env.xdg_config_home = Some("relative".into());
    assert_eq!(config_of(&mut t), t.config_path().display().to_string());
    t.env.xdg_config_home = Some(t.root.join("xdg").into_os_string());
    assert_eq!(
        config_of(&mut t),
        t.root.join("xdg/rcjob/config.json").display().to_string()
    );
    t.env.rcjob_config = Some(t.root.join("c.json").into_os_string());
    assert_eq!(
        config_of(&mut t),
        t.root.join("c.json").display().to_string()
    );
    let (_, out, _) = t.run(&["list", "--format", "json", "--config", "rel.json"]);
    assert!(
        out.contains(&t.home.join("rel.json").display().to_string()),
        "{out}"
    );

    // rclone: PATH order, skipping non-executable files.
    t.env = T::new_env(&t);
    t.with_jobs(&[("a", Mode::Copy)]);
    let bin1 = t.root.join("bin1");
    let bin2 = t.root.join("bin2");
    let bin3 = t.root.join("bin3");
    for dir in [&bin1, &bin2, &bin3] {
        fs::create_dir_all(dir).unwrap();
    }
    fs::write(bin1.join("rclone"), "not executable").unwrap();
    executable(&bin2.join("rclone"));
    executable(&bin3.join("rclone"));
    executable(&bin3.join("myrclone"));
    t.env.path = Some(std::env::join_paths([&bin1, &bin2, &bin3]).unwrap());
    let program = |t: &mut T, args: &[&str]| -> PathBuf {
        let (code, _, err) = t.run(args);
        assert_eq!(code, 0, "{err}");
        t.backend.programs.last().unwrap().clone()
    };
    assert_eq!(program(&mut t, &[]), bin2.join("rclone"));
    t.env.rcjob_rclone = Some("myrclone".into());
    assert_eq!(program(&mut t, &[]), bin3.join("myrclone"));
    t.env.rcjob_rclone = Some("/opt/x/rclone".into());
    assert_eq!(program(&mut t, &[]), PathBuf::from("/opt/x/rclone"));
    assert_eq!(
        program(&mut t, &["--rclone", "./tools/r"]),
        t.home.join("tools/r")
    );

    drop(t);
    let mut bare = T::new();
    bare.env.home = None;
    let (code, _, err) = bare.run(&["list"]);
    assert_eq!(code, 1);
    assert_eq!(
        err,
        "rcjob: cannot determine the config location; set RCJOB_CONFIG or HOME\n"
    );
}

impl T {
    fn new_env(t: &T) -> Env {
        Env {
            home: Some(t.home.clone()),
            xdg_config_home: None,
            rcjob_config: None,
            rcjob_rclone: None,
            path: Some(t.root.join("bin").into_os_string()),
            cwd: t.home.clone(),
        }
    }
}

#[test]
fn commands_fail_fast_when_locked() {
    let mut t = T::new();
    t.with_jobs(&[("notes", Mode::Twoway)]);
    t.dir("other");
    let before = fs::read_to_string(t.config_path()).unwrap();
    let lock_file = t.home.join(".config/rcjob/config.json.lock");
    let _held = FileLock::try_acquire(&lock_file).unwrap();
    for args in [
        vec![],
        vec!["add", "other", "gdrive:other", "--copy"],
        vec!["remove", "notes"],
        vec!["reset", "notes"],
    ] {
        let (code, _, err) = t.run(&args);
        assert_eq!(code, 4, "{args:?}");
        assert_eq!(
            err,
            format!(
                "rcjob: another rcjob is running (lock: {})\n",
                lock_file.display()
            )
        );
    }
    assert_eq!(fs::read_to_string(t.config_path()).unwrap(), before);
    assert!(t.calls().is_empty());
    let (code, _, _) = t.run(&["list"]);
    assert_eq!(code, 0);
}

#[test]
fn config_and_io_errors_map_to_exit_codes() {
    let mut t = T::new();
    fs::create_dir_all(t.config_path().parent().unwrap()).unwrap();
    fs::write(t.config_path(), "{broken").unwrap();
    let (code, _, err) = t.run(&["list"]);
    assert_eq!(code, 5);
    assert!(
        err.contains(&t.config_path().display().to_string()),
        "{err}"
    );
    let (code, _, _) = t.run(&[]);
    assert_eq!(code, 5);

    t.with_jobs(&[("a", Mode::Copy)]);
    t.dir("other");
    let dir = t.config_path().parent().unwrap().to_path_buf();
    fs::write(dir.join("config.json.lock"), b"").unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o500)).unwrap();
    let (code, _, err) = t.run(&["add", "other", "gdrive:other", "--copy"]);
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(code, 1, "{err}");
    assert!(err.starts_with("rcjob: cannot save"), "{err}");

    fs::write(t.root.join("blocker"), b"x").unwrap();
    let config = t.root.join("blocker/config.json");
    let (code, _, err) = t.run(&[
        "--config",
        config.to_str().unwrap(),
        "add",
        "other",
        "gdrive:x",
        "--copy",
    ]);
    assert_eq!(code, 1, "{err}");
    assert!(err.starts_with("rcjob: cannot lock"), "{err}");
}

#[test]
fn help_version_and_parse_errors() {
    let mut t = T::new();
    for args in [vec!["--help"], vec!["add", "--help"], vec!["-h"]] {
        let (code, out, err) = t.run(&args);
        assert_eq!(code, 0);
        assert!(out.contains("Usage:"), "{out}");
        assert_eq!(err, "");
    }
    for flag in ["--version", "-V"] {
        let (code, out, _) = t.run(&[flag]);
        assert_eq!(code, 0);
        assert_eq!(out, format!("rcjob {}\n", env!("CARGO_PKG_VERSION")));
    }
    for args in [vec!["frobnicate", "--x"], vec!["list", "--format", "yaml"]] {
        let (code, out, err) = t.run(&args);
        assert_eq!(code, 2, "{args:?}");
        assert_eq!(out, "");
        assert!(err.contains("error:"), "{err}");
    }
    assert_eq!(fs::read_dir(&t.home).unwrap().count(), 0);
}

#[test]
fn env_from_process_reads_the_environment() {
    let env = Env::from_process();
    assert_eq!(env.cwd, std::env::current_dir().unwrap());
    assert_eq!(env.path, std::env::var_os("PATH"));
}

#[test]
fn errors_from_config_keep_their_category() {
    use crate::config::ConfigError;
    assert_eq!(CliError::from(ConfigError::Input("i".into())).code(), 2);
    assert_eq!(CliError::from(ConfigError::Io("i".into())).code(), 5);
    assert_eq!(CliError::from(ConfigError::Format("f".into())).code(), 5);
}

#[test]
fn global_flags_go_anywhere_and_run_flags_need_run() {
    let mut t = T::new();
    let config = t.root.join("custom.json");
    let config = config.to_str().unwrap();
    for args in [
        vec!["--config", config, "list"],
        vec!["list", "--config", config],
    ] {
        let (code, out, err) = t.run(&args);
        assert_eq!(code, 0, "{args:?}: {err}");
        assert!(out.starts_with("No jobs yet."));
    }
    let (code, _, err) = t.run(&["notes"]);
    assert_eq!(code, 2);
    assert!(err.contains("unrecognized subcommand"), "{err}");
    for args in [
        vec!["-n", "list"],
        vec!["--force", "run"],
        vec!["-v", "remove", "x"],
    ] {
        let (code, out, err) = t.run(&args);
        assert_eq!(code, 2, "{args:?}");
        assert_eq!(out, "");
        assert_eq!(
            err,
            "rcjob: --dry-run, --verbose and --force go after the subcommand, e.g. rcjob run --dry-run JOB\n"
        );
    }
    assert_eq!(fs::read_dir(&t.home).unwrap().count(), 0);
}
