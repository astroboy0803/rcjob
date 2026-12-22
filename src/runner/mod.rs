//! Runs the selected jobs one after another (see specs/runner/spec.md).

use crate::config::{Config, Job, Mode, display_path};
use crate::rclone::{
    Flags, MIN_BISYNC, Rclone, RcloneError, Version, build_args, command_line, mkdir_args,
};
use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

const CONFLICT_LIST_LIMIT: usize = 20;
/// bisync's exit code for a critical abort that needs `--resync` to recover.
const BISYNC_NEEDS_RESYNC: i32 = 7;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Options {
    pub dry_run: bool,
    pub verbose: bool,
    /// Run oneway jobs even when the local directory is empty.
    pub force: bool,
}

/// Every selected job is counted exactly once in `ok`, `failed` or `skipped`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Summary {
    pub ok: usize,
    pub failed: usize,
    pub skipped: usize,
    pub interrupted: bool,
}

/// What a run needs; the caller holds the config lock for the whole run.
pub struct Session<'a> {
    pub config: &'a mut Config,
    pub config_path: &'a Path,
    pub home: Option<&'a Path>,
    pub rclone: &'a mut dyn Rclone,
    /// Parsed `rclone version`; `None` when it could not be parsed.
    pub version: Option<Version>,
    pub out: &'a mut dyn Write,
    pub err: &'a mut dyn Write,
}

enum Outcome {
    Ok,
    Failed,
    Skipped,
}

// Output errors (e.g. a closed pipe) must not stop a sync, so they are ignored.
macro_rules! say {
    ($w:expr, $($arg:tt)*) => {{ let _ = writeln!($w, $($arg)*); }};
}

/// Runs `selected` (indexes into `session.config.jobs`) in order (RUN-01 to RUN-10).
pub fn run_jobs(session: &mut Session, selected: &[usize], options: Options) -> Summary {
    let mut summary = Summary::default();
    if options.dry_run {
        say!(
            session.out,
            "DRY RUN: rclone runs with --dry-run; nothing will be changed."
        );
    }
    let total = selected.len();
    for (position, &index) in selected.iter().enumerate() {
        if session.rclone.interrupted() {
            summary.skipped += total - position;
            break;
        }
        let job = &session.config.jobs[index];
        say!(
            session.out,
            "\n[{}/{total}] {}  {}  {} -> {}",
            position + 1,
            job.name,
            job.mode,
            display_path(&job.local, session.home),
            job.remote
        );
        match run_one(session, index, options) {
            Outcome::Ok => summary.ok += 1,
            Outcome::Failed => summary.failed += 1,
            Outcome::Skipped => summary.skipped += 1,
        }
    }
    summary.interrupted = session.rclone.interrupted();
    let mut line = format!(
        "\nDone: {} ok, {} failed, {} skipped",
        summary.ok, summary.failed, summary.skipped
    );
    if options.dry_run {
        line.push_str(" (dry run)");
    }
    if summary.interrupted {
        line.push_str(" (interrupted)");
    }
    say!(session.out, "{line}");
    summary
}

/// The single-job flow fixed by the spec: checks first, state written only after success.
fn run_one(session: &mut Session, index: usize, options: Options) -> Outcome {
    let job = session.config.jobs[index].clone();
    if !job.local.is_dir() {
        say!(
            session.err,
            "FAILED: local directory {} does not exist; rclone was not run.",
            job.local.display()
        );
        return Outcome::Failed;
    }
    if job.mode == Mode::Oneway && !options.force && dir_is_empty(&job.local) {
        say!(
            session.err,
            "SKIPPED: {} is empty, and a oneway sync would delete everything in {}. \
             Run again with --force if that is intended.",
            job.local.display(),
            job.remote
        );
        return Outcome::Skipped;
    }
    let twoway = job.mode == Mode::Twoway;
    if twoway {
        match session.version {
            Some(v) if v < MIN_BISYNC => {
                say!(
                    session.err,
                    "FAILED: twoway jobs need rclone {} or later (found v{v}).",
                    minimum()
                );
                return Outcome::Failed;
            }
            Some(_) => {}
            None => say!(
                session.err,
                "warning: could not read the rclone version; twoway jobs need {} or later.",
                minimum()
            ),
        }
        if !job.initialized && !options.dry_run {
            // bisync needs both base directories to exist; --resync does not create the remote.
            match execute(session, &mkdir_args(&job.remote)) {
                Ok(Some(0)) => {}
                Ok(Some(code)) => {
                    say!(
                        session.err,
                        "FAILED: could not create {} (rclone exited with code {code}).",
                        job.remote
                    );
                    return Outcome::Failed;
                }
                Ok(None) => {
                    say!(
                        session.err,
                        "FAILED: could not create {} (rclone was terminated by a signal).",
                        job.remote
                    );
                    return Outcome::Failed;
                }
                Err(e) => {
                    say!(session.err, "FAILED: {e}");
                    return Outcome::Failed;
                }
            }
        }
    }
    let flags = Flags {
        dry_run: options.dry_run,
        verbose: options.verbose,
    };
    match execute(session, &build_args(&job, flags)) {
        Ok(Some(0)) => {}
        Ok(Some(code)) => {
            say!(session.err, "FAILED: rclone exited with code {code}.");
            if twoway && code == BISYNC_NEEDS_RESYNC {
                say!(
                    session.err,
                    "hint: bisync needs a fresh baseline. Check both sides, then run: \
                     rcjob reset {name} && rcjob run --dry-run {name}",
                    name = job.name
                );
            }
            return Outcome::Failed;
        }
        Ok(None) => {
            say!(session.err, "FAILED: rclone was terminated by a signal.");
            return Outcome::Failed;
        }
        Err(e) => {
            say!(session.err, "FAILED: {e}");
            return Outcome::Failed;
        }
    }
    if twoway && !options.dry_run {
        if !job.initialized && !save_initialized(session, index, &job) {
            return Outcome::Failed;
        }
        report_conflicts(session, &job);
    }
    Outcome::Ok
}

