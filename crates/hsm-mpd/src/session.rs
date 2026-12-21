mod channels;
mod client;
mod idle_events;
mod virtual_fs;

use std::{
    sync::{Arc, RwLock, atomic::AtomicU64},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use arc_swap::ArcSwap;
use hsm_ipc::client::{ClientError, nonblocking::Client};
use thiserror::Error;

use crate::{
    protocol::VirtualFs,
    session::{channels::ChannelManager, virtual_fs::VirtualFsManager},
    transport::SessionBuilder,
};

pub use client::{ChannelError, ClientSession};
pub use idle_events::{IdleEventListener, IdleSubsystem, SubsystemVersions};

pub enum NonFatalSessionError {
    NotPermitted,
    Arguments,
    NotFound,
}

#[derive(Debug, Error)]
#[error(transparent)]
pub struct SessionError(#[from] hsm_ipc::client::ClientError);

impl SessionError {
    pub fn kind(&self) -> Option<NonFatalSessionError> {
        use hsm_ipc::ProtocolError;
        use hsm_ipc::client::ClientError;
        Some(match &self.0 {
            ClientError::Protocol(error) => match error {
                ProtocolError::BadFormat(_) | ProtocolError::Server(_) => {
                    return None;
                }
                ProtocolError::RequestNotPermitted(_) => NonFatalSessionError::NotPermitted,
                ProtocolError::Arguments(_) => NonFatalSessionError::Arguments,
                ProtocolError::NotFound(_) => NonFatalSessionError::NotFound,
            },
            _ => return None,
        })
    }
}

struct SharedSessionState {
    pub started_at: Instant,
    pub last_db_update: AtomicU64,
    pub current_error_message: RwLock<String>,
    pub virtual_fs_cache: ArcSwap<VirtualFs>,
    pub channel_manager: ChannelManager,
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
            notify_tx: notify_tx.clone(),
            connection_builder,
            shared_state: Arc::new(SharedSessionState {
                started_at: Instant::now(),
                last_db_update: AtomicU64::new(now_secs),
                current_error_message: RwLock::new(String::new()),
                virtual_fs_cache: ArcSwap::new(Arc::new(VirtualFs::default())),
                channel_manager: ChannelManager::new(notify_tx),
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

    pub async fn virtual_fs_manager(
        &self,
    ) -> Result<VirtualFsManager<S::Reader, S::Writer>, SessionError> {
        let (reader, writer) = self
            .connection_builder
            .connect()
            .await
            .map_err(ClientError::IoFailed)?;

        let connection = Client::new(reader, writer);

        Ok(VirtualFsManager::subscribe_new(
            connection,
            &self.notify_tx,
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
