use std::{
    sync::{Arc, atomic::Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use enumflags2::{BitFlag as _, BitFlags, bitflags};
use hsm_ipc::client::nonblocking::EventStream;
use log::warn;
use smol::io::{AsyncBufRead, AsyncWrite};

use crate::session::{SessionError, SharedSessionState};

#[bitflags]
#[repr(u16)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IdleSubsystem {
    Database,
    Update,
    StoredPlaylist,
    Playlist,
    Player,
    Mixer,
    AudioOutput,
    Options,
    Partition,
    Sticker,
    Subscription,
    Message,
    Neighbor,
    Mount,
}

impl IdleSubsystem {
    pub const NUM_SUBSYSTEMS: usize = 14;
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SubsystemVersions {
    versions: [u32; IdleSubsystem::NUM_SUBSYSTEMS],
}

impl SubsystemVersions {
    fn bit_pos(subsystem: IdleSubsystem) -> usize {
        (subsystem as u16).trailing_zeros() as usize
    }

    pub fn get(&self, subsystem: IdleSubsystem) -> u32 {
        self.versions[Self::bit_pos(subsystem)]
    }

    pub fn set(&mut self, subsystem: IdleSubsystem, version: u32) {
        self.versions[Self::bit_pos(subsystem)] = version;
    }

    pub fn bump(&mut self, subsystem: IdleSubsystem) {
        let version = &mut self.versions[Self::bit_pos(subsystem)];
        *version = version.wrapping_add(1);
    }

    pub fn is_behind(&mut self, new: &Self, filter: BitFlags<IdleSubsystem>) -> bool {
        for subsystem in filter {
            let self_version = &mut self.versions[Self::bit_pos(subsystem)];
            let new_version = new.versions[Self::bit_pos(subsystem)];

            // new_version can wrap and end up lower than self_version
            if *self_version != new_version {
                return true;
            }
        }

        false
    }

    /// Update self to the new versions and return the changed subsystems.
    pub fn update(
        &mut self,
        new: &Self,
        filter: BitFlags<IdleSubsystem>,
    ) -> BitFlags<IdleSubsystem> {
        let mut changed = IdleSubsystem::empty();

        for subsystem in filter {
            let self_version = &mut self.versions[Self::bit_pos(subsystem)];
            let new_version = new.versions[Self::bit_pos(subsystem)];

            // new_version can wrap and end up lower than self_version
            if *self_version != new_version {
                *self_version = new_version;
                changed.insert(subsystem);
            }
        }

        changed
    }
}

pub struct IdleEventListener<R, W> {
    connection: EventStream<R, W>,
    notify_tx: async_watch::Sender<SubsystemVersions>,
    shared_state: Arc<SharedSessionState>,
}

impl<R, W> IdleEventListener<R, W> {
    pub(super) fn new(
        connection: EventStream<R, W>,
        notify_tx: async_watch::Sender<SubsystemVersions>,
        shared_state: Arc<SharedSessionState>,
    ) -> Self {
        Self {
            connection,
            notify_tx,
            shared_state,
        }
    }

    fn on_event(&self, event: hsm_ipc::Event) {
        if matches!(
            event,
            hsm_ipc::Event::Database(
                hsm_ipc::DatabaseEvent::DatabaseSaved | hsm_ipc::DatabaseEvent::UpdateFinished(_)
            )
        ) {
            let now_secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            self.shared_state
                .last_db_update
                .store(now_secs, Ordering::Release);
        }

        let subsystem = match event {
            hsm_ipc::Event::Controls(controls_event) => match controls_event {
                hsm_ipc::ControlsEvent::LoopMode(_)
                | hsm_ipc::ControlsEvent::Shuffle(_)
                | hsm_ipc::ControlsEvent::SingleMode(_) => IdleSubsystem::Options,
                hsm_ipc::ControlsEvent::Volume(_) => IdleSubsystem::Mixer,
            },

            hsm_ipc::Event::Database(database_event) => match database_event {
                hsm_ipc::DatabaseEvent::UpdateStarted(_)
                | hsm_ipc::DatabaseEvent::UpdateFinished(_) => IdleSubsystem::Update,
                hsm_ipc::DatabaseEvent::DatabaseSaved => IdleSubsystem::Database,
            },

            hsm_ipc::Event::Playback(_) => IdleSubsystem::Player,
            hsm_ipc::Event::QueueModified => IdleSubsystem::Playlist,
            hsm_ipc::Event::OutputsModified => IdleSubsystem::AudioOutput,
            _ => {
                warn!("Unknown event: {event:?}");
                return;
            }
        };

        self.notify_tx
            .send_modify(|versions| versions.bump(subsystem));
    }
}

impl<R: AsyncBufRead + Unpin, W: AsyncWrite + Unpin> IdleEventListener<R, W> {
    pub async fn read_events(mut self) -> Result<!, SessionError> {
        loop {
            let event = self.connection.next_event().await?;
            self.on_event(event);
        }
    }
}
