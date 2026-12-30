mod cli;
mod protocol;
mod session;
mod signals;
mod transport;

use std::{process::ExitCode, sync::Arc};

use clap::Parser as _;
use futures_concurrency::future::Race as _;
use log::{error, info};
use smol::Executor;
use thiserror::Error;

use crate::{
    cli::Cli,
    session::{SessionError, SessionManager},
    signals::{SignalHandler, SignalHandlerError},
    transport::ListenError,
};

#[derive(Debug, Error)]
enum Error {
    #[error(transparent)]
    SignalHandler(#[from] SignalHandlerError),

    #[error(transparent)]
    Listener(#[from] ListenError),

    #[error(transparent)]
    Session(#[from] SessionError),
}

async fn run(executor: &Arc<Executor<'static>>) -> Result<(), Error> {
    let mut signal_handler = SignalHandler::init()?;

    let session_manager = Arc::new(SessionManager::new(transport::UnixSocket(
        hsm_ipc::socket::socket_path().to_owned(),
    )));

    let event_listener = session_manager.events_listener().await?;
    let virtual_fs_manager = session_manager.virtual_fs_manager().await?;

    (
        async { event_listener.read_events().await? },
        async { virtual_fs_manager.run().await? },
        async {
            transport::serve(
                transport::UnixSocket(transport::mpd_socket_path().to_owned()),
                executor,
                &session_manager,
            )
            .await?
        },
        async {
            transport::serve(
                transport::TcpSocket(transport::mpd_tcp_address()),
                executor,
                &session_manager,
            )
            .await?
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

    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
