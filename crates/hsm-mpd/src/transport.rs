mod tcp;
mod unix;

use std::{io, mem::DropGuard, path::PathBuf, pin, sync::Arc};

use log::{error, warn};
use smol::{
    Executor,
    io::{AsyncBufRead, AsyncRead, AsyncWrite},
    stream::{Stream, StreamExt as _},
};
use thiserror::Error;

use crate::{protocol::handle_client, session::SessionManager};

pub use tcp::*;
pub use unix::*;

#[derive(Debug, Error)]
pub enum ListenError {
    #[error("The mpd socket file was already in use at {0} Is another mpd instance running?")]
    SocketInUse(PathBuf),

    #[error("The address {0} is already in use. Is another mpd instance running?")]
    AddressInUse(String),

    #[error("Failed to create mpd socket: {0}")]
    CreateFailed(#[source] io::Error),

    #[error("Mpd listener unexpectedly closed")]
    ListenerClosed,
}
pub trait SessionBuilder: Send + Sync + 'static {
    type Reader: AsyncRead + Unpin + Send + 'static;
    type Writer: AsyncWrite + Unpin + Send + 'static;

    fn connect(
        &self,
    ) -> impl Future<Output = Result<(Self::Reader, Self::Writer), io::Error>> + Send;
}

pub trait MpdListener {
    type Reader: AsyncBufRead + Unpin + Send + 'static;
    type Writer: AsyncWrite + Unpin + Send + 'static;

    fn incoming(
        &self,
    ) -> impl Future<Output = Result<impl Stream<Item = (Self::Reader, Self::Writer)>, ListenError>>;

    fn clean_up(&self);
}

pub async fn serve<L: MpdListener, S: SessionBuilder>(
    listener: L,
    executor: &Arc<Executor<'static>>,
    session_manager: &Arc<SessionManager<S>>,
) -> Result<!, ListenError> {
    let listener = DropGuard::new(listener, |l| l.clean_up());
    let mut incoming = pin::pin!(listener.incoming().await?);

    while let Some((reader, writer)) = incoming.next().await {
        let session_manager = session_manager.clone();

        executor
            .spawn(async move {
                let session = match session_manager.session().await {
                    Ok(session) => session,
                    Err(error) => {
                        error!(
                            "Error creating connection to homeslashmusic for mpd client: {error}"
                        );
                        return;
                    }
                };

                if let Err(error) = handle_client::<L, S>(reader, writer, session).await {
                    warn!("Error handling mpd client connection: {error}");
                }
            })
            .detach();
    }

    Err(ListenError::ListenerClosed)
}
