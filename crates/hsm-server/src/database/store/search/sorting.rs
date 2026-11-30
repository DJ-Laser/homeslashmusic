use std::cmp::Ordering;

use hsm_ipc::{
    AlbumSortKey, AlbumSummary, ArtistSortKey, ArtistSummary, PlaylistSortKey, PlaylistSummary,
    SongSortKey, SongSummary, TrackGroupSortKey, TrackGroupSummary, TrackSortKey, TrackSummary,
};

use crate::database::store::DatabaseStore;

impl DatabaseStore {
    pub(super) fn sort_track(sort: TrackSortKey, a: &TrackSummary, b: &TrackSummary) -> Ordering {
        match sort {
            TrackSortKey::Unspecified | TrackSortKey::Title => a.title.cmp(&b.title),
            TrackSortKey::Provider => a
                .provider
                .cmp(&b.provider)
                .then_with(|| a.title.cmp(&b.title)),
        }
    }

    pub(super) fn sort_track_group(
        sort: TrackGroupSortKey,
        a: &TrackGroupSummary,
        b: &TrackGroupSummary,
    ) -> Ordering {
        match sort {
            TrackGroupSortKey::Unspecified | TrackGroupSortKey::Title => a.title.cmp(&b.title),
            TrackGroupSortKey::Provider => a
                .provider
                .cmp(&b.provider)
                .then_with(|| a.title.cmp(&b.title)),
        }
    }

    pub(super) fn sort_song(sort: SongSortKey, a: &SongSummary, b: &SongSummary) -> Ordering {
        match sort {
            SongSortKey::Unspecified | SongSortKey::Title => a.title.cmp(&b.title),
            SongSortKey::Date => a.date.cmp(&b.date).then_with(|| a.title.cmp(&b.title)),
        }
    }

    pub(super) fn sort_album(sort: AlbumSortKey, a: &AlbumSummary, b: &AlbumSummary) -> Ordering {
        match sort {
            AlbumSortKey::Unspecified | AlbumSortKey::Title => a.title.cmp(&b.title),
            AlbumSortKey::Date => a.date.cmp(&b.date).then_with(|| a.title.cmp(&b.title)),
        }
    }

    pub(super) fn sort_artist(
        sort: ArtistSortKey,
        a: &ArtistSummary,
        b: &ArtistSummary,
    ) -> Ordering {
        match sort {
            ArtistSortKey::Unspecified | ArtistSortKey::Name => {
                let key_a = a.sort_name.as_deref().unwrap_or(&a.name);
                let key_b = b.sort_name.as_deref().unwrap_or(&b.name);
                key_a.cmp(key_b)
            }
        }
    }

    pub(super) fn sort_playlist(
        sort: PlaylistSortKey,
        a: &PlaylistSummary,
        b: &PlaylistSummary,
    ) -> Ordering {
        match sort {
            PlaylistSortKey::Unspecified | PlaylistSortKey::Title => a.title.cmp(&b.title),
            PlaylistSortKey::Provider => a
                .provider
                .cmp(&b.provider)
                .then_with(|| a.title.cmp(&b.title)),
        }
    }
}
