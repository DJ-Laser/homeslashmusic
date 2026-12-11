use std::{io::Write as _, str::FromStr as _};

use hsm_ipc::{
    InsertItem, InsertItemFilterKey, InsertPosition, QueuedTrackId, Request, SearchPage,
    SearchQuery, SingleRequest, SongOrTrackFilterKey, client::BatchRequestBuilder, requests,
};

use crate::{
    protocol::{
        SongRange,
        ack::{CommandError, ErrorKind},
        commands::{CommandContext, CommandDispatchError},
        parse_insert_position, parse_unsigned_int,
    },
    transport::SessionBuilder,
};

async fn add_impl<Q, R, F>(
    ctx: &mut CommandContext<'_, impl SessionBuilder>,
    map_query: F,
    provider_filter: Q::FilterKey,
    not_found_error: &'static str,
) -> Result<Vec<QueuedTrackId>, CommandDispatchError>
where
    Q: SearchQuery<Output: Into<InsertItem>>,
    R: SingleRequest,
    R: Request<Response = SearchPage<Q::Output>>,
    F: FnOnce(Q) -> R,
{
    let params = ctx.args.params(1..=2)?;
    let search_request = |path: &str| {
        map_query(
            Q::new(path.into())
                .with_filter(provider_filter, String::new())
                .with_limit(Some(1)),
        )
    };

    let (position, insert_item) = match params.as_slice() {
        [path, position] => {
            let mut batch = BatchRequestBuilder::new();
            let queue = batch.push(requests::GetQueuedTrackIds);
            let current_track = batch.push(requests::GetCurrentQueuedTrackId);
            let search = batch.push(search_request(path));

            let mut res = ctx.session.send(batch.parallel()).await?;
            let queue = res.take(queue)?;
            let current_track = res.take(current_track)?;

            let position = parse_insert_position(position, &queue, current_track)?;
            let mut search = res.take(search)?;

            (position, search.items.pop().map(Into::into))
        }
        [path] => {
            let mut search = ctx.session.send(search_request(path)).await?;

            (InsertPosition::End, search.items.pop().map(Into::into))
        }
        [..] => unreachable!(),
    };

    let Some(insert_item) = insert_item else {
        return Err(CommandError {
            kind: ErrorKind::NoExist,
            message: not_found_error.into(),
        }
        .into());
    };

    let track_ids = ctx
        .session
        .send(requests::LoadTracks(insert_item, position))
        .await?;

    Ok(track_ids)
}

pub async fn add(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    add_impl(
        &mut ctx,
        requests::SearchInsertItems,
        InsertItemFilterKey::Provider,
        "No such directory",
    )
    .await?;

    Ok(())
}

pub async fn addid(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let ids = add_impl(
        &mut ctx,
        requests::SearchSongsOrTracks,
        SongOrTrackFilterKey::Provider,
        "No such song",
    )
    .await?;

    let Some(first_id) = ids.first() else {
        return Err(CommandError {
            kind: ErrorKind::NoExist,
            message: "No such song".into(),
        }
        .into());
    };

    writeln!(ctx.writer, "Id: {first_id}")?;

    Ok(())
}

pub async fn clear(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [] = ctx.args.fixed_params()?;

    ctx.session.send(requests::ClearQueue).await?;

    Ok(())
}

pub async fn delete(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [songs] = ctx.args.fixed_params()?;
    let mut songs = SongRange::from_str(songs)?;

    if songs.is_empty() {
        return Ok(());
    }

    let queue = ctx.session.send(requests::GetQueuedTrackIds).await?;

    if songs.is_open_ended() {
        if songs.start() > queue.len() {
            return Err(CommandError {
                kind: ErrorKind::Arg,
                message: format!("Bad song index: {}", songs.start()),
            }
            .into());
        }

        songs.set_end(queue.len());
    } else if songs.end() > queue.len() {
        return Err(CommandError {
            kind: ErrorKind::Arg,
            message: format!("Bad song index: {}", songs.end()),
        }
        .into());
    }

    ctx.session
        .send(requests::RemoveTracks(queue[songs.into_inner()].to_vec()))
        .await?;

    Ok(())
}

pub async fn deleteid(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [id] = ctx.args.fixed_params()?;
    let id = QueuedTrackId(parse_unsigned_int(id)?.into());

    ctx.session.send(requests::RemoveTracks(vec![id])).await?;

    Ok(())
}

async fn move_impl(
    ctx: &mut CommandContext<'_, impl SessionBuilder>,
    get_tracks: impl FnOnce(&[QueuedTrackId]) -> Result<Vec<QueuedTrackId>, CommandDispatchError>,
    position: &str,
) -> Result<(), CommandDispatchError> {
    let mut batch = BatchRequestBuilder::new();
    let queue = batch.push(requests::GetQueuedTrackIds);
    let current_track = batch.push(requests::GetCurrentQueuedTrackId);

    let mut res = ctx.session.send(batch.parallel()).await?;
    let queue = res.take(queue)?;
    let current_track = res.take(current_track)?;

    let position = parse_insert_position(position, &queue, current_track)?;

    ctx.session
        .send(requests::MoveTracks(get_tracks(&queue)?, position))
        .await?;

    Ok(())
}

pub async fn r#move(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [songs, position] = ctx.args.fixed_params()?;
    let songs = SongRange::from_str(songs)?;

    if songs.is_empty() {
        return Ok(());
    }

    move_impl(
        &mut ctx,
        |queue| {
            if songs.is_open_ended() {
                return Err(CommandError {
                    kind: ErrorKind::Arg,
                    message: "Open-ended range not supported".into(),
                }
                .into());
            }

            if songs.end() > queue.len() {
                return Err(CommandError {
                    kind: ErrorKind::Arg,
                    message: format!("Bad song index: {}", songs.end()),
                }
                .into());
            }

            Ok(queue[songs.into_inner()].to_vec())
        },
        position,
    )
    .await?;

    Ok(())
}

pub async fn moveid(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [id, position] = ctx.args.fixed_params()?;
    let id = QueuedTrackId(parse_unsigned_int(id)?.into());

    move_impl(&mut ctx, |_| Ok(vec![id]), position).await?;

    Ok(())
}
