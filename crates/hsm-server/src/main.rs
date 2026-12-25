mod audio;
mod cli;
mod config;
mod database;
mod ipc;
mod mpris;
mod signals;

use std::{path::PathBuf, process::ExitCode, sync::Arc};

use clap::Parser as _;
use futures_concurrency::future::Race as _;
use hsm_ipc::Event;
use log::{error, info};
use smol::Executor;
use thiserror::Error;

use crate::{
    audio::{AudioServerError, Player, PlayerError, start_audio_server},
    cli::{Cli, Command},
    config::{config_file_path, parse_config_file},
    database::LoadDbError,
    signals::{SignalHandler, SignalHandlerError},
};
use crate::{database::DatabaseHandle, ipc::IpcServerError, mpris::MprisServerError};

#[derive(Debug, Error)]
pub enum MainError {
    #[error(transparent)]
    AudioServer(#[from] AudioServerError),

    #[error(transparent)]
    Player(#[from] PlayerError),

    #[error(transparent)]
    SignalHandler(#[from] SignalHandlerError),

    #[error(transparent)]
    Mpris(#[from] MprisServerError),

    #[error(transparent)]
    Ipc(#[from] IpcServerError),

    #[error(transparent)]
    LoadDatabse(#[from] LoadDbError),

    #[error(transparent)]
    ParseConfig(#[from] Box<kdl_config::KdlConfigError>),
}

#[derive(Debug, Clone)]
pub struct AppHandle {
    pub executor: Arc<Executor<'static>>,
    pub database: DatabaseHandle,
    pub player: Arc<Player>,
    pub event_rx: async_broadcast::InactiveReceiver<Event>,
}

impl AppHandle {
    pub fn subscribe(&self) -> async_broadcast::Receiver<Event> {
        self.event_rx.activate_cloned()
    }
}

async fn run_servers(executor: Arc<Executor<'static>>) -> Result<(), MainError> {
    let mut signal_handler = SignalHandler::init()?;

    let config_path = config_file_path()?;
    let config = parse_config_file(config_path.clone(), true).await?;

    let (mut event_tx, event_rx) = async_broadcast::broadcast(128);
    event_tx.set_overflow(true);
    event_tx.set_await_active(false);

    let player = start_audio_server(config.player, event_tx.clone()).await?;
    let (database, database_autosaver) =
        database::load_or_init_database(&executor, config.database, event_tx).await?;

    let handle = AppHandle {
        executor,
        database,
        player: player.clone(),
        event_rx: event_rx.deactivate(),
    };

    let res = (
        async { player.run().await.map_err(Into::into) },
        async {
            mpris::run_mpris_server(handle.clone()).await?;
            Ok(())
        },
        async {
            ipc::run_ipc_server(handle.clone()).await?;
            Ok(())
        },
        async {
            signal_handler.wait_for_quit().await;
            Ok(())
        },
    )
        .race()
        .await;

    database_autosaver.stop().await;

    res
}

async fn run(executor: Arc<Executor<'static>>) -> ExitCode {
    if let Err(ref error) = run_servers(executor.clone()).await {
        error!("{error}");
        info!("hsm-server shutting down");
        ExitCode::FAILURE
    } else {
        info!("hsm-server shutting down");
        ExitCode::SUCCESS
    }
}

async fn validate(config: PathBuf) -> ExitCode {
    if let Err(error) = parse_config_file(config, false).await {
        error!("{error}");
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn main() -> ExitCode {
    env_logger::builder()
        .filter_level(log::LevelFilter::Info)
        .filter_module("symphonia", log::LevelFilter::Warn)
        .filter_module("lofty", log::LevelFilter::Error)
        .init();

    let executor: Arc<Executor<'static>> = Arc::new(Executor::new());

    let command = Cli::parse().command;

    smol::block_on(executor.run(async {
        match command {
            None => run(executor.clone()).await,
            Some(Command::Validate { config }) => validate(config).await,
        }
    }))
}
