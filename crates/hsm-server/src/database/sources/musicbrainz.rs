use std::{collections::HashMap, num::NonZeroU32, sync::LazyLock, time::Duration};

use governor::{Jitter, Quota, RateLimiter};
use hsm_ipc::SongRelationship;
use musicbrainz_rs::{
    Fetch as _, FetchQuery,
    entity::{
        artist::Artist,
        artist_credit::ArtistCredit as MusicBrainzArtistCredit,
        genre::Genre,
        recording::Recording,
        relations::{Relation, RelationContent},
        release::Release,
        release_group::ReleaseGroup,
    },
};
use thiserror::Error;

use crate::database::{
    DatabaseHandle,
    store::{
        AlbumData, AlbumId, ArtistCredit, ArtistCreditItem, ArtistData, ArtistId, DatabaseStore,
        DerivedAlbumData, DerivedArtistData, DerivedReleaseData, DerivedSongData, MusicBrainzId,
        ReleaseData, ReleaseId, SongData, SongId,
    },
};

#[derive(Debug, Error)]
pub enum MusicBrainzFetchError {
    #[error(transparent)]
    ApiError(Box<musicbrainz_rs::ApiEndpointError>),
}

impl From<musicbrainz_rs::ApiEndpointError> for MusicBrainzFetchError {
    fn from(value: musicbrainz_rs::ApiEndpointError) -> Self {
        Self::ApiError(Box::new(value))
    }
}

type GlobalLimiter = RateLimiter<
    governor::state::NotKeyed,
    governor::state::InMemoryState,
    governor::clock::DefaultClock,
    governor::middleware::NoOpMiddleware,
>;

async fn fetch_rate_limited<T>(
    mbid: &MusicBrainzId,
    query: &mut FetchQuery<T>,
) -> Result<T, MusicBrainzFetchError>
where
    T: Clone + serde::de::DeserializeOwned + Sync,
    T: musicbrainz_rs::Fetch + musicbrainz_rs::APIPath,
{
    static MB_LIMITER: LazyLock<GlobalLimiter> = LazyLock::new(|| {
        let quota = Quota::per_second(NonZeroU32::new(1).expect("1 > 0"));
        RateLimiter::direct(quota)
    });

    MB_LIMITER
        .until_ready_with_jitter(Jitter::up_to(Duration::from_millis(250)))
        .await;

    query
        .id(&mbid.to_string())
        .execute_async()
        .await
        .map_err(Into::into)
}

fn get_genres(genres: Option<Vec<Genre>>) -> Vec<String> {
    genres
        .into_iter()
        .flatten()
        .map(|genre| genre.name)
        .collect()
}

fn insert_artist(
    db: &mut DatabaseStore,
    mbid: MusicBrainzId,
    mb_artist: Artist,
    is_complete: bool,
) -> ArtistId {
    let artist = ArtistData {
        mbid: Some(mbid),
        locations: Vec::new(),
        derived: DerivedArtistData::default(),

        name: mb_artist.name,
        sort_name: Some(mb_artist.sort_name),
        genres: get_genres(mb_artist.genres),
    };

    let id = db.update_or_insert_artist_by_mbid(mbid, artist);
    if is_complete {
        db.complete_mbid_query(mbid);
    }

    id
}

fn insert_album(
    db: &mut DatabaseStore,
    mbid: MusicBrainzId,
    mb_release_group: ReleaseGroup,
    is_complete: bool,
) -> AlbumId {
    let artists = get_artists(db, mb_release_group.artist_credit);

    let album = AlbumData {
        mbid: Some(mbid),
        derived: DerivedAlbumData::default(),

        title: mb_release_group.title,
        first_release_date: mb_release_group.first_release_date.map(Into::into),
        genres: get_genres(mb_release_group.genres),

        artists,
    };

    let id = db.update_or_insert_album(album);
    if is_complete {
        db.complete_mbid_query(mbid);
    }

    id
}

fn insert_song(
    db: &mut DatabaseStore,
    mbid: MusicBrainzId,
    mb_recording: Recording,
    is_complete: bool,
) -> SongId {
    let artists = get_artists(db, mb_recording.artist_credit);

    let relationships = if is_complete {
        get_song_relationships(db, mb_recording.relations)
    } else {
        HashMap::new()
    };

    let song = SongData {
        mbid: Some(mbid),
        derived: DerivedSongData::default(),

        title: mb_recording.title,
        length: mb_recording
            .length
            .map(|ms| Duration::from_millis(u64::from(ms))),
        first_release_date: mb_recording.first_release_date.map(Into::into),
        genres: get_genres(mb_recording.genres),

        artists,

        relationships,
    };

    let id = db.update_or_insert_song(song);
    if is_complete {
        db.complete_mbid_query(mbid);
    }

    id
}

