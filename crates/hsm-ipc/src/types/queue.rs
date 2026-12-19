use std::fmt::Display;

use serde::{Deserialize, Serialize};

use crate::{
    AlbumId, IdAndName, PlaylistId, ReleaseId, SongId, TrackDetails, TrackGroupId, TrackId,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum InsertItem {
    Song(SongId),
    Track(TrackId),
    TrackGroup(TrackGroupId),
    Release(ReleaseId),
    Album(AlbumId),
    Playlist(PlaylistId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InsertPosition {
    Start,
    Before(QueuedTrackId),
    After(QueuedTrackId),
    BeforeCurrent,
    AfterCurrent,
    End,
}

/// A unique id given to an instance of a `Track` in the queue.
/// If there are multiple instances of the same track, each will have a different `QueuedTrackId`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct QueuedTrackId(pub u64);

impl Display for QueuedTrackId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// An instance of a track in the queue.
/// The same track may have many instances, and each will have a unique id.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QueuedTrack {
    pub queue_id: QueuedTrackId,
    pub track: TrackDetails,
    pub album: Option<QueuedTrackAlbum>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QueuedTrackAlbum {
    pub release: IdAndName<ReleaseId>,
    pub album: IdAndName<AlbumId>,
}
