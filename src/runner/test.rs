use super::*;
use crate::config::{Conflict, Job, Mode};
use crate::rclone::RcloneError;
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

fn temp_dir() -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "rcjob-run-{}-{}",
        std::process::id(),
        NEXT_DIR.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

type Hook = Box<dyn FnMut(&[String])>;

/// Records calls; results are chosen by subcommand (`sync`, `bisync`, `mkdir`, ...).
struct Fake {
    program: PathBuf,
    calls: Vec<Vec<String>>,
    results: HashMap<&'static str, Result<Option<i32>, String>>,
    hook: Option<Hook>,
    interrupt_after: Option<usize>,
}

impl Fake {
    fn new() -> Self {
        Fake {
            program: PathBuf::from("/fake/rclone"),
            calls: vec![],
            results: HashMap::new(),
            hook: None,
            interrupt_after: None,
        }
    }
    fn result(mut self, command: &'static str, result: Result<Option<i32>, String>) -> Self {
        self.results.insert(command, result);
        self
    }
    fn commands(&self) -> Vec<String> {
        self.calls.iter().map(|c| c[0].clone()).collect()
    }
}

impl Rclone for Fake {
    fn program(&self) -> &Path {
        &self.program
    }
    fn version(&mut self) -> Result<String, RcloneError> {
        Ok("rclone v1.76.1".into())
    }
    fn run(&mut self, args: &[OsString]) -> Result<Option<i32>, RcloneError> {
        let args: Vec<String> = args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        if let Some(hook) = self.hook.as_mut() {
            hook(&args);
        }
        let result = self
            .results
            .get(args[0].as_str())
            .cloned()
            .unwrap_or(Ok(Some(0)));
        self.calls.push(args);
        result.map_err(RcloneError::Spawn)
    }
    fn interrupted(&self) -> bool {
        self.interrupt_after.is_some_and(|n| self.calls.len() >= n)
    }
}

struct Area {
    root: PathBuf,
    config: Config,
    config_path: PathBuf,
}

impl Area {
    fn new() -> Self {
        let root = temp_dir();
        let config_path = root.join("cfg/config.json");
        Area {
            root,
            config: Config::default(),
            config_path,
        }
    }

    /// Adds a job whose local directory exists and holds one file.
    fn job(&mut self, name: &str, mode: Mode) -> PathBuf {
        let local = self.root.join(name);
        fs::create_dir_all(&local).unwrap();
        fs::write(local.join("file.txt"), b"x").unwrap();
        self.raw_job(name, mode, local.clone());
        local
    }

    fn raw_job(&mut self, name: &str, mode: Mode, local: PathBuf) {
        self.config.jobs.push(Job {
            name: name.into(),
            local,
            remote: format!("remote:{name}"),
            mode,
            conflict: Conflict::None,
            initialized: false,
            rclone_args: vec![],
        });
    }

