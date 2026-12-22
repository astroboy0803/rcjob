//! WF-T01, WF-T02: the real binary against tests/fixtures/fake-rclone.

mod support;

use std::time::{Duration, Instant};
use support::{Area, text};

#[test]
fn offline_flow_covers_add_sync_conflict_failure_reset_and_remove() {
    let mut area = Area::new("flow");
    let work = area.dir("my work");
    let notes = area.dir("notes");
    let work_s = work.to_str().unwrap();
    let notes_s = notes.to_str().unwrap();

    let out = area.run(&["add", work_s, "fake:Backup/my work", "--oneway"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(
        text(&out.stdout).starts_with("added my-work  oneway  ~/my work -> fake:Backup/my work\n")
    );
    let out = area.run(&["add", notes_s, "fake:notes", "--twoway"]);
    assert!(out.status.success());

    let out = area.run(&["list"]);
    let listing = text(&out.stdout);
    assert!(listing.contains("my-work  oneway  ~/my work"), "{listing}");
    assert!(listing.contains("needs resync"), "{listing}");

    // Dry run: --dry-run everywhere, no mkdir, no state change.
    let out = area.run(&["--dry-run"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let calls = area.calls();
    assert_eq!(calls.len(), 2);
    assert!(calls.iter().all(|c| c.last().unwrap() == "--dry-run"));
    assert_eq!(calls[0][..3], ["sync", work_s, "fake:Backup/my work"]);
    assert!(calls[1].contains(&"--resync".to_string()));
    assert!(text(&area.run(&["list"]).stdout).contains("needs resync"));

    // First real run: sync, mkdir, bisync --resync; the path with a space stays one argument.
    area.clear_calls();
    let out = area.run(&[]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let calls = area.calls();
    let commands: Vec<&str> = calls.iter().map(|c| c[0].as_str()).collect();
    assert_eq!(commands, ["sync", "mkdir", "bisync"]);
    assert_eq!(calls[0], ["sync", work_s, "fake:Backup/my work"]);
    assert_eq!(calls[1], ["mkdir", "fake:notes"]);
    assert!(calls[2].ends_with(&["--resync".into(), "--resync-mode".into(), "newer".into()]));
    let stdout = text(&out.stdout);
    assert!(stdout.contains("$ fake-rclone sync '"), "{stdout}");
    assert!(
        stdout.contains("Baseline created; later runs of notes sync changes in both directions.")
    );

    // Second run: no --resync, conflict copy reported.
    area.clear_calls();
    area.set("FAKE_RCLONE_CONFLICT", "notes.md.conflict1");
    let out = area.run(&["run", "notes"]);
    assert_eq!(out.status.code(), Some(0));
    let calls = area.calls();
    assert_eq!(calls.len(), 1);
    assert!(!calls[0].contains(&"--resync".to_string()));
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("CONFLICTS: 1 file(s) in ~/notes were changed on both sides"),
        "{stderr}"
    );
    assert!(stderr.contains("  notes.md.conflict1\n"), "{stderr}");
    area.unset("FAKE_RCLONE_CONFLICT");

    // bisync critical abort.
    area.set("FAKE_RCLONE_EXIT_BISYNC", "7");
    let out = area.run(&[]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("FAILED: rclone exited with code 7."),
        "{stderr}"
    );
    assert!(
        stderr.contains("rcjob reset notes && rcjob run --dry-run notes"),
        "{stderr}"
    );
    assert!(text(&out.stdout).contains("Done: 1 ok, 1 failed, 0 skipped"));
    area.unset("FAKE_RCLONE_EXIT_BISYNC");

    let out = area.run(&["reset", "notes"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(text(&area.run(&["list"]).stdout).contains("needs resync"));
    let out = area.run(&["remove", "notes"]);
    assert_eq!(out.status.code(), Some(0));

    let out = area.run(&["list", "--format", "json"]);
    let value: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let names: Vec<&str> = value["jobs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|j| j["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["my-work"]);
    assert!(
        notes.join("file.txt").exists(),
        "remove never touches files"
    );
}

#[test]
fn sigterm_is_forwarded_and_remaining_jobs_are_skipped() {
    let mut area = Area::new("signal");
    let a = area.dir("a");
    let b = area.dir("b");
    for (dir, remote) in [(&a, "fake:a"), (&b, "fake:b")] {
        let out = area.run(&["add", dir.to_str().unwrap(), remote, "--copy"]);
        assert!(out.status.success());
    }
    let started = area.root.join("started");
    area.set("FAKE_RCLONE_WAIT", started.to_str().unwrap());
    let child = area
        .command(&support::fake_rclone())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    while !started.exists() {
        assert!(Instant::now() < deadline, "fake rclone did not start");
        std::thread::sleep(Duration::from_millis(20));
    }
    // SAFETY: plain kill(2) on the child we spawned.
    assert_eq!(unsafe { libc::kill(child.id() as i32, libc::SIGTERM) }, 0);
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(130), "{}", text(&out.stderr));
    let calls = area.calls();
    assert_eq!(calls.len(), 1, "only the first job started");
    let log = std::fs::read_to_string(&area.log).unwrap();
    assert!(log.ends_with("TERM\n"), "SIGTERM reached rclone: {log}");
    assert!(text(&out.stdout).contains("Done: 0 ok, 1 failed, 1 skipped (interrupted)"));
}
