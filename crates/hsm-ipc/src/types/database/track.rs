use std::{fmt::Display, time::Duration};

use serde::{Deserialize, Serialize};

use crate::{EntitySource, ProviderId, SongSummary, TrackGroupIdBundle};

/// The databse identifier for a `Track`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TrackId(pub u64);

impl Display for TrackId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackDetails {
    pub id: TrackId,
    pub provider: ProviderId,
    pub source: EntitySource,

    pub song: SongSummary,
    pub track_group: Option<TrackGroupIdBundle>,

    pub length: Duration,
    pub track_number: Option<u32>,
    pub disc_number: Option<u32>,
}
