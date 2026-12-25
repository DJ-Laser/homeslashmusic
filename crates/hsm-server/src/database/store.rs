mod albums;
mod artist_credit;
mod artists;
mod mbid;
mod playlists;
mod providers;
mod releases;
mod search;
mod songs;
mod track_groups;
mod tracks;

use std::collections::HashMap;

use hsm_ipc::InsertItem;
use serde::{Deserialize, Serialize};
use slotmap::{DenseSlotMap, Key as _};
use thiserror::Error;

use crate::{
    audio::NewTrackListEntry,
    database::sources::{
        ArtistLocation, PlaylistLocation, TrackGroupLocation, TrackLocation, UpdateState,
    },
};

pub use albums::*;
pub use artist_credit::*;
pub use artists::*;
pub use mbid::*;
pub use playlists::*;
pub use providers::*;
pub use releases::*;
pub use search::*;
pub use songs::*;
pub use track_groups::*;
pub use tracks::*;

macro_rules! key_ipc_impls {
    ($name:ident) => {
        impl From<hsm_ipc::$name> for $name {
            fn from(value: hsm_ipc::$name) -> Self {
                slotmap::KeyData::from_ffi(value.0).into()
            }
        }

        impl From<$name> for hsm_ipc::$name {
            fn from(value: $name) -> Self {
                hsm_ipc::$name(value.data().as_ffi())
            }
        }
    };
}

key_ipc_impls!(TrackId);
key_ipc_impls!(TrackGroupId);
key_ipc_impls!(SongId);
key_ipc_impls!(ReleaseId);
key_ipc_impls!(AlbumId);
key_ipc_impls!(ArtistId);
key_ipc_impls!(PlaylistId);

#[derive(Error, Debug)]
pub enum MissingDatabaseId {
    #[error("Database does not contain track {0}")]
    Track(TrackId),
    #[error("Database does not contain track group {0}")]
    TrackGroup(TrackGroupId),
    #[error("Database does not contain song {0}")]
    Song(SongId),
    #[error("Database does not contain release {0}")]
    Release(ReleaseId),
    #[error("Database does not contain album {0}")]
    Album(AlbumId),
    #[error("Database does not contain artist {0}")]
    Artist(ArtistId),
    #[error("Database does not contain playlist {0}")]
    Playlist(PlaylistId),
}

#[derive(Debug, Default)]
struct Lookup {
    track: HashMap<TrackLocation, TrackId>,
    track_group: HashMap<TrackGroupLocation, TrackGroupId>,
    playlist: HashMap<PlaylistLocation, PlaylistId>,

    song: HashMap<MusicBrainzId, SongId>,
    release: HashMap<MusicBrainzId, ReleaseId>,
    album: HashMap<MusicBrainzId, AlbumId>,
    artist_by_mbid: HashMap<MusicBrainzId, ArtistId>,
    artist_by_location: HashMap<ArtistLocation, ArtistId>,
}

impl Lookup {
    fn clear(&mut self) {
        self.track.clear();
        self.track_group.clear();
        self.playlist.clear();
        self.song.clear();
        self.album.clear();
        self.artist_by_mbid.clear();
        self.artist_by_location.clear();
    }
}

#[derive(Debug, Serialize, Deserialize, Default)]
pub struct DatabaseStore {
    tracks: DenseSlotMap<TrackId, TrackData>,
    track_groups: DenseSlotMap<TrackGroupId, TrackGroupData>,
    playlists: DenseSlotMap<PlaylistId, PlaylistData>,

    songs: DenseSlotMap<SongId, SongData>,
    releases: DenseSlotMap<ReleaseId, ReleaseData>,
    albums: DenseSlotMap<AlbumId, AlbumData>,
    artists: DenseSlotMap<ArtistId, ArtistData>,

    #[serde(skip)]
    lookup: Lookup,
    #[serde(skip)]
    provider_priorities: ProviderPriorities,
    preference_overrides: PreferrenceOverrides,
    mbid_query_state: MbidQueryState,
}

