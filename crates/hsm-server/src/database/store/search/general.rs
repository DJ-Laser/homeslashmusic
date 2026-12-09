use hsm_ipc::{
    AlbumFilterKey, AlbumOrTrackGroup, AlbumOrTrackGroupFilterKey, AlbumOrTrackGroupSearchQuery,
    AlbumOrTrackGroupSortKey, ArtistFilterKey, GeneralFilterKey, GeneralSearchQuery,
    GeneralSortKey, InsertItemFilterKey, InsertItemSearchQuery, InsertItemSortKey,
    InsertItemSummary, PlaylistFilterKey, SearchQuery as _, SearchResult, SongFilterKey,
    SongOrTrack, SongOrTrackFilterKey, SongOrTrackSearchQuery, SongOrTrackSortKey, TrackFilterKey,
    TrackGroupFilterKey,
};

use crate::database::store::{DatabaseStore, search::SearchEngine};

fn title_or_name(res: &SearchResult) -> &str {
    match res {
        SearchResult::Track(t) => &t.title,
        SearchResult::Song(s) => &s.title,
        SearchResult::TrackGroup(g) => &g.title,
        SearchResult::Album(a) => &a.title,
        SearchResult::Artist(a) => a.sort_name.as_deref().unwrap_or(&a.name),
        SearchResult::Playlist(p) => &p.title,
    }
}

fn song_or_track_title(res: &SongOrTrack) -> &str {
    match res {
        SongOrTrack::Track(t) => &t.title,
        SongOrTrack::Song(s) => &s.title,
    }
}

fn album_or_group_title(res: &AlbumOrTrackGroup) -> &str {
    match res {
        AlbumOrTrackGroup::TrackGroup(g) => &g.title,
        AlbumOrTrackGroup::Album(a) => &a.title,
    }
}

fn insert_item_title(res: &InsertItemSummary) -> &str {
    match res {
        InsertItemSummary::Track(t) => &t.title,
        InsertItemSummary::Song(s) => &s.title,
        InsertItemSummary::TrackGroup(g) => &g.title,
        InsertItemSummary::Album(a) => &a.title,
        InsertItemSummary::Playlist(p) => &p.title,
    }
}

impl DatabaseStore {
    pub fn search_general(&self, query: &GeneralSearchQuery) -> hsm_ipc::SearchPage<SearchResult> {
        let mut engine = SearchEngine::new(query);

        let mut scored: Vec<(SearchResult, u32)> = Vec::new();

        self.search_songs_or_tracks_or_into(
            &mut engine,
            |key| match key {
                GeneralFilterKey::Any => Some(SongFilterKey::TitleArtist),
                GeneralFilterKey::TitleOrName => Some(SongFilterKey::Title),
                GeneralFilterKey::Artist => Some(SongFilterKey::Artist),
                GeneralFilterKey::Genre => Some(SongFilterKey::Genre),
                GeneralFilterKey::Provider => Some(SongFilterKey::Provider),
            },
            |key| match key {
                GeneralFilterKey::Any => Some(TrackFilterKey::TitleGroupArtist),
                GeneralFilterKey::TitleOrName => Some(TrackFilterKey::Title),
                GeneralFilterKey::Artist => Some(TrackFilterKey::Artist),
                GeneralFilterKey::Genre => None,
                GeneralFilterKey::Provider => Some(TrackFilterKey::Provider),
            },
            SearchResult::Song,
            SearchResult::Track,
            &mut scored,
        );

        self.search_albums_or_track_groups_into(
            &mut engine,
            |key| match key {
                GeneralFilterKey::Any => Some(AlbumFilterKey::TitleArtist),
                GeneralFilterKey::TitleOrName => Some(AlbumFilterKey::Title),
                GeneralFilterKey::Artist => Some(AlbumFilterKey::Artist),
                GeneralFilterKey::Genre => Some(AlbumFilterKey::Genre),
                GeneralFilterKey::Provider => Some(AlbumFilterKey::Provider),
            },
            |key| match key {
                GeneralFilterKey::Any => Some(TrackGroupFilterKey::TitleArtist),
                GeneralFilterKey::TitleOrName => Some(TrackGroupFilterKey::Title),
                GeneralFilterKey::Artist => Some(TrackGroupFilterKey::Artist),
                GeneralFilterKey::Genre => None,
                GeneralFilterKey::Provider => Some(TrackGroupFilterKey::Provider),
            },
            SearchResult::Album,
            SearchResult::TrackGroup,
            &mut scored,
        );

        self.search_artists_into(
            &mut engine,
            |key| match key {
                GeneralFilterKey::Any
                | GeneralFilterKey::TitleOrName
                | GeneralFilterKey::Artist => Some(ArtistFilterKey::Name),
                GeneralFilterKey::Genre => Some(ArtistFilterKey::Genre),
                GeneralFilterKey::Provider => Some(ArtistFilterKey::Provider),
            },
            SearchResult::Artist,
            &mut scored,
        );

        self.search_playlists_into(
            &mut engine,
            |key| match key {
                GeneralFilterKey::Any | GeneralFilterKey::TitleOrName => {
                    Some(PlaylistFilterKey::Title)
                }
                GeneralFilterKey::Artist => None, // scores 0 instead of rejecting
                GeneralFilterKey::Genre => Some(PlaylistFilterKey::Genre),
                GeneralFilterKey::Provider => Some(PlaylistFilterKey::Provider),
            },
            SearchResult::Playlist,
            &mut scored,
        );

        engine.sort(scored, |a, b| match query.sort() {
            GeneralSortKey::Unspecified | GeneralSortKey::Title => {
                title_or_name(a).cmp(title_or_name(b))
            }
        })
    }

