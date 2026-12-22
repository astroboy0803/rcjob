//! Job list model and config file contract (see specs/config/spec.md).

use crate::tools::atomic_file::write_atomic_0600;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::fmt;
use std::fs::{self, DirBuilder};
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Component, Path, PathBuf};

/// The only config format version this build reads and writes.
pub const CONFIG_VERSION: u32 = 1;

const MAX_NAME_LEN: usize = 64;
const RESERVED_NAMES: [&str; 8] = ["run", "add", "list", "ls", "remove", "rm", "reset", "help"];
const MANAGED_FLAGS: [&str; 10] = [
    "--dry-run",
    "-n",
    "--interactive",
    "-i",
    "--resync",
    "--resync-mode",
    "--conflict-resolve",
    "--conflict-loser",
    "--conflict-suffix",
    "--suffix-keep-extension",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// `rclone sync`: the remote becomes identical to the local directory.
    Oneway,
    /// `rclone copy`: new and changed files only, never deletes.
    Copy,
    /// `rclone bisync`.
    Twoway,
}

/// Values of `rclone bisync --conflict-resolve`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Conflict {
    #[default]
    None,
    Newer,
    Older,
    Larger,
    Smaller,
    Path1,
    Path2,
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Mode::Oneway => "oneway",
            Mode::Copy => "copy",
            Mode::Twoway => "twoway",
        })
    }
}

impl fmt::Display for Conflict {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            Conflict::None => "none",
            Conflict::Newer => "newer",
            Conflict::Older => "older",
            Conflict::Larger => "larger",
            Conflict::Smaller => "smaller",
            Conflict::Path1 => "path1",
            Conflict::Path2 => "path2",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub name: String,
    pub local: PathBuf,
    pub remote: String,
    pub mode: Mode,
    /// Only meaningful for twoway jobs.
    pub conflict: Conflict,
    /// Only meaningful for twoway jobs: bisync finished its first `--resync`.
    pub initialized: bool,
    pub rclone_args: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub version: u32,
    pub jobs: Vec<Job>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            version: CONFIG_VERSION,
            jobs: Vec::new(),
        }
    }
}

#[derive(Debug)]
pub enum ConfigError {
    /// The config file could not be read.
    Io(String),
    /// The config file's contents are invalid or from a newer rcjob.
    Format(String),
    /// User input (name, selector, path, arguments, duplicate) is invalid.
    Input(String),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ConfigError::Io(m) | ConfigError::Format(m) | ConfigError::Input(m) => f.write_str(m),
        }
    }
}

/// On-disk shape: optional fields so that "present on a non-twoway job" can be detected.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    version: u32,
    jobs: Vec<RawJob>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawJob {
    name: String,
    local: String,
    remote: String,
    mode: Mode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    conflict: Option<Conflict>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    initialized: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rclone_args: Option<Vec<String>>,
}

