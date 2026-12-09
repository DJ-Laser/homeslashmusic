use std::{fmt::Display, num::ParseIntError, range::Range, str::FromStr};

use crate::protocol::ack::{CommandError, ErrorKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OneshotMode {
    Off,
    On,
    Oneshot,
}

impl OneshotMode {
    pub fn parse_for(s: &str, label: &str) -> Result<Self, CommandError> {
        match s {
            "0" => Ok(Self::Off),
            "1" => Ok(Self::On),
            "oneshot" => Ok(Self::Oneshot),
            _ => Err(CommandError {
                kind: ErrorKind::Arg,
                message: format!("Unrecognized {label} mode, expected 0, 1, or oneshot"),
            }),
        }
    }
}

impl Display for OneshotMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Off => f.write_str("0"),
            Self::On => f.write_str("1"),
            Self::Oneshot => f.write_str("oneshot"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayGainMode {
    Off,
    Track,
    Album,
    Auto,
}

impl FromStr for ReplayGainMode {
    type Err = CommandError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "off" => Ok(Self::Off),
            "track" => Ok(Self::Track),
            "album" => Ok(Self::Album),
            "auto" => Ok(Self::Auto),
            _ => Err(CommandError {
                kind: ErrorKind::Arg,
                message: "Unrecognized replay gain mode".into(),
            }),
        }
    }
}

fn parse_int_arg<N: num_traits::PrimInt + FromStr<Err = ParseIntError>>(
    s: &str,
    msg: &str,
) -> Result<N, CommandError> {
    let error = match s.parse::<N>() {
        Ok(n) => return Ok(n),
        Err(error) => error,
    };

    let is_signed = N::min_value() < N::zero();

    let error = match error.kind() {
        std::num::IntErrorKind::Empty | std::num::IntErrorKind::InvalidDigit => CommandError {
            kind: ErrorKind::Arg,
            message: format!("{msg}: {s}"),
        },
        std::num::IntErrorKind::PosOverflow => CommandError {
            kind: ErrorKind::Arg,
            message: format!("Number too large: {s}"),
        },
        std::num::IntErrorKind::NegOverflow => CommandError {
            kind: ErrorKind::Arg,
            message: if is_signed {
                format!("Number too small: {s}")
            } else {
                format!("Number is negative: {s}")
            },
        },
        _ => CommandError {
            kind: ErrorKind::Arg,
            message: format!("Failed to parse number: {s}"),
        },
    };

    Err(error)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SongRange(Range<usize>);

impl SongRange {
    pub const fn open_ended(start: usize) -> Self {
        Self(Range {
            start,
            end: usize::MAX,
        })
    }

    pub const fn all() -> Self {
        Self::open_ended(0)
    }

    pub const fn single(i: usize) -> Self {
        Self(Range {
            start: i,
            end: i.saturating_add(1),
        })
    }

    pub fn new(start: usize, end: usize) -> Result<Self, CommandError> {
        if start > end {
            return Err(CommandError {
                kind: ErrorKind::Arg,
                message: format!("Malformed range: {start}:{end}"),
            });
        }

        Ok(Self(Range { start, end }))
    }

    pub const fn start(&self) -> usize {
        self.0.start
    }

    pub const fn end(&self) -> usize {
        self.0.end
    }

    pub const fn is_open_ended(&self) -> bool {
        self.end() == usize::MAX
    }

    pub const fn is_all(&self) -> bool {
        self.start() == 0 && self.is_open_ended()
    }

    /// Get the number of items covered by this range.
    pub const fn len(&self) -> usize {
        self.0.end - self.0.start
    }

    pub const fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub const fn contains(&self, i: usize) -> bool {
        i >= self.start() && i < self.end()
    }

    fn parse_range_val(s: &str) -> Result<usize, CommandError> {
        parse_int_arg(s, "Integer or range expected")
    }
}

impl FromStr for SongRange {
    type Err = CommandError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s == "-1" {
            return Ok(Self::all());
        }

        if let Some((start_str, end_str)) = s.split_once(':') {
            let start = Self::parse_range_val(start_str)?;

            if end_str.is_empty() {
                return Ok(Self::open_ended(start));
            }

            let end = Self::parse_range_val(end_str)?;

            Self::new(start, end)
        } else {
            let pos = Self::parse_range_val(s)?;

            Ok(Self::single(pos))
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IdleSubsystem {
    Database,
    Update,
    StoredPlaylist,
    Playlist,
    Player,
    Mixer,
    Output,
    Options,

    /// Variant for all valid subsystem names that homeslashmusic will never notify.
    Never,
}

impl IdleSubsystem {
    pub const NUM_SUBSYSTEMS: usize = 8;
}

impl FromStr for IdleSubsystem {
    type Err = CommandError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "database" => Ok(Self::Database),
            "update" => Ok(Self::Update),
            "stored_playlist" => Ok(Self::StoredPlaylist),
            "playlist" => Ok(Self::Playlist),
            "player" => Ok(Self::Player),
            "mixer" => Ok(Self::Mixer),
            "output" => Ok(Self::Output),
            "options" => Ok(Self::Options),
            "partition" | "sticker" | "subscription" | "message" | "neighbor" | "mount" => {
                Ok(Self::Never)
            }
            _ => Err(CommandError {
                kind: ErrorKind::Arg,
                message: format!("Unrecognized idle event: {s}"),
            }),
        }
    }
}

impl Display for IdleSubsystem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Database => write!(f, "database"),
            Self::Update => write!(f, "update"),
            Self::StoredPlaylist => write!(f, "stored_playlist"),
            Self::Playlist => write!(f, "playlist"),
            Self::Player => write!(f, "player"),
            Self::Mixer => write!(f, "mixer"),
            Self::Output => write!(f, "output"),
            Self::Options => write!(f, "options"),
            Self::Never => Ok(()),
        }
    }
}
