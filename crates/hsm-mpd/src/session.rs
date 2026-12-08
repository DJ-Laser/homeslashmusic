mod client;
mod idle_events;

use hsm_ipc::client::{ClientError, nonblocking::Client};
use thiserror::Error;

pub use client::ClientSession;
pub use idle_events::{IdleEventListener, SubsystemMask, SubsystemVersions};

use crate::transport::SessionBuilder;

#[derive(Debug, Error)]
#[error(transparent)]
pub struct SessionError(#[from] hsm_ipc::client::ClientError);

pub struct SessionManager<S> {
    notify_tx: async_watch::Sender<SubsystemVersions>,
    connection_builder: S,
}

impl<S: SessionBuilder> SessionManager<S> {
    pub fn new(connection_builder: S) -> Self {
        let notify_tx = async_watch::Sender::new(SubsystemVersions::default());

        Self {
            notify_tx,
            connection_builder,
        }
    }

    pub async fn events_listener(
        &self,
    ) -> Result<IdleEventListener<S::Reader, S::Writer>, SessionError> {
        let (reader, writer) = self
            .connection_builder
            .connect()
            .await
            .map_err(ClientError::IoFailed)?;

        let connection = Client::new(reader, writer).into_event_stream().await?;

        Ok(IdleEventListener::new(connection, self.notify_tx.clone()))
    }

    pub async fn session(&self) -> Result<ClientSession<S::Reader, S::Writer>, SessionError> {
        let (reader, writer) = self
            .connection_builder
            .connect()
            .await
            .map_err(ClientError::IoFailed)?;

        let connection = Client::new(reader, writer);

        Ok(ClientSession::subscribe_new(connection, &self.notify_tx))
    }
}
