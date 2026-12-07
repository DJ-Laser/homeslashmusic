pub mod builders;
mod client;
mod idle_events;

use hsm_ipc::client::nonblocking::Client;
use smol::io::{AsyncBufRead, AsyncWrite};
use thiserror::Error;

use crate::session::idle_events::SubsystemVersions;

pub use client::ClientSession;
pub use idle_events::IdleEventListener;

#[derive(Debug, Error)]
#[error(transparent)]
pub struct SessionError(#[from] hsm_ipc::client::ClientError);

pub trait ConnectionBuilder: Send + Sync + 'static {
    type Reader: AsyncBufRead + Unpin + Send + 'static;
    type Writer: AsyncWrite + Unpin + Send + 'static;

    fn connect(
        &self,
    ) -> impl Future<Output = Result<(Self::Reader, Self::Writer), SessionError>> + Send;
}

pub struct SessionManager<T> {
    notify_tx: async_watch::Sender<SubsystemVersions>,
    connection_builder: T,
}

impl<T: ConnectionBuilder> SessionManager<T> {
    pub fn new(connection_builder: T) -> Self {
        let notify_tx = async_watch::Sender::new(SubsystemVersions::default());

        Self {
            notify_tx,
            connection_builder,
        }
    }

    pub async fn events_listener(
        &self,
    ) -> Result<IdleEventListener<T::Reader, T::Writer>, SessionError> {
        let (reader, writer) = self.connection_builder.connect().await?;
        let connection = Client::new(reader, writer).into_event_stream().await?;

        Ok(IdleEventListener::new(connection, self.notify_tx.clone()))
    }

    pub async fn session(&self) -> Result<ClientSession<T::Reader, T::Writer>, SessionError> {
        let (reader, writer) = self.connection_builder.connect().await?;
        let connection = Client::new(reader, writer);

        Ok(ClientSession::subscribe_new(connection, &self.notify_tx))
    }
}
