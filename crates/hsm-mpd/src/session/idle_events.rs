use std::{
    sync::{Arc, atomic::Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use hsm_ipc::client::nonblocking::EventStream;
use log::warn;
use smol::io::{AsyncBufRead, AsyncWrite};

use crate::{
    protocol::IdleSubsystem,
    session::{SessionError, SharedSessionState},
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SubsystemMask(u16);

impl SubsystemMask {
    pub const EMPTY: Self = Self(0x0);
    pub const ALL: Self = Self(0xFF);

    pub fn from_subsystem(subsystem: IdleSubsystem) -> Self {
        if subsystem == IdleSubsystem::Never {
            return Self::EMPTY;
        }

        Self(1 << (subsystem as u16))
    }

    pub fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub fn intersect(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    pub fn insert(self, subsystem: IdleSubsystem) -> Self {
        if subsystem == IdleSubsystem::Never {
            return self;
        }

        self.union(Self::from_subsystem(subsystem))
    }

    pub fn contains(self, subsystem: IdleSubsystem) -> bool {
        if subsystem == IdleSubsystem::Never {
            return false;
        }

        !self.intersect(Self::from_subsystem(subsystem)).is_empty()
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn iter(self) -> impl Iterator<Item = IdleSubsystem> {
        [
            IdleSubsystem::Database,
            IdleSubsystem::Update,
            IdleSubsystem::StoredPlaylist,
            IdleSubsystem::Playlist,
            IdleSubsystem::Player,
            IdleSubsystem::Mixer,
            IdleSubsystem::Output,
            IdleSubsystem::Options,
        ]
        .into_iter()
        .filter(move |&sub| self.contains(sub))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SubsystemVersions {
    versions: [u32; IdleSubsystem::NUM_SUBSYSTEMS],
}

impl SubsystemVersions {
    pub fn get(&self, subsystem: IdleSubsystem) -> u32 {
        if subsystem == IdleSubsystem::Never {
            return 0;
        }

        self.versions[subsystem as usize]
    }

    fn bump(&mut self, subsystem: IdleSubsystem) {
        if subsystem == IdleSubsystem::Never {
            return;
        }

        let version = &mut self.versions[subsystem as usize];
        *version = version.wrapping_add(1);
    }

    pub fn is_behind(&mut self, new: &Self, filter: SubsystemMask) -> bool {
        for subsystem in filter.iter() {
            let self_version = &mut self.versions[subsystem as usize];
            let new_version = new.versions[subsystem as usize];

            // new_version can wrap and end up lower than self_version
            if *self_version != new_version {
                return true;
            }
        }

        false
    }

    /// Update self to the new versions and return the changed subsystems.
    pub fn update(&mut self, new: &Self, filter: SubsystemMask) -> SubsystemMask {
        let mut changed = SubsystemMask::EMPTY;

        for subsystem in filter.iter() {
            let self_version = &mut self.versions[subsystem as usize];
            let new_version = new.versions[subsystem as usize];

            // new_version can wrap and end up lower than self_version
            if *self_version != new_version {
                *self_version = new_version;
                changed = changed.insert(subsystem);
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
            hsm_ipc::Event::OutputsModified => IdleSubsystem::Output,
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
