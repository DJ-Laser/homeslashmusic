use std::{
    collections::HashSet, fmt::Display, num::ParseIntError, range::Range, str::FromStr,
    time::Duration,
};

use enumflags2::bitflags;
use hsm_ipc::{InsertPosition, QueuedTrackId, SeekPosition};
use num_traits::Signed as _;

use crate::{
    protocol::{
        ack::{CommandError, ErrorKind},
        filters::{FilterExpr, FilterOp, TagType},
    },
    session::IdleSubsystem,
};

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

pub fn parse_unsigned_int(s: &str) -> Result<u32, CommandError> {
    parse_int_arg(s, "Integer expected")
}

pub fn parse_unsigned_int_max(s: &str, max: u32) -> Result<u32, CommandError> {
    let value = parse_unsigned_int(s)?;
    if value > max {
        return Err(CommandError {
            kind: ErrorKind::Arg,
            message: format!("Number too large: {value}"),
        });
    }

    Ok(value)
}

pub fn parse_signed_int(s: &str) -> Result<i32, CommandError> {
    parse_int_arg(s, "Integer expected")
}

pub fn parse_signed_int_bounded(s: &str, min: i32, max: i32) -> Result<i32, CommandError> {
    let value = parse_signed_int(s)?;
    if value > max {
        return Err(CommandError {
            kind: ErrorKind::Arg,
            message: format!("Number too large: {value}"),
        });
    } else if value < min {
        return Err(CommandError {
            kind: ErrorKind::Arg,
            message: format!("Number too small: {value}"),
        });
    }

    Ok(value)
}

pub fn parse_float(s: &str) -> Result<f32, CommandError> {
    s.parse().map_err(|_| CommandError {
        kind: ErrorKind::Arg,
        message: format!("Float expected: {s}"),
    })
}

pub fn parse_bool(s: &str) -> Result<bool, CommandError> {
    match s {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err(CommandError {
            kind: ErrorKind::Arg,
            message: format!("Boolean (0/1) expected: {s}"),
        }),
    }
}

pub fn parse_non_negative_duration(s: &str) -> Result<Duration, CommandError> {
    let seconds = parse_float(s)?;
    if !seconds.is_finite() {
        return Err(CommandError {
            kind: ErrorKind::Arg,
            message: format!("Finite value expected: {s}"),
        });
    } else if seconds < 0.0 {
        return Err(CommandError {
            kind: ErrorKind::Arg,
            message: format!("Negative value not allowed: {s}"),
        });
    }

    let Ok(duration) = Duration::try_from_secs_f32(seconds) else {
        return Err(CommandError {
            kind: ErrorKind::Arg,
            message: format!("Number too large: {s}"),
        });
    };

    Ok(duration)
}

pub fn parse_seek_position(s: &str) -> Result<SeekPosition, CommandError> {
    if let Some(rest) = s.strip_prefix('+') {
        Ok(SeekPosition::Forward(parse_non_negative_duration(rest)?))
    } else if let Some(rest) = s.strip_prefix('-') {
        Ok(SeekPosition::Backward(parse_non_negative_duration(rest)?))
    } else {
        Ok(SeekPosition::To(parse_non_negative_duration(s)?))
    }
}

