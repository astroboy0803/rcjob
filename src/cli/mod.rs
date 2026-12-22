//! Command-line interface, locations, locking and exit codes (see specs/cli/spec.md).

use crate::config::{
    self, Config, ConfigError, Conflict, Job, Mode, clean_remote, display_path, lock_path,
    looks_like_remote, normalize_local,
};
use crate::rclone::{self, Rclone, SystemRclone, parse_version, shell_quote};
use crate::runner::{self, Options, Session};
use crate::tools::file_lock::{FileLock, LockError};
use clap::{ArgGroup, Args, Parser, Subcommand, ValueEnum};
use serde::Serialize;
use std::ffi::OsString;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Once;

const NO_JOBS: &str = "No jobs yet. Add one with: rcjob add LOCAL REMOTE --oneway|--copy|--twoway";
const EXIT_INTERRUPTED: i32 = 130;

/// The environment rcjob reads, captured once so tests can supply their own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Env {
    pub home: Option<PathBuf>,
    pub xdg_config_home: Option<OsString>,
    pub rcjob_config: Option<OsString>,
    pub rcjob_rclone: Option<OsString>,
    pub path: Option<OsString>,
    pub cwd: PathBuf,
}

impl Env {
    pub fn from_process() -> Env {
        let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
        Env {
            home: var("HOME").map(PathBuf::from),
            xdg_config_home: var("XDG_CONFIG_HOME"),
            rcjob_config: var("RCJOB_CONFIG"),
            rcjob_rclone: var("RCJOB_RCLONE"),
            path: std::env::var_os("PATH"),
            cwd: std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")),
        }
    }
}

/// Creates the rclone implementation for a resolved program path.
pub trait Backend {
    fn rclone(&mut self, program: PathBuf) -> Box<dyn Rclone>;
}

/// The real rclone; installs the signal handlers the first time it is used (RCL-07).
pub struct SystemBackend;

impl Backend for SystemBackend {
    fn rclone(&mut self, program: PathBuf) -> Box<dyn Rclone> {
        static HANDLERS: Once = Once::new();
        HANDLERS.call_once(rclone::install_signal_handlers);
        Box::new(SystemRclone::new(program))
    }
}

/// Failures that end a command; each maps to one exit code (CLI-08).
#[derive(Debug)]
pub enum CliError {
    Usage(String),
    Io(String),
    Rclone(String),
    Locked(PathBuf),
    Config(String),
}

impl CliError {
    pub fn code(&self) -> i32 {
        match self {
            CliError::Io(_) => 1,
            CliError::Usage(_) => 2,
            CliError::Rclone(_) => 3,
            CliError::Locked(_) => 4,
            CliError::Config(_) => 5,
        }
    }

    fn message(&self) -> String {
        match self {
            CliError::Usage(m) | CliError::Io(m) | CliError::Rclone(m) | CliError::Config(m) => {
                m.clone()
            }
            CliError::Locked(path) => {
                format!("another rcjob is running (lock: {})", path.display())
            }
        }
    }
}

impl From<ConfigError> for CliError {
    fn from(e: ConfigError) -> Self {
        match e {
            ConfigError::Input(m) => CliError::Usage(m),
            ConfigError::Io(m) | ConfigError::Format(m) => CliError::Config(m),
        }
    }
}

#[derive(Parser)]
#[command(
    name = "rcjob",
    version,
    about = "Keep a list of rclone sync jobs and run them all with one command",
    long_about = "Keep a list of rclone sync jobs and run them all with one command.\n\
                  Without a subcommand, rcjob runs every job (the same as `rcjob run`).",
    disable_help_subcommand = true
)]
struct Cli {
    /// Config file [default: ~/.config/rcjob/config.json]
    #[arg(long, global = true, value_name = "PATH")]
    config: Option<PathBuf>,
    /// rclone executable [default: rclone on PATH]
    #[arg(long, global = true, value_name = "PATH")]
    rclone: Option<PathBuf>,
    #[command(flatten)]
    run: RunFlags,
    #[command(subcommand)]
    command: Option<Command>,
}

