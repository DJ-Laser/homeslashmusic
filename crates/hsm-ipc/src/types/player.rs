use std::time::Duration;

use serde::{Deserialize, Serialize};

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlaybackState {
    Playing,
    Paused,
    Stopped,
}

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LoopMode {
    /// Stop when reaching the end of the queue.
    Off,
    /// Begin playing the first track when reaching the end of the queue.
    Queue,
    /// Restart the current track when reaching the end of the queue.
    Track,
}

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SingleMode {
    /// Progress therough the queue normally.
    Off,
    /// Stop the player when a track finishes.
    On,
    /// Stop the player when the current track finishes, the set the single mode to Off.
    Once,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SeekOffset {
    Forward(Duration),
    Backward(Duration),
}

impl TryFrom<SeekPosition> for SeekOffset {
    type Error = Duration;

    fn try_from(value: SeekPosition) -> Result<Self, Self::Error> {
        match value {
            SeekPosition::Forward(d) => Ok(Self::Forward(d)),
            SeekPosition::Backward(d) => Ok(Self::Backward(d)),
            SeekPosition::To(d) => Err(d),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SeekPosition {
    Forward(Duration),
    Backward(Duration),
    To(Duration),
}

impl From<SeekOffset> for SeekPosition {
    fn from(value: SeekOffset) -> Self {
        match value {
            SeekOffset::Forward(d) => Self::Forward(d),
            SeekOffset::Backward(d) => Self::Backward(d),
        }
    }
}
