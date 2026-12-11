use std::time::Duration;

use hsm_ipc::{
    PlaybackState, QueuedTrackId, SeekOffset, SeekPosition, client::BatchRequestBuilder, requests,
};

use crate::{
    protocol::{
        ack::{CommandError, ErrorKind},
        args::{parse_bool, parse_non_negative_duration, parse_seek_position, parse_unsigned_int},
        commands::{CommandContext, CommandDispatchError},
    },
    session::{NonFatalSessionError, SessionError},
    transport::SessionBuilder,
};

pub async fn next(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [] = ctx.args.fixed_params()?;

    ctx.session.send(requests::GoToNextTrack).await?;
    Ok(())
}

pub async fn previous(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [] = ctx.args.fixed_params()?;

    ctx.session.send(requests::GoToPreviousTrack).await?;
    Ok(())
}

pub async fn stop(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [] = ctx.args.fixed_params()?;

    ctx.session.send(requests::StopPlayback).await?;
    Ok(())
}

pub async fn pause(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let params = ctx.args.params(0..=1)?;

    match params.as_slice() {
        [state_str] => {
            let should_pause = parse_bool(state_str)?;
            if should_pause {
                ctx.session.send(requests::Pause).await?;
            } else {
                ctx.session.send(requests::Play).await?;
            }
        }
        [] => {
            // Toggle pause/play and leave player if stopped
            let state = ctx.session.send(requests::GetPlaybackState).await?;
            match state {
                PlaybackState::Playing => {
                    ctx.session.send(requests::Pause).await?;
                }
                PlaybackState::Paused => {
                    ctx.session.send(requests::Play).await?;
                }
                PlaybackState::Stopped => {}
            }
        }
        [..] => unreachable!(),
    }

    Ok(())
}

pub async fn play(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let mut params = ctx.args.params(0..=1)?;

    let Some(pos) = params.pop() else {
        // No arguments means start playing at current position
        ctx.session.send(requests::Play).await?;
        return Ok(());
    };

    // MPD treats `play -1` as "start playing current/first track without jumping"
    if pos == "-1" {
        ctx.session.send(requests::Play).await?;
        return Ok(());
    }

    let pos = parse_unsigned_int(pos)?;

    let mut batch = BatchRequestBuilder::new();
    let jump = batch.push(requests::GoToQueueIndex(pos.into()));
    let play = batch.push(requests::Play);

    let mut res = ctx.session.send(batch.sequential()).await?;
    let found = match res.take(jump).map_err(SessionError::from) {
        Ok(()) => {
            res.take(play)?;
            true
        }
        Err(error) => match error.kind() {
            Some(NonFatalSessionError::NotFound) => false,
            _ => return Err(error.into()),
        },
    };

    if !found {
        return Err(CommandError {
            kind: ErrorKind::Arg,
            message: format!("Bad song index: {pos}"),
        }
        .into());
    }

    Ok(())
}

pub async fn playid(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let params = ctx.args.params(0..=1)?;

    match params.as_slice() {
        [] => {
            ctx.session.send(requests::Play).await?;
        }
        [pos] => {
            // MPD treats `playid -1` as "start playing current/first track without jumping"
            if *pos == "-1" {
                ctx.session.send(requests::Play).await?;
                return Ok(());
            }
            let track_id = QueuedTrackId(parse_unsigned_int(pos)?.into());

            let mut batch = BatchRequestBuilder::new();
            let jump = batch.push(requests::GoToTrack(track_id));
            let play = batch.push(requests::Play);

            let mut res = ctx.session.send(batch.sequential()).await?;
            let found = match res.take(jump).map_err(SessionError::from) {
                Ok(()) => {
                    res.take(play)?;
                    true
                }
                Err(error) => match error.kind() {
                    Some(NonFatalSessionError::NotFound) => false,
                    _ => return Err(error.into()),
                },
            };

            if !found {
                return Err(CommandError {
                    kind: ErrorKind::NoExist,
                    message: format!("No such song: {pos}"),
                }
                .into());
            }
        }
        _ => unreachable!(),
    }

    Ok(())
}

