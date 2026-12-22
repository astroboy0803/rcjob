//! WF-T03, WF-T04: explicit tests against the real rclone. Ignored by default; they need
//! authorization (see standards/project/testing.md). Run with:
//!
//!   cargo test --test e2e_real_rclone -- --ignored --test-threads=1
//!
//! RCJOB_E2E_RCLONE selects the rclone binary (default: rclone on PATH). WF-T04 also needs
//! RCJOB_E2E_REMOTE, a disposable remote directory that the test purges when it ends.

mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use support::{Area, text};

fn rclone() -> PathBuf {
    PathBuf::from(std::env::var_os("RCJOB_E2E_RCLONE").unwrap_or_else(|| "rclone".into()))
}

fn ok(out: &Output) -> String {
    assert!(
        out.status.success(),
        "exit {:?}\nstdout:\n{}\nstderr:\n{}",
        out.status.code(),
        text(&out.stdout),
        text(&out.stderr)
    );
    text(&out.stdout)
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn snapshot(dirs: &[&Path]) -> Vec<Vec<(String, Vec<u8>)>> {
    dirs.iter()
        .map(|dir| {
            names(dir)
                .into_iter()
                .map(|n| {
                    let bytes = fs::read(dir.join(&n)).unwrap_or_default();
                    (n, bytes)
                })
                .collect()
        })
        .collect()
}

#[test]
#[ignore = "runs the real rclone; needs authorization"]
fn real_rclone_local_paths_cover_all_modes() {
    let area = Area::new("real-local");
    let rclone = rclone();
    let run = |args: &[&str]| area.run_with(&rclone, args);

    let src_one = area.dir("one src");
    let dst_one = area.dir("one dst");
    fs::write(dst_one.join("extra.txt"), b"only on the destination").unwrap();
    let src_copy = area.dir("copy src");
    let dst_copy = area.dir("copy dst");
    fs::write(dst_copy.join("extra.txt"), b"only on the destination").unwrap();
    let left = area.dir("two left");
    let right = area.root.join("two right"); // created by rcjob's mkdir

    for (local, remote, mode) in [
        (&src_one, &dst_one, "--oneway"),
        (&src_copy, &dst_copy, "--copy"),
        (&left, &right, "--twoway"),
    ] {
        ok(&run(&[
            "add",
            local.to_str().unwrap(),
            remote.to_str().unwrap(),
            mode,
        ]));
    }

    // Dry run changes nothing anywhere.
    let dirs: [&Path; 5] = [&src_one, &dst_one, &src_copy, &dst_copy, &left];
    let before = snapshot(&dirs);
    ok(&run(&["--dry-run"]));
    assert_eq!(snapshot(&dirs), before);
    assert!(
        !right.exists(),
        "dry run must not create the remote directory"
    );

    // Real run.
    let stdout = ok(&run(&[]));
    assert!(
        stdout.contains("Done: 3 ok, 0 failed, 0 skipped"),
        "{stdout}"
    );
    assert_eq!(names(&dst_one), ["file.txt"], "oneway deletes extra files");
    assert_eq!(
        names(&dst_copy),
        ["extra.txt", "file.txt"],
        "copy deletes nothing"
    );
    assert_eq!(names(&right), ["file.txt"], "twoway baseline");
    assert!(text(&run(&["list"]).stdout).contains("ready"));

    // Changes travel both ways.
    fs::write(right.join("from-right.txt"), b"r").unwrap();
    fs::write(left.join("from-left.txt"), b"l").unwrap();
    ok(&run(&["run", "two-left"]));
    assert_eq!(
        names(&left),
        ["file.txt", "from-left.txt", "from-right.txt"]
    );
    assert_eq!(names(&right), names(&left));

    // Both sides change the same file: both copies kept and reported.
    std::thread::sleep(std::time::Duration::from_secs(2));
    fs::write(left.join("file.txt"), b"left edit").unwrap();
    fs::write(right.join("file.txt"), b"right edit, longer").unwrap();
    let out = run(&["run", "two-left"]);
    ok(&out);
    let stderr = text(&out.stderr);
    assert!(stderr.contains("CONFLICTS:"), "{stderr}");
    for side in [&left, &right] {
        let found = names(side);
        assert!(
            found.contains(&"file.txt.conflict1".to_string()),
            "{found:?}"
        );
        assert!(
            found.contains(&"file.txt.conflict2".to_string()),
            "{found:?}"
        );
    }
}

#[test]
#[ignore = "writes to a real cloud remote; needs authorization and RCJOB_E2E_REMOTE"]
fn real_cloud_remote_twoway_round_trip() {
    let remote = std::env::var("RCJOB_E2E_REMOTE")
        .expect("set RCJOB_E2E_REMOTE to a disposable remote directory, e.g. gdrive:rcjob-e2e");
    let rclone = rclone();
    let mut area = Area::new("real-cloud");
    // The area replaces HOME, so point rclone at the caller's own config explicitly.
    let rclone_config = std::env::var("RCLONE_CONFIG").unwrap_or_else(|_| {
        let home = std::env::var("HOME").expect("HOME");
        format!("{home}/.config/rclone/rclone.conf")
    });
    area.set("RCLONE_CONFIG", &rclone_config);
    let purge = || {
        let _ = Command::new(&rclone)
            .env("RCLONE_CONFIG", &rclone_config)
            .args(["purge", &remote])
            .output();
    };
    purge();

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let local = area.dir("cloud local");
        let run = |args: &[&str]| area.run_with(&rclone, args);
        ok(&run(&["add", local.to_str().unwrap(), &remote, "--twoway"]));
        ok(&run(&["--dry-run"]));
        ok(&run(&[]));
        fs::write(local.join("second.txt"), b"2").unwrap();
        ok(&run(&[]));
        let listing = Command::new(&rclone)
            .env("RCLONE_CONFIG", &rclone_config)
            .args(["lsf", &remote])
            .output()
            .unwrap();
        let files = ok(&listing);
        assert!(files.lines().any(|l| l == "file.txt"), "{files}");
        assert!(files.lines().any(|l| l == "second.txt"), "{files}");
    }));
    purge();
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}
