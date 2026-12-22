//! Helpers for running the real `rcjob` binary in an isolated temporary area.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

pub struct Area {
    pub root: PathBuf,
    pub config: PathBuf,
    pub log: PathBuf,
    envs: Vec<(String, String)>,
}

impl Area {
    pub fn new(label: &str) -> Area {
        let root = std::env::temp_dir().join(format!(
            "rcjob-it-{label}-{}-{}",
            std::process::id(),
            NEXT_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        Area {
            config: root.join("config/config.json"),
            log: root.join("rclone.log"),
            root,
            envs: vec![],
        }
    }

    /// A directory under the area holding one file.
    pub fn dir(&self, name: &str) -> PathBuf {
        let path = self.root.join(name);
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("file.txt"), b"x").unwrap();
        path
    }

    pub fn set(&mut self, key: &str, value: impl AsRef<str>) {
        self.envs.retain(|(k, _)| k != key);
        self.envs.push((key.into(), value.as_ref().into()));
    }

    pub fn unset(&mut self, key: &str) {
        self.envs.retain(|(k, _)| k != key);
    }

    /// The rcjob command with config, fake rclone and HOME confined to this area.
    pub fn command(&self, rclone: &Path) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_rcjob"));
        command
            .env("HOME", &self.root)
            .env("RCJOB_CONFIG", &self.config)
            .env("RCJOB_RCLONE", rclone)
            .env("FAKE_RCLONE_LOG", &self.log)
            .env_remove("XDG_CONFIG_HOME");
        for (k, v) in &self.envs {
            command.env(k, v);
        }
        command
    }

    pub fn run_with(&self, rclone: &Path, args: &[&str]) -> Output {
        self.command(rclone).args(args).output().unwrap()
    }

    pub fn run(&self, args: &[&str]) -> Output {
        self.run_with(&fake_rclone(), args)
    }

    /// rclone invocations recorded by the fake, one argument list per call.
    pub fn calls(&self) -> Vec<Vec<String>> {
        let Ok(text) = fs::read_to_string(&self.log) else {
            return vec![];
        };
        let mut calls = vec![];
        let mut current = vec![];
        for line in text.lines() {
            if line == "--END--" {
                calls.push(std::mem::take(&mut current));
            } else {
                current.push(line.to_string());
            }
        }
        calls
    }

    pub fn clear_calls(&self) {
        let _ = fs::remove_file(&self.log);
    }
}

impl Drop for Area {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

pub fn fake_rclone() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-rclone")
}

pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}
