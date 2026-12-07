mod cli;
mod commands;
mod ipc;
mod tui;

use std::io;

use clap::Parser as _;
use thiserror::Error;

use cli::Cli;
use commands::handle_command;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("Error communicating with server")]
    StreamReadWrite(#[source] io::Error),

    #[error("Failed to make ansolute path: {0}")]
    AbsolutePathFailed(io::Error),

    #[error("Error when sending ipc request: {0}")]
    Ipc(#[from] hsm_ipc::client::ClientError),

    #[error(transparent)]
    Terminal(io::Error),
}
fn main() -> Result<(), crate::AppError> {
    let command = Cli::parse();

    if let Some(command) = command.command {
        let mut client = ipc::connect()?;

        return handle_command(&mut client, command);
    }

    ratatui::run(tui::app).map_err(AppError::Terminal)?;

    Ok(())
}