/// `rcjob` without a subcommand runs every job; selecting jobs needs `rcjob run JOB...`,
/// so a job name can never be mistaken for a subcommand.
#[derive(Args, Default)]
struct RunFlags {
    /// Pass --dry-run to rclone: show what would change, change nothing
    #[arg(short = 'n', long)]
    dry_run: bool,
    /// Pass -v to rclone
    #[arg(short, long)]
    verbose: bool,
    /// Run oneway jobs even when the local directory is empty
    #[arg(long)]
    force: bool,
}

#[derive(Args)]
struct RunArgs {
    #[command(flatten)]
    flags: RunFlags,
    /// Jobs to run: name, number from `rcjob list`, local path or remote [default: all]
    #[arg(value_name = "JOB")]
    jobs: Vec<String>,
}

#[derive(Subcommand)]
enum Command {
    /// Sync every job, or only the given ones, in its own direction
    Run(RunArgs),
    /// Add a job
    Add(AddArgs),
    /// List the jobs
    #[command(visible_alias = "ls")]
    List {
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
    /// Remove a job (no files are touched)
    #[command(visible_alias = "rm")]
    Remove { job: String },
    /// Make a twoway job rebuild its baseline with --resync on the next run
    Reset { job: String },
}

#[derive(Args)]
#[command(group(ArgGroup::new("direction").required(true).args(["oneway", "copy", "twoway"])))]
struct AddArgs {
    /// Local directory
    local: String,
    /// rclone remote, e.g. gdrive:Backup/work
    remote: String,
    /// rclone sync: REMOTE becomes identical to LOCAL (extra files there are deleted)
    #[arg(long)]
    oneway: bool,
    /// rclone copy: new and changed files only, nothing is deleted
    #[arg(long)]
    copy: bool,
    /// rclone bisync: changes on either side go to the other
    #[arg(long)]
    twoway: bool,
    /// Job name [default: derived from LOCAL]
    #[arg(long)]
    name: Option<String>,
    /// What bisync does when both sides changed a file; the other copy is always kept
    #[arg(long, value_enum)]
    conflict: Option<ConflictArg>,
    /// Extra rclone arguments, after --
    #[arg(last = true, value_name = "RCLONE_ARGS")]
    rclone_args: Vec<String>,
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    Text,
    Json,
}

#[derive(Clone, Copy, ValueEnum)]
enum ConflictArg {
    None,
    Newer,
    Older,
    Larger,
    Smaller,
    Path1,
    Path2,
}

impl From<ConflictArg> for Conflict {
    fn from(c: ConflictArg) -> Self {
        match c {
            ConflictArg::None => Conflict::None,
            ConflictArg::Newer => Conflict::Newer,
            ConflictArg::Older => Conflict::Older,
            ConflictArg::Larger => Conflict::Larger,
            ConflictArg::Smaller => Conflict::Smaller,
            ConflictArg::Path1 => Conflict::Path1,
            ConflictArg::Path2 => Conflict::Path2,
        }
    }
}

/// Runs one rcjob command and returns its exit code (CLI-01 to CLI-09).
pub fn run(
    args: Vec<OsString>,
    env: &Env,
    backend: &mut dyn Backend,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(e) => {
            let text = e.render().to_string();
            return if e.use_stderr() {
                let _ = write!(err, "{text}");
                2
            } else {
                let _ = write!(out, "{text}");
                0
            };
        }
    };
    let flags = &cli.run;
    if cli.command.is_some() && (flags.dry_run || flags.verbose || flags.force) {
        let _ = writeln!(
            err,
            "rcjob: --dry-run, --verbose and --force go after the subcommand, e.g. rcjob run --dry-run JOB"
        );
        return 2;
    }
    let mut ctx = Context {
        env,
        config_flag: cli.config,
        rclone_flag: cli.rclone,
        out,
        err,
    };
    let result = match cli.command {
        None => ctx.run(
            RunArgs {
                flags: cli.run,
                jobs: vec![],
            },
            backend,
        ),
        Some(Command::Run(args)) => ctx.run(args, backend),
        Some(Command::Add(args)) => ctx.add(args),
        Some(Command::List { format }) => ctx.list(format),
        Some(Command::Remove { job }) => ctx.remove(&job),
        Some(Command::Reset { job }) => ctx.reset(&job),
    };
    match result {
        Ok(code) => code,
        Err(e) => {
            let _ = writeln!(ctx.err, "rcjob: {}", e.message());
            e.code()
        }
    }
}

