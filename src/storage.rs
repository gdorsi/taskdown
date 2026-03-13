use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::Path;

use tempfile::NamedTempFile;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::dates::{format_storage, parse_storage};
use crate::error::{Error, Result};
use crate::model::{Priority, Task};
use crate::repo::Workspace;

pub const CONFIG_TOML: &str = "schema = 1\n";
const TITLE: &str = "# Taskdown";
const SCHEMA: &str = "<!-- taskdown: schema=1 -->";
const ACTIVE_HEADING: &str = "## Active";
const ARCHIVE_HEADING: &str = "## Archive";
const HEADER_ROW: &str = "| UUID | Description | Status | Project | Priority | Tags | Due | Wait | Scheduled | Start | Entry | Modified | End | Annotations |";
const SEPARATOR_ROW: &str =
    "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |";

const COLUMNS: [&str; 14] = [
    "UUID",
    "Description",
    "Status",
    "Project",
    "Priority",
    "Tags",
    "Due",
    "Wait",
    "Scheduled",
    "Start",
    "Entry",
    "Modified",
    "End",
    "Annotations",
];

#[derive(Debug, Default, Clone)]
pub struct TaskState {
    pub tasks: Vec<Task>,
}

impl TaskState {
    pub fn empty() -> Self {
        Self { tasks: Vec::new() }
    }

    pub fn normalize(&mut self, now: OffsetDateTime) {
        for task in &mut self.tasks {
            task.reconcile_wait(now);
        }
    }

    pub fn find_task_index(&self, selector: &str) -> Result<usize> {
        let mut matches = Vec::new();
        for (index, task) in self.tasks.iter().enumerate() {
            let mut buffer = Uuid::encode_buffer();
            let uuid = task.uuid.hyphenated().encode_lower(&mut buffer);
            if uuid.starts_with(selector) {
                matches.push((index, task.short_id()));
            }
        }

        match matches.as_slice() {
            [] => Err(Error::TaskNotFound(selector.to_string())),
            [(index, _)] => Ok(*index),
            many => Err(Error::AmbiguousSelector {
                selector: selector.to_string(),
                matches: many.iter().map(|(_, short_id)| short_id.clone()).collect(),
            }),
        }
    }
}

pub fn init_files(workspace: &Workspace) -> Result<()> {
    workspace.ensure_dir()?;
    if !workspace.config_path.exists() {
        write_string_atomically(&workspace.config_path, CONFIG_TOML)?;
    }
    if !workspace.tasks_path.exists() {
        write_string_atomically(&workspace.tasks_path, &serialize(&TaskState::empty())?)?;
    }
    Ok(())
}

pub fn load_optional(workspace: &Workspace) -> Result<TaskState> {
    if !workspace.tasks_path.exists() {
        return Ok(TaskState::empty());
    }
    parse(&fs::read_to_string(&workspace.tasks_path)?)
}

pub fn save(workspace: &Workspace, state: &TaskState) -> Result<()> {
    init_files(workspace)?;
    write_string_atomically(&workspace.tasks_path, &serialize(state)?)
}

fn serialize(state: &TaskState) -> Result<String> {
    let mut output = String::new();
    output.push_str(TITLE);
    output.push('\n');
    output.push_str(SCHEMA);
    output.push_str("\n\n");
    output.push_str(ACTIVE_HEADING);
    output.push_str("\n\n");
    output.push_str(HEADER_ROW);
    output.push('\n');
    output.push_str(SEPARATOR_ROW);
    output.push('\n');

    for task in state.tasks.iter().filter(|task| !task.is_archived()) {
        output.push_str(&serialize_row(task)?);
        output.push('\n');
    }

    output.push('\n');
    output.push_str(ARCHIVE_HEADING);
    output.push_str("\n\n");
    output.push_str(HEADER_ROW);
    output.push('\n');
    output.push_str(SEPARATOR_ROW);
    output.push('\n');

    for task in state.tasks.iter().filter(|task| task.is_archived()) {
        output.push_str(&serialize_row(task)?);
        output.push('\n');
    }

    Ok(output)
}