pub fn parse_insert_position(
    s: &str,
    queue: &[QueuedTrackId],
    current_id: Option<QueuedTrackId>,
    move_ids: Option<&[QueuedTrackId]>,
) -> Result<InsertPosition, CommandError> {
    let target_idx = if let Some(rest) = s.strip_prefix('+') {
        let current_idx = current_id
            .and_then(|id| queue.iter().position(|&qid| qid == id))
            .ok_or_else(|| CommandError {
                kind: ErrorKind::PlayerSync,
                message: "No current song".into(),
            })?;

        let offset = parse_unsigned_int(rest)? as usize;
        if offset == 0 {
            return Ok(InsertPosition::AfterCurrent);
        }

        current_idx + offset
    } else if let Some(rest) = s.strip_prefix('-') {
        let current_idx = current_id
            .and_then(|id| queue.iter().position(|&qid| qid == id))
            .ok_or_else(|| CommandError {
                kind: ErrorKind::PlayerSync,
                message: "No current song".into(),
            })?;

        let offset = parse_unsigned_int(rest)? as usize;
        if offset == 0 {
            return Ok(InsertPosition::BeforeCurrent);
        }

        current_idx
            .checked_sub(offset)
            .ok_or_else(|| CommandError {
                kind: ErrorKind::Arg,
                message: format!("Number too large: {offset}"),
            })?
    } else {
        parse_unsigned_int(s)? as usize
    };

    if let Some(move_ids) = move_ids {
        if target_idx + move_ids.len() > queue.len() {
            return Err(CommandError {
                kind: ErrorKind::Arg,
                message: "Bad song index".into(),
            });
        }

        let moving_set: HashSet<_> = move_ids.iter().copied().collect();
        let remaining: Vec<_> = queue
            .iter()
            .copied()
            .filter(|id| !moving_set.contains(id))
            .collect();

        Ok(match remaining.get(target_idx) {
            Some(&anchor_id) => InsertPosition::Before(anchor_id),
            None => InsertPosition::End,
        })
    } else {
        if target_idx > queue.len() {
            return Err(CommandError {
                kind: ErrorKind::Arg,
                message: "Bad song index".into(),
            });
        }

        Ok(match queue.get(target_idx) {
            Some(&anchor_id) => InsertPosition::Before(anchor_id),
            None => InsertPosition::End,
        })
    }
}

pub fn parse_filter_args(
    mut params: &mut [&mut str],
    default_filter_op: FilterOp,
) -> Result<FilterExpr, CommandError> {
    if params.is_empty() {
        return Err(CommandError {
            kind: ErrorKind::Arg,
            message: "Incorrect number of filter arguments".into(),
        });
    }

    let mut filters = Vec::new();

    while !params.is_empty() {
        if let Some('(') = params[0].chars().next() {
            filters.push(FilterExpr::from_expression(params[0])?);

            params = &mut params[1..];
            continue;
        }

        if params.len() < 2 {
            return Err(CommandError {
                kind: ErrorKind::Arg,
                message: "Incorrect number of filter arguments".into(),
            });
        }

        filters.push(FilterExpr::from_tag_value(
            params[0],
            params[1],
            default_filter_op,
        )?);
        params = &mut params[2..];
    }

    Ok(FilterExpr::And(filters).normalize())
}

pub fn parse_filter_sort(params: &mut Vec<&mut str>) -> Result<Option<TagType>, CommandError> {
    if params.len() < 2 {
        return Ok(None);
    }

    let window_idx = params.len() - 2;
    let res = match (&*params[window_idx], &*params[window_idx + 1]) {
        ("sort", sort_tag) => {
            let Ok(sort_tag) = TagType::from_str(sort_tag) else {
                return Err(CommandError {
                    kind: ErrorKind::Arg,
                    message: "Unknown sort tag".into(),
                });
            };

            Ok(sort_tag)
        }
        _ => return Ok(None),
    };

    params.drain(window_idx..);
    res.map(Some)
}

pub fn parse_filter_group(params: &mut Vec<&mut str>) -> Result<Option<TagType>, CommandError> {
    if params.len() < 2 {
        return Ok(None);
    }

    let window_idx = params.len() - 2;
    let res = match (&*params[window_idx], &*params[window_idx + 1]) {
        ("group", group_tag) => TagType::from_str(group_tag),
        _ => return Ok(None),
    };

    params.drain(window_idx..);
    res.map(Some)
}

