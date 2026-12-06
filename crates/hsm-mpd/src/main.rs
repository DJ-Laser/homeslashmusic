mod cli;
mod protocol;
mod session;
mod signals;
mod socket;

use std::{process::ExitCode, sync::Arc};

use clap::Parser as _;
use futures_concurrency::future::Race as _;
use log::{error, info};
use smol::Executor;
use thiserror::Error;

use crate::{
    cli::Cli,
    signals::{SignalHandler, SignalHandlerError},
    socket::SocketError,
};

#[derive(Debug, Error)]
enum Error {
    #[error(transparent)]
    SignalHandler(#[from] SignalHandlerError),

    #[error(transparent)]
    Socket(#[from] SocketError),
}

async fn run(executor: &Arc<Executor<'static>>) -> Result<(), Error> {
    let mut signal_handler = SignalHandler::init()?;

    (
        async {
            socket::serve(executor).await?;
            Ok(())
        },
        async {
            signal_handler.wait_for_quit().await;
            Ok(())
        },
    )
        .race()
        .await
}

fn main() -> ExitCode {
    env_logger::builder()
        .filter_level(log::LevelFilter::Info)
        .init();

    let executor: Arc<Executor<'static>> = Arc::new(Executor::new());

    let _ = Cli::parse();

    let res: Result<(), Error> = { smol::block_on(executor.run(run(&executor))) };

    if let Err(ref error) = res {
        error!("{error}");
    }

    info!("hsm-mpd shutting down");

    if res.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
