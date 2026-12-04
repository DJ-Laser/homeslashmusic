use std::{io::BufReader, os::unix::net::UnixStream};

use hsm_ipc::client::{Client, ClientError};

use crate::AppError;

pub type IpcClient = Client<BufReader<UnixStream>, UnixStream>;

pub fn connect() -> Result<IpcClient, AppError> {
    let socket_path = hsm_ipc::socket::socket_path();
    let stream = UnixStream::connect(socket_path)
        .map_err(|error| AppError::Ipc(ClientError::IoFailed(error)))?;

    let reader = BufReader::new(
        stream
            .try_clone()
            .map_err(|error| AppError::Ipc(ClientError::IoFailed(error)))?,
    );
    let writer = stream;

    Ok(Client::new(reader, writer))
}