pub fn parse_filter_position(
    params: &mut Vec<&mut str>,
    queue: &[QueuedTrackId],
    current_id: Option<QueuedTrackId>,
) -> Result<Option<InsertPosition>, CommandError> {
    if params.len() < 2 {
        return Ok(None);
    }

    let window_idx = params.len() - 2;
    let res = match (&*params[window_idx], &*params[window_idx + 1]) {
        ("window", position) => parse_insert_position(position, queue, current_id, None),
        _ => return Ok(None),
    };

    params.drain(window_idx..);
    res.map(Some)
}

pub fn parse_filter_window(params: &mut Vec<&mut str>) -> Result<Option<SongRange>, CommandError> {
    if params.len() < 2 {
        return Ok(None);
    }

    let window_idx = params.len() - 2;
    let res = match (&*params[window_idx], &*params[window_idx + 1]) {
        ("window", range) => SongRange::from_str(range),
        _ => return Ok(None),
    };

    params.drain(window_idx..);
    res.map(Some)
}

pub fn parse_time_range(s: &str) -> Result<(Option<f32>, Option<f32>), CommandError> {
    let error: CommandError = CommandError {
        kind: ErrorKind::Arg,
        message: "Bad range".into(),
    };

    let Some((start, end)) = s.split_once(':') else {
        return Err(error);
    };

    let parse_time = |time: &str| {
        if time.is_empty() {
            Ok(None)
        } else {
            let Ok(time) = parse_float(time) else {
                return Err(());
            };

            if !time.is_finite() || time.is_negative() {
                return Err(());
            }

            Ok(Some(time))
        }
    };

    let Ok(start) = parse_time(start) else {
        return Err(error);
    };

    let Ok(end) = parse_time(end) else {
        return Err(error);
    };

    if let (Some(start), Some(end)) = (start, end)
        && start > end
    {
        return Err(error);
    }

    Ok((start, end))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OneshotMode {
    Off,
    On,
    Oneshot,
}

impl OneshotMode {
    pub fn parse_for(label: &str, s: &str) -> Result<Self, CommandError> {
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

impl Display for ReplayGainMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReplayGainMode::Off => write!(f, "off"),
            ReplayGainMode::Track => write!(f, "track"),
            ReplayGainMode::Album => write!(f, "album"),
            ReplayGainMode::Auto => write!(f, "auto"),
        }
    }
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
            "output" => Ok(Self::AudioOutput),
            "options" => Ok(Self::Options),
            "partition" => Ok(Self::Partition),
            "sticker" => Ok(Self::Sticker),
            "subscription" => Ok(Self::Subscription),
            "message" => Ok(Self::Message),
            "neighbor" => Ok(Self::Neighbor),
            "mount" => Ok(Self::Mount),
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
            Self::AudioOutput => write!(f, "output"),
            Self::Options => write!(f, "options"),
            Self::Partition => write!(f, "partition"),
            Self::Sticker => write!(f, "sticker"),
            Self::Subscription => write!(f, "subscription"),
            Self::Message => write!(f, "message"),
            Self::Neighbor => write!(f, "neighbor"),
            Self::Mount => write!(f, "mount"),
        }
    }
}

#[bitflags]
#[repr(u16)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtocolFeature {
    HidePlaylistsInRoot,
}

impl FromStr for ProtocolFeature {
    type Err = CommandError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "hide_playlists_in_root" => Ok(Self::HidePlaylistsInRoot),
            _ => Err(CommandError {
                kind: ErrorKind::Arg,
                message: "Unknown protocol feature".into(),
            }),
        }
    }
}

impl Display for ProtocolFeature {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::HidePlaylistsInRoot => f.write_str("hide_playlists_in_root"),
        }
    }
}

