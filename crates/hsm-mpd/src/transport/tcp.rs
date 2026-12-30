use std::io;

use log::{error, info};
use smol::{
    io::BufReader,
    net::{TcpListener, TcpStream},
    stream::{self, Stream},
};

use crate::transport::{ListenError, MpdListener};

pub struct TcpSocket(pub String);

impl MpdListener for TcpSocket {
    type Reader = BufReader<TcpStream>;
    type Writer = TcpStream;

    async fn incoming(
        &self,
    ) -> Result<impl Stream<Item = (Self::Reader, Self::Writer)>, ListenError> {
        let tcp_address = &self.0;

        let listener =
            TcpListener::bind(tcp_address)
                .await
                .map_err(|error| match error.kind() {
                    io::ErrorKind::AddrInUse => ListenError::AddressInUse(tcp_address.clone()),
                    _ => ListenError::CreateFailed(error),
                })?;

        info!("Listening for mpd clients on {tcp_address}");

        let stream = stream::unfold(listener, |listener| async {
            loop {
                match listener.accept().await {
                    Err(error) => {
                        error!("Failed accept mpd client connection: {error}");
                    }
                    Ok((stream, _)) => {
                        let reader = BufReader::new(stream.clone());

                        break Some(((reader, stream.clone()), listener));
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

pub fn mpd_tcp_address() -> String {
    "127.0.0.1:6600".into()
}
