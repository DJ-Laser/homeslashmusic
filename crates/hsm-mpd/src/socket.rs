use std::{
    env, io,
    mem::DropGuard,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock},
};

use log::{error, info, warn};
use smol::{
    Executor,
    io::BufReader,
    net::unix::{UnixListener, UnixStream},
    stream::StreamExt as _,
};
use thiserror::Error;

use crate::{
    protocol::handle_client,
    session::{ConnectionBuilder, SessionManager},
};

#[derive(Debug, Error)]
pub enum SocketError {
    #[error("The mpd socket file was already in use at {0} Is another mpd instance running?")]
    SocketInUse(PathBuf),

    #[error("Failed to create mpd socket: {0}")]
    CreateFailed(#[source] io::Error),

    #[error("Mpd socket listener unexpectedly closed")]
    ListenerClosed,
}

fn mpd_socket_path() -> &'static Path {
    static SOCKET_PATH: LazyLock<PathBuf> = LazyLock::new(|| {
        if let Ok(path) = env::var("MPD_HOST")
            && path.starts_with('/')
        {
            return PathBuf::from(path);
        }

        let base_dir = env::var_os("XDG_RUNTIME_DIR").map_or_else(env::temp_dir, PathBuf::from);

        base_dir.join("mpd").join("socket")
    });

    &SOCKET_PATH
}

async fn is_socket_in_use(socket_path: &Path) -> Result<bool, SocketError> {
    let socket_in_use = match UnixStream::connect(&socket_path).await {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) if error.kind() == io::ErrorKind::ConnectionRefused => {
            smol::fs::remove_file(&socket_path).await.map(|()| false)
        }
        Err(error) => Err(error),
        Ok(_) => Ok(true),
    }
    .map_err(SocketError::CreateFailed)?;

    Ok(socket_in_use)
}

fn cleanup_socket(socket_path: &Path) {
    _ = std::fs::remove_file(socket_path);
}

pub async fn serve(
    executor: &Arc<Executor<'static>>,
    session_manager: &Arc<SessionManager<impl ConnectionBuilder>>,
) -> Result<(), SocketError> {
    let socket_path = mpd_socket_path();

    if is_socket_in_use(&socket_path).await? {
        return Err(SocketError::SocketInUse(socket_path.to_owned()));
    }

    if let Some(parent) = socket_path.parent() {
        smol::fs::create_dir_all(parent)
            .await
            .map_err(SocketError::CreateFailed)?;
    }

    let listener = DropGuard::new(
        UnixListener::bind(socket_path).map_err(SocketError::CreateFailed)?,
        |_| cleanup_socket(socket_path),
    );

    info!("Listening for mpd clients on {}", socket_path.display());

    while let Some(stream) = listener.incoming().next().await {
        match stream {
            Err(error) => {
                error!("Failed accept mpd client connection: {error}");
            }
            Ok(stream) => {
                let session_manager = session_manager.clone();

                executor
                    .spawn(async move {
                        let (reader, mut writer) = smol::io::split(stream);
                        let mut reader = BufReader::new(reader);

                        let session = match session_manager.session().await {
                            Ok(session) => session,
                            Err(error) => {
                                error!(
                                    "Error creating connection to homeslashmusic for mpd client: {error}"
                                );
                                return;
                            }
                        };

                        if let Err(error) = handle_client(&mut reader, &mut writer, session).await {
                            warn!("Error handling mpd client connection: {error}");
                        }
                    })
                    .detach();
            }
        }
    }

    Err(SocketError::ListenerClosed)
}