struct Context<'a> {
    env: &'a Env,
    config_flag: Option<PathBuf>,
    rclone_flag: Option<PathBuf>,
    out: &'a mut dyn Write,
    err: &'a mut dyn Write,
}

// Output errors (e.g. a closed pipe) are ignored, as in the runner.
macro_rules! say {
    ($w:expr, $($arg:tt)*) => {{ let _ = writeln!($w, $($arg)*); }};
}

impl Context<'_> {
    fn home(&self) -> Option<&Path> {
        self.env.home.as_deref()
    }

    fn absolute(&self, path: impl Into<PathBuf>) -> PathBuf {
        let path = path.into();
        if path.is_absolute() {
            path
        } else {
            self.env.cwd.join(path)
        }
    }

    /// CLI-06: --config, RCJOB_CONFIG, XDG_CONFIG_HOME (absolute only), HOME.
    fn config_path(&self) -> Result<PathBuf, CliError> {
        if let Some(path) = &self.config_flag {
            return Ok(self.absolute(path));
        }
        if let Some(path) = self.env.rcjob_config.as_ref().filter(|v| !v.is_empty()) {
            return Ok(self.absolute(path));
        }
        if let Some(xdg) = self
            .env
            .xdg_config_home
            .as_ref()
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
        {
            return Ok(xdg.join("rcjob/config.json"));
        }
        if let Some(home) = self.home() {
            return Ok(home.join(".config/rcjob/config.json"));
        }
        Err(CliError::Io(
            "cannot determine the config location; set RCJOB_CONFIG or HOME".into(),
        ))
    }

    /// CLI-06: --rclone, RCJOB_RCLONE, then `rclone`; names without '/' are looked up in PATH.
    fn rclone_program(&self) -> Option<PathBuf> {
        let wanted: OsString = match (&self.rclone_flag, &self.env.rcjob_rclone) {
            (Some(flag), _) => flag.clone().into_os_string(),
            (None, Some(var)) if !var.is_empty() => var.clone(),
            _ => "rclone".into(),
        };
        if wanted.as_encoded_bytes().contains(&b'/') {
            return Some(self.absolute(wanted));
        }
        let path = self.env.path.as_ref()?;
        std::env::split_paths(path)
            .map(|dir| self.absolute(dir).join(&wanted))
            .find(|candidate| is_executable_file(candidate))
    }

    fn lock(&self, config_path: &Path) -> Result<FileLock, CliError> {
        let path = lock_path(config_path);
        FileLock::try_acquire(&path).map_err(|e| match e {
            LockError::Busy => CliError::Locked(path.clone()),
            LockError::Io(e) => CliError::Io(format!("cannot lock {}: {e}", path.display())),
        })
    }

    fn save(config: &Config, path: &Path) -> Result<(), CliError> {
        config
            .save(path)
            .map_err(|e| CliError::Io(format!("cannot save {}: {e}", path.display())))
    }

    /// CLI-01
    fn run(&mut self, args: RunArgs, backend: &mut dyn Backend) -> Result<i32, CliError> {
        let path = self.config_path()?;
        if Config::load(&path)?.jobs.is_empty() {
            say!(self.out, "{NO_JOBS}");
            return Ok(0);
        }
        let _lock = self.lock(&path)?;
        let mut config = Config::load(&path)?;
        let mut selected: Vec<usize> = Vec::new();
        if args.jobs.is_empty() {
            selected.extend(0..config.jobs.len());
        } else {
            for job in &args.jobs {
                let index = config.select(job, &self.env.cwd, self.home())?;
                if !selected.contains(&index) {
                    selected.push(index);
                }
            }
        }
        let program = self.rclone_program().ok_or_else(|| {
            CliError::Rclone(
                "rclone not found; install it (brew install rclone) or set RCJOB_RCLONE".into(),
            )
        })?;
        let mut rclone = backend.rclone(program);
        let version_text = rclone
            .version()
            .map_err(|e| CliError::Rclone(e.to_string()))?;
        let home = self.env.home.clone();
        let mut session = Session {
            config: &mut config,
            config_path: &path,
            home: home.as_deref(),
            rclone: rclone.as_mut(),
            version: parse_version(&version_text),
            out: &mut *self.out,
            err: &mut *self.err,
        };
        let options = Options {
            dry_run: args.flags.dry_run,
            verbose: args.flags.verbose,
            force: args.flags.force,
        };
        let summary = runner::run_jobs(&mut session, &selected, options);
        Ok(if summary.interrupted {
            EXIT_INTERRUPTED
        } else if summary.failed + summary.skipped > 0 {
            1
        } else {
            0
        })
    }

    /// CLI-02
    fn add(&mut self, args: AddArgs) -> Result<i32, CliError> {
        let mode = if args.oneway {
            Mode::Oneway
        } else if args.copy {
            Mode::Copy
        } else {
            Mode::Twoway
        };
        if args.conflict.is_some() && mode != Mode::Twoway {
            return Err(CliError::Usage(
                "--conflict only applies to --twoway jobs".into(),
            ));
        }
        if looks_like_remote(&args.local) {
            return Err(CliError::Usage(format!(
                "LOCAL comes first: {} looks like a remote",
                args.local
            )));
        }
        let local = normalize_local(&args.local, &self.env.cwd, self.home())?;
        if !local.is_dir() {
            return Err(CliError::Usage(format!(
                "{} is not an existing directory",
                local.display()
            )));
        }
        let remote = clean_remote(&args.remote);
        if remote.is_empty() {
            return Err(CliError::Usage("REMOTE is empty".into()));
        }
        config::check_rclone_args(&args.rclone_args)?;
        let path = self.config_path()?;
        let _lock = self.lock(&path)?;
        let mut config = Config::load(&path)?;
        let name = match args.name {
            Some(name) => {
                config::validate_name(&name)?;
                name
            }
            None => config.unique_name(&local),
        };
        if !looks_like_remote(&remote) {
            say!(
                self.err,
                "warning: {remote} has no \"name:\" prefix, so rclone treats it as a local path."
            );
        }
        let job = Job {
            name,
            local,
            remote,
            mode,
            conflict: args.conflict.map(Conflict::from).unwrap_or_default(),
            initialized: false,
            rclone_args: args.rclone_args,
        };
        config.add(job.clone())?;
        Self::save(&config, &path)?;
        let shown = display_path(&job.local, self.home());
        say!(
            self.out,
            "added {}  {}  {} -> {}",
            job.name,
            job.mode,
            shown,
            job.remote
        );
        match mode {
            Mode::Oneway => say!(
                self.out,
                "Files in {} that are not in {shown} will be deleted on each run. \
                 Preview with: rcjob run --dry-run {}",
                job.remote,
                job.name
            ),
            Mode::Twoway => say!(
                self.out,
                "The first run builds a baseline with bisync --resync (the newer copy wins \
                 where both sides differ). Preview with: rcjob run --dry-run {}",
                job.name
            ),
            Mode::Copy => {}
        }
        Ok(0)
    }

    /// CLI-03
    fn list(&mut self, format: Format) -> Result<i32, CliError> {
        let path = self.config_path()?;
        let config = Config::load(&path)?;
        match format {
            Format::Json => {
                let listing = Listing {
                    config: path.display().to_string(),
                    jobs: config
                        .jobs
                        .iter()
                        .enumerate()
                        .map(|(i, job)| ListedJob::new(i + 1, job))
                        .collect(),
                };
                let text = serde_json::to_string_pretty(&listing)
                    .map_err(|e| CliError::Io(e.to_string()))?;
                say!(self.out, "{text}");
            }
            Format::Text if config.jobs.is_empty() => say!(self.out, "{NO_JOBS}"),
            Format::Text => {
                let mut rows =
                    vec![["#", "NAME", "MODE", "LOCAL", "REMOTE", "STATE"].map(String::from)];
                for (i, job) in config.jobs.iter().enumerate() {
                    rows.push([
                        (i + 1).to_string(),
                        job.name.clone(),
                        job.mode.to_string(),
                        display_path(&job.local, self.home()),
                        job.remote.clone(),
                        state(job),
                    ]);
                }
                for line in align(&rows) {
                    say!(self.out, "{line}");
                }
                say!(self.out, "\nconfig: {}", display_path(&path, self.home()));
            }
        }
        Ok(0)
    }

    /// CLI-04
    fn remove(&mut self, selector: &str) -> Result<i32, CliError> {
        let path = self.config_path()?;
        let _lock = self.lock(&path)?;
        let mut config = Config::load(&path)?;
        let index = config.select(selector, &self.env.cwd, self.home())?;
        let job = config.jobs.remove(index);
        Self::save(&config, &path)?;
        say!(
            self.out,
            "removed {}  {}  {} -> {}\nNo files were changed on either side.",
            job.name,
            job.mode,
            display_path(&job.local, self.home()),
            job.remote
        );
        if job.mode == Mode::Twoway {
            say!(
                self.out,
                "bisync state for this pair remains in rclone's cache directory and can be deleted manually."
            );
        }
        Ok(0)
    }

    /// CLI-05
    fn reset(&mut self, selector: &str) -> Result<i32, CliError> {
        let path = self.config_path()?;
        let _lock = self.lock(&path)?;
        let mut config = Config::load(&path)?;
        let index = config.select(selector, &self.env.cwd, self.home())?;
        let job = &mut config.jobs[index];
        if job.mode != Mode::Twoway {
            return Err(CliError::Usage(format!(
                "{} is a {} job; reset only applies to twoway jobs.",
                job.name, job.mode
            )));
        }
        job.initialized = false;
        let name = job.name.clone();
        Self::save(&config, &path)?;
        say!(
            self.out,
            "{name} will rebuild its baseline with --resync on the next run."
        );
        Ok(0)
    }
}

