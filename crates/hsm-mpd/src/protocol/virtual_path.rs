use std::{iter, str::FromStr};

use hsm_ipc::{AlbumId, PlaylistId, ReleaseId, SongId, TrackGroupId, TrackId};

fn parse_tagged_id(s: &str, tag: char) -> Option<u64> {
    let (_, suffix) = s.rsplit_once('-')?;
    let digits = suffix.strip_prefix(tag)?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }

    digits.parse().ok()
}

pub enum VirtualPath {
    Root,
    VirtualPrefix(Vec<String>),
    Track(TrackId),
    TrackGroup(TrackGroupId),
    TrackGroupTrack(TrackGroupId, TrackId),
    Song(SongId),
    Release(ReleaseId),
    ReleaseTrack(ReleaseId, TrackId),
    Album(AlbumId),
    AlbumTrack(AlbumId, TrackId),
    Playlist(PlaylistId),
}

impl FromStr for VirtualPath {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let mut segments = s.rsplit('/').filter(|s| !s.is_empty());
        let Some(leaf) = segments.next() else {
            return Ok(Self::Root);
        };

        let branch = segments.next();

        Ok(match branch {
            Some(branch) if let Some(track_group_id) = parse_tagged_id(branch, 'g') => {
                let track_id = parse_tagged_id(leaf, 't').ok_or(())?;

                Self::TrackGroupTrack(TrackGroupId(track_group_id), TrackId(track_id))
            }
            Some(branch) if let Some(release_id) = parse_tagged_id(branch, 'r') => {
                let track_id = parse_tagged_id(leaf, 't').ok_or(())?;

                Self::ReleaseTrack(ReleaseId(release_id), TrackId(track_id))
            }
            Some(branch) if let Some(album_id) = parse_tagged_id(branch, 'a') => {
                let track_id = parse_tagged_id(leaf, 't').ok_or(())?;

                Self::AlbumTrack(AlbumId(album_id), TrackId(track_id))
            }
            _ => {
                if let Some(id) = parse_tagged_id(leaf, 't') {
                    Self::Track(TrackId(id))
                } else if let Some(id) = parse_tagged_id(leaf, 'g') {
                    Self::TrackGroup(TrackGroupId(id))
                } else if let Some(id) = parse_tagged_id(leaf, 's') {
                    Self::Song(SongId(id))
                } else if let Some(id) = parse_tagged_id(leaf, 'r') {
                    Self::Release(ReleaseId(id))
                } else if let Some(id) = parse_tagged_id(leaf, 'a') {
                    Self::Album(AlbumId(id))
                } else if let Some(id) = parse_tagged_id(leaf, 'p') {
                    Self::Playlist(PlaylistId(id))
                } else {
                    let segments_reverse = iter::once(leaf)
                        .chain(branch)
                        .chain(segments)
                        .map(str::to_owned);

                    Self::VirtualPrefix(segments_reverse.rev().collect())
                }
            }
        })
    }
}
