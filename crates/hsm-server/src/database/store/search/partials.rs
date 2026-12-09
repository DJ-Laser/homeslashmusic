use std::collections::HashSet;

use hsm_ipc::{
    AlbumFilterKey, AlbumSummary, ArtistFilterKey, ArtistSummary, PlaylistFilterKey,
    PlaylistSummary, SearchQuery, SongFilterKey, SongSummary, TrackFilterKey, TrackGroupFilterKey,
    TrackGroupSummary, TrackSummary,
};
use log::error;

use crate::database::store::{
    AlbumData, AlbumId, DatabaseStore, SongData, SongId, TrackData, TrackGroupData, TrackGroupId,
    TrackId, search::SearchEngine,
};

impl DatabaseStore {
    pub fn search_songs_or_tracks_or_into<Q: SearchQuery>(
        &self,
        engine: &mut SearchEngine<Q>,
        map_song_key: impl Fn(Q::FilterKey) -> Option<SongFilterKey>,
        map_track_key: impl Fn(Q::FilterKey) -> Option<TrackFilterKey>,
        map_song_out: impl Fn(SongSummary) -> Q::Output,
        map_track_out: impl Fn(TrackSummary) -> Q::Output,

        out: &mut Vec<(Q::Output, u32)>,
    ) {
        #[derive(Clone, Copy)]
        enum SearchableTrack<'a> {
            Track(TrackId, &'a TrackData),
            Song(SongId, &'a SongData),
        }

        let mut seen_songs = HashSet::new();

        let items = self.tracks.iter().filter_map(|(track_id, track)| {
            if let Some(song_id) = track.song {
                if !seen_songs.insert(song_id) {
                    return None;
                }
                let song = self
                    .get_song(song_id)
                    .inspect_err(|err| {
                        error!("Failed to resolve song for track {track_id}: {err}");
                    })
                    .ok()?;
                Some(SearchableTrack::Song(song_id, song))
            } else {
                Some(SearchableTrack::Track(track_id, track))
            }
        });

        engine.search_into(
            items,
            |entity, key, pat| match entity {
                SearchableTrack::Song(id, song) => {
                    map_song_key(key).map_or(Some(0), |key| self.score_song(id, song, key, pat))
                }
                SearchableTrack::Track(id, track) => {
                    map_track_key(key).map_or(Some(0), |key| self.score_track(id, track, key, pat))
                }
            },
            |entity| match entity {
                SearchableTrack::Song(id, song) => map_song_out(Self::song_summary(id, song)),
                SearchableTrack::Track(id, track) => map_track_out(self.track_summary(id, track)),
            },
            out,
        );
    }

    pub fn search_albums_or_track_groups_into<Q: SearchQuery>(
        &self,
        engine: &mut SearchEngine<Q>,
        map_album_key: impl Fn(Q::FilterKey) -> Option<AlbumFilterKey>,
        map_track_group_key: impl Fn(Q::FilterKey) -> Option<TrackGroupFilterKey>,
        map_album_out: impl Fn(AlbumSummary) -> Q::Output,
        map_track_group_out: impl Fn(TrackGroupSummary) -> Q::Output,
        out: &mut Vec<(Q::Output, u32)>,
    ) {
        #[derive(Clone, Copy)]
        enum SearchableTrackGroup<'a> {
            TrackGroup(TrackGroupId, &'a TrackGroupData),
            Album(AlbumId, &'a AlbumData),
        }

        let mut seen_albums = HashSet::new();

        let items = self.track_groups.iter().filter_map(|(group_id, group)| {
            if let Some(album_id) = group.album {
                if !seen_albums.insert(album_id) {
                    return None;
                }
                let album = self
                    .get_album(album_id)
                    .inspect_err(|err| {
                        error!("Failed to resolve album for track group {group_id}: {err}");
                    })
                    .ok()?;
                Some(SearchableTrackGroup::Album(album_id, album))
            } else {
                Some(SearchableTrackGroup::TrackGroup(group_id, group))
            }
        });

        engine.search_into(
            items,
            |entity, key, pat| match entity {
                SearchableTrackGroup::Album(id, album) => {
                    map_album_key(key).map_or(Some(0), |key| self.score_album(id, album, key, pat))
                }
                SearchableTrackGroup::TrackGroup(id, group) => map_track_group_key(key)
                    .map_or(Some(0), |key| self.score_track_group(id, group, key, pat)),
            },
            |entity| match entity {
                SearchableTrackGroup::Album(id, album) => {
                    map_album_out(Self::album_summary(id, album))
                }
                SearchableTrackGroup::TrackGroup(id, group) => {
                    map_track_group_out(self.track_group_summary(id, group))
                }
            },
            out,
        );
    }

    pub fn search_artists_into<Q>(
        &self,
        engine: &mut SearchEngine<Q>,
        map_key: impl Fn(Q::FilterKey) -> Option<ArtistFilterKey>,
        map_out: impl Fn(ArtistSummary) -> Q::Output,
        out: &mut Vec<(Q::Output, u32)>,
    ) where
        Q: SearchQuery,
    {
        engine.search_into(
            &self.artists,
            |(id, artist), key, pat| {
                map_key(key).map_or(Some(0), |k| self.score_artist(id, artist, k, pat))
            },
            |(id, artist)| map_out(Self::artist_summary(id, artist)),
            out,
        );
    }

    pub fn search_playlists_into<Q>(
        &self,
        engine: &mut SearchEngine<Q>,
        map_key: impl Fn(Q::FilterKey) -> Option<PlaylistFilterKey>,
        map_out: impl Fn(PlaylistSummary) -> Q::Output,
        out: &mut Vec<(Q::Output, u32)>,
    ) where
        Q: SearchQuery,
    {
        engine.search_into(
            &self.playlists,
            |(id, playlist), key, pat| {
                map_key(key).map_or(Some(0), |k| Self::score_playlist(id, playlist, k, pat))
            },
            |(id, playlist)| map_out(Self::playlist_summary(id, playlist)),
            out,
        );
    }
}
