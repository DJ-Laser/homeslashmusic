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
        }
    }

    pub fn playlist_version(&self) -> u32 {
        self.notify_rx.borrow().get(IdleSubsystem::Playlist)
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

    pub async fn idle(&mut self, subsystem_filter: SubsystemMask) -> SubsystemMask {
        loop {
            let changed = {
                let latest = self.notify_rx.borrow_and_update();
                self.last_subsystem_versions
                    .update(&latest, subsystem_filter)
            };

            if !changed.is_empty() {
                return changed;
            }

            let Ok(()) = self.notify_rx.changed().await else {
                std::future::pending::<!>().await
            };
        }
    }
}