fn insert_release(
    db: &mut DatabaseStore,
    mbid: MusicBrainzId,
    mb_release: Release,
    is_complete: bool,
) -> Option<ReleaseId> {
    let mb_release_group = mb_release.release_group?;
    let rg_mbid = MusicBrainzId::parse_str(&mb_release_group.id).ok()?;

    let album = db
        .lookup_album(rg_mbid)
        .unwrap_or_else(|| insert_album(db, rg_mbid, mb_release_group, false));

    let artists = get_artists(db, mb_release.artist_credit);

    let mut media = mb_release.media.unwrap_or_default();
    media.sort_by_key(|m| m.position.unwrap_or(u32::MAX));

    let mut songs = Vec::new();
    for medium in media {
        let mut tracks = medium.tracks.unwrap_or_default();
        tracks.sort_by_key(|t| t.position);

        for track in tracks {
            let Some(recording) = track.recording else {
                continue;
            };
            let Ok(rec_mbid) = MusicBrainzId::parse_str(&recording.id) else {
                continue;
            };

            let song_id = db
                .lookup_song(rec_mbid)
                .unwrap_or_else(|| insert_song(db, rec_mbid, recording, false));

            if !songs.contains(&song_id) {
                songs.push(song_id);
            }
        }
    }

    let release = ReleaseData {
        mbid: Some(mbid),
        derived: DerivedReleaseData::default(),

        album,
        songs,

        title: mb_release.title,
        release_date: mb_release.date.map(Into::into),
        artists,
    };

    let id = db.update_or_insert_release(release);
    if is_complete {
        db.complete_mbid_query(mbid);
    }

    Some(id)
}

pub async fn fetch_artist(
    handle: &DatabaseHandle,
    mbid: MusicBrainzId,
) -> Result<(), MusicBrainzFetchError> {
    let mb_artist = fetch_rate_limited(&mbid, Artist::fetch().with_genres()).await?;

    handle.write_db(|db| insert_artist(db, mbid, mb_artist, true));

    Ok(())
}

fn get_artists(
    db: &mut DatabaseStore,
    artist_credits: Option<Vec<MusicBrainzArtistCredit>>,
) -> ArtistCredit {
    let Some(artist_credits) = artist_credits else {
        return ArtistCredit::new(None, Vec::new());
    };

    let mut artists = Vec::new();

    for credit in artist_credits {
        let id = if let Ok(mbid) = MusicBrainzId::parse_str(&credit.artist.id) {
            let id = db
                .lookup_artist_by_mbid(mbid)
                .unwrap_or_else(|| insert_artist(db, mbid, credit.artist, false));

            Some(id)
        } else {
            None
        };

        artists.push(ArtistCreditItem {
            id,
            name: credit.name,
            join_phrase: credit.joinphrase.unwrap_or_default(),
        });
    }

    if artists.is_empty() {
        ArtistCredit::new(None, Vec::new())
    } else {
        ArtistCredit::Rich(artists)
    }
}

pub async fn fetch_release_group(
    handle: &DatabaseHandle,
    mbid: MusicBrainzId,
) -> Result<(), MusicBrainzFetchError> {
    let mb_release_group =
        fetch_rate_limited(&mbid, ReleaseGroup::fetch().with_genres().with_artists()).await?;

    handle.write_db(|db| insert_album(db, mbid, mb_release_group, true));

    Ok(())
}

pub async fn fetch_release(
    handle: &DatabaseHandle,
    mbid: MusicBrainzId,
) -> Result<(), MusicBrainzFetchError> {
    let mb_release = fetch_rate_limited(
        &mbid,
        Release::fetch()
            .with_artists()
            .with_release_groups()
            .with_recordings(),
    )
    .await?;

    handle.write_db(|db| {
        insert_release(db, mbid, mb_release, true);
    });

    Ok(())
}

fn get_song_relationships(
    db: &mut DatabaseStore,
    relations: Option<Vec<Relation>>,
) -> HashMap<SongRelationship, Vec<SongId>> {
    let Some(mut relations) = relations else {
        return HashMap::new();
    };

    // Preserve ordered track lists, and put unordered relationships at the end
    relations.sort_by_key(|rel| rel.ordering_key.unwrap_or(u64::MAX));

    let mut relationships: HashMap<SongRelationship, Vec<SongId>> = HashMap::new();

    for relation in relations {
        // Forward means that this song is the remix/compilation
        if relation.direction != "forward" {
            continue;
        }

        let kind = match relation.relation_type.as_str() {
            "remix" => SongRelationship::Remix,
            "mashes up" => SongRelationship::Mashup,
            "DJ-mix" => SongRelationship::DjMix,
            "compilation" => SongRelationship::Compilation,
            _ => continue,
        };

        let RelationContent::Recording(target_recording) = relation.content else {
            continue;
        };

        let Ok(mbid) = MusicBrainzId::parse_str(&target_recording.id) else {
            continue;
        };

        let target_id = db
            .lookup_song(mbid)
            .unwrap_or_else(|| insert_song(db, mbid, *target_recording, false));

        let list = relationships.entry(kind).or_default();
        if !list.contains(&target_id) {
            list.push(target_id);
        }
    }

    relationships
}

pub async fn fetch_recording(
    handle: &DatabaseHandle,
    mbid: MusicBrainzId,
) -> Result<(), MusicBrainzFetchError> {
    let mb_recording = fetch_rate_limited(
        &mbid,
        Recording::fetch()
            .with_genres()
            .with_artists()
            .with_recording_relations(),
    )
    .await?;

    handle.write_db(|db| insert_song(db, mbid, mb_recording, true));

    Ok(())
}
