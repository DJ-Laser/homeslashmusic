use std::collections::HashSet;

use hsm_ipc::{
    AlbumFilterKey, ArtistFilterKey, GeneralFilterKey, GeneralSearchQuery, GeneralSortKey,
    PlaylistFilterKey, SearchQuery as _, SearchResult, SongFilterKey, TrackFilterKey,
    TrackGroupFilterKey,
};
use log::error;

use crate::database::store::{
    AlbumData, AlbumId, DatabaseStore, SongData, SongId, TrackData, TrackGroupData, TrackGroupId,
    TrackId, search::SearchEngine,
};

fn search_result_title(res: &SearchResult) -> &str {
    match res {
        SearchResult::Track(t) => &t.title,
        SearchResult::Song(s) => &s.title,
        SearchResult::TrackGroup(g) => &g.title,
        SearchResult::Album(a) => &a.title,
        SearchResult::Artist(a) => a.sort_name.as_deref().unwrap_or(&a.name),
        SearchResult::Playlist(p) => &p.title,
    }
}

fn search_result_provider(res: &SearchResult) -> Option<&str> {
    match res {
        SearchResult::Track(t) => Some(t.provider.name()),
        SearchResult::TrackGroup(g) => Some(g.provider.name()),
        SearchResult::Playlist(p) => Some(p.provider.name()),
        SearchResult::Song(_) | SearchResult::Album(_) | SearchResult::Artist(_) => None,
    }
}

impl DatabaseStore {
    fn search_tracks_or_songs(
        &self,
        engine: &mut SearchEngine<GeneralSearchQuery>,
        out: &mut Vec<(SearchResult, u32)>,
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
                    let key = match key {
                        GeneralFilterKey::Any => SongFilterKey::TitleArtist,
                        GeneralFilterKey::Title => SongFilterKey::Title,
                        GeneralFilterKey::Artist => SongFilterKey::Artist,
                        GeneralFilterKey::Genre => SongFilterKey::Genre,
                        GeneralFilterKey::Provider => SongFilterKey::Provider,
                    };
                    self.score_song(id, song, key, pat)
                }
                SearchableTrack::Track(id, track) => {
                    let key = match key {
                        GeneralFilterKey::Any => TrackFilterKey::TitleGroupArtist,
                        GeneralFilterKey::Title => TrackFilterKey::Title,
                        GeneralFilterKey::Artist => TrackFilterKey::Artist,
                        GeneralFilterKey::Genre => return None,
                        GeneralFilterKey::Provider => TrackFilterKey::Provider,
                    };
                    self.score_track(id, track, key, pat)
                }
            },
            |entity| match entity {
                SearchableTrack::Song(id, song) => SearchResult::Song(Self::song_summary(id, song)),
                SearchableTrack::Track(id, track) => {
                    SearchResult::Track(self.track_summary(id, track))
                }
            },
            out,
        );
    }

    fn search_track_groups_or_albums(
        &self,
        engine: &mut SearchEngine<GeneralSearchQuery>,
        out: &mut Vec<(SearchResult, u32)>,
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
                    let key = match key {
                        GeneralFilterKey::Any => AlbumFilterKey::TitleArtist,
                        GeneralFilterKey::Title => AlbumFilterKey::Title,
                        GeneralFilterKey::Artist => AlbumFilterKey::Artist,
                        GeneralFilterKey::Genre => AlbumFilterKey::Genre,
                        GeneralFilterKey::Provider => AlbumFilterKey::Provider,
                    };
                    self.score_album(id, album, key, pat)
                }
                SearchableTrackGroup::TrackGroup(id, group) => {
                    let key = match key {
                        GeneralFilterKey::Any => TrackGroupFilterKey::TitleArtist,
                        GeneralFilterKey::Title => TrackGroupFilterKey::Title,
                        GeneralFilterKey::Artist => TrackGroupFilterKey::Artist,
                        GeneralFilterKey::Genre => return None,
                        GeneralFilterKey::Provider => TrackGroupFilterKey::Provider,
                    };
                    self.score_track_group(id, group, key, pat)
                }
            },
            |entity| match entity {
                SearchableTrackGroup::Album(id, album) => {
                    SearchResult::Album(Self::album_summary(id, album))
                }
                SearchableTrackGroup::TrackGroup(id, group) => {
                    SearchResult::TrackGroup(self.track_group_summary(id, group))
                }
            },
            out,
        );
    }

    pub fn search_general(&self, query: &GeneralSearchQuery) -> hsm_ipc::SearchPage<SearchResult> {
        let mut engine = SearchEngine::new(query);

        let mut scored: Vec<(SearchResult, u32)> = Vec::new();

        self.search_tracks_or_songs(&mut engine, &mut scored);
        self.search_track_groups_or_albums(&mut engine, &mut scored);

        engine.search_into(
            &self.artists,
            |(id, artist), key, pat| {
                let key = match key {
                    GeneralFilterKey::Any | GeneralFilterKey::Title | GeneralFilterKey::Artist => {
                        ArtistFilterKey::Name
                    }
                    GeneralFilterKey::Genre => ArtistFilterKey::Genre,
                    GeneralFilterKey::Provider => ArtistFilterKey::Provider,
                };
                self.score_artist(id, artist, key, pat)
            },
            |(id, artist)| SearchResult::Artist(Self::artist_summary(id, artist)),
            &mut scored,
        );

        engine.search_into(
            &self.playlists,
            |(id, playlist), key, pat| {
                let key = match key {
                    GeneralFilterKey::Any | GeneralFilterKey::Title => PlaylistFilterKey::Title,
                    GeneralFilterKey::Artist => return None,
                    GeneralFilterKey::Genre => PlaylistFilterKey::Genre,
                    GeneralFilterKey::Provider => PlaylistFilterKey::Provider,
                };
                Self::score_playlist(id, playlist, key, pat)
            },
            |(id, playlist)| SearchResult::Playlist(Self::playlist_summary(id, playlist)),
            &mut scored,
        );

        engine.sort(scored, |a, b| match query.sort() {
            GeneralSortKey::Unspecified | GeneralSortKey::Title => {
                search_result_title(a).cmp(search_result_title(b))
            }
            GeneralSortKey::Provider => search_result_provider(a)
                .cmp(&search_result_provider(b))
                .then_with(|| search_result_title(a).cmp(search_result_title(b))),
        })
    }
}