fn minimum() -> String {
    format!("v{}.{}", MIN_BISYNC.major, MIN_BISYNC.minor)
}

fn execute(session: &mut Session, args: &[OsString]) -> Result<Option<i32>, RcloneError> {
    say!(
        session.out,
        "$ {}",
        command_line(session.rclone.program(), args)
    );
    // rclone writes straight to the terminal; flush so our lines come first.
    let _ = session.out.flush();
    let _ = session.err.flush();
    session.rclone.run(args)
}

fn save_initialized(session: &mut Session, index: usize, job: &Job) -> bool {
    session.config.jobs[index].initialized = true;
    match session.config.save(session.config_path) {
        Ok(()) => {
            say!(
                session.out,
                "Baseline created; later runs of {} sync changes in both directions.",
                job.name
            );
            true
        }
        Err(e) => {
            // Keep memory in line with the file so a later save cannot record it either.
            session.config.jobs[index].initialized = false;
            say!(
                session.err,
                "FAILED: sync succeeded but saving {} failed: {e}; the next run will use --resync again.",
                session.config_path.display()
            );
            false
        }
    }
}

fn report_conflicts(session: &mut Session, job: &Job) {
    let found = find_conflicts(&job.local);
    if found.is_empty() {
        return;
    }
    say!(
        session.err,
        "CONFLICTS: {} file(s) in {} were changed on both sides; both copies were kept:",
        found.len(),
        display_path(&job.local, session.home)
    );
    for path in found.iter().take(CONFLICT_LIST_LIMIT) {
        say!(session.err, "  {}", path.display());
    }
    if found.len() > CONFLICT_LIST_LIMIT {
        say!(
            session.err,
            "  ... and {} more",
            found.len() - CONFLICT_LIST_LIMIT
        );
    }
    say!(
        session.err,
        "Keep the copy you want under the original name and delete the other; \
         the next run syncs your choice."
    );
}

fn dir_is_empty(dir: &Path) -> bool {
    match fs::read_dir(dir) {
        Ok(entries) => entries
            .filter_map(Result::ok)
            .all(|e| e.file_name() == ".DS_Store"),
        // Unreadable: let rclone report the real problem.
        Err(_) => false,
    }
}

/// Files under `dir` named `NAME.conflictN`, relative to `dir` and sorted (RUN-07).
/// Symlinked directories are not followed and unreadable entries are skipped.
pub fn find_conflicts(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    walk(dir, Path::new(""), &mut found);
    found.sort();
    found
}

fn walk(dir: &Path, relative: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name();
        let rel = relative.join(&name);
        if kind.is_dir() {
            walk(&entry.path(), &rel, found);
        } else if kind.is_file() && is_conflict_name(&name.to_string_lossy()) {
            found.push(rel);
        }
    }
}

fn is_conflict_name(name: &str) -> bool {
    match name.rfind(".conflict") {
        Some(at) if at > 0 => {
            let number = &name[at + ".conflict".len()..];
            !number.is_empty() && number.chars().all(|c| c.is_ascii_digit())
        }
        _ => false,
    }
}

#[cfg(test)]
mod test;