impl DatabaseStore {
    pub fn rebuild_providers(&mut self, priorities: ProviderPriorities) {
        self.provider_priorities = priorities;

        let song_ids: Vec<_> = self.songs.keys().collect();
        for song_id in song_ids {
            Self::sort_song_tracks(
                song_id,
                &self.tracks,
                &mut self.songs,
                &self.preference_overrides,
                &self.provider_priorities,
            );
        }

        let release_ids: Vec<_> = self.releases.keys().collect();
        for release_id in release_ids {
            Self::sort_release_track_groups(
                release_id,
                &self.track_groups,
                &mut self.releases,
                &mut self.albums,
                &self.preference_overrides,
                &self.provider_priorities,
            );
        }
    }

    pub fn rebuild_derived(&mut self) {
        self.lookup.clear();

        for track_group in self.track_groups.values_mut() {
            track_group.derived.clear();
        }
        for song in self.songs.values_mut() {
            song.derived.clear();
        }
        for release in self.releases.values_mut() {
            release.derived.clear();
        }
        for album in self.albums.values_mut() {
            album.derived.clear();
        }
        for artist in self.artists.values_mut() {
            artist.derived.clear();
        }
        for playlist in self.playlists.values_mut() {
            playlist.derived.clear();
        }

        for (id, track) in &self.tracks {
            self.lookup.insert_track(track, id);
            Self::update_track_links(
                &self.tracks,
                &mut self.track_groups,
                &mut self.songs,
                &mut self.releases,
                &mut self.albums,
                &self.preference_overrides,
                &self.provider_priorities,
                id,
                track,
                false,
            );
        }

        for (id, track_group) in &self.track_groups {
            self.lookup.insert_track_group(track_group, id);
            Self::update_track_group_links(
                &self.tracks,
                &self.track_groups,
                &mut self.songs,
                &mut self.releases,
                &mut self.albums,
                &self.preference_overrides,
                &self.provider_priorities,
                id,
                track_group,
                false,
            );
        }

        let mut song_ids = Vec::with_capacity(self.songs.len());
        for (id, song) in &self.songs {
            self.lookup.insert_song(song, id);
            Self::update_song_links(&mut self.artists, id, song, false);
            song_ids.push(id);
        }

        for id in song_ids {
            Self::update_song_relationship_links(&mut self.songs, id, false);
        }

        for (id, release) in &self.releases {
            self.lookup.insert_release(release, id);
            Self::update_release_links(
                &self.tracks,
                &self.track_groups,
                &mut self.songs,
                &self.releases,
                &mut self.albums,
                &mut self.artists,
                &self.preference_overrides,
                &self.provider_priorities,
                id,
                release,
                false,
            );
        }

        for (id, album) in &self.albums {
            self.lookup.insert_album(album, id);
            Self::update_album_links(&mut self.artists, id, album, false);
        }

        for (id, artist) in &self.artists {
            self.lookup.insert_artist(artist, id);
        }

        let mut playlist_ids = Vec::with_capacity(self.playlists.len());
        for (id, playlist) in &self.playlists {
            self.lookup.insert_playlist(playlist, id);
            playlist_ids.push(id);
        }

        for id in playlist_ids {
            Self::update_playlist_links(
                &mut self.songs,
                &mut self.releases,
                &mut self.albums,
                &mut self.playlists,
                id,
                false,
            );
        }
    }

    pub fn purge_orphaned_entities(&mut self) {
        // Remove songs in a loop to catch long relationship chains
        loop {
            let remove_songs: Vec<_> = self
                .songs
                .iter()
                .filter_map(|(id, song)| {
                    if song.derived.tracks.is_empty()
                        && song.derived.in_playlists.is_empty()
                        && song.derived.related_to.is_empty()
                    {
                        return Some(id);
                    }

                    None
                })
                .collect();

            if remove_songs.is_empty() {
                break;
            }

            for id in remove_songs {
                self.remove_song(id);
            }
        }

        let remove_albums: Vec<_> = self
            .albums
            .iter()
            .filter_map(|(id, album)| {
                if album.derived.releases.is_empty() && album.derived.in_playlists.is_empty() {
                    return Some(id);
                }

                None
            })
            .collect();

        for id in remove_albums {
            self.remove_album(id);
        }

        let remove_artists: Vec<_> = self
            .artists
            .iter()
            .filter_map(|(id, artist)| {
                if artist.derived.songs.is_empty()
                    && artist.derived.releases.is_empty()
                    && artist.derived.albums.is_empty()
                {
                    return Some(id);
                }

                None
            })
            .collect();

        for id in remove_artists {
            self.remove_artist(id);
        }
    }

