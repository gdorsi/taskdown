use std::cmp::Ordering;
use std::str::FromStr;

use clap::ValueEnum;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Priority {
    #[serde(rename = "L")]
    L,
    #[serde(rename = "M")]
    M,
    #[serde(rename = "H")]
    H,
}

impl Priority {
    pub fn rank(self) -> u8 {
        match self {
            Self::H => 0,
            Self::M => 1,
            Self::L => 2,
        }
    }
}

impl std::fmt::Display for Priority {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::L => formatter.write_str("L"),
            Self::M => formatter.write_str("M"),
            Self::H => formatter.write_str("H"),
        }
    }
}

impl FromStr for Priority {
    type Err = ();

    fn from_str(input: &str) -> std::result::Result<Self, Self::Err> {
        match input.trim().to_ascii_uppercase().as_str() {
            "L" => Ok(Self::L),
            "M" => Ok(Self::M),
            "H" => Ok(Self::H),
            _ => Err(()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum TaskStatus {
    Pending,
    Waiting,
    Completed,
    Deleted,
}

impl TaskStatus {
    pub fn is_archived(self) -> bool {
        matches!(self, Self::Completed | Self::Deleted)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Waiting => "waiting",
            Self::Completed => "completed",
            Self::Deleted => "deleted",
        }
    }
}

impl std::fmt::Display for TaskStatus {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for TaskStatus {
    type Err = ();

    fn from_str(input: &str) -> std::result::Result<Self, Self::Err> {
        match input.trim().to_ascii_lowercase().as_str() {
            "pending" => Ok(Self::Pending),
            "waiting" => Ok(Self::Waiting),
            "completed" => Ok(Self::Completed),
            "deleted" => Ok(Self::Deleted),
            _ => Err(()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Annotation {
    #[serde(with = "time::serde::rfc3339")]
    pub entry: OffsetDateTime,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub uuid: Uuid,
    pub description: String,
    pub status: TaskStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub priority: Option<Priority>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    pub due: Option<OffsetDateTime>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    pub wait: Option<OffsetDateTime>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    pub scheduled: Option<OffsetDateTime>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    pub start: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    pub entry: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub modified: OffsetDateTime,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "time::serde::rfc3339::option"
    )]
    pub end: Option<OffsetDateTime>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub annotations: Vec<Annotation>,
}

impl Task {
    pub fn new(
        description: String,
        project: Option<String>,
        priority: Option<Priority>,
        tags: Vec<String>,
        due: Option<OffsetDateTime>,
        wait: Option<OffsetDateTime>,
        scheduled: Option<OffsetDateTime>,
        now: OffsetDateTime,
    ) -> Self {
        let mut task = Self {
            uuid: Uuid::new_v4(),
            description,
            status: TaskStatus::Pending,
            project,
            priority,
            tags,
            due,
            wait,
            scheduled,
            start: None,
            entry: now,
            modified: now,
            end: None,
            annotations: Vec::new(),
        };
        task.reconcile_wait(now);
        task
    }

    pub fn is_archived(&self) -> bool {
        self.status.is_archived()
    }

    pub fn is_actionable(&self, now: OffsetDateTime) -> bool {
        matches!(self.status, TaskStatus::Pending)
            && self.wait.map(|wait| wait <= now).unwrap_or(true)
    }

    pub fn reconcile_wait(&mut self, now: OffsetDateTime) {
        if self.status.is_archived() {
            return;
        }

        match self.wait {
            Some(wait) if wait > now => {
                self.status = TaskStatus::Waiting;
            }
            _ => {
                self.status = TaskStatus::Pending;
                self.wait = None;
            }
        }
    }

    pub fn touch(&mut self, now: OffsetDateTime) {
        self.modified = now;
    }

    pub fn short_id(&self) -> String {
        let mut buffer = Uuid::encode_buffer();
        self.uuid.hyphenated().encode_lower(&mut buffer)[..8].to_string()
    }

    pub fn add_tag(&mut self, tag: String) {
        if !self.tags.iter().any(|existing| existing == &tag) {
            self.tags.push(tag);
        }
    }

    pub fn remove_tag(&mut self, tag: &str) {
        self.tags.retain(|existing| existing != tag);
    }

    pub fn annotate(&mut self, description: String, now: OffsetDateTime) {
        self.annotations.push(Annotation {
            entry: now,
            description,
        });
        self.touch(now);
    }

    pub fn transition_to(&mut self, status: TaskStatus, now: OffsetDateTime) {
        self.status = status;
        self.end = Some(now);
        self.wait = None;
        self.touch(now);
    }
}

#[derive(Debug, Clone, Default)]
pub struct TaskFilter {
    pub status: Option<TaskStatus>,
    pub project: Option<String>,
    pub tags: Vec<String>,
    pub priority: Option<Priority>,
    pub text: Option<String>,
    pub due: Option<OffsetDateTime>,
    pub wait: Option<OffsetDateTime>,
    pub scheduled: Option<OffsetDateTime>,
    pub include_archive: bool,
}

impl TaskFilter {
    pub fn matches(&self, task: &Task) -> bool {
        if !self.include_archive && task.is_archived() {
            return false;
        }

        if let Some(status) = self.status {
            if task.status != status {
                return false;
            }
        }

        if let Some(project) = &self.project {
            if task.project.as_deref() != Some(project.as_str()) {
                return false;
            }
        }

        if let Some(priority) = self.priority {
            if task.priority != Some(priority) {
                return false;
            }
        }

        if let Some(text) = &self.text {
            let haystack = task.description.to_ascii_lowercase();
            if !haystack.contains(&text.to_ascii_lowercase()) {
                return false;
            }
        }

        if !self.tags.is_empty()
            && !self
                .tags
                .iter()
                .all(|tag| task.tags.iter().any(|existing| existing == tag))
        {
            return false;
        }

        if let Some(due) = self.due {
            if task.due.is_none_or(|value| value > due) {
                return false;
            }
        }

        if let Some(wait) = self.wait {
            if task.wait.is_none_or(|value| value > wait) {
                return false;
            }
        }

        if let Some(scheduled) = self.scheduled {
            if task.scheduled.is_none_or(|value| value > scheduled) {
                return false;
            }
        }

        true
    }
}

pub fn compare_for_view(left: &Task, right: &Task) -> Ordering {
    due_sort_key(left)
        .cmp(&due_sort_key(right))
        .then_with(|| priority_rank(left).cmp(&priority_rank(right)))
        .then_with(|| left.entry.cmp(&right.entry))
        .then_with(|| left.uuid.cmp(&right.uuid))
}

fn due_sort_key(task: &Task) -> (bool, Option<OffsetDateTime>) {
    (task.due.is_none(), task.due)
}

fn priority_rank(task: &Task) -> u8 {
    task.priority.map(Priority::rank).unwrap_or(3)
}

#[cfg(test)]
mod tests {
    use time::format_description::well_known::Rfc3339;

    use super::*;

    fn parse(input: &str) -> OffsetDateTime {
        OffsetDateTime::parse(input, &Rfc3339).unwrap()
    }

    #[test]
    fn waiting_tasks_normalize_back_to_pending() {
        let mut task = Task::new(
            "example".to_string(),
            None,
            None,
            Vec::new(),
            None,
            Some(parse("2026-03-12T10:00:00Z")),
            None,
            parse("2026-03-13T10:00:00Z"),
        );
        task.reconcile_wait(parse("2026-03-13T10:00:00Z"));
        assert_eq!(task.status, TaskStatus::Pending);
        assert!(task.wait.is_none());
    }
}
