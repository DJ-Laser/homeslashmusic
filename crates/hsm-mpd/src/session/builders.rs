use std::path::PathBuf;

use hsm_ipc::client::ClientError;
use smol::{io::BufReader, net::unix::UnixStream};

use crate::session::SessionError;

use crate::session::ConnectionBuilder;

pub struct UnixSocket(pub PathBuf);

impl ConnectionBuilder for UnixSocket {
    type Reader = BufReader<UnixStream>;

    type Writer = UnixStream;

    async fn connect(&self) -> Result<(Self::Reader, Self::Writer), super::SessionError> {
        let stream = UnixStream::connect(&self.0)
            .await
            .map_err(|error| SessionError(ClientError::IoFailed(error)))?;

        let reader = BufReader::new(stream.clone());
        let writer = stream;

        Ok((reader, writer))
    }
}
