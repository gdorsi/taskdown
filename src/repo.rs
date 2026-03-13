use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::{Error, Result};

pub struct Workspace {
    pub taskdown_dir: PathBuf,
    pub tasks_path: PathBuf,
    pub config_path: PathBuf,
    pub lock_path: PathBuf,
}

impl Workspace {
    pub fn discover() -> Result<Self> {
        let current_dir = std::env::current_dir()?;
        Self::discover_from(current_dir)
    }

    pub fn discover_from(path: impl AsRef<Path>) -> Result<Self> {
        let output = Command::new("git")
            .arg("rev-parse")
            .arg("--show-toplevel")
            .current_dir(path)
            .output()?;

        if !output.status.success() {
            return Err(Error::GitRepoNotFound);
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let git_root = stdout.trim();
        if git_root.is_empty() {
            return Err(Error::GitCommandFailed(
                String::from_utf8_lossy(&output.stderr).trim().to_string(),
            ));
        }

        let git_root = PathBuf::from(git_root);
        let taskdown_dir = git_root.join(".taskdown");
        Ok(Self {
            tasks_path: taskdown_dir.join("tasks.md"),
            config_path: taskdown_dir.join("config.toml"),
            lock_path: taskdown_dir.join(".lock"),
            taskdown_dir,
        })
    }

    pub fn ensure_dir(&self) -> Result<()> {
        fs::create_dir_all(&self.taskdown_dir)?;
        Ok(())
    }

    pub fn acquire_lock(&self) -> Result<RepoLock> {
        self.ensure_dir()?;
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&self.lock_path)
        {
            Ok(_) => Ok(RepoLock {
                path: self.lock_path.clone(),
            }),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                Err(Error::LockBusy(self.lock_path.clone()))
            }
            Err(error) => Err(error.into()),
        }
    }
}

pub struct RepoLock {
    path: PathBuf,
}

impl Drop for RepoLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}