fn is_executable_file(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// The STATE column of `rcjob list`.
fn state(job: &Job) -> String {
    let mut parts = Vec::new();
    if job.mode == Mode::Twoway {
        parts.push(
            if job.initialized {
                "ready"
            } else {
                "needs resync"
            }
            .to_string(),
        );
        if job.conflict != Conflict::None {
            parts.push(format!("conflict={}", job.conflict));
        }
    }
    if !job.rclone_args.is_empty() {
        let args: Vec<String> = job.rclone_args.iter().map(|a| shell_quote(a)).collect();
        parts.push(format!("args: {}", args.join(" ")));
    }
    parts.join(", ")
}

/// Pads every column but the last to its widest cell, two spaces apart, no trailing spaces.
fn align(rows: &[[String; 6]]) -> Vec<String> {
    let mut widths = [0usize; 6];
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }
    rows.iter()
        .map(|row| {
            let mut line = String::new();
            for (i, cell) in row.iter().enumerate() {
                line.push_str(cell);
                if i + 1 < row.len() {
                    let pad = widths[i] - cell.chars().count() + 2;
                    line.extend(std::iter::repeat_n(' ', pad));
                }
            }
            line.trim_end().to_string()
        })
        .collect()
}

#[derive(Serialize)]
struct Listing {
    config: String,
    jobs: Vec<ListedJob>,
}

#[derive(Serialize)]
struct ListedJob {
    number: usize,
    name: String,
    mode: Mode,
    local: String,
    remote: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    conflict: Option<Conflict>,
    #[serde(skip_serializing_if = "Option::is_none")]
    initialized: Option<bool>,
    rclone_args: Vec<String>,
}

impl ListedJob {
    fn new(number: usize, job: &Job) -> Self {
        let twoway = job.mode == Mode::Twoway;
        ListedJob {
            number,
            name: job.name.clone(),
            mode: job.mode,
            local: job.local.display().to_string(),
            remote: job.remote.clone(),
            conflict: twoway.then_some(job.conflict),
            initialized: twoway.then_some(job.initialized),
            rclone_args: job.rclone_args.clone(),
        }
    }
}

#[cfg(test)]
mod test;
