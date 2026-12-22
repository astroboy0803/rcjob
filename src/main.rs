use rcjob::cli::{self, Backend, Env, SystemBackend};
use std::ffi::OsString;

fn run_main_with(args: Vec<OsString>, env: &Env, backend: &mut dyn Backend) -> i32 {
    cli::run(
        args,
        env,
        backend,
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    )
}

fn main() {
    let code = run_main_with(
        std::env::args_os().collect(),
        &Env::from_process(),
        &mut SystemBackend,
    );
    std::process::exit(code);
}

#[cfg(test)]
#[path = "main/test.rs"]
mod test;
