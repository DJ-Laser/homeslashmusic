use std::{
    env, io,
    path::{Path, PathBuf},
    sync::LazyLock,
};

use log::{error, info};
use smol::{
    io::{BufReader, ReadHalf, WriteHalf},
    net::unix::{UnixListener, UnixStream},
    stream::{self, Stream},
};

use crate::transport::{ListenError, MpdListener, SessionBuilder};

pub struct UnixSocket(pub PathBuf);

impl SessionBuilder for UnixSocket {
    type Reader = BufReader<UnixStream>;
    type Writer = UnixStream;

    async fn connect(&self) -> Result<(Self::Reader, Self::Writer), io::Error> {
        let stream = UnixStream::connect(&self.0).await?;

        let reader = BufReader::new(stream.clone());
        let writer = stream;

        Ok((reader, writer))
    }
}

async fn is_socket_in_use(socket_path: &Path) -> Result<bool, ListenError> {
    let socket_in_use = match UnixStream::connect(&socket_path).await {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) if error.kind() == io::ErrorKind::ConnectionRefused => {
            smol::fs::remove_file(&socket_path).await.map(|()| false)
        }
        Err(error) => Err(error),
        Ok(_) => Ok(true),
    }
    .map_err(ListenError::CreateFailed)?;

    Ok(socket_in_use)
}

impl MpdListener for UnixSocket {
    type Reader = BufReader<ReadHalf<UnixStream>>;
    type Writer = WriteHalf<UnixStream>;

    async fn incoming(
        &self,
    ) -> Result<impl Stream<Item = (Self::Reader, Self::Writer)>, ListenError> {
        let socket_path = &self.0;

        if is_socket_in_use(socket_path).await? {
            return Err(ListenError::SocketInUse(socket_path.to_owned()));
        }

        if let Some(parent) = socket_path.parent() {
            smol::fs::create_dir_all(parent)
                .await
                .map_err(ListenError::CreateFailed)?;
        }

        let listener = UnixListener::bind(socket_path).map_err(ListenError::CreateFailed)?;

        info!("Listening for mpd clients on {}", socket_path.display());

        let stream = stream::unfold(listener, |listener| async {
            loop {
                match listener.accept().await {
                    Err(error) => {
                        error!("Failed accept mpd client connection: {error}");
                    }
                    Ok((stream, _)) => {
                        let (reader, writer) = smol::io::split(stream);
                        let reader = BufReader::new(reader);

                        break Some(((reader, writer), listener));
                    }
                }
            }
        });

        Ok(stream)
    }

    fn clean_up(&self) {
        _ = std::fs::remove_file(&self.0);
    }
}

pub fn mpd_socket_path() -> &'static Path {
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
