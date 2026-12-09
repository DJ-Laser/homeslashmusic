use std::{collections::HashMap, io::Write as _};

use hsm_ipc::{
    AlbumOrTrackGroupFilterKey, AlbumOrTrackGroupSearchQuery, ArtistFilterKey, ArtistSearchQuery,
    PlaybackState, SongOrTrackFilterKey, SongOrTrackSearchQuery, client::BatchRequestBuilder,
    requests,
};

use crate::{
    protocol::{
        OneshotMode,
        commands::{CommandContext, CommandDispatchError},
        resposnes::write_queue_track,
    },
    transport::SessionBuilder,
};

pub async fn clearerror(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let _ = ctx.args.fixed_params::<0>()?;

    ctx.session.clear_error();
    Ok(())
}

pub async fn currentsong(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let _ = ctx.args.fixed_params::<0>()?;

    let mut batch = BatchRequestBuilder::new();
    let queue = batch.push(requests::GetQueuedTrackIds);
    let current = batch.push(requests::GetCurrentQueuedTrack);

    let mut res = ctx.session.send(batch.parallel()).await?;
    let queue = res.take(queue)?;
    let current = res.take(current)?;

    if let Some(current) = current
        && let Some(pos) = queue.iter().position(|&id| id == current.id)
    {
        write_queue_track(ctx.writer, pos, &current)?;
    }

    Ok(())
}

pub async fn status(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let _ = ctx.args.fixed_params::<0>()?;

    let mut batch = BatchRequestBuilder::new();
    let volume = batch.push(requests::GetVolume);
    let loop_mode = batch.push(requests::GetLoopMode);
    let single_mode = batch.push(requests::GetSingleMode);
    let shuffle = batch.push(requests::GetShuffle);
    let queue = batch.push(requests::GetQueuedTrackIds);
    let playback_state = batch.push(requests::GetPlaybackState);
    let current = batch.push(requests::GetCurrentQueuedTrack);
    let current_position = batch.push(requests::GetPosition);
    let jobs = batch.push(requests::ActiveJobs);

    let mut res = ctx.session.send(batch.parallel()).await?;
    let volume = res.take(volume)?;
    let loop_mode = res.take(loop_mode)?;
    let single_mode = res.take(single_mode)?;
    let shuffle = res.take(shuffle)?;
    let queue = res.take(queue)?;
    let playback_state = res.take(playback_state)?;
    let current = res.take(current)?;
    let current_position = res.take(current_position)?;
    let jobs = res.take(jobs)?;

    #[expect(
        clippy::cast_possible_truncation,
        reason = "Clamping volume to 0..=100"
    )]
    #[expect(
        clippy::cast_sign_loss,
        reason = "Volume should never be negative, and is clamped"
    )]
    let volume_percent = ((volume * 100.0).round() as u32).clamp(0, 100);

    let repeat = loop_mode != hsm_ipc::LoopMode::Off;
    let single = match single_mode {
        hsm_ipc::SingleMode::Off => OneshotMode::Off,
        hsm_ipc::SingleMode::On => OneshotMode::On,
        hsm_ipc::SingleMode::Once => OneshotMode::Oneshot,
    };

    let state = match playback_state {
        hsm_ipc::PlaybackState::Playing => "play",
        hsm_ipc::PlaybackState::Paused => "pause",
        hsm_ipc::PlaybackState::Stopped => "stop",
    };

    writeln!(ctx.writer, "partition: default")?;
    writeln!(ctx.writer, "volume: {volume_percent}")?;
    writeln!(ctx.writer, "repeat: {}", u8::from(repeat))?;
    writeln!(ctx.writer, "random: {}", u8::from(shuffle))?;
    writeln!(ctx.writer, "single: {single}")?;
    writeln!(ctx.writer, "consume: 0")?;
    writeln!(ctx.writer, "playlist: {}", ctx.session.playlist_version())?;
    writeln!(ctx.writer, "playlistlength: {}", queue.len())?;
    writeln!(ctx.writer, "state: {state}")?;

    if let Some(current) = current
        && let Some(position) = queue.iter().position(|&id| id == current.id)
    {
        writeln!(ctx.writer, "song: {position}")?;
        writeln!(ctx.writer, "songid: {}", current.id)?;

        let next_idx = match (loop_mode, single_mode) {
            // Playback will stop after current if in single mode
            (_, hsm_ipc::SingleMode::On | hsm_ipc::SingleMode::Once) => None,
            (hsm_ipc::LoopMode::Off, hsm_ipc::SingleMode::Off) => Some(position + 1),
            (hsm_ipc::LoopMode::Track, hsm_ipc::SingleMode::Off) => Some(position),
            (hsm_ipc::LoopMode::Queue, hsm_ipc::SingleMode::Off) => {
                Some((position + 1) % queue.len())
            }
        };

        if let Some(next_idx) = next_idx
            && let Some(next) = queue.get(next_idx)
        {
            writeln!(ctx.writer, "nextsong: {next_idx}")?;
            writeln!(ctx.writer, "nextsongid: {next}")?;
        }

        if playback_state != PlaybackState::Stopped {
            writeln!(
                ctx.writer,
                "time: {}:{}",
                current_position.as_secs(),
                current.metadata.length.as_secs()
            )?;
            writeln!(ctx.writer, "elapsed: {:.3}", current_position.as_secs_f64())?;
            writeln!(
                ctx.writer,
                "duration: {:.3}",
                current.metadata.length.as_secs_f64()
            )?;
        }
    }

    if let Some(job) = jobs.iter().min_by_key(|job| job.0) {
        writeln!(ctx.writer, "updating_db: {job}")?;
    }

    if let Some(error) = ctx.session.current_error() {
        writeln!(ctx.writer, "error: {error}")?;
    }

    Ok(())
}

pub async fn stats(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let _ = ctx.args.fixed_params::<0>()?;

    let mut batch = BatchRequestBuilder::new();
    let artists = batch.push(requests::SearchArtists(ArtistSearchQuery {
        filters: HashMap::from([(ArtistFilterKey::Provider, String::new())]),
        limit: Some(0),
        ..Default::default()
    }));
    let albums = batch.push(requests::SearchAlbumsOrTrackGroups(
        AlbumOrTrackGroupSearchQuery {
            filters: HashMap::from([(AlbumOrTrackGroupFilterKey::Provider, String::new())]),
            limit: Some(0),
            ..Default::default()
        },
    ));
    let songs = batch.push(requests::SearchSongsOrTracks(SongOrTrackSearchQuery {
        filters: HashMap::from([(SongOrTrackFilterKey::Provider, String::new())]),
        limit: Some(0),
        ..Default::default()
    }));

    let mut res = ctx.session.send(batch.parallel()).await?;
    let artists = res.take(artists)?;
    let albums = res.take(albums)?;
    let songs = res.take(songs)?;

    writeln!(ctx.writer, "artists: {}", artists.total_count)?;
    writeln!(ctx.writer, "albums: {}", albums.total_count)?;
    writeln!(ctx.writer, "songs: {}", songs.total_count)?;
    writeln!(ctx.writer, "db_playtime: 0")?;
    writeln!(ctx.writer, "uptime: {}", ctx.session.uptime().as_secs())?;
    writeln!(ctx.writer, "db_update: {}", ctx.session.last_db_update())?;
    writeln!(ctx.writer, "playtime: 0")?;

    Ok(())
}
