use std::time::Duration;

use crate::{JobId, LoopMode, PlaybackState, QueuedTrackId, SingleMode};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub enum Event {
    Playback(PlaybackEvent),
    Controls(ControlsEvent),
    Database(DatabaseEvent),
    QueueModified,
    OutputsModified,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum PlaybackEvent {
    CurrentTrack(Option<(QueuedTrackId, Duration)>),
    PlaybackState(PlaybackState),
    Seek(Duration),
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum ControlsEvent {
    LoopMode(LoopMode),
    SingleMode(SingleMode),
    Shuffle(bool),
    Volume(f32),
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum DatabaseEvent {
    UpdateStarted(JobId),
    UpdateFinished(JobId),
    DatabaseSaved,
}