    pub fn search_songs_or_tracks(
        &self,
        query: &SongOrTrackSearchQuery,
    ) -> hsm_ipc::SearchPage<SongOrTrack> {
        let mut engine = SearchEngine::new(query);
        let mut scored = Vec::new();

        self.search_songs_or_tracks_or_into(
            &mut engine,
            |key| match key {
                SongOrTrackFilterKey::TitleAlbumArtist => Some(SongFilterKey::TitleArtist),
                SongOrTrackFilterKey::Title => Some(SongFilterKey::Title),
                SongOrTrackFilterKey::Artist => Some(SongFilterKey::Artist),
                SongOrTrackFilterKey::Provider => Some(SongFilterKey::Provider),
            },
            |key| match key {
                SongOrTrackFilterKey::TitleAlbumArtist => Some(TrackFilterKey::TitleGroupArtist),
                SongOrTrackFilterKey::Title => Some(TrackFilterKey::Title),
                SongOrTrackFilterKey::Artist => Some(TrackFilterKey::Artist),
                SongOrTrackFilterKey::Provider => Some(TrackFilterKey::Provider),
            },
            SongOrTrack::Song,
            SongOrTrack::Track,
            &mut scored,
        );

        engine.sort(scored, |a, b| match query.sort() {
            SongOrTrackSortKey::Unspecified | SongOrTrackSortKey::Title => {
                song_or_track_title(a).cmp(song_or_track_title(b))
            }
        })
    }