impl Config {
    /// Loads and validates the config; a missing file is an empty config (CFG-01, CFG-02).
    pub fn load(path: &Path) -> Result<Config, ConfigError> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Config::default()),
            Err(e) => {
                return Err(ConfigError::Io(format!(
                    "cannot read {}: {e}",
                    path.display()
                )));
            }
        };
        let format = |detail: String| ConfigError::Format(format!("{}: {detail}", path.display()));
        let value: serde_json::Value =
            serde_json::from_slice(&bytes).map_err(|e| format(e.to_string()))?;
        match value.get("version").and_then(serde_json::Value::as_u64) {
            Some(v) if v > u64::from(CONFIG_VERSION) => {
                return Err(format(format!(
                    "config version {v} was written by a newer rcjob; upgrade rcjob to use it"
                )));
            }
            Some(0) => return Err(format("unsupported config version 0".into())),
            _ => {}
        }
        let raw: RawConfig = serde_json::from_value(value).map_err(|e| format(e.to_string()))?;
        let mut config = Config {
            version: raw.version,
            jobs: Vec::with_capacity(raw.jobs.len()),
        };
        for raw_job in raw.jobs {
            let twoway = raw_job.mode == Mode::Twoway;
            if !twoway && (raw_job.conflict.is_some() || raw_job.initialized.is_some()) {
                return Err(format(format!(
                    "job \"{}\": conflict and initialized only apply to twoway jobs",
                    raw_job.name
                )));
            }
            let job = Job {
                name: raw_job.name,
                local: PathBuf::from(raw_job.local),
                remote: raw_job.remote,
                mode: raw_job.mode,
                conflict: raw_job.conflict.unwrap_or_default(),
                initialized: raw_job.initialized.unwrap_or(false),
                rclone_args: raw_job.rclone_args.unwrap_or_default(),
            };
            check_job(&job, &config.jobs).map_err(|e| format(e.to_string()))?;
            config.jobs.push(job);
        }
        Ok(config)
    }

    /// Writes the config atomically with mode 0600; a new parent directory gets 0700 (CFG-03).
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty())
            && !parent.is_dir()
        {
            DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(parent)?;
        }
        let mut jobs = Vec::with_capacity(self.jobs.len());
        for job in &self.jobs {
            let twoway = job.mode == Mode::Twoway;
            let local = job.local.to_str().ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("path is not valid UTF-8: {}", job.local.display()),
                )
            })?;
            jobs.push(RawJob {
                name: job.name.clone(),
                local: local.to_owned(),
                remote: job.remote.clone(),
                mode: job.mode,
                conflict: (twoway && job.conflict != Conflict::None).then_some(job.conflict),
                initialized: (twoway && job.initialized).then_some(true),
                rclone_args: (!job.rclone_args.is_empty()).then(|| job.rclone_args.clone()),
            });
        }
        let raw = RawConfig {
            version: self.version,
            jobs,
        };
        let mut bytes = serde_json::to_vec_pretty(&raw).map_err(io::Error::other)?;
        bytes.push(b'\n');
        write_atomic_0600(path, &bytes)
    }

    /// Validates a job and appends it (CFG-05).
    pub fn add(&mut self, job: Job) -> Result<(), ConfigError> {
        check_job(&job, &self.jobs)?;
        self.jobs.push(job);
        Ok(())
    }

    /// Derives a valid, unused job name from the local directory's last component (CFG-04).
    pub fn unique_name(&self, local: &Path) -> String {
        let last = local
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let sanitized: String = last
            .chars()
            .map(|c| if is_name_char(c) { c } else { '-' })
            .collect();
        let mut base: String = sanitized
            .trim_start_matches(|c: char| !c.is_ascii_alphanumeric())
            .chars()
            .take(MAX_NAME_LEN)
            .collect();
        if base.is_empty() || all_digits(&base) || is_reserved(&base) {
            base = "job".into();
        }
        let taken = |name: &str| self.jobs.iter().any(|j| j.name == name);
        if !taken(&base) {
            return base;
        }
        (2..)
            .map(|n| {
                let suffix = format!("-{n}");
                let body: String = base.chars().take(MAX_NAME_LEN - suffix.len()).collect();
                body + &suffix
            })
            .find(|candidate| !taken(candidate))
            .expect("an unused name always exists")
    }

    /// Resolves a JOB argument to an index into `jobs` (CFG-06).
    pub fn select(
        &self,
        selector: &str,
        cwd: &Path,
        home: Option<&Path>,
    ) -> Result<usize, ConfigError> {
        if !selector.is_empty() && all_digits(selector) {
            let count = self.jobs.len();
            return match selector.parse::<usize>() {
                Ok(n) if (1..=count).contains(&n) => Ok(n - 1),
                _ => Err(ConfigError::Input(format!(
                    "no job #{selector} (there are {count}; see `rcjob list`)"
                ))),
            };
        }
        if let Some(i) = self.jobs.iter().position(|j| j.name == selector) {
            return Ok(i);
        }
        if let Ok(local) = normalize_local(selector, cwd, home)
            && let Some(i) = self.unique_match(selector, |j| j.local == local)?
        {
            return Ok(i);
        }
        let remote = clean_remote(selector);
        if let Some(i) = self.unique_match(selector, |j| j.remote == remote)? {
            return Ok(i);
        }
        Err(ConfigError::Input(format!(
            "no job matches \"{selector}\" (see `rcjob list`)"
        )))
    }

    fn unique_match(
        &self,
        selector: &str,
        matches: impl Fn(&Job) -> bool,
    ) -> Result<Option<usize>, ConfigError> {
        let hits: Vec<usize> = (0..self.jobs.len())
            .filter(|&i| matches(&self.jobs[i]))
            .collect();
        match hits.as_slice() {
            [] => Ok(None),
            [i] => Ok(Some(*i)),
            _ => {
                let names: Vec<&str> = hits.iter().map(|&i| self.jobs[i].name.as_str()).collect();
                Err(ConfigError::Input(format!(
                    "\"{selector}\" matches more than one job: {}; use the job name instead",
                    names.join(", ")
                )))
            }
        }
    }
}