impl FromStr for TagType {
    type Err = CommandError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "artist" => Ok(Self::Artist),
            "artistsort" => Ok(Self::ArtistSort),
            "album" => Ok(Self::Album),
            "albumsort" => Ok(Self::AlbumSort),
            "albumartist" => Ok(Self::AlbumArtist),
            "albumartistsort" => Ok(Self::AlbumArtistSort),
            "title" => Ok(Self::Title),
            "titlesort" => Ok(Self::TitleSort),
            "track" => Ok(Self::Track),
            "name" => Ok(Self::Name),
            "genre" => Ok(Self::Genre),
            "mood" => Ok(Self::Mood),
            "date" => Ok(Self::Date),
            "originaldate" => Ok(Self::OriginalDate),
            "composer" => Ok(Self::Composer),
            "composersort" => Ok(Self::ComposerSort),
            "performer" => Ok(Self::Performer),
            "conductor" => Ok(Self::Conductor),
            "work" => Ok(Self::Work),
            "ensemble" => Ok(Self::Ensemble),
            "movement" => Ok(Self::Movement),
            "movementnumber" => Ok(Self::MovementNumber),
            "showmovement" => Ok(Self::ShowMovement),
            "location" => Ok(Self::Location),
            "grouping" => Ok(Self::Grouping),
            "comment" => Ok(Self::Comment),
            "disc" => Ok(Self::Disc),
            "discsubtitle" => Ok(Self::DiscSubtitle),
            "label" => Ok(Self::Label),
            "releasetype" => Ok(Self::ReleaseType),
            "musicbrainz_artistid" => Ok(Self::MusicBrainzArtistId),
            "musicbrainz_albumid" => Ok(Self::MusicBrainzAlbumId),
            "musicbrainz_albumartistid" => Ok(Self::MusicBrainzAlbumArtistId),
            "musicbrainz_trackid" => Ok(Self::MusicBrainzTrackId),
            "musicbrainz_releasegroupid" => Ok(Self::MusicBrainzReleaseGroupId),
            "musicbrainz_releasetrackid" => Ok(Self::MusicBrainzReleaseTrackId),
            "musicbrainz_workid" => Ok(Self::MusicBrainzWorkId),
            unknown => Err(CommandError {
                kind: ErrorKind::Arg,
                message: format!("Unknown tag type: {unknown}"),
            }),
        }
    }
}

impl Display for TagType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Artist => "Artist",
            Self::ArtistSort => "ArtistSort",
            Self::Album => "Album",
            Self::AlbumSort => "AlbumSort",
            Self::AlbumArtist => "AlbumArtist",
            Self::AlbumArtistSort => "AlbumArtistSort",
            Self::Title => "Title",
            Self::TitleSort => "TitleSort",
            Self::Track => "Track",
            Self::Name => "Name",
            Self::Genre => "Genre",
            Self::Mood => "Mood",
            Self::Date => "Date",
            Self::OriginalDate => "OriginalDate",
            Self::Composer => "Composer",
            Self::ComposerSort => "ComposerSort",
            Self::Performer => "Performer",
            Self::Conductor => "Conductor",
            Self::Work => "Work",
            Self::Ensemble => "Ensemble",
            Self::Movement => "Movement",
            Self::MovementNumber => "MovementNumber",
            Self::ShowMovement => "ShowMovement",
            Self::Location => "Location",
            Self::Grouping => "Grouping",
            Self::Comment => "Comment",
            Self::Disc => "Disc",
            Self::DiscSubtitle => "DiscSubtitle",
            Self::Label => "Label",
            Self::ReleaseType => "ReleaseType",
            Self::MusicBrainzArtistId => "MUSICBRAINZ_ARTISTID",
            Self::MusicBrainzAlbumId => "MUSICBRAINZ_ALBUMID",
            Self::MusicBrainzAlbumArtistId => "MUSICBRAINZ_ALBUMARTISTID",
            Self::MusicBrainzTrackId => "MUSICBRAINZ_TRACKID",
            Self::MusicBrainzReleaseGroupId => "MUSICBRAINZ_RELEASEGROUPID",
            Self::MusicBrainzReleaseTrackId => "MUSICBRAINZ_RELEASETRACKID",
            Self::MusicBrainzWorkId => "MUSICBRAINZ_WORKID",
        })
    }
}
