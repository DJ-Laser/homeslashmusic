use std::{collections::HashMap, sync::Mutex};

use smol::channel;

use crate::{protocol::IdleSubsystem, session::SubsystemVersions};

#[derive(Debug)]

pub struct ChannelMessage {
    pub channel: String,
    pub message: String,
}

#[derive(Debug)]
pub struct ChannelManager {
    notify_tx: async_watch::Sender<SubsystemVersions>,
    channels: Mutex<HashMap<String, Vec<channel::Sender<ChannelMessage>>>>,
}

impl ChannelManager {
    pub fn new(notify_tx: async_watch::Sender<SubsystemVersions>) -> Self {
        Self {
            notify_tx,
            channels: Mutex::new(HashMap::new()),
        }
    }

    pub fn subscribe(&self, channel: String, sender: channel::Sender<ChannelMessage>) {
        let mut channels = self.channels.lock().unwrap();
        channels.entry(channel).or_default().push(sender);

        self.notify_tx
            .send_modify(|versions| versions.bump(IdleSubsystem::Subscription));
    }

    pub fn unsubscribe(&self, channel: &str, sender: &channel::Sender<ChannelMessage>) {
        let mut channels = self.channels.lock().unwrap();
        if let Some(senders) = channels.get_mut(channel) {
            senders.retain(|other| !sender.same_channel(other));
        }

        self.notify_tx
            .send_modify(|versions| versions.bump(IdleSubsystem::Subscription));
    }

    pub fn send(&self, channel: &str, message: &str) -> bool {
        let channels = self.channels.lock().unwrap();
        if let Some(senders) = channels.get(channel)
            && !senders.is_empty()
        {
            for sender in senders {
                _ = sender.try_send(ChannelMessage {
                    channel: channel.to_owned(),
                    message: message.to_owned(),
                });
            }

            self.notify_tx
                .send_modify(|versions| versions.bump(IdleSubsystem::Message));

            true
        } else {
            false
        }
    }

    pub fn active_channels(&self) -> Vec<String> {
        let channels = self.channels.lock().unwrap();
        channels
            .iter()
            .filter(|(_, senders)| !senders.is_empty())
            .map(|(channel, _)| channel.clone())
            .collect()
    }
}