/// Shared by `add` (input errors) and `load` (reported as format errors).
fn check_job(job: &Job, existing: &[Job]) -> Result<(), ConfigError> {
    validate_name(&job.name)?;
    if existing.iter().any(|j| j.name == job.name) {
        return Err(ConfigError::Input(format!(
            "duplicate job name \"{}\"",
            job.name
        )));
    }
    if !job.local.is_absolute() {
        return Err(ConfigError::Input(format!(
            "job \"{}\": local path must be absolute: {}",
            job.name,
            job.local.display()
        )));
    }
    if job.remote.is_empty() {
        return Err(ConfigError::Input(format!(
            "job \"{}\": remote is empty",
            job.name
        )));
    }
    if let Some(other) = existing
        .iter()
        .find(|j| j.local == job.local && j.remote == job.remote)
    {
        return Err(ConfigError::Input(format!(
            "jobs \"{}\" and \"{}\" have the same local directory and remote",
            other.name, job.name
        )));
    }
    check_rclone_args(&job.rclone_args)?;
    if job.mode != Mode::Twoway && (job.conflict != Conflict::None || job.initialized) {
        return Err(ConfigError::Input(format!(
            "job \"{}\": conflict and initialized only apply to twoway jobs",
            job.name
        )));
    }
    Ok(())
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')
}

fn all_digits(s: &str) -> bool {
    s.chars().all(|c| c.is_ascii_digit())
}

fn is_reserved(name: &str) -> bool {
    RESERVED_NAMES.iter().any(|r| r.eq_ignore_ascii_case(name))
}

/// Checks a user-chosen job name (CFG-04).
pub fn validate_name(name: &str) -> Result<(), ConfigError> {
    let valid = !name.is_empty()
        && name.len() <= MAX_NAME_LEN
        && name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric())
        && name.chars().all(is_name_char)
        && !all_digits(name)
        && !is_reserved(name);
    if valid {
        Ok(())
    } else {
        Err(ConfigError::Input(format!(
            "invalid job name \"{name}\": use 1-{MAX_NAME_LEN} letters, digits, '.', '_' or '-', \
             starting with a letter or digit, not only digits, and not a command name"
        )))
    }
}

/// Expands `~`, resolves against `cwd` and cleans `.`/`..` lexically (CFG-07).
pub fn normalize_local(
    input: &str,
    cwd: &Path,
    home: Option<&Path>,
) -> Result<PathBuf, ConfigError> {
    if input.is_empty() {
        return Err(ConfigError::Input("empty local path".into()));
    }
    let path = if input == "~" || input.starts_with("~/") {
        let home = home
            .ok_or_else(|| ConfigError::Input(format!("cannot expand {input}: HOME is not set")))?;
        home.join(input[1..].trim_start_matches('/'))
    } else {
        cwd.join(input)
    };
    let mut clean = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if clean.parent().is_some() {
                    clean.pop();
                }
            }
            other => clean.push(other),
        }
    }
    Ok(clean)
}

/// True when rclone would read `s` as `remote:path` (CFG-07).
pub fn looks_like_remote(s: &str) -> bool {
    if s.starts_with(['/', '~', '.']) {
        return false;
    }
    s.split('/').next().is_some_and(|head| head.contains(':'))
}

/// Drops redundant trailing slashes, keeping `name:` and `name:/` (CFG-07).
pub fn clean_remote(s: &str) -> String {
    let mut r = s.to_owned();
    while r.len() > 1 && r.ends_with('/') && !r.ends_with(":/") {
        r.pop();
    }
    r
}

/// Rejects rclone flags that rcjob manages itself (CFG-08).
pub fn check_rclone_args(args: &[String]) -> Result<(), ConfigError> {
    for arg in args {
        let flag = arg.split('=').next().unwrap_or_default();
        if MANAGED_FLAGS.contains(&flag) {
            return Err(ConfigError::Input(format!(
                "\"{arg}\" is not allowed in the extra rclone arguments: rcjob manages {flag} itself"
            )));
        }
    }
    Ok(())
}

/// Shortens paths under `home` to `~/...` for display (CFG-09).
pub fn display_path(path: &Path, home: Option<&Path>) -> String {
    if let Some(home) = home {
        if path == home {
            return "~".into();
        }
        if let Ok(rest) = path.strip_prefix(home) {
            return format!("~/{}", rest.display());
        }
    }
    path.display().to_string()
}

/// The single-instance lock file that belongs to a config file (CFG-09).
pub fn lock_path(config_path: &Path) -> PathBuf {
    let mut s = OsString::from(config_path.as_os_str());
    s.push(".lock");
    PathBuf::from(s)
}

#[cfg(test)]
mod test;
