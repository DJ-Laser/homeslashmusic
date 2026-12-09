mod client;
mod idle_events;

use std::{
    sync::{Arc, RwLock, atomic::AtomicU64},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use hsm_ipc::client::{ClientError, nonblocking::Client};
use thiserror::Error;

pub use client::ClientSession;
pub use idle_events::{IdleEventListener, SubsystemMask, SubsystemVersions};

use crate::transport::SessionBuilder;

#[derive(Debug, Error)]
#[error(transparent)]
pub struct SessionError(#[from] hsm_ipc::client::ClientError);

struct SharedSessionState {
    pub started_at: Instant,
    pub last_db_update: AtomicU64,
    pub current_error_message: RwLock<String>,
}

pub struct SessionManager<S> {
    notify_tx: async_watch::Sender<SubsystemVersions>,
    connection_builder: S,
    shared_state: Arc<SharedSessionState>,
}

impl<S: SessionBuilder> SessionManager<S> {
    pub fn new(connection_builder: S) -> Self {
        let notify_tx = async_watch::Sender::new(SubsystemVersions::default());
        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        Self {
            notify_tx,
            connection_builder,
            shared_state: Arc::new(SharedSessionState {
                started_at: Instant::now(),
                last_db_update: AtomicU64::new(now_secs),
                current_error_message: RwLock::new(String::new()),
            }),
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

        Ok(IdleEventListener::new(
            connection,
            self.notify_tx.clone(),
            self.shared_state.clone(),
        ))
    }

    pub async fn session(&self) -> Result<ClientSession<S::Reader, S::Writer>, SessionError> {
        let (reader, writer) = self
            .connection_builder
            .connect()
            .await
            .map_err(ClientError::IoFailed)?;

        let connection = Client::new(reader, writer);

        Ok(ClientSession::subscribe_new(
            connection,
            &self.notify_tx,
            self.shared_state.clone(),
        ))
    }
}
