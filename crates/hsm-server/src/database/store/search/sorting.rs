use std::cmp::Ordering;

use hsm_ipc::{
    AlbumSortKey, AlbumSummary, ArtistSortKey, ArtistSummary, PlaylistSortKey, PlaylistSummary,
    ReleaseSortKey, ReleaseSummary, SongSortKey, SongSummary,
};

use crate::database::store::DatabaseStore;

impl DatabaseStore {
    pub(super) fn sort_song(sort: SongSortKey, a: &SongSummary, b: &SongSummary) -> Ordering {
        match sort {
            SongSortKey::Title => a.title.cmp(&b.title),
            SongSortKey::FirstReleaseDate => a.first_release_date.cmp(&b.first_release_date),
        }
    }

    pub(super) fn sort_release(
        sort: ReleaseSortKey,
        a: &ReleaseSummary,
        b: &ReleaseSummary,
    ) -> Ordering {
        match sort {
            ReleaseSortKey::Title => a.title.cmp(&b.title),
            ReleaseSortKey::ReleaseDate => a.release_date.cmp(&b.release_date),
        }
    }

    pub(super) fn sort_album(sort: AlbumSortKey, a: &AlbumSummary, b: &AlbumSummary) -> Ordering {
        match sort {
            AlbumSortKey::Title => a.title.cmp(&b.title),
            AlbumSortKey::FirstReleaseDate => a.first_release_date.cmp(&b.first_release_date),
        }
    }

    pub(super) fn sort_artist(
        sort: ArtistSortKey,
        a: &ArtistSummary,
        b: &ArtistSummary,
    ) -> Ordering {
        match sort {
            ArtistSortKey::Name => {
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
            PlaylistSortKey::Title => a.title.cmp(&b.title),
        }
    }
}
