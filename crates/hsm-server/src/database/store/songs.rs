use std::{collections::HashMap, fmt::Display, time::Duration};

use hsm_ipc::SongRelationship;
use hsm_server_macros::Indexable;
use log::error;
use serde::{Deserialize, Serialize};

use crate::database::store::{
    AlbumId, ArtistCredit, DatabaseStore, EntityIndexes, IndexKeys, MissingDatabaseId,
    MusicBrainzId, ReleaseId,
};

slotmap::new_key_type! {
    pub struct SongId;
}

impl Display for SongId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0.as_ffi())
    }
}

#[derive(Debug, Clone, Indexable, Serialize, Deserialize)]
#[indexable(id = SongId, indexes = EntityIndexes)]
pub struct SongData {
    /// The `MusicBrainzId` for this song.
    #[indexable(container = song_by_mbid)]
    pub mbid: Option<MusicBrainzId>,

    /// Name of the song.
    pub title: String,
    /// The length of this song.
    pub length: Option<Duration>,
    /// The date this song was released.
    pub first_release_date: Option<String>,

    #[indexable(container = artist_songs)]
    pub artists: ArtistCredit,

    /// The genres associated with this song, sorted by relevance.
    pub genres: Vec<String>,

    /// Relationships from this song to the songs it remixes/compiles.
    #[indexable(container = song_related_to, via = song_relationship_index_keys)]
    pub relationships: HashMap<SongRelationship, Vec<SongId>>,
}

fn song_relationship_index_keys(
    item: &HashMap<SongRelationship, Vec<SongId>>,
) -> impl IndexKeys<(SongId, SongRelationship)> {
    struct Keys<'a>(&'a HashMap<SongRelationship, Vec<SongId>>);

    impl<'a> IndexKeys<(SongId, SongRelationship)> for Keys<'a> {
        fn for_each_key(self, mut f: impl FnMut((SongId, SongRelationship))) {
            for (rel, songs) in self.0 {
                for song in songs {
                    f((*song, *rel));
                }
            }
        }
    }

    Keys(item)
}

impl DatabaseStore {
    pub fn get_song(&self, id: SongId) -> Result<&SongData, MissingDatabaseId> {
        self.songs.get(id).ok_or(MissingDatabaseId::Song(id))
    }

    pub fn lookup_song(&self, mbid: MusicBrainzId) -> Option<SongId> {
        self.song_by_mbid(&mbid)
    }

    fn insert_song(&mut self, song: SongData) -> SongId {
        self.songs.insert(song, &mut self.indexes)
    }

    pub fn update_or_insert_song(&mut self, song: SongData) -> SongId {
        let Some(mbid) = song.mbid else {
            return self.insert_song(song);
        };

        let Some(id) = self.lookup_song(mbid) else {
            return self.insert_song(song);
        };

        if self.songs.update(id, song, &mut self.indexes).is_none() {
            error!(
                "Error updating song with mbid {mbid}: {}",
                MissingDatabaseId::Song(id)
            );
        };

        id
    }

    pub fn remove_song(&mut self, id: SongId) {
        self.songs.remove(id, &mut self.indexes);
        self.preference_overrides.song_tracks.remove(&id);
    }

    pub fn get_song_summary(&self, id: SongId) -> Result<hsm_ipc::SongSummary, MissingDatabaseId> {
        let song = self.get_song(id)?;

        Ok(hsm_ipc::SongSummary {
            id: id.into(),
            mbid: song.mbid,
            title: song.title.clone(),
            length: song.length,
            first_release_date: song.first_release_date.clone(),
            artists: song.artists.clone().into(),
            genres: song.genres.clone(),
        })
    }

    /// Iterates over release cannonical songs and track-group release relations.
    pub fn song_all_releases(&self, song_id: SongId) -> impl Iterator<Item = ReleaseId> + '_ {
        let mut seen = Vec::new();

        let from_release_songs = self.song_in_releases(&song_id).iter().copied();
        let from_tracks = self
            .song_tracks(&song_id)
            .iter()
            .filter_map(|&tid| self.tracks.get(tid)?.track_group)
            .filter_map(|gid| self.track_groups.get(gid).map(|g| g.release));

        from_release_songs.chain(from_tracks).filter(move |&rid| {
            if seen.contains(&rid) {
                false
            } else {
                seen.push(rid);
                true
            }
        })
    }

    /// Iterates over deduplicated albums from release cannonical songs and track-group release relations.
    pub fn song_all_albums(&self, song_id: SongId) -> impl Iterator<Item = AlbumId> + '_ {
        let mut seen = Vec::new();

        self.song_all_releases(song_id)
            .filter_map(|rid| self.releases.get(rid).map(|r| r.album))
            .filter(move |&aid| {
                if seen.contains(&aid) {
                    false
                } else {
                    seen.push(aid);
                    true
                }
            })
    }

    pub fn get_song_details(&self, id: SongId) -> Result<hsm_ipc::SongDetails, MissingDatabaseId> {
        let song = self.get_song(id)?;
        let tracks = self.song_tracks(&id);

        Ok(hsm_ipc::SongDetails {
            id: id.into(),
            mbid: song.mbid,
            title: song.title.clone(),
            length: song.length,
            first_release_date: song.first_release_date.clone(),
            artists: song.artists.clone().into(),
            genres: song.genres.clone(),

            tracks: tracks.iter().copied().map(Into::into).collect(),
            in_releases: self.song_all_releases(id).map(Into::into).collect(),
            in_albums: self.song_all_albums(id).map(Into::into).collect(),
            relationships: song
                .relationships
                .iter()
                .map(|(rel, ids)| (rel.clone(), ids.iter().copied().map(Into::into).collect()))
                .collect(),
            related_to: self
                .indexes
                .song_related_to
                .get(&id)
                .into_iter()
                .flat_map(|index| index.iter())
                .map(|(rel, ids)| (rel.clone(), ids.iter().copied().map(Into::into).collect()))
                .collect(),
            in_playlists: self
                .indexes
                .song_in_playlists
                .get(&id)
                .iter()
                .copied()
                .map(Into::into)
                .collect(),
        })
    }

    pub(super) fn is_song_single(&self, id: SongId) -> bool {
        let releases = self.song_in_releases(&id);

        releases.is_empty()
            || releases
                .iter()
                .all(|&rid| self.get_release(rid).is_ok_and(Self::is_release_single))
    }
}
