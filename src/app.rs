use std::ffi::OsString;

use clap::Parser;
use serde_json::json;
use time::OffsetDateTime;

use crate::cli::{
    AddArgs, AnnotateArgs, Cli, Commands, FilterArgs, ListArgs, ModifyArgs, NextArgs,
    SelectManyArgs, SelectOneArgs,
};
use crate::dates::{now_utc, parse_input};
use crate::error::{Error, Result};
use crate::model::{Task, TaskFilter, TaskStatus, compare_for_view};
use crate::output::render_tasks;
use crate::repo::Workspace;
use crate::storage::{self, TaskState};

pub fn run<I, T>(args: I) -> Result<()>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let cli = Cli::parse_from(args);
    dispatch(cli)
}

fn dispatch(cli: Cli) -> Result<()> {
    match cli.command.unwrap_or(Commands::List(ListArgs::default())) {
        Commands::Init => command_init(),
        Commands::Add(args) => command_add(args),
        Commands::List(args) => command_list(args),
        Commands::Next(args) => command_next(args),
        Commands::Modify(args) => command_modify(args),
        Commands::Done(args) => command_transition(args, TaskStatus::Completed),
        Commands::Delete(args) => command_transition(args, TaskStatus::Deleted),
        Commands::Start(args) => command_start(args),
        Commands::Stop(args) => command_stop(args),
        Commands::Annotate(args) => command_annotate(args),
        Commands::Export(args) => command_export(args),
        Commands::Help => {
            crate::cli::render_help()?;
            Ok(())
        }
        Commands::Version => {
            println!("{}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
    }
}

fn command_init() -> Result<()> {
    let workspace = Workspace::discover()?;
    let _lock = workspace.acquire_lock()?;
    storage::init_files(&workspace)?;
    println!(
        "Initialized taskdown in {} with {}",
        workspace.git_root.display(),
        workspace.tasks_path.display()
    );
    Ok(())
}

fn command_add(args: AddArgs) -> Result<()> {
    let workspace = Workspace::discover()?;
    let _lock = workspace.acquire_lock()?;
    storage::init_files(&workspace)?;
    let now = now_utc();
    let mut state = storage::load_optional(&workspace)?;
    state.normalize(now);

    let task = Task::new(
        state.allocate_task_id(),
        join_words(args.description),
        args.project,
        args.priority,
        dedupe_tags(args.tags),
        parse_optional(args.due.as_deref(), now)?,
        parse_optional(args.wait.as_deref(), now)?,
        parse_optional(args.scheduled.as_deref(), now)?,
        now,
    );
    state.tasks.push(task);
    storage::save(&workspace, &state)?;
    let added = state
        .tasks
        .last()
        .ok_or_else(|| Error::Validation("task was not persisted".to_string()))?;
    println!("Added {} {}", added.short_id(), added.description);
    Ok(())
}

fn command_list(args: ListArgs) -> Result<()> {
    let workspace = Workspace::discover()?;
    let now = now_utc();
    let mut state = storage::load_optional(&workspace)?;
    state.normalize(now);
    let filter = build_filter(&args.filter, now)?;
    let tasks = filtered_tasks(&state, &filter);
    print!("{}", render_tasks(&tasks));
    Ok(())
}

fn command_next(args: NextArgs) -> Result<()> {
    let workspace = Workspace::discover()?;
    let now = now_utc();
    let mut state = storage::load_optional(&workspace)?;
    state.normalize(now);
    let filter = build_filter(&args.filter, now)?;
    let mut tasks = filtered_tasks(&state, &filter);
    tasks.retain(|task| task.is_actionable(now));
    if !args.all && tasks.len() > 10 {
        tasks.truncate(10);
    }
    print!("{}", render_tasks(&tasks));
    Ok(())
}

fn command_modify(args: ModifyArgs) -> Result<()> {
    let workspace = Workspace::discover()?;
    let _lock = workspace.acquire_lock()?;
    storage::init_files(&workspace)?;
    let now = now_utc();
    let mut state = storage::load_optional(&workspace)?;
    state.normalize(now);
    let index = state.find_task_index(&args.selector)?;
    let task = state
        .tasks
        .get_mut(index)
        .ok_or_else(|| Error::TaskNotFound(args.selector.clone()))?;

    if let Some(description) = args.description {
        task.description = description;
    }
    if let Some(project) = args.project {
        task.project = Some(project);
    }
    if let Some(priority) = args.priority {
        task.priority = Some(priority);
    }
    if args.clear_due {
        task.due = None;
    }
    if let Some(due) = args.due {
        task.due = Some(parse_input(&due, now)?);
    }
    if args.clear_wait {
        task.wait = None;
    }
    if let Some(wait) = args.wait {
        task.wait = Some(parse_input(&wait, now)?);
    }
    if args.clear_scheduled {
        task.scheduled = None;
    }
    if let Some(scheduled) = args.scheduled {
        task.scheduled = Some(parse_input(&scheduled, now)?);
    }
    for tag in dedupe_tags(args.add_tags) {
        task.add_tag(tag);
    }
    for tag in &args.remove_tags {
        task.remove_tag(tag);
    }
    task.reconcile_wait(now);
    task.touch(now);
    storage::save(&workspace, &state)?;
    println!("Modified {}", state.tasks[index].short_id());
    Ok(())
}

fn command_transition(args: SelectManyArgs, status: TaskStatus) -> Result<()> {
    let workspace = Workspace::discover()?;
    let _lock = workspace.acquire_lock()?;
    storage::init_files(&workspace)?;
    let now = now_utc();
    let mut state = storage::load_optional(&workspace)?;
    state.normalize(now);

    let mut selectors = Vec::new();
    for selector in &args.selectors {
        let index = state.find_task_index(selector)?;
        if !selectors.contains(&index) {
            selectors.push(index);
        }
    }
    selectors.sort_unstable();

    let mut completed = 0usize;
    for index in selectors.into_iter().rev() {
        let mut task = state.tasks.remove(index);
        if task.is_archived() {
            return Err(Error::Validation(format!(
                "task {} is already archived",
                task.short_id()
            )));
        }
        task.transition_to(status, now);
        state.tasks.push(task);
        completed += 1;
    }

    storage::save(&workspace, &state)?;
    let verb = match status {
        TaskStatus::Completed => "Completed",
        TaskStatus::Deleted => "Deleted",
        _ => "Updated",
    };
    println!("{verb} {completed} task(s).");
    Ok(())
}

fn command_start(args: SelectOneArgs) -> Result<()> {
    let workspace = Workspace::discover()?;
    let _lock = workspace.acquire_lock()?;
    storage::init_files(&workspace)?;
    let now = now_utc();
    let mut state = storage::load_optional(&workspace)?;
    state.normalize(now);
    let index = state.find_task_index(&args.selector)?;
    let task = &mut state.tasks[index];

    if task.is_archived() {
        return Err(Error::Validation(
            "cannot start an archived task".to_string(),
        ));
    }
    if task.status == TaskStatus::Waiting {
        return Err(Error::Validation("cannot start a waiting task".to_string()));
    }
    if task.start.is_some() {
        return Err(Error::Validation("task is already started".to_string()));
    }

    task.start = Some(now);
    task.touch(now);
    storage::save(&workspace, &state)?;
    println!("Started {}", state.tasks[index].short_id());
    Ok(())
}

fn command_stop(args: SelectOneArgs) -> Result<()> {
    let workspace = Workspace::discover()?;
    let _lock = workspace.acquire_lock()?;
    storage::init_files(&workspace)?;
    let now = now_utc();
    let mut state = storage::load_optional(&workspace)?;
    state.normalize(now);
    let index = state.find_task_index(&args.selector)?;
    let task = &mut state.tasks[index];

    if task.start.is_none() {
        return Err(Error::Validation("task is not started".to_string()));
    }

    task.start = None;
    task.touch(now);
    storage::save(&workspace, &state)?;
    println!("Stopped {}", state.tasks[index].short_id());
    Ok(())
}

fn command_annotate(args: AnnotateArgs) -> Result<()> {
    let workspace = Workspace::discover()?;
    let _lock = workspace.acquire_lock()?;
    storage::init_files(&workspace)?;
    let now = now_utc();
    let mut state = storage::load_optional(&workspace)?;
    state.normalize(now);
    let index = state.find_task_index(&args.selector)?;
    let task = &mut state.tasks[index];
    task.annotate(join_words(args.text), now);
    storage::save(&workspace, &state)?;
    println!("Annotated {}", state.tasks[index].short_id());
    Ok(())
}

fn command_export(args: ListArgs) -> Result<()> {
    let workspace = Workspace::discover()?;
    let now = now_utc();
    let mut state = storage::load_optional(&workspace)?;
    state.normalize(now);
    let filter = build_filter(&args.filter, now)?;
    let tasks = filtered_tasks(&state, &filter);
    println!("{}", serde_json::to_string_pretty(&json!(tasks))?);
    Ok(())
}

fn build_filter(args: &FilterArgs, now: OffsetDateTime) -> Result<TaskFilter> {
    Ok(TaskFilter {
        status: args.status,
        project: args.project.clone(),
        tags: dedupe_tags(args.tags.clone()),
        priority: args.priority,
        text: args.text.clone(),
        due: parse_optional(args.due.as_deref(), now)?,
        wait: parse_optional(args.wait.as_deref(), now)?,
        scheduled: parse_optional(args.scheduled.as_deref(), now)?,
        include_archive: args.archive,
    })
}

fn filtered_tasks<'a>(state: &'a TaskState, filter: &TaskFilter) -> Vec<&'a Task> {
    let mut tasks: Vec<&Task> = state
        .tasks
        .iter()
        .filter(|task| filter.matches(task))
        .collect();
    tasks.sort_by(|left, right| compare_for_view(left, right));
    tasks
}

fn parse_optional(input: Option<&str>, now: OffsetDateTime) -> Result<Option<OffsetDateTime>> {
    input.map(|value| parse_input(value, now)).transpose()
}

fn join_words(words: Vec<String>) -> String {
    words.join(" ")
}

fn dedupe_tags(tags: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut output = Vec::new();
    for tag in tags {
        if seen.insert(tag.clone()) {
            output.push(tag);
        }
    }
    output
}