    pub fn purge_post_update(&mut self, state: &UpdateState) {
        let provider_excluded = |provider: &ProviderId| {
            if let Some(ref updated_providers) = state.updated_providers
                && !updated_providers.contains(provider)
            {
                return true;
            }

            state.failed_providers.contains(provider)
        };

        let remove_playlists: Vec<_> = self
            .playlists
            .iter()
            .filter_map(|(id, playlist)| {
                if provider_excluded(&playlist.provider) {
                    return None;
                }

                if !state.seen_playlists.contains_key(&playlist.location) {
                    return Some(id);
                }

                None
            })
            .collect();

        for id in remove_playlists {
            self.remove_playlist(id);
        }

        let remove_tracks: Vec<_> = self
            .tracks
            .iter()
            .filter_map(|(id, track)| {
                if provider_excluded(&track.provider) {
                    return None;
                }

                if !state.seen_tracks.contains_key(&track.location) {
                    return Some(id);
                }

                None
            })
            .collect();

        for id in remove_tracks {
            self.remove_track(id);
        }

        let remove_track_groups: Vec<_> = self
            .track_groups
            .iter()
            .filter_map(|(id, track_group)| {
                if provider_excluded(&track_group.provider) {
                    return None;
                }

                if !state.seen_track_groups.contains_key(&track_group.location) {
                    return Some(id);
                }

                None
            })
            .collect();

        for id in remove_track_groups {
            self.remove_track_group(id);
        }

        self.purge_orphaned_entities();
    }

    pub fn get_insert_tracks(
        &self,
        item: &InsertItem,
        insert_tracks: &mut Vec<NewTrackListEntry>,
    ) -> Result<(), InsertItemError> {
        let mut push_track = |id: TrackId| {
            let track = self.get_track(id)?;
            insert_tracks.push(NewTrackListEntry {
                db_id: id.into(),
                location: track.location.clone(),
                length: track.length,
                replay_gain: track.replay_gain.clone(),
            });

            Ok::<(), InsertItemError>(())
        };

        match *item {
            InsertItem::Track(track_id) => push_track(track_id.into())?,
            InsertItem::TrackGroup(track_group_id) => {
                let track_group_id = track_group_id.into();
                let track_group = self.get_track_group(track_group_id)?;

                for track in track_group.derived.tracks() {
                    push_track(*track)?;
                }
            }

            InsertItem::Song(song_id) => {
                let song_id = song_id.into();
                let song = self.get_song(song_id)?;

                push_track(
                    *song
                        .derived
                        .tracks()
                        .first()
                        .ok_or(InsertItemError::SongNoTracks(song_id))?,
                )?;
            }
            InsertItem::Release(release_id) => {
                let release_id = release_id.into();
                let release = self.get_release(release_id)?;

                let track_group_id = *release
                    .derived
                    .track_groups()
                    .first()
                    .ok_or(InsertItemError::ReleaseNoTrackGroups(release_id))?;

                let track_group = self.get_track_group(track_group_id)?;

                for track in track_group.derived.tracks() {
                    push_track(*track)?;
                }
            }
            InsertItem::Album(album_id) => {
                let album_id = album_id.into();
                let album = self.get_album(album_id)?;

                let release_id = *album
                    .derived
                    .releases()
                    .first()
                    .ok_or(InsertItemError::AlbumNoTrackGroups(album_id))?;

                let release = self.get_release(release_id)?;

                let track_group_id = *release
                    .derived
                    .track_groups()
                    .first()
                    .ok_or(InsertItemError::AlbumNoTrackGroups(album_id))?;

                let track_group = self.get_track_group(track_group_id)?;

                for track in track_group.derived.tracks() {
                    push_track(*track)?;
                }
            }
            InsertItem::Playlist(_) => {
                return Err(InsertItemError::PlaylistsUnsupported);
            }
        }

        Ok(())
    }
}

#[derive(Debug, Error)]
pub enum InsertItemError {
    #[error(transparent)]
    Missing(#[from] MissingDatabaseId),
    #[error("Song {0} has no tracks to load")]
    SongNoTracks(SongId),
    #[error("Album {0} has no track groups to load")]
    ReleaseNoTrackGroups(ReleaseId),
    #[error("Album {0} has no track groups to load")]
    AlbumNoTrackGroups(AlbumId),
    #[error("Playlists are not yet supported")]
    PlaylistsUnsupported,
}