fn parse(content: &str) -> Result<TaskState> {
    let lines: Vec<&str> = content.lines().collect();
    if lines.len() < 8 {
        return Err(Error::Storage("file is too short".to_string()));
    }
    if lines.first().copied() != Some(TITLE) {
        return Err(Error::Storage("missing title line".to_string()));
    }
    if lines.get(1).copied() != Some(SCHEMA) {
        return Err(Error::Storage("missing schema line".to_string()));
    }

    let mut index = 2;
    skip_blank_lines(&lines, &mut index);
    expect_line(&lines, &mut index, ACTIVE_HEADING)?;
    skip_blank_lines(&lines, &mut index);
    parse_table_header(&lines, &mut index)?;
    let active_rows = parse_table_rows(&lines, &mut index)?;
    skip_blank_lines(&lines, &mut index);
    expect_line(&lines, &mut index, ARCHIVE_HEADING)?;
    skip_blank_lines(&lines, &mut index);
    parse_table_header(&lines, &mut index)?;
    let archive_rows = parse_table_rows(&lines, &mut index)?;
    skip_blank_lines(&lines, &mut index);
    if index != lines.len() {
        return Err(Error::Storage("unexpected trailing content".to_string()));
    }

    let mut seen = HashSet::new();
    let mut tasks = Vec::with_capacity(active_rows.len() + archive_rows.len());
    for row in active_rows {
        let task = parse_row(&row, false)?;
        if !seen.insert(task.uuid) {
            return Err(Error::Storage(format!(
                "duplicate UUID found: {}",
                task.uuid
            )));
        }
        tasks.push(task);
    }
    for row in archive_rows {
        let task = parse_row(&row, true)?;
        if !seen.insert(task.uuid) {
            return Err(Error::Storage(format!(
                "duplicate UUID found: {}",
                task.uuid
            )));
        }
        tasks.push(task);
    }

    Ok(TaskState { tasks })
}

fn expect_line(lines: &[&str], index: &mut usize, expected: &str) -> Result<()> {
    match lines.get(*index).copied() {
        Some(line) if line == expected => {
            *index += 1;
            Ok(())
        }
        _ => Err(Error::Storage(format!("expected line '{expected}'"))),
    }
}

fn skip_blank_lines(lines: &[&str], index: &mut usize) {
    while matches!(lines.get(*index), Some(line) if line.trim().is_empty()) {
        *index += 1;
    }
}

fn parse_table_header(lines: &[&str], index: &mut usize) -> Result<()> {
    let header = lines
        .get(*index)
        .copied()
        .ok_or_else(|| Error::Storage("missing table header".to_string()))?;
    if split_row(header)? != COLUMNS {
        return Err(Error::Storage("unexpected table header".to_string()));
    }
    *index += 1;

    let separator = lines
        .get(*index)
        .copied()
        .ok_or_else(|| Error::Storage("missing table separator".to_string()))?;
    if separator != SEPARATOR_ROW {
        return Err(Error::Storage("unexpected table separator".to_string()));
    }
    *index += 1;
    Ok(())
}

fn parse_table_rows(lines: &[&str], index: &mut usize) -> Result<Vec<Vec<String>>> {
    let mut rows = Vec::new();
    while let Some(line) = lines.get(*index).copied() {
        if line.trim().is_empty() || line.starts_with("## ") {
            break;
        }
        rows.push(split_row(line)?);
        *index += 1;
    }
    Ok(rows)
}

fn split_row(line: &str) -> Result<Vec<String>> {
    let bytes = line.as_bytes();
    if bytes.len() < 2 || bytes.first() != Some(&b'|') || bytes.last() != Some(&b'|') {
        return Err(Error::Storage(format!("invalid table row: {line}")));
    }

    let mut cells = Vec::new();
    let mut start = 1;
    let mut index = 1;
    while index < bytes.len() {
        if bytes[index] == b'|' && count_backslashes(bytes, index).is_multiple_of(2) {
            let raw = line[start..index].trim();
            cells.push(unescape_cell(raw));
            start = index + 1;
        }
        index += 1;
    }

    if start != bytes.len() {
        return Err(Error::Storage(format!("invalid table row: {line}")));
    }

    Ok(cells)
}