    pub fn search_albums_or_track_groups(
        &self,
        query: &AlbumOrTrackGroupSearchQuery,
    ) -> hsm_ipc::SearchPage<AlbumOrTrackGroup> {
        let mut engine = SearchEngine::new(query);
        let mut scored = Vec::new();

        self.search_albums_or_track_groups_into(
            &mut engine,
            |key| match key {
                AlbumOrTrackGroupFilterKey::TitleArtist => Some(AlbumFilterKey::TitleArtist),
                AlbumOrTrackGroupFilterKey::Title => Some(AlbumFilterKey::Title),
                AlbumOrTrackGroupFilterKey::Artist => Some(AlbumFilterKey::Artist),
                AlbumOrTrackGroupFilterKey::Provider => Some(AlbumFilterKey::Provider),
            },
            |key| match key {
                AlbumOrTrackGroupFilterKey::TitleArtist => Some(TrackGroupFilterKey::TitleArtist),
                AlbumOrTrackGroupFilterKey::Title => Some(TrackGroupFilterKey::Title),
                AlbumOrTrackGroupFilterKey::Artist => Some(TrackGroupFilterKey::Artist),
                AlbumOrTrackGroupFilterKey::Provider => Some(TrackGroupFilterKey::Provider),
            },
            AlbumOrTrackGroup::Album,
            AlbumOrTrackGroup::TrackGroup,
            &mut scored,
        );

        engine.sort(scored, |a, b| match query.sort() {
            AlbumOrTrackGroupSortKey::Unspecified | AlbumOrTrackGroupSortKey::Title => {
                album_or_group_title(a).cmp(album_or_group_title(b))
            }
        })
    }

    pub fn search_insert_items(
        &self,
        query: &InsertItemSearchQuery,
    ) -> hsm_ipc::SearchPage<InsertItemSummary> {
        let mut engine = SearchEngine::new(query);
        let mut scored = Vec::new();

        self.search_songs_or_tracks_or_into(
            &mut engine,
            |key| match key {
                InsertItemFilterKey::Any => Some(SongFilterKey::TitleArtist),
                InsertItemFilterKey::Title => Some(SongFilterKey::Title),
                InsertItemFilterKey::Artist => Some(SongFilterKey::Artist),
                InsertItemFilterKey::Genre => Some(SongFilterKey::Genre),
                InsertItemFilterKey::Provider => Some(SongFilterKey::Provider),
            },
            |key| match key {
                InsertItemFilterKey::Any => Some(TrackFilterKey::TitleGroupArtist),
                InsertItemFilterKey::Title => Some(TrackFilterKey::Title),
                InsertItemFilterKey::Artist => Some(TrackFilterKey::Artist),
                InsertItemFilterKey::Genre => None,
                InsertItemFilterKey::Provider => Some(TrackFilterKey::Provider),
            },
            InsertItemSummary::Song,
            InsertItemSummary::Track,
            &mut scored,
        );

        self.search_albums_or_track_groups_into(
            &mut engine,
            |key| match key {
                InsertItemFilterKey::Any => Some(AlbumFilterKey::TitleArtist),
                InsertItemFilterKey::Title => Some(AlbumFilterKey::Title),
                InsertItemFilterKey::Artist => Some(AlbumFilterKey::Artist),
                InsertItemFilterKey::Genre => Some(AlbumFilterKey::Genre),
                InsertItemFilterKey::Provider => Some(AlbumFilterKey::Provider),
            },
            |key| match key {
                InsertItemFilterKey::Any => Some(TrackGroupFilterKey::TitleArtist),
                InsertItemFilterKey::Title => Some(TrackGroupFilterKey::Title),
                InsertItemFilterKey::Artist => Some(TrackGroupFilterKey::Artist),
                InsertItemFilterKey::Genre => None,
                InsertItemFilterKey::Provider => Some(TrackGroupFilterKey::Provider),
            },
            InsertItemSummary::Album,
            InsertItemSummary::TrackGroup,
            &mut scored,
        );

        self.search_playlists_into(
            &mut engine,
            |key| match key {
                InsertItemFilterKey::Any | InsertItemFilterKey::Title => {
                    Some(PlaylistFilterKey::Title)
                }
                InsertItemFilterKey::Artist => None, // scores 0 instead of rejecting
                InsertItemFilterKey::Genre => Some(PlaylistFilterKey::Genre),
                InsertItemFilterKey::Provider => Some(PlaylistFilterKey::Provider),
            },
            InsertItemSummary::Playlist,
            &mut scored,
        );

        engine.sort(scored, |a, b| match query.sort() {
            InsertItemSortKey::Unspecified | InsertItemSortKey::Title => {
                insert_item_title(a).cmp(insert_item_title(b))
            }
        })
    }
}