async fn play_and_seek_track(
    ctx: &mut CommandContext<'_, impl SessionBuilder>,
    track_id: QueuedTrackId,
    time: Duration,
) -> Result<bool, CommandDispatchError> {
    let mut batch = BatchRequestBuilder::new();
    let jump = batch.push(requests::GoToTrack(track_id));
    let play = batch.push(requests::Play);
    let seek = batch.push(requests::SeekTo(track_id, time));

    let mut res = ctx.session.send(batch.sequential()).await?;
    match res.take(jump).map_err(SessionError::from) {
        Ok(()) => {
            res.take(play)?;
            res.take(seek)?;
            Ok(true)
        }
        Err(error) => match error.kind() {
            Some(NonFatalSessionError::NotFound) => Ok(false),
            _ => Err(error.into()),
        },
    }
}

pub async fn seek(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [pos, time] = ctx.args.fixed_params()?;
    let pos = parse_unsigned_int(pos)? as usize;
    let time = parse_non_negative_duration(time)?;

    let mut batch = BatchRequestBuilder::new();
    let queue = batch.push(requests::GetQueuedTrackIds);
    let state = batch.push(requests::GetPlaybackState);

    let mut res = ctx.session.send(batch.parallel()).await?;
    let queue = res.take(queue)?;
    let state = res.take(state)?;

    if state == PlaybackState::Stopped {
        return Err(CommandError {
            kind: ErrorKind::PlayerSync,
            message: "Not playing".into(),
        }
        .into());
    }

    let Some(&track_id) = queue.get(pos) else {
        return Err(CommandError {
            kind: ErrorKind::Arg,
            message: format!("Bad song index: {pos}"),
        }
        .into());
    };

    if !play_and_seek_track(&mut ctx, track_id, time).await? {
        return Err(CommandError {
            kind: ErrorKind::Arg,
            message: format!("Bad song index: {pos}"),
        }
        .into());
    }

    Ok(())
}

pub async fn seekid(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [track_id, time] = ctx.args.fixed_params()?;
    let track_id = QueuedTrackId(parse_unsigned_int(track_id)?.into());
    let time = parse_non_negative_duration(time)?;

    let state = ctx.session.send(requests::GetPlaybackState).await?;

    if state == PlaybackState::Stopped {
        return Err(CommandError {
            kind: ErrorKind::PlayerSync,
            message: "Not playing".into(),
        }
        .into());
    }

    if !play_and_seek_track(&mut ctx, track_id, time).await? {
        return Err(CommandError {
            kind: ErrorKind::NoExist,
            message: format!("No such song: {track_id}"),
        }
        .into());
    }

    Ok(())
}

pub async fn seekcur(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [time] = ctx.args.fixed_params()?;

    let state = ctx.session.send(requests::GetPlaybackState).await?;

    if state == PlaybackState::Stopped {
        return Err(CommandError {
            kind: ErrorKind::PlayerSync,
            message: "Not playing".into(),
        }
        .into());
    }

    match parse_seek_position(time)? {
        SeekPosition::Forward(d) => {
            ctx.session
                .send(requests::SeekCurrent(SeekOffset::Forward(d)))
                .await?;
        }
        SeekPosition::Backward(d) => {
            ctx.session
                .send(requests::SeekCurrent(SeekOffset::Backward(d)))
                .await?;
        }
        SeekPosition::To(position) => {
            let Some(current_id) = ctx.session.send(requests::GetCurrentQueuedTrackId).await?
            else {
                return Err(CommandError {
                    kind: ErrorKind::PlayerSync,
                    message: "Not playing".into(),
                }
                .into());
            };

            ctx.session
                .send(requests::SeekTo(current_id, position))
                .await?;
        }
    }

    Ok(())
}
