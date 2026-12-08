use hsm_ipc::client::nonblocking::Client;
use smol::io::{AsyncBufRead, AsyncWrite};

use crate::{
    protocol::IdleSubsystem,
    session::{
        SessionError,
        idle_events::{SubsystemMask, SubsystemVersions},
    },
};

pub struct ClientSession<R, W> {
    connection: Client<R, W>,
    notify_rx: async_watch::Receiver<SubsystemVersions>,
    last_subsystem_versions: SubsystemVersions,
    current_error_message: String,
}

impl<R, W> ClientSession<R, W> {
    pub(super) fn subscribe_new(
        connection: Client<R, W>,
        notify_tx: &async_watch::Sender<SubsystemVersions>,
    ) -> Self {
        Self {
            connection,
            notify_rx: notify_tx.subscribe(),
            last_subsystem_versions: notify_tx.borrow().clone(),
            current_error_message: String::new(),
        }
    }

    pub fn playlist_version(&self) -> u32 {
        self.notify_rx.borrow().get(IdleSubsystem::Playlist)
    }

    pub fn clear_error(&mut self) {
        self.current_error_message.clear();
    }

    pub fn current_error(&self) -> Option<&str> {
        if self.current_error_message.is_empty() {
            return None;
        }

        Some(&self.current_error_message)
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

    pub fn read_and_update_subsystems(&mut self, subsystem_filter: SubsystemMask) -> SubsystemMask {
        let latest = self.notify_rx.borrow_and_update();
        self.last_subsystem_versions
            .update(&latest, subsystem_filter)
    }

    pub async fn wait_for_subsystem_change(&mut self, subsystem_filter: SubsystemMask) {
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
