use std::sync::{Arc, atomic::AtomicU64};

use log::warn;

use crate::protocol::IdleSubsystem;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SubsystemMask(u16);

impl SubsystemMask {
    pub const EMPTY: Self = Self(0x0);
    pub const ALL: Self = Self(0xFF);

    pub fn from_subsystem(subsystem: IdleSubsystem) -> Self {
        Self(1 << (subsystem as u16))
    }

    pub fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub fn intersect(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    pub fn insert(self, subsystem: IdleSubsystem) -> Self {
        self.union(Self::from_subsystem(subsystem))
    }

    pub fn contains(self, subsystem: IdleSubsystem) -> bool {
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
    pub versions: [u64; 8],
}

impl SubsystemVersions {
    fn bump(&mut self, subsystem: IdleSubsystem) {
        self.versions[subsystem as usize] += 1;
    }

    /// Update self to the new versions and return the changed subsystems.
    pub fn update(&mut self, new: &Self, filter: SubsystemMask) -> SubsystemMask {
        let mut changed = SubsystemMask::EMPTY;

        for subsystem in filter.iter() {
            let self_version = &mut self.versions[subsystem as usize];
            let new_version = new.versions[subsystem as usize];

            if *self_version < new_version {
                *self_version = new_version;
                changed = changed.insert(subsystem);
            }
        }

        changed
    }
}

pub struct IdleManager {
    notify_tx: async_watch::Sender<SubsystemVersions>,
    versions: SubsystemVersions,
    playlist_version: Arc<AtomicU64>,
}

impl IdleManager {
    pub fn on_event(&mut self, event: hsm_ipc::Event) {
        let subsystem = match event {
            hsm_ipc::Event::Controls(controls_event) => match controls_event {
                hsm_ipc::ControlsEvent::LoopMode(_) | hsm_ipc::ControlsEvent::Shuffle(_) => {
                    IdleSubsystem::Options
                }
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

        self.versions.bump(subsystem);

        let _ = self.notify_tx.send_replace(self.versions.clone());
    }
}
