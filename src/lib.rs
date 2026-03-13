mod app;
mod cli;
mod dates;
mod error;
mod model;
mod output;
mod repo;
mod storage;

pub use error::{Error, Result};

pub fn run() -> Result<()> {
    app::run(std::env::args_os())
}
