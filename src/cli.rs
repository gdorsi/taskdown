use clap::{ArgAction, Args, CommandFactory, Parser, Subcommand};

use crate::model::{Priority, TaskStatus};

#[derive(Debug, Parser)]
#[command(
    name = "taskdown",
    version,
    about = "A git-friendly Markdown task tracker inspired by Taskwarrior",
    disable_help_subcommand = true
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    Init,
    Add(AddArgs),
    List(ListArgs),
    Next(NextArgs),
    Modify(ModifyArgs),
    Done(SelectManyArgs),
    Delete(SelectManyArgs),
    Start(SelectOneArgs),
    Stop(SelectOneArgs),
    Annotate(AnnotateArgs),
    Export(ListArgs),
    Help,
    Version,
}

#[derive(Debug, Default, Args, Clone)]
pub struct FilterArgs {
    #[arg(long, value_parser = parse_status)]
    pub status: Option<TaskStatus>,
    #[arg(long)]
    pub project: Option<String>,
    #[arg(long = "tag", action = ArgAction::Append)]
    pub tags: Vec<String>,
    #[arg(long, value_parser = parse_priority)]
    pub priority: Option<Priority>,
    #[arg(long)]
    pub text: Option<String>,
    #[arg(long)]
    pub due: Option<String>,
    #[arg(long)]
    pub wait: Option<String>,
    #[arg(long)]
    pub scheduled: Option<String>,
    #[arg(long)]
    pub archive: bool,
}

#[derive(Debug, Default, Args, Clone)]
pub struct ListArgs {
    #[command(flatten)]
    pub filter: FilterArgs,
}

#[derive(Debug, Default, Args, Clone)]
pub struct NextArgs {
    #[command(flatten)]
    pub filter: FilterArgs,
    #[arg(long)]
    pub all: bool,
}

#[derive(Debug, Args, Clone)]
pub struct AddArgs {
    #[arg(required = true)]
    pub description: Vec<String>,
    #[arg(long)]
    pub project: Option<String>,
    #[arg(long = "tag", action = ArgAction::Append)]
    pub tags: Vec<String>,
    #[arg(long, value_parser = parse_priority)]
    pub priority: Option<Priority>,
    #[arg(long)]
    pub due: Option<String>,
    #[arg(long)]
    pub wait: Option<String>,
    #[arg(long)]
    pub scheduled: Option<String>,
}

#[derive(Debug, Args, Clone)]
pub struct ModifyArgs {
    pub selector: String,
    #[arg(long)]
    pub description: Option<String>,
    #[arg(long)]
    pub project: Option<String>,
    #[arg(long, value_parser = parse_priority)]
    pub priority: Option<Priority>,
    #[arg(long, conflicts_with = "clear_due")]
    pub due: Option<String>,
    #[arg(long)]
    pub clear_due: bool,
    #[arg(long, conflicts_with = "clear_wait")]
    pub wait: Option<String>,
    #[arg(long)]
    pub clear_wait: bool,
    #[arg(long, conflicts_with = "clear_scheduled")]
    pub scheduled: Option<String>,
    #[arg(long)]
    pub clear_scheduled: bool,
    #[arg(long = "add-tag", action = ArgAction::Append)]
    pub add_tags: Vec<String>,
    #[arg(long = "remove-tag", action = ArgAction::Append)]
    pub remove_tags: Vec<String>,
}

#[derive(Debug, Args, Clone)]
pub struct SelectManyArgs {
    #[arg(required = true)]
    pub selectors: Vec<String>,
}

#[derive(Debug, Args, Clone)]
pub struct SelectOneArgs {
    pub selector: String,
}

#[derive(Debug, Args, Clone)]
pub struct AnnotateArgs {
    pub selector: String,
    #[arg(required = true)]
    pub text: Vec<String>,
}

pub fn render_help() -> std::io::Result<()> {
    let mut command = Cli::command();
    command.print_help()?;
    println!();
    Ok(())
}

fn parse_priority(input: &str) -> std::result::Result<Priority, String> {
    input
        .parse()
        .map_err(|_| "priority must be one of L, M, or H".to_string())
}

fn parse_status(input: &str) -> std::result::Result<TaskStatus, String> {
    input
        .parse()
        .map_err(|_| "status must be one of pending, waiting, completed, or deleted".to_string())
}
