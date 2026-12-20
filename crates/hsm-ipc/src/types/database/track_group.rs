use std::fmt::Display;

use serde::{Deserialize, Serialize};

use crate::{EntitySource, ProviderId, ReleaseSummary, TrackDetails};

/// The databse identifier for a `TrackGroup`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TrackGroupId(pub u64);

impl Display for TrackGroupId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackGroupDetails {
    pub id: TrackGroupId,
    pub provider: ProviderId,
    pub source: EntitySource,

    pub release: ReleaseSummary,

    /// Cannonical track count for this track group.
    /// May or may not match the number of tracks.
    pub track_count: Option<u32>,
    pub tracks: Vec<TrackDetails>,
}
