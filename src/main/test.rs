use super::run_main_with;
use rcjob::cli::{Backend, Env};
use rcjob::rclone::Rclone;
use std::path::PathBuf;

struct NoRclone;

impl Backend for NoRclone {
    fn rclone(&mut self, _program: PathBuf) -> Box<dyn Rclone> {
        panic!("help, version and parse errors never need rclone")
    }
}

fn env() -> Env {
    let home = std::env::temp_dir().join(format!("rcjob-main-{}", std::process::id()));
    Env {
        home: Some(home.clone()),
        xdg_config_home: None,
        rcjob_config: None,
        rcjob_rclone: None,
        path: None,
        cwd: home,
    }
}

#[test]
fn main_returns_cli_exit_codes() {
    assert_eq!(
        run_main_with(
            vec!["rcjob".into(), "--version".into()],
            &env(),
            &mut NoRclone
        ),
        0
    );
    assert_eq!(
        run_main_with(
            vec!["rcjob".into(), "list".into(), "--bogus".into()],
            &env(),
            &mut NoRclone
        ),
        2
    );
}
