//! Everything rcjob does with the rclone executable (see specs/rclone/spec.md).

use crate::config::{Job, Mode};
use std::ffi::OsString;
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// Options that apply to every rclone call of a run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Flags {
    pub dry_run: bool,
    pub verbose: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// Oldest rclone that supports every bisync flag rcjob passes (RCL-03).
pub const MIN_BISYNC: Version = Version {
    major: 1,
    minor: 66,
    patch: 0,
};

/// The rclone arguments for one job, without the program name (RCL-01).
pub fn build_args(job: &Job, flags: Flags) -> Vec<OsString> {
    let command = match job.mode {
        Mode::Oneway => "sync",
        Mode::Copy => "copy",
        Mode::Twoway => "bisync",
    };
    let mut args: Vec<OsString> = vec![
        command.into(),
        job.local.clone().into_os_string(),
        job.remote.clone().into(),
    ];
    if job.mode == Mode::Twoway {
        let conflict = job.conflict.to_string();
        // The loser and suffix are pinned so conflict files are always NAME.conflictN,
        // never deleted, whatever rclone's defaults become.
        for arg in [
            "--conflict-resolve",
            conflict.as_str(),
            "--conflict-loser",
            "num",
            "--conflict-suffix",
            "conflict",
            "--resilient",
            "--recover",
        ] {
            args.push(arg.into());
        }
        if !job.initialized {
            for arg in ["--resync", "--resync-mode", "newer"] {
                args.push(arg.into());
            }
        }
    }
    args.extend(job.rclone_args.iter().map(OsString::from));
    if flags.dry_run {
        args.push("--dry-run".into());
    }
    if flags.verbose {
        args.push("-v".into());
    }
    args
}

/// Arguments that create the remote directory bisync needs before its first run (RCL-02).
pub fn mkdir_args(remote: &str) -> Vec<OsString> {
    vec!["mkdir".into(), remote.into()]
}

/// Reads `vX.Y[.Z]` from the first line of `rclone version` output (RCL-03).
pub fn parse_version(text: &str) -> Option<Version> {
    let line = text.lines().next()?;
    line.match_indices('v')
        .find_map(|(i, _)| parse_dotted(&line[i + 1..]))
}

fn parse_dotted(s: &str) -> Option<Version> {
    let mut parts = [0u32; 3];
    let mut rest = s;
    for (index, part) in parts.iter_mut().enumerate() {
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        if digits == 0 {
            if index == 2 {
                break; // the patch number is optional
            }
            return None;
        }
        *part = rest[..digits].parse().ok()?;
        rest = &rest[digits..];
        if index < 2 {
            match rest.strip_prefix('.') {
                Some(after) => rest = after,
                None if index == 1 => break,
                None => return None,
            }
        }
    }
    Some(Version {
        major: parts[0],
        minor: parts[1],
        patch: parts[2],
    })
}

/// A command line that can be pasted into a POSIX shell (RCL-04).
pub fn command_line(program: &Path, args: &[OsString]) -> String {
    let name = program
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| program.display().to_string());
    let mut out = shell_quote(&name);
    for arg in args {
        out.push(' ');
        out.push_str(&shell_quote(&arg.to_string_lossy()));
    }
    out
}

/// Quotes one argument for a POSIX shell (RCL-04).
pub fn shell_quote(s: &str) -> String {
    if s.is_empty() {
        return "''".into();
    }
    if s.chars()
        .all(|c| c.is_ascii_alphanumeric() || "-_./:=@,+%".contains(c))
    {
        return s.into();
    }
    format!("'{}'", s.replace('\'', r"'\''"))
}

#[derive(Debug)]
pub enum RcloneError {
    /// rclone could not be started, or `rclone version` failed.
    Spawn(String),
}

impl fmt::Display for RcloneError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            RcloneError::Spawn(m) => f.write_str(m),
        }
    }
}

/// How rcjob talks to rclone; tests substitute a fake.
pub trait Rclone {
    /// The program shown in printed commands.
    fn program(&self) -> &Path;
    /// Runs `rclone version` and returns its standard output (RCL-05).
    fn version(&mut self) -> Result<String, RcloneError>;
    /// Runs rclone to completion; `None` means it was ended by a signal (RCL-06).
    fn run(&mut self, args: &[OsString]) -> Result<Option<i32>, RcloneError>;
    /// Whether this process has received Ctrl-C or SIGTERM (RCL-07).
    fn interrupted(&self) -> bool;
}

/// Calls the real rclone executable.
pub struct SystemRclone {
    program: PathBuf,
}

impl SystemRclone {
    pub fn new(program: PathBuf) -> Self {
        SystemRclone { program }
    }
}

const POLL_INTERVAL: Duration = Duration::from_millis(50);

impl Rclone for SystemRclone {
    fn program(&self) -> &Path {
        &self.program
    }

    fn version(&mut self) -> Result<String, RcloneError> {
        let output = Command::new(&self.program)
            .arg("version")
            .stdin(Stdio::null())
            .output()
            .map_err(|e| self.spawn_error(e))?;
        if !output.status.success() {
            return Err(RcloneError::Spawn(format!(
                "`{} version` failed ({})",
                self.program.display(),
                output.status
            )));
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    fn run(&mut self, args: &[OsString]) -> Result<Option<i32>, RcloneError> {
        let terms_before = SIGTERMS.load(Ordering::SeqCst);
        let mut child = Command::new(&self.program)
            .args(args)
            .spawn()
            .map_err(|e| self.spawn_error(e))?;
        let mut forwarded = false;
        loop {
            if let Some(status) = child.try_wait().map_err(|e| self.spawn_error(e))? {
                return Ok(status.code());
            }
            if !forwarded && SIGTERMS.load(Ordering::SeqCst) > terms_before {
                // Let rclone shut down cleanly (bisync removes its lock file); never SIGKILL.
                unsafe { libc::kill(child.id() as libc::pid_t, libc::SIGTERM) };
                forwarded = true;
            }
            std::thread::sleep(POLL_INTERVAL);
        }
    }

    fn interrupted(&self) -> bool {
        INTERRUPTS.load(Ordering::SeqCst) > 0
    }
}

impl SystemRclone {
    fn spawn_error(&self, e: std::io::Error) -> RcloneError {
        RcloneError::Spawn(format!("cannot run {}: {e}", self.program.display()))
    }
}

static INTERRUPTS: AtomicUsize = AtomicUsize::new(0);
static SIGTERMS: AtomicUsize = AtomicUsize::new(0);

extern "C" fn record_signal(signal: libc::c_int) {
    // Only atomic stores: async-signal-safe.
    INTERRUPTS.fetch_add(1, Ordering::SeqCst);
    if signal == libc::SIGTERM {
        SIGTERMS.fetch_add(1, Ordering::SeqCst);
    }
}

/// Records Ctrl-C and SIGTERM instead of dying, so the running rclone can finish (RCL-07).
pub fn install_signal_handlers() {
    let handler = record_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
    unsafe {
        libc::signal(libc::SIGINT, handler);
        libc::signal(libc::SIGTERM, handler);
    }
}

#[cfg(test)]
mod test;