    fn run(
        &mut self,
        fake: &mut Fake,
        selected: &[usize],
        version: Option<Version>,
        options: Options,
    ) -> (Summary, String, String) {
        let mut out = Vec::new();
        let mut err = Vec::new();
        let home = self.root.clone();
        let mut session = Session {
            config: &mut self.config,
            config_path: &self.config_path,
            home: Some(&home),
            rclone: fake,
            version,
            out: &mut out,
            err: &mut err,
        };
        let summary = run_jobs(&mut session, selected, options);
        (
            summary,
            String::from_utf8(out).unwrap(),
            String::from_utf8(err).unwrap(),
        )
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

const V176: Option<Version> = Some(Version {
    major: 1,
    minor: 76,
    patch: 1,
});

fn summary(ok: usize, failed: usize, skipped: usize, interrupted: bool) -> Summary {
    Summary {
        ok,
        failed,
        skipped,
        interrupted,
    }
}

#[test]
fn runs_selected_jobs_in_order_with_headers_and_summary() {
    let mut area = Area::new();
    area.job("one", Mode::Oneway);
    area.job("two", Mode::Copy);
    area.job("three", Mode::Twoway);
    area.config.jobs[2].initialized = true;
    let mut fake = Fake::new();
    let (result, out, err) = area.run(&mut fake, &[2, 0, 1], V176, Options::default());
    assert_eq!(fake.commands(), ["bisync", "sync", "copy"]);
    assert_eq!(result, summary(3, 0, 0, false));
    assert_eq!(err, "");
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "");
    assert_eq!(lines[1], "[1/3] three  twoway  ~/three -> remote:three");
    assert!(lines[2].starts_with("$ rclone bisync "), "{}", lines[2]);
    assert_eq!(lines[4], "[2/3] one  oneway  ~/one -> remote:one");
    assert!(lines[5].starts_with("$ rclone sync "), "{}", lines[5]);
    assert_eq!(lines[7], "[3/3] two  copy  ~/two -> remote:two");
    assert_eq!(*lines.last().unwrap(), "Done: 3 ok, 0 failed, 0 skipped");
    assert!(!out.contains("DRY RUN"));
}

#[test]
fn missing_local_directory_fails_without_calling_rclone() {
    let mut area = Area::new();
    let missing = area.root.join("unplugged");
    area.raw_job("gone", Mode::Oneway, missing.clone());
    let file = area.root.join("plain-file");
    fs::write(&file, b"x").unwrap();
    area.raw_job("file", Mode::Copy, file.clone());
    let mut fake = Fake::new();
    let (result, out, err) = area.run(&mut fake, &[0, 1], V176, Options::default());
    assert!(fake.calls.is_empty());
    assert_eq!(result, summary(0, 2, 0, false));
    for path in [&missing, &file] {
        assert!(
            err.contains(&format!(
                "FAILED: local directory {} does not exist; rclone was not run.",
                path.display()
            )),
            "{err}"
        );
    }
    assert!(out.ends_with("Done: 0 ok, 2 failed, 0 skipped\n"));
}

#[test]
fn empty_oneway_source_is_skipped_unless_forced() {
    let mut area = Area::new();
    let empty = area.root.join("empty");
    fs::create_dir_all(&empty).unwrap();
    fs::write(empty.join(".DS_Store"), b"").unwrap();
    area.raw_job("sync", Mode::Oneway, empty.clone());
    area.raw_job("copy", Mode::Copy, empty.clone());
    area.raw_job("both", Mode::Twoway, empty.clone());
    area.config.jobs[2].initialized = true;
    let mut fake = Fake::new();
    let (result, _, err) = area.run(&mut fake, &[0, 1, 2], V176, Options::default());
    assert_eq!(fake.commands(), ["copy", "bisync"]);
    assert_eq!(result, summary(2, 0, 1, false));
    assert!(err.contains(&format!(
        "SKIPPED: {} is empty, and a oneway sync would delete everything in remote:sync. \
         Run again with --force if that is intended.",
        empty.display()
    )));
    let mut fake = Fake::new();
    let forced = Options {
        force: true,
        ..Options::default()
    };
    let (result, _, err) = area.run(&mut fake, &[0, 1, 2], V176, forced);
    assert_eq!(fake.commands(), ["sync", "copy", "bisync"]);
    assert_eq!(result, summary(3, 0, 0, false));
    assert!(!err.contains("SKIPPED"));
}

#[test]
fn twoway_requires_minimum_rclone_version() {
    let mut area = Area::new();
    area.job("both", Mode::Twoway);
    area.config.jobs[0].initialized = true;
    area.job("pics", Mode::Copy);
    let old = Some(Version {
        major: 1,
        minor: 65,
        patch: 0,
    });
    let mut fake = Fake::new();
    let (result, _, err) = area.run(&mut fake, &[0, 1], old, Options::default());
    assert_eq!(fake.commands(), ["copy"]);
    assert_eq!(result, summary(1, 1, 0, false));
    assert!(err.contains("FAILED: twoway jobs need rclone v1.66 or later (found v1.65.0)."));
    let mut fake = Fake::new();
    let (result, _, err) = area.run(&mut fake, &[0, 1], None, Options::default());
    assert_eq!(fake.commands(), ["bisync", "copy"]);
    assert_eq!(result, summary(2, 0, 0, false));
    assert!(
        err.contains(
            "warning: could not read the rclone version; twoway jobs need v1.66 or later."
        )
    );
}

#[test]
fn twoway_first_run_creates_remote_resyncs_and_saves_state() {
    let mut area = Area::new();
    area.job("notes", Mode::Twoway);
    let mut fake = Fake::new();
    let (result, out, _) = area.run(&mut fake, &[0], V176, Options::default());
    assert_eq!(result, summary(1, 0, 0, false));
    assert_eq!(fake.calls[0], ["mkdir", "remote:notes"]);
    assert_eq!(fake.calls[1][0], "bisync");
    assert!(fake.calls[1].ends_with(&["--resync".into(), "--resync-mode".into(), "newer".into()]));
    assert!(out.contains("Baseline created; later runs of notes sync changes in both directions."));
    assert!(out.contains("$ rclone mkdir remote:notes"));
    assert!(Config::load(&area.config_path).unwrap().jobs[0].initialized);
    assert!(area.config.jobs[0].initialized);

    let mut fake = Fake::new();
    let (_, out, _) = area.run(&mut fake, &[0], V176, Options::default());
    assert_eq!(fake.commands(), ["bisync"]);
    assert!(!fake.calls[0].contains(&"--resync".to_string()));
    assert!(!out.contains("Baseline created"));
}

#[test]
fn twoway_init_failures_leave_state_unchanged() {
    let mut area = Area::new();
    area.job("notes", Mode::Twoway);

    let mut fake = Fake::new().result("mkdir", Ok(Some(1)));
    let (result, _, err) = area.run(&mut fake, &[0], V176, Options::default());
    assert_eq!(fake.commands(), ["mkdir"]);
    assert_eq!(result, summary(0, 1, 0, false));
    assert!(err.contains("FAILED: could not create remote:notes (rclone exited with code 1)."));

    let mut fake = Fake::new().result("mkdir", Ok(None));
    let (_, _, err) = area.run(&mut fake, &[0], V176, Options::default());
    assert!(
        err.contains("FAILED: could not create remote:notes (rclone was terminated by a signal).")
    );

    let mut fake = Fake::new().result("mkdir", Err("cannot run /fake/rclone".into()));
    let (_, _, err) = area.run(&mut fake, &[0], V176, Options::default());
    assert!(err.contains("FAILED: cannot run /fake/rclone"));

    let mut fake = Fake::new().result("bisync", Ok(Some(2)));
    let (result, _, _) = area.run(&mut fake, &[0], V176, Options::default());
    assert_eq!(fake.commands(), ["mkdir", "bisync"]);
    assert_eq!(result, summary(0, 1, 0, false));
    assert!(!area.config.jobs[0].initialized);
    assert!(!area.config_path.exists());

    let blocker = area.root.join("blocker");
    fs::write(&blocker, b"x").unwrap();
    area.config_path = blocker.join("config.json");
    let mut fake = Fake::new();
    let (result, out, err) = area.run(&mut fake, &[0], V176, Options::default());
    assert_eq!(result, summary(0, 1, 0, false));
    assert!(err.contains(&format!(
        "FAILED: sync succeeded but saving {} failed:",
        area.config_path.display()
    )));
    assert!(err.contains("the next run will use --resync again."));
    assert!(!out.contains("Baseline created"));
}

#[test]
fn dry_run_adds_flag_and_changes_no_state() {
    let mut area = Area::new();
    let notes = area.job("notes", Mode::Twoway);
    fs::write(notes.join("old.md.conflict1"), b"x").unwrap();
    area.job("work", Mode::Oneway);
    let mut fake = Fake::new();
    let dry = Options {
        dry_run: true,
        ..Options::default()
    };
    let (result, out, err) = area.run(&mut fake, &[0, 1], V176, dry);
    assert!(out.starts_with("DRY RUN: rclone runs with --dry-run; nothing will be changed.\n"));
    assert_eq!(fake.commands(), ["bisync", "sync"]);
    assert!(
        fake.calls
            .iter()
            .all(|c| c.contains(&"--dry-run".to_string()))
    );
    assert!(fake.calls[0].contains(&"--resync".to_string()));
    assert!(!area.config_path.exists());
    assert!(!area.config.jobs[0].initialized);
    assert!(!err.contains("CONFLICTS"));
    assert!(out.ends_with("Done: 2 ok, 0 failed, 0 skipped (dry run)\n"));
    assert_eq!(result, summary(2, 0, 0, false));
}

#[test]
fn conflict_files_are_listed_after_twoway_sync() {
    let mut area = Area::new();
    let notes = area.job("notes", Mode::Twoway);
    area.config.jobs[0].initialized = true;
    let elsewhere = area.root.join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    fs::write(elsewhere.join("hidden.txt.conflict1"), b"x").unwrap();
    std::os::unix::fs::symlink(&elsewhere, notes.join("link")).unwrap();
    let dir = notes.clone();
    let mut fake = Fake::new();
    fake.hook = Some(Box::new(move |_| {
        fs::create_dir_all(dir.join("a")).unwrap();
        fs::write(dir.join("a/notes.md.conflict1"), b"x").unwrap();
        fs::write(dir.join("notes.md.conflict2"), b"x").unwrap();
        for n in 0..22 {
            fs::write(dir.join(format!("f{n:02}.txt.conflict1")), b"x").unwrap();
        }
        for name in ["x.conflict", "y.conflictA", "z.conflict1.bak"] {
            fs::write(dir.join(name), b"x").unwrap();
        }
    }));
    let (result, _, err) = area.run(&mut fake, &[0], V176, Options::default());
    assert_eq!(result, summary(1, 0, 0, false));
    let expected_head = "CONFLICTS: 24 file(s) in ~/notes were changed on both sides; both copies were kept:\n  a/notes.md.conflict1\n  f00.txt.conflict1\n";
    assert!(err.starts_with(expected_head), "{err}");
    assert_eq!(err.lines().filter(|l| l.starts_with("  ")).count(), 21);
    assert!(
        err.contains("  f18.txt.conflict1\n  ... and 4 more\n"),
        "{err}"
    );
    assert!(err.ends_with(
        "Keep the copy you want under the original name and delete the other; the next run syncs your choice.\n"
    ));
}

#[test]
fn find_conflicts_matches_numbered_suffix_only() {
    let root = temp_dir();
    fs::create_dir_all(root.join("sub")).unwrap();
    for name in [
        "b.txt.conflict12",
        "sub/a.conflict1",
        "x.conflict",
        "y.conflictA",
        "z.conflict1.bak",
        "conflict1",
    ] {
        fs::write(root.join(name), b"x").unwrap();
    }
    fs::create_dir_all(root.join("dir.conflict1")).unwrap();
    assert_eq!(
        find_conflicts(&root),
        vec![
            PathBuf::from("b.txt.conflict12"),
            PathBuf::from("sub/a.conflict1")
        ]
    );
    assert!(find_conflicts(&root.join("missing")).is_empty());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn rclone_failures_are_reported_with_resync_hint_on_code_7() {
    let mut area = Area::new();
    area.job("one", Mode::Oneway);
    area.job("two", Mode::Twoway);
    area.config.jobs[1].initialized = true;
    area.job("pics", Mode::Copy);
    let mut fake = Fake::new()
        .result("sync", Ok(Some(7)))
        .result("bisync", Ok(Some(7)))
        .result("copy", Ok(None));
    let (result, _, err) = area.run(&mut fake, &[0, 1, 2], V176, Options::default());
    assert_eq!(result, summary(0, 3, 0, false));
    assert_eq!(err.matches("FAILED: rclone exited with code 7.").count(), 2);
    assert_eq!(err.matches("hint:").count(), 1);
    assert!(err.contains(
        "hint: bisync needs a fresh baseline. Check both sides, then run: rcjob reset two && rcjob run --dry-run two"
    ));
    assert!(err.contains("FAILED: rclone was terminated by a signal."));

    let mut fake = Fake::new().result("sync", Err("cannot run /fake/rclone: gone".into()));
    let (result, _, err) = area.run(&mut fake, &[0], V176, Options::default());
    assert_eq!(result, summary(0, 1, 0, false));
    assert!(err.contains("FAILED: cannot run /fake/rclone: gone"));
}

#[test]
fn interrupt_stops_before_next_job() {
    let mut area = Area::new();
    area.job("a", Mode::Copy);
    area.job("b", Mode::Copy);
    area.job("c", Mode::Copy);
    let mut fake = Fake::new();
    fake.interrupt_after = Some(1);
    let (result, out, _) = area.run(&mut fake, &[0, 1, 2], V176, Options::default());
    assert_eq!(fake.calls.len(), 1);
    assert_eq!(result, summary(1, 0, 2, true));
    assert!(out.ends_with("Done: 1 ok, 0 failed, 2 skipped (interrupted)\n"));

    let mut fake = Fake::new();
    fake.interrupt_after = Some(0);
    let dry = Options {
        dry_run: true,
        ..Options::default()
    };
    let (result, out, _) = area.run(&mut fake, &[0, 1], V176, dry);
    assert!(fake.calls.is_empty());
    assert_eq!(result, summary(0, 0, 2, true));
    assert!(out.ends_with("Done: 0 ok, 0 failed, 2 skipped (dry run) (interrupted)\n"));
}
