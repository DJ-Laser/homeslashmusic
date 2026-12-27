mod albums;
mod artist_credit;
mod artists;
mod mbid;
mod playlists;
mod providers;
mod releases;
mod search;
mod songs;
mod tables;
mod track_groups;
mod tracks;

use hsm_ipc::{InsertItem, SongRelationship};
use serde::{Deserialize, Serialize};
use slotmap::Key as _;
use thiserror::Error;

use crate::{
    audio::NewTrackListEntry,
    database::{
        sources::{
            ArtistLocation, PlaylistLocation, TrackGroupLocation, TrackLocation, UpdateState,
        },
        store::tables::{EntityTable, MappedIndex, MultiIndex, UniqueIndex, impl_index_keys},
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
pub use tables::{IndexContainer, IndexKeys, IndexKeysRef, IndexOperation};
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

impl_index_keys!(
    TrackLocation,
    TrackGroupLocation,
    PlaylistLocation,
    ArtistLocation,
    MusicBrainzId,
    TrackId,
    TrackGroupId,
    SongId,
    ReleaseId,
    AlbumId,
    ArtistId,
    PlaylistId,
);

#[derive(Debug, Default)]
struct EntityIndexes {
    // Entity locations (unique)
    track_by_location: UniqueIndex<TrackLocation, TrackId>,
    track_group_by_location: UniqueIndex<TrackGroupLocation, TrackGroupId>,
    playlist_by_location: UniqueIndex<PlaylistLocation, PlaylistId>,
    artist_by_location: UniqueIndex<ArtistLocation, ArtistId>,

    // Entity musicbrainz ids (unique)
    song_by_mbid: UniqueIndex<MusicBrainzId, SongId>,
    release_by_mbid: UniqueIndex<MusicBrainzId, ReleaseId>,
    album_by_mbid: UniqueIndex<MusicBrainzId, AlbumId>,
    artist_by_mbid: UniqueIndex<MusicBrainzId, ArtistId>,

    // Track resolution sorted hierarchy (one to many)
    song_tracks: MultiIndex<SongId, TrackId>,
    track_group_tracks: MultiIndex<TrackGroupId, TrackId>,
    release_track_groups: MultiIndex<ReleaseId, TrackGroupId>,
    album_releases: MultiIndex<AlbumId, ReleaseId>,

    // Membership/credit relations (one to many)
    song_in_releases: MultiIndex<SongId, ReleaseId>,
    song_in_albums: MultiIndex<SongId, AlbumId>,
    artist_songs: MultiIndex<ArtistId, SongId>,
    artist_releases: MultiIndex<ArtistId, ReleaseId>,
    artist_albums: MultiIndex<ArtistId, AlbumId>,

    // Song to song relations (many to many)
    song_related_to: MappedIndex<SongId, MultiIndex<SongRelationship, SongId>>,

    // Playlist inclusion relations (one to many)
    song_in_playlists: MultiIndex<SongId, PlaylistId>,
    release_in_playlists: MultiIndex<ReleaseId, PlaylistId>,
    album_in_playlists: MultiIndex<AlbumId, PlaylistId>,
    playlist_in_playlists: MultiIndex<PlaylistId, PlaylistId>,
}

impl EntityIndexes {
    fn clear(&mut self) {
        self.track_by_location.clear();
        self.track_group_by_location.clear();
        self.playlist_by_location.clear();
        self.artist_by_location.clear();

        self.song_by_mbid.clear();
        self.release_by_mbid.clear();
        self.album_by_mbid.clear();
        self.artist_by_mbid.clear();

        self.song_tracks.clear();
        self.track_group_tracks.clear();
        self.release_track_groups.clear();
        self.album_releases.clear();

        self.song_in_releases.clear();
        self.song_in_albums.clear();
        self.artist_songs.clear();
        self.artist_releases.clear();
        self.artist_albums.clear();

        self.song_related_to.clear();

        self.song_in_playlists.clear();
        self.release_in_playlists.clear();
        self.album_in_playlists.clear();
        self.playlist_in_playlists.clear();
    }
}

#[derive(Debug, Serialize, Deserialize, Default)]
pub struct DatabaseStore {
    tracks: EntityTable<TrackId, TrackData>,
    track_groups: EntityTable<TrackGroupId, TrackGroupData>,
    playlists: EntityTable<PlaylistId, PlaylistData>,

    songs: EntityTable<SongId, SongData>,
    releases: EntityTable<ReleaseId, ReleaseData>,
    albums: EntityTable<AlbumId, AlbumData>,
    artists: EntityTable<ArtistId, ArtistData>,

    #[serde(skip)]
    indexes: EntityIndexes,
    #[serde(skip)]
    provider_priorities: ProviderPriorities,
    preference_overrides: PreferrenceOverrides,
    mbid_query_state: MbidQueryState,
}

impl DatabaseStore {
    pub fn rebuild_providers(&mut self, priorities: ProviderPriorities) {
        self.provider_priorities = priorities;
        todo!()

        /*let song_ids: Vec<_> = self.songs.keys().collect();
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
        }*/
    }

    pub fn rebuild_derived(&mut self) {
        self.indexes.clear();
        self.tracks.reindex_all(&mut self.indexes);
        self.track_groups.reindex_all(&mut self.indexes);
        self.releases.reindex_all(&mut self.indexes);
        self.albums.reindex_all(&mut self.indexes);
        self.songs.reindex_all(&mut self.indexes);
        self.artists.reindex_all(&mut self.indexes);
        self.playlists.reindex_all(&mut self.indexes);

        //self.rebuild_providers();
    }

    pub fn purge_orphaned_entities(&mut self) {
        // 1. Remove orphaned releases before songs and albums
        let remove_releases: Vec<_> = self
            .releases
            .keys()
            .filter_map(|id| {
                if self.indexes.release_track_groups.contains_key(&id)
                    || self.indexes.release_in_playlists.contains_key(&id)
                {
                    return None;
                }

                Some(id)
            })
            .collect();

        for id in remove_releases {
            self.preference_overrides.release_track_groups.remove(&id);
            self.remove_release(id);
        }

        // 2. Remove orphaned albums before songs
        let remove_albums: Vec<_> = self
            .albums
            .keys()
            .filter_map(|id| {
                if self.indexes.album_releases.contains_key(&id)
                    || self.indexes.album_in_playlists.contains_key(&id)
                {
                    return None;
                }

                Some(id)
            })
            .collect();

        for id in remove_albums {
            self.preference_overrides.album_releases.remove(&id);
            self.remove_album(id);
        }

        // 3. Remove orphaned songs in a loop to catch long relationship chains
        loop {
            let remove_songs: Vec<_> = self
                .songs
                .keys()
                .filter_map(|id| {
                    if self.indexes.song_tracks.contains_key(&id)
                        || self.indexes.song_in_playlists.contains_key(&id)
                        || self.indexes.song_in_releases.contains_key(&id)
                        || self.indexes.song_in_albums.contains_key(&id)
                        || self.indexes.song_related_to.contains_key(&id)
                    {
                        return None;
                    }

                    Some(id)
                })
                .collect();

            if remove_songs.is_empty() {
                break;
            }

            for id in remove_songs {
                self.preference_overrides.song_tracks.remove(&id);
                self.remove_song(id);
            }
        }

        // 4. Remove orphaned artists after releases/songs/albums
        let remove_artists: Vec<_> = self
            .artists
            .keys()
            .filter_map(|id| {
                if self.indexes.artist_songs.contains_key(&id)
                    || self.indexes.artist_releases.contains_key(&id)
                    || self.indexes.artist_albums.contains_key(&id)
                {
                    return None;
                }

                Some(id)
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
                for track in self.indexes.track_group_tracks.get(&track_group_id.into()) {
                    push_track(*track)?;
                }
            }

            InsertItem::Song(song_id) => {
                let song_id = song_id.into();

                push_track(
                    *self
                        .indexes
                        .song_tracks
                        .get(&song_id)
                        .first()
                        .ok_or(InsertItemError::SongNoTracks(song_id))?,
                )?;
            }
            InsertItem::Release(release_id) => {
                let release_id = release_id.into();

                let track_group_id = *self
                    .indexes
                    .release_track_groups
                    .get(&release_id)
                    .first()
                    .ok_or(InsertItemError::ReleaseNoTrackGroups(release_id))?;

                for track in self.indexes.track_group_tracks.get(&track_group_id) {
                    push_track(*track)?;
                }
            }
            InsertItem::Album(album_id) => {
                let album_id = album_id.into();

                let track_group_id = self
                    .indexes
                    .album_releases
                    .get(&album_id)
                    .iter()
                    .find_map(|rid| self.indexes.release_track_groups.get(rid).first().copied())
                    .ok_or(InsertItemError::AlbumNoTrackGroups(album_id))?;

                for track in self.indexes.track_group_tracks.get(&track_group_id) {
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
