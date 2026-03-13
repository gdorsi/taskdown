use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use assert_cmd::prelude::*;
use predicates::prelude::*;
use serde_json::Value;
use tempfile::TempDir;

struct TestRepo {
    _tempdir: TempDir,
    root: PathBuf,
}

impl TestRepo {
    fn new() -> Self {
        let tempdir = tempfile::tempdir().unwrap();
        let root = tempdir.path().to_path_buf();
        Command::new("git")
            .arg("init")
            .arg("-b")
            .arg("main")
            .current_dir(&root)
            .assert()
            .success();
        Self {
            _tempdir: tempdir,
            root,
        }
    }

    fn nested(&self) -> PathBuf {
        let path = self.root.join("nested/deeper");
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn run(&self, args: &[&str]) -> assert_cmd::assert::Assert {
        let mut command = Command::cargo_bin("taskdown").unwrap();
        command.current_dir(&self.root).args(args).assert()
    }

    fn run_in(&self, dir: &Path, args: &[&str]) -> assert_cmd::assert::Assert {
        let mut command = Command::cargo_bin("taskdown").unwrap();
        command.current_dir(dir).args(args).assert()
    }

    fn tasks_path(&self) -> PathBuf {
        self.root.join("TODO.md")
    }

    fn read_tasks(&self) -> String {
        fs::read_to_string(self.tasks_path()).unwrap()
    }
}

#[test]
fn init_creates_canonical_storage_files() {
    let repo = TestRepo::new();
    repo.run(&["init"]).success();

    assert!(repo.tasks_path().exists());
    assert!(!repo.root.join(".taskdown/config.toml").exists());
    let tasks = repo.read_tasks();
    assert!(tasks.starts_with("# Taskdown\n<!-- taskdown: schema=1 -->\n\n## Active\n\n| ID "));
    assert!(tasks.contains("\n## Archive\n\n| ID "));
}

#[test]
fn add_bootstraps_storage_and_exports_json() {
    let repo = TestRepo::new();
    repo.run(&[
        "add",
        "Write",
        "docs",
        "--project",
        "core",
        "--tag",
        "docs",
        "--priority",
        "H",
        "--due",
        "2026-03-20",
    ])
    .success()
    .stdout(predicate::str::contains("Added"));

    assert!(repo.tasks_path().exists());
    assert!(!repo.root.join(".taskdown/config.toml").exists());
    repo.run(&["list"])
        .success()
        .stdout(predicate::str::contains("Write docs"));

    let output = Command::cargo_bin("taskdown")
        .unwrap()
        .current_dir(&repo.root)
        .args(["export"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    let task = &value.as_array().unwrap()[0];
    assert_eq!(task["description"], "Write docs");
    assert_eq!(task["project"], "core");
    assert_eq!(task["priority"], "H");
    assert_eq!(task["tags"], serde_json::json!(["docs"]));
}

#[test]
fn repo_root_is_resolved_from_nested_directory() {
    let repo = TestRepo::new();
    let nested = repo.nested();
    repo.run_in(&nested, &["add", "Nested", "task"]).success();
    assert!(repo.tasks_path().exists());
    assert!(repo.read_tasks().contains("Nested task"));
}

#[test]
fn modify_start_stop_done_delete_and_archive_flow() {
    let repo = TestRepo::new();
    repo.run(&["add", "Ship", "feature"]).success();
    repo.run(&["add", "Remove", "old", "thing"]).success();

    let export_output = Command::cargo_bin("taskdown")
        .unwrap()
        .current_dir(&repo.root)
        .args(["export", "--archive"])
        .output()
        .unwrap();
    let json: Value = serde_json::from_slice(&export_output.stdout).unwrap();
    let first_id = json.as_array().unwrap()[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let second_id = json.as_array().unwrap()[1]["id"]
        .as_str()
        .unwrap()
        .to_string();

    repo.run(&[
        "modify",
        &first_id,
        "--project",
        "release",
        "--priority",
        "M",
        "--add-tag",
        "ship",
        "--due",
        "eod",
    ])
    .success();
    repo.run(&["annotate", &first_id, "note", "with", "details"])
        .success();
    repo.run(&["start", &first_id]).success();
    repo.run(&["stop", &first_id]).success();
    repo.run(&["done", &first_id]).success();
    repo.run(&["delete", &second_id]).success();

    repo.run(&["list"])
        .success()
        .stdout(predicate::str::contains("No tasks found."));
    repo.run(&["list", "--archive"])
        .success()
        .stdout(predicate::str::contains("Ship feature"))
        .stdout(predicate::str::contains("Remove old thing"));

    let tasks = repo.read_tasks();
    assert!(tasks.contains("completed"));
    assert!(tasks.contains("deleted"));
    assert!(tasks.contains("note with details"));
}

#[test]
fn next_hides_waiting_tasks_and_limits_results() {
    let repo = TestRepo::new();
    repo.run(&["add", "Soon", "--due", "today", "--priority", "M"])
        .success();
    repo.run(&["add", "Later", "--due", "tomorrow", "--priority", "H"])
        .success();
    repo.run(&["add", "Waiting", "--wait", "tomorrow"])
        .success();
    for index in 0..10 {
        repo.run(&["add", &format!("bulk-{index}")]).success();
    }

    let next_output = Command::cargo_bin("taskdown")
        .unwrap()
        .current_dir(&repo.root)
        .args(["next"])
        .output()
        .unwrap();
    let stdout = String::from_utf8(next_output.stdout).unwrap();
    assert!(stdout.contains("Soon"));
    assert!(!stdout.contains("Waiting"));
    assert!(!stdout.contains("bulk-9"));

    let next_all_output = Command::cargo_bin("taskdown")
        .unwrap()
        .current_dir(&repo.root)
        .args(["next", "--all"])
        .output()
        .unwrap();
    let stdout_all = String::from_utf8(next_all_output.stdout).unwrap();
    assert!(stdout_all.contains("bulk-9"));
}

#[test]
fn ambiguous_uuid_prefix_is_reported() {
    let repo = TestRepo::new();
    fs::create_dir_all(repo.root.join(".taskdown")).unwrap();
    fs::write(
        repo.tasks_path(),
        "# Taskdown\n<!-- taskdown: schema=1 -->\n\n## Active\n\n| ID       | Description | Status  | Project | Priority | Tags | Due | Wait | Scheduled | Start | Entry                | Modified             | End | Annotations |\n| -------- | ----------- | ------- | ------- | -------- | ---- | --- | ---- | --------- | ----- | -------------------- | -------------------- | --- | ----------- |\n| abcdef11 | one         | pending |         |          | []   |     |      |           |       | 2026-03-13T10:00:00Z | 2026-03-13T10:00:00Z |     | []          |\n| abcdef12 | two         | pending |         |          | []   |     |      |           |       | 2026-03-13T10:00:00Z | 2026-03-13T10:00:00Z |     | []          |\n\n## Archive\n\n| ID | Description | Status | Project | Priority | Tags | Due | Wait | Scheduled | Start | Entry | Modified | End | Annotations |\n| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n",
    )
    .unwrap();

    repo.run(&["done", "abcdef1"])
        .failure()
        .stderr(predicate::str::contains("ambiguous"));
}

#[test]
fn non_git_repo_errors_cleanly() {
    let tempdir = tempfile::tempdir().unwrap();
    let mut command = Command::cargo_bin("taskdown").unwrap();
    command
        .current_dir(tempdir.path())
        .args(["list"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("not inside a git repository"));
}

#[test]
fn lock_contention_is_reported() {
    let repo = TestRepo::new();
    fs::create_dir_all(repo.root.join(".taskdown")).unwrap();
    fs::write(repo.root.join(".taskdown/.lock"), "").unwrap();
    repo.run(&["add", "blocked"])
        .failure()
        .stderr(predicate::str::contains("lock file is already present"));
}