fn count_backslashes(bytes: &[u8], mut index: usize) -> usize {
    let mut count = 0;
    while index > 0 && bytes[index - 1] == b'\\' {
        count += 1;
        index -= 1;
    }
    count
}

fn unescape_cell(cell: &str) -> String {
    let mut output = String::new();
    let mut chars = cell.chars();
    while let Some(character) = chars.next() {
        if character != '\\' {
            output.push(character);
            continue;
        }

        match chars.next() {
            Some('n') => output.push('\n'),
            Some('r') => output.push('\r'),
            Some('t') => output.push('\t'),
            Some('|') => output.push('|'),
            Some('\\') => output.push('\\'),
            Some(other) => output.push(other),
            None => output.push('\\'),
        }
    }
    output
}

fn escape_cell(cell: &str) -> String {
    let mut output = String::new();
    for character in cell.chars() {
        match character {
            '\\' => output.push_str("\\\\"),
            '|' => output.push_str("\\|"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            other => output.push(other),
        }
    }
    output
}

fn parse_row(cells: &[String], archived_table: bool) -> Result<Task> {
    if cells.len() != COLUMNS.len() {
        return Err(Error::Storage(format!(
            "row has {} cells, expected {}",
            cells.len(),
            COLUMNS.len()
        )));
    }

    let uuid = Uuid::parse_str(&cells[0])
        .map_err(|_| Error::Storage(format!("invalid UUID: {}", cells[0])))?;
    let status: crate::model::TaskStatus = cells[2]
        .parse()
        .map_err(|_| Error::Storage(format!("invalid status: {}", cells[2])))?;
    if archived_table != status.is_archived() {
        return Err(Error::Storage(format!(
            "task {} is in the wrong section for status {}",
            uuid, status
        )));
    }

    let task = Task {
        uuid,
        description: required(&cells[1], "Description")?.to_string(),
        status,
        project: optional_string(&cells[3]),
        priority: optional_priority(&cells[4])?,
        tags: optional_json(&cells[5])?,
        due: optional_timestamp(&cells[6])?,
        wait: optional_timestamp(&cells[7])?,
        scheduled: optional_timestamp(&cells[8])?,
        start: optional_timestamp(&cells[9])?,
        entry: parse_storage(required(&cells[10], "Entry")?)?,
        modified: parse_storage(required(&cells[11], "Modified")?)?,
        end: optional_timestamp(&cells[12])?,
        annotations: optional_json(&cells[13])?,
    };

    if task.status.is_archived() && task.end.is_none() {
        return Err(Error::Storage(format!(
            "archived task {} is missing end",
            task.uuid
        )));
    }

    Ok(task)
}

fn required<'a>(value: &'a str, field: &str) -> Result<&'a str> {
    if value.is_empty() {
        return Err(Error::Storage(format!("{field} is required")));
    }
    Ok(value)
}

fn optional_string(value: &str) -> Option<String> {
    (!value.is_empty()).then(|| value.to_string())
}

fn optional_priority(value: &str) -> Result<Option<Priority>> {
    if value.is_empty() {
        return Ok(None);
    }
    value
        .parse()
        .map(Some)
        .map_err(|_| Error::Storage(format!("invalid priority: {value}")))
}

fn optional_timestamp(value: &str) -> Result<Option<OffsetDateTime>> {
    if value.is_empty() {
        return Ok(None);
    }
    parse_storage(value).map(Some)
}

fn optional_json<T>(value: &str) -> Result<T>
where
    T: serde::de::DeserializeOwned + Default,
{
    if value.is_empty() {
        return Ok(T::default());
    }
    serde_json::from_str(value).map_err(Error::Json)
}

