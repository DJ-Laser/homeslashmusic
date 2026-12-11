use std::{
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

use enumflags2::{BitFlag as _, BitFlags};
use hsm_ipc::client::nonblocking::Client;
use smol::io::{AsyncBufRead, AsyncWrite};

use crate::{
    protocol::{IdleSubsystem, ProtocolFeature},
    session::{SessionError, SharedSessionState, idle_events::SubsystemVersions},
};

pub struct ClientSession<R, W> {
    connection: Client<R, W>,
    notify_rx: async_watch::Receiver<SubsystemVersions>,
    last_subsystem_versions: SubsystemVersions,
    shared_state: Arc<SharedSessionState>,

    protocol_features: BitFlags<ProtocolFeature>,
    binary_limit: usize,
}

impl<R, W> ClientSession<R, W> {
    pub(super) fn subscribe_new(
        connection: Client<R, W>,
        notify_tx: &async_watch::Sender<SubsystemVersions>,
        shared_state: Arc<SharedSessionState>,
    ) -> Self {
        Self {
            connection,
            notify_rx: notify_tx.subscribe(),
            last_subsystem_versions: notify_tx.borrow().clone(),
            shared_state,
            protocol_features: ProtocolFeature::empty(),
            binary_limit: 8192,
        }
    }

    pub fn playlist_version(&self) -> u32 {
        self.notify_rx.borrow().get(IdleSubsystem::Playlist)
    }

    pub fn clear_error(&mut self) {
        {
            if self
                .shared_state
                .current_error_message
                .read()
                .unwrap()
                .is_empty()
            {
                return;
            }
        }

        self.shared_state
            .current_error_message
            .write()
            .unwrap()
            .clear();
    }

    pub fn current_error(&self) -> Option<String> {
        let message = self.shared_state.current_error_message.read().unwrap();
        if message.is_empty() {
            return None;
        }

        Some(message.clone())
    }

    pub fn uptime(&self) -> Duration {
        self.shared_state.started_at.elapsed()
    }

    pub fn last_db_update(&self) -> u64 {
        self.shared_state.last_db_update.load(Ordering::Acquire)
    }

    pub fn protocol_features(&self) -> BitFlags<ProtocolFeature> {
        self.protocol_features
    }

    pub fn protocol_features_mut(&mut self) -> &mut BitFlags<ProtocolFeature> {
        &mut self.protocol_features
    }

    pub fn binary_limit(&self) -> usize {
        self.binary_limit
    }

    pub fn set_binary_limit(&mut self, limit: usize) {
        self.binary_limit = limit;
    }
}

impl<R: AsyncBufRead + Unpin, W: AsyncWrite + Unpin> ClientSession<R, W> {
    pub async fn send<Req: hsm_ipc::Request>(
        &mut self,
        request: Req,
    ) -> Result<Req::Response, SessionError> {
        let response = self.connection.send(request).await?;
        Ok(response)
    }

    pub fn read_and_update_subsystems(
        &mut self,
        subsystem_filter: BitFlags<IdleSubsystem>,
    ) -> BitFlags<IdleSubsystem> {
        let latest = self.notify_rx.borrow_and_update();
        self.last_subsystem_versions
            .update(&latest, subsystem_filter)
    }

    pub async fn wait_for_subsystem_change(&mut self, subsystem_filter: BitFlags<IdleSubsystem>) {
        loop {
            let changed = {
                let latest = self.notify_rx.borrow_and_update();
                self.last_subsystem_versions
                    .is_behind(&latest, subsystem_filter)
            };

            if changed {
                return;
            }

            let Ok(()) = self.notify_rx.changed().await else {
                std::future::pending::<!>().await
            };
        }
    }
}
