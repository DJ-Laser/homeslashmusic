use std::{
    collections::HashSet,
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

use enumflags2::{BitFlag as _, BitFlags};
use hsm_ipc::client::nonblocking::Client;
use smol::{
    channel,
    io::{AsyncBufRead, AsyncWrite},
};

use crate::{
    protocol::{ProtocolFeature, TagType, VirtualFs},
    session::{
        SessionError, SharedSessionState,
        channels::ChannelMessage,
        idle_events::{IdleSubsystem, SubsystemVersions},
    },
};

pub enum ChannelError {
    SubscriptionLimitExceeded,
    AlreadySubscribed,
    NotSubscribed,
    ChannelNoExist,
}

pub struct ClientSession<R, W> {
    connection: Client<R, W>,
    notify_rx: async_watch::Receiver<SubsystemVersions>,
    last_subsystem_versions: SubsystemVersions,
    shared_state: Arc<SharedSessionState>,

    subscribed_channels: HashSet<String>,
    channel_tx: channel::Sender<ChannelMessage>,
    channel_rx: channel::Receiver<ChannelMessage>,

    protocol_features: BitFlags<ProtocolFeature>,
    tag_types: BitFlags<TagType>,
    binary_limit: usize,
}

impl<R, W> ClientSession<R, W> {
    pub(super) fn subscribe_new(
        connection: Client<R, W>,
        notify_tx: &async_watch::Sender<SubsystemVersions>,
        shared_state: Arc<SharedSessionState>,
    ) -> Self {
        let (channel_tx, channel_rx) = channel::bounded(64);

        Self {
            connection,
            notify_rx: notify_tx.subscribe(),
            last_subsystem_versions: notify_tx.borrow().clone(),
            shared_state,
            subscribed_channels: HashSet::new(),
            channel_tx,
            channel_rx,
            protocol_features: ProtocolFeature::empty(),
            tag_types: TagType::all(),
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

    pub fn tag_types(&self) -> BitFlags<TagType> {
        self.tag_types
    }

    pub fn tag_types_mut(&mut self) -> &mut BitFlags<TagType> {
        &mut self.tag_types
    }

    pub fn binary_limit(&self) -> usize {
        self.binary_limit
    }

    pub fn set_binary_limit(&mut self, limit: usize) {
        self.binary_limit = limit;
    }

    pub fn subscribe(&mut self, channel: String) -> Result<(), ChannelError> {
        if self.subscribed_channels.len() >= 16 {
            return Err(ChannelError::SubscriptionLimitExceeded);
        }

        if !self.subscribed_channels.insert(channel.clone()) {
            return Err(ChannelError::AlreadySubscribed);
        }

        self.shared_state
            .channel_manager
            .subscribe(channel, self.channel_tx.clone());
        Ok(())
    }

    pub fn unsubscribe(&mut self, channel: &str) -> Result<(), ChannelError> {
        if !self.subscribed_channels.remove(channel) {
            return Err(ChannelError::NotSubscribed);
        }

        self.shared_state
            .channel_manager
            .unsubscribe(channel, &self.channel_tx);
        Ok(())
    }

    pub fn channels(&self) -> Vec<String> {
        self.shared_state.channel_manager.active_channels()
    }

    pub fn send_message(&self, channel: &str, message: &str) -> Result<(), ChannelError> {
        if self.shared_state.channel_manager.send(channel, message) {
            Ok(())
        } else {
            Err(ChannelError::ChannelNoExist)
        }
    }

    pub fn read_messages(&self) -> Vec<ChannelMessage> {
        let mut messages = Vec::with_capacity(self.channel_rx.len());
        while let Ok(message) = self.channel_rx.try_recv() {
            messages.push(message);
        }

        messages
    }

    pub fn read_and_update_subsystems(
        &mut self,
        subsystem_filter: BitFlags<IdleSubsystem>,
    ) -> BitFlags<IdleSubsystem> {
        let latest = self.notify_rx.borrow_and_update();
        if self.channel_rx.is_empty() {
            self.last_subsystem_versions
                .set(IdleSubsystem::Message, latest.get(IdleSubsystem::Message));
        }

        self.last_subsystem_versions
            .update(&latest, subsystem_filter)
    }

    pub async fn wait_for_subsystem_change(&mut self, subsystem_filter: BitFlags<IdleSubsystem>) {
        loop {
            let changed = {
                let latest = self.notify_rx.borrow_and_update();
                if self.channel_rx.is_empty() {
                    self.last_subsystem_versions
                        .set(IdleSubsystem::Message, latest.get(IdleSubsystem::Message));
                }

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

    pub fn get_fs(&self) -> Arc<VirtualFs> {
        self.shared_state.virtual_fs_cache.load_full()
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
}

impl<R, W> Drop for ClientSession<R, W> {
    fn drop(&mut self) {
        for channel in &self.subscribed_channels {
            self.shared_state
                .channel_manager
                .unsubscribe(channel, &self.channel_tx);
        }
    }
}