fn serialize_row(task: &Task) -> Result<String> {
    let tags = if task.tags.is_empty() {
        String::new()
    } else {
        serde_json::to_string(&task.tags)?
    };
    let annotations = if task.annotations.is_empty() {
        String::new()
    } else {
        serde_json::to_string(&task.annotations)?
    };
    let cells = [
        task.uuid.to_string(),
        task.description.clone(),
        task.status.to_string(),
        task.project.clone().unwrap_or_default(),
        task.priority
            .map(|value| value.to_string())
            .unwrap_or_default(),
        tags,
        optional_storage(task.due)?,
        optional_storage(task.wait)?,
        optional_storage(task.scheduled)?,
        optional_storage(task.start)?,
        format_storage(task.entry)?,
        format_storage(task.modified)?,
        optional_storage(task.end)?,
        annotations,
    ];

    Ok(format!(
        "| {} |",
        cells
            .iter()
            .map(|cell| escape_cell(cell))
            .collect::<Vec<_>>()
            .join(" | ")
    ))
}

fn optional_storage(value: Option<OffsetDateTime>) -> Result<String> {
    value
        .map(format_storage)
        .transpose()
        .map(|value| value.unwrap_or_default())
}

fn write_string_atomically(path: &Path, contents: &str) -> Result<()> {
    write_string_atomically_inner(path, contents, || Ok(()))
}

fn write_string_atomically_inner<F>(path: &Path, contents: &str, before_persist: F) -> Result<()>
where
    F: FnOnce() -> Result<()>,
{
    let parent = path
        .parent()
        .ok_or_else(|| Error::Validation("path has no parent directory".to_string()))?;
    fs::create_dir_all(parent)?;

    let mut temp_file = NamedTempFile::new_in(parent)?;
    temp_file.write_all(contents.as_bytes())?;
    temp_file.flush()?;
    temp_file.as_file().sync_all()?;
    before_persist()?;
    temp_file
        .persist(path)
        .map_err(|error| Error::Io(error.error))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Annotation, TaskStatus};

    fn sample_state() -> TaskState {
        TaskState {
            tasks: vec![
                Task {
                    uuid: Uuid::parse_str("11111111-1111-1111-1111-111111111111").unwrap(),
                    description: "Fix parser | and slashes".to_string(),
                    status: TaskStatus::Pending,
                    project: Some("core".to_string()),
                    priority: Some(Priority::H),
                    tags: vec!["bug".to_string(), "urgent".to_string()],
                    due: Some(parse_storage("2026-03-20T00:00:00Z").unwrap()),
                    wait: None,
                    scheduled: None,
                    start: None,
                    entry: parse_storage("2026-03-13T10:00:00Z").unwrap(),
                    modified: parse_storage("2026-03-13T10:00:00Z").unwrap(),
                    end: None,
                    annotations: vec![Annotation {
                        entry: parse_storage("2026-03-13T10:05:00Z").unwrap(),
                        description: "first line\nsecond line".to_string(),
                    }],
                },
                Task {
                    uuid: Uuid::parse_str("22222222-2222-2222-2222-222222222222").unwrap(),
                    description: "Archived".to_string(),
                    status: TaskStatus::Completed,
                    project: None,
                    priority: None,
                    tags: Vec::new(),
                    due: None,
                    wait: None,
                    scheduled: None,
                    start: None,
                    entry: parse_storage("2026-03-13T09:00:00Z").unwrap(),
                    modified: parse_storage("2026-03-13T11:00:00Z").unwrap(),
                    end: Some(parse_storage("2026-03-13T11:00:00Z").unwrap()),
                    annotations: Vec::new(),
                },
            ],
        }
    }

    #[test]
    fn round_trip_is_stable() {
        let state = sample_state();
        let serialized = serialize(&state).unwrap();
        let reparsed = parse(&serialized).unwrap();
        let reserialized = serialize(&reparsed).unwrap();
        assert_eq!(serialized, reserialized);
    }

    #[test]
    fn malformed_schema_is_rejected() {
        let content = "# Wrong\n<!-- taskdown: schema=1 -->\n";
        assert!(parse(content).is_err());
    }

    #[test]
    fn atomic_writer_leaves_original_file_on_failure() {
        let tempdir = tempfile::tempdir().unwrap();
        let path = tempdir.path().join("tasks.md");
        fs::write(&path, "original").unwrap();
        let result = write_string_atomically_inner(&path, "new", || {
            Err(Error::Validation("boom".to_string()))
        });
        assert!(result.is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "original");
    }
}
