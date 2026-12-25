use std::time::Duration;

use crate::{
    AlbumDetails, AlbumId, AlbumSearchQuery, AlbumSummary, ArtistDetails, ArtistId,
    ArtistSearchQuery, ArtistSummary, GeneralSearchQuery, InsertItem, InsertItemSearchQuery,
    InsertItemSummary, InsertPosition, JobId, LoopMode, PlaybackState, PlaylistDetails, PlaylistId,
    PlaylistSearchQuery, PlaylistSummary, ProviderId, QueuedTrack, QueuedTrackId, ReleaseDetails,
    ReleaseId, ReleaseSearchQuery, ReleaseSummary, SearchPage, SearchResult, SeekOffset,
    SingleMode, SongDetails, SongId, SongSearchQuery, SongSummary, TrackDetails, TrackGroupDetails,
    TrackGroupId, TrackId, Version, define_requests,
};

define_requests! {
    /// Get the `hsm_ipc::version()` of the server.
    GetVersion() -> Version;

    // ####################
    // ## Queue/Playback ##
    // ####################

    GetPlaybackState() -> PlaybackState;
    Play() -> ();
    Pause() -> ();
    StopPlayback() -> ();
    TogglePlayback() -> ();

    /// Get the metadata for the current track.
    GetCurrentQueuedTrack() -> Option<QueuedTrack>;
    /// Get only the queued track id for the current track.
    GetCurrentQueuedTrackId() -> Option<QueuedTrackId>;

    /// Skip to the specified track.
    /// A missing id will cause an error and abort any sequential batches.
    GoToTrack(QueuedTrackId) -> ();
    /// Skip to the specified index.
    /// A missing index will cause an error and abort any sequential batches.
    GoToQueueIndex(u64) -> ();

    GoToNextTrack() -> ();
    GoToPreviousTrack() -> ();

    GetLoopMode() -> LoopMode;
    SetLoopMode(LoopMode) -> ();

    GetSingleMode() -> SingleMode;
    SetSingleMode(SingleMode) -> ();

    GetShuffle() -> bool;
    SetShuffle(bool) -> ();

    /// Returns a fraction from 0-1 where 0 is muted and 1 is full volume.
    GetVolume() -> f32;
    /// Accepts a fraction from 0-1 where 0 is muted and 1 is full volume.
    /// Values less than 0 or greater than 1 will be clamped.
    SetVolume(f32) -> ();

    /// Returns the position within the current track.
    GetPosition() -> Duration;
    /// Seeks within the current track.
    SeekCurrent(SeekOffset) -> ();
    /// Seeks to a fixed position within the current song.
    /// If the provided `TrackId` is not equal to the current track, the request is discarded as stale.
    /// Returns true the seek was successful, and false if it was discarded.
    SeekTo(QueuedTrackId, Duration) -> bool;

    /// Get the metadata for the tracks in the queue.
    GetQueuedTracks() -> Vec<QueuedTrack>;
    /// Get only the queued track id for the tracks in the queue.
    GetQueuedTrackIds() -> Vec<QueuedTrackId>;

    /// Remove all tracks from the queue and stop playback.
    ClearQueue() -> ();

    /// Load tracks from the database into the queue.
    /// The id of all queued tracks will be returned.
    LoadItem(InsertItem, InsertPosition) -> Vec<QueuedTrackId>;

    /// Load tracks from the database into the queue.
    /// The id of all queued tracks will be returned.
    LoadItems(Vec<InsertItem>, InsertPosition) -> Vec<QueuedTrackId>;

    /// Move tracks already in the queue to a new position.
    MoveTracks(Vec<QueuedTrackId>, InsertPosition) -> ();

    /// Remove tracks from the queue.
    RemoveTracks(Vec<QueuedTrackId>) -> ();

    // ##############
    // ## Dataabse ##
    // ##############

    /// Start a full database update.
    UpdateDatabase() -> JobId;

    /// Update a subset of database providers
    UpdateProviders(Vec<ProviderId>) -> JobId;

    ActiveJobs() -> Vec<JobId>;

    GetProviders() -> Vec<ProviderId>;

    Search(GeneralSearchQuery) -> SearchPage<SearchResult>;
    SearchInsertItems(InsertItemSearchQuery) -> SearchPage<InsertItemSummary>;

    SearchSongs(SongSearchQuery) -> SearchPage<SongSummary>;
    SearchReleases(ReleaseSearchQuery) -> SearchPage<ReleaseSummary>;
    SearchAlbums(AlbumSearchQuery) -> SearchPage<AlbumSummary>;
    SearchArtists(ArtistSearchQuery) -> SearchPage<ArtistSummary>;
    SearchPlaylists(PlaylistSearchQuery) -> SearchPage<PlaylistSummary>;

    GetTrack(TrackId) -> TrackDetails;
    GetTrackGroup(TrackGroupId) -> TrackGroupDetails;
    GetSong(SongId) -> SongDetails;
    GetRelease(ReleaseId) -> ReleaseDetails;
    GetAlbum(AlbumId) -> AlbumDetails;
    GetArtist(ArtistId) -> ArtistDetails;
    GetPlaylist(PlaylistId) -> PlaylistDetails;

    GetTracks(Vec<TrackId>) -> Vec<TrackDetails>;
    GetTrackGroups(Vec<TrackGroupId>) -> Vec<TrackGroupDetails>;
    GetSongs(Vec<SongId>) -> Vec<SongDetails>;
    GetReleases(Vec<ReleaseId>) -> Vec<ReleaseDetails>;
    GetAlbums(Vec<AlbumId>) -> Vec<AlbumDetails>;
    GetArtists(Vec<ArtistId>) -> Vec<ArtistDetails>;
    GetPlaylists(Vec<PlaylistId>) -> Vec<PlaylistDetails>;

    GetSongPreferredTrack(SongId, Option<ProviderId>) -> Option<TrackDetails>;
    GetSongPreferredTracks(Vec<SongId>, Option<ProviderId>) -> Vec<TrackDetails>;
    GetReleasePreferredTrackGroup(ReleaseId, Option<ProviderId>) -> Option<TrackGroupDetails>;
    GetReleasePreferredTrackGroups(Vec<ReleaseId>, Option<ProviderId>) -> Vec<TrackGroupDetails>;
    GetAlbumPreferredTrackGroup(AlbumId, Option<ProviderId>) -> Option<TrackGroupDetails>;
    GetAlbumPreferredTrackGroups(Vec<AlbumId>, Option<ProviderId>) -> Vec<TrackGroupDetails>;

    SetSongPreferredTracks(SongId, Vec<TrackId>) -> ();
    SetReleasePreferredTrackGroups(ReleaseId, Vec<TrackGroupId>) -> ();
    SetAlbumPreferredReleases(AlbumId, Vec<ReleaseId>) -> ();
}
