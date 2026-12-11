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
        parse_filter_expression, parse_insert_position, parse_time_range, parse_unsigned_int,
        parse_unsigned_int_max,
        resposnes::{write_queue_track, write_queue_track_file},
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

            let position = parse_insert_position(position, &queue, current_track, None)?;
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

fn resolve_queue_range<T>(
    queue: &[T],
    songs: &SongRange,
    allow_open_ended: bool,
) -> Result<(usize, usize), CommandDispatchError> {
    if !allow_open_ended && songs.is_open_ended() {
        return Err(CommandError {
            kind: ErrorKind::Arg,
            message: "Open-ended range not supported".into(),
        }
        .into());
    }

    if songs.start() > queue.len() {
        return Err(CommandError {
            kind: ErrorKind::Arg,
            message: format!("Bad song index: {}", songs.start()),
        }
        .into());
    }

    if songs.is_open_ended() {
        return Ok((songs.start(), queue.len()));
    } else if songs.end() > queue.len() {
        return Err(CommandError {
            kind: ErrorKind::Arg,
            message: format!("Bad song index: {}", songs.end()),
        }
        .into());
    }

    Ok((songs.start(), songs.end()))
}

pub async fn delete(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [songs] = ctx.args.fixed_params()?;
    let songs = SongRange::from_str(songs)?;

    if songs.is_empty() {
        return Ok(());
    }

    let queue = ctx.session.send(requests::GetQueuedTrackIds).await?;

    let (start, end) = resolve_queue_range(&queue, &songs, true)?;

    ctx.session
        .send(requests::RemoveTracks(queue[start..end].to_vec()))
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

    let move_ids = get_tracks(&queue)?;
    let position = parse_insert_position(position, &queue, current_track, Some(&move_ids))?;

    ctx.session
        .send(requests::MoveTracks(move_ids, position))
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
            let (start, end) = resolve_queue_range(queue, &songs, false)?;

            Ok(queue[start..end].to_vec())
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

pub async fn playlist(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [] = ctx.args.fixed_params()?;

    let queue = ctx.session.send(requests::GetQueuedTracks).await?;

    for (pos, track) in queue.iter().enumerate() {
        write!(ctx.writer, "{pos}:")?;
        write_queue_track_file(ctx.writer, track)?;
    }

    Ok(())
}

pub async fn playlistid(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let params = ctx.args.params(0..=1)?;
    let target_id = params
        .first()
        .map(|s| parse_unsigned_int(s).map(|id| QueuedTrackId(id.into())))
        .transpose()?;

    let queue = ctx.session.send(requests::GetQueuedTracks).await?;

    if let Some(target_id) = target_id {
        let Some((pos, track)) = queue.iter().enumerate().find(|(_, t)| t.id == target_id) else {
            return Err(CommandError {
                kind: ErrorKind::NoExist,
                message: format!("No such song: {target_id}"),
            }
            .into());
        };

        write_queue_track(ctx.writer, pos, track)?;
    } else {
        for (pos, track) in queue.iter().enumerate() {
            write_queue_track(ctx.writer, pos, track)?;
        }
    }

    Ok(())
}

pub async fn playlistinfo(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let params = ctx.args.params(0..=1)?;
    let songs = params.first().map(|s| SongRange::from_str(s)).transpose()?;

    let queue = ctx.session.send(requests::GetQueuedTracks).await?;

    if let Some(songs) = songs {
        let (start, end) = resolve_queue_range(&queue, &songs, true)?;

        for (offset, track) in queue[start..end].iter().enumerate() {
            write_queue_track(ctx.writer, start + offset, track)?;
        }
    } else {
        for (pos, track) in queue.iter().enumerate() {
            write_queue_track(ctx.writer, pos, track)?;
        }
    }

    Ok(())
}

async fn playlist_search_impl(
    ctx: &mut CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let params = ctx.args.params(1..=5)?;
    let _ = parse_filter_expression(params[0])?;

    let mut rest = &params[1..];
    if let ["sort", sort_tag, remaining @ ..] = rest {
        if sort_tag.is_empty() {
            return Err(CommandError {
                kind: ErrorKind::Arg,
                message: "Unknown sort tag".into(),
            }
            .into());
        }
        rest = remaining;
    }

    match rest {
        [] => {}
        ["window", range] => {
            let _ = SongRange::from_str(range)?;
        }
        _ => {
            return Err(CommandError {
                kind: ErrorKind::Arg,
                message: "Unknown filter type".into(),
            }
            .into());
        }
    }

    // Intentional no-op until filter evaluation is implemented
    Ok(())
}

pub async fn playlistfind(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    playlist_search_impl(&mut ctx).await?;

    Ok(())
}

pub async fn playlistsearch(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    playlist_search_impl(&mut ctx).await?;

    Ok(())
}

async fn plchanges_impl<R, T>(
    ctx: &mut CommandContext<'_, impl SessionBuilder>,
    request: R,
    write_track: impl Fn(&mut Vec<u8>, usize, &T) -> Result<(), CommandDispatchError>,
) -> Result<(), CommandDispatchError>
where
    R: Request<Response = Vec<T>>,
{
    let params = ctx.args.params(1..=2)?;
    let version = parse_unsigned_int(params[0])?;
    let songs = params.get(1).map(|s| SongRange::from_str(s)).transpose()?;

    if version == ctx.session.playlist_version() {
        return Ok(());
    }

    let queue = ctx.session.send(request).await?;
    let (start, end) = if let Some(songs) = songs {
        resolve_queue_range(&queue, &songs, true)?
    } else {
        (0, queue.len())
    };

    for (offset, item) in queue[start..end].iter().enumerate() {
        write_track(ctx.writer, start + offset, item)?;
    }

    Ok(())
}

pub async fn plchanges(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    plchanges_impl(&mut ctx, requests::GetQueuedTracks, |writer, pos, track| {
        write_queue_track(writer, pos, track)?;

        Ok(())
    })
    .await?;

    Ok(())
}

pub async fn plchangesposid(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    plchanges_impl(&mut ctx, requests::GetQueuedTrackIds, |writer, pos, id| {
        writeln!(writer, "cpos: {pos}")?;
        writeln!(writer, "Id: {id}")?;

        Ok(())
    })
    .await?;

    Ok(())
}

pub async fn prio(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let params = ctx.args.params(2..)?;
    let _ = parse_unsigned_int_max(params[0], 255)?;

    let queue = ctx.session.send(requests::GetQueuedTrackIds).await?;

    for songs in &params[1..] {
        let songs = SongRange::from_str(songs)?;

        let _ = resolve_queue_range(&queue, &songs, true)?;
    }

    // Intentional no-op
    Ok(())
}

pub async fn prioid(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let params = ctx.args.params(2..)?;
    let _ = parse_unsigned_int_max(params[0], 255)?;

    let queue = ctx.session.send(requests::GetQueuedTrackIds).await?;

    for id in &params[1..] {
        let id = QueuedTrackId(parse_unsigned_int(id)?.into());

        if !queue.contains(&id) {
            return Err(CommandError {
                kind: ErrorKind::NoExist,
                message: format!("No such song: {id}"),
            }
            .into());
        }
    }

    // Intentional no-op
    Ok(())
}

pub async fn rangeid(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [id, range] = ctx.args.fixed_params()?;
    let id = QueuedTrackId(parse_unsigned_int(id)?.into());
    let _ = parse_time_range(range)?;

    let queue = ctx.session.send(requests::GetQueuedTrackIds).await?;

    if !queue.contains(&id) {
        return Err(CommandError {
            kind: ErrorKind::NoExist,
            message: format!("No such song: {id}"),
        }
        .into());
    }

    // Intentional no-op
    Ok(())
}

pub async fn shuffle(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let params = ctx.args.params(0..=1)?;

    // Parse a valid range if provided, even though it will be ignored
    if let Some(songs) = params.first() {
        let songs = SongRange::from_str(songs)?;
        let queue = ctx.session.send(requests::GetQueuedTrackIds).await?;
        let _ = resolve_queue_range(&queue, &songs, true)?;
    }

    // "Shuffle" the whole queue by rebuilding the shuffle indicies
    let mut batch = BatchRequestBuilder::new();
    batch.push(requests::SetShuffle(false));
    batch.push(requests::SetShuffle(true));

    ctx.session.send(batch.sequential()).await?.remaining_ok()?;

    Ok(())
}

async fn swap_impl(
    ctx: &mut CommandContext<'_, impl SessionBuilder>,
    queue: &[QueuedTrackId],
    pos_a: usize,
    pos_b: usize,
) -> Result<(), CommandDispatchError> {
    if pos_a == pos_b {
        return Ok(());
    }

    let (pos_a, pos_b) = if pos_a < pos_b {
        (pos_a, pos_b)
    } else {
        (pos_b, pos_a)
    };

    let id_a = queue[pos_a];
    let id_b = queue[pos_b];

    if pos_b == pos_a + 1 {
        ctx.session
            .send(requests::MoveTracks(
                vec![id_b],
                InsertPosition::Before(id_a),
            ))
            .await?;
    } else {
        let mut batch = BatchRequestBuilder::new();
        batch.push(requests::MoveTracks(
            vec![id_b],
            InsertPosition::Before(id_a),
        ));
        batch.push(requests::MoveTracks(
            vec![id_a],
            InsertPosition::After(queue[pos_b - 1]),
        ));

        ctx.session.send(batch.sequential()).await?.remaining_ok()?;
    }

    Ok(())
}

pub async fn swap(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [song_a, song_b] = ctx.args.fixed_params()?;
    let pos_a = parse_unsigned_int(song_a)? as usize;
    let pos_b = parse_unsigned_int(song_b)? as usize;

    let queue = ctx.session.send(requests::GetQueuedTrackIds).await?;

    if pos_a >= queue.len() {
        return Err(CommandError {
            kind: ErrorKind::Arg,
            message: format!("Bad song index: {pos_a}"),
        }
        .into());
    }

    if pos_b >= queue.len() {
        return Err(CommandError {
            kind: ErrorKind::Arg,
            message: format!("Bad song index: {pos_b}"),
        }
        .into());
    }

    swap_impl(&mut ctx, &queue, pos_a, pos_b).await
}

pub async fn swapid(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [id_a, id_b] = ctx.args.fixed_params()?;
    let id_a = QueuedTrackId(parse_unsigned_int(id_a)?.into());
    let id_b = QueuedTrackId(parse_unsigned_int(id_b)?.into());

    let queue = ctx.session.send(requests::GetQueuedTrackIds).await?;

    let Some(pos_a) = queue.iter().position(|&id| id == id_a) else {
        return Err(CommandError {
            kind: ErrorKind::NoExist,
            message: format!("No such song: {id_a}"),
        }
        .into());
    };

    let Some(pos_b) = queue.iter().position(|&id| id == id_b) else {
        return Err(CommandError {
            kind: ErrorKind::NoExist,
            message: format!("No such song: {id_b}"),
        }
        .into());
    };

    swap_impl(&mut ctx, &queue, pos_a, pos_b).await
}

async fn tag_id_impl(
    ctx: &mut CommandContext<'_, impl SessionBuilder>,
    id: &str,
) -> Result<(), CommandDispatchError> {
    let id = QueuedTrackId(parse_unsigned_int(id)?.into());

    let queue = ctx.session.send(requests::GetQueuedTrackIds).await?;
    if !queue.contains(&id) {
        return Err(CommandError {
            kind: ErrorKind::NoExist,
            message: format!("No such song: {id}"),
        }
        .into());
    }

    Ok(())
}

pub async fn addtagid(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [id, _tag, _value] = ctx.args.fixed_params()?;

    tag_id_impl(&mut ctx, id).await?;

    // Intentional no-op
    Ok(())
}

pub async fn cleartagid(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let params = ctx.args.params(1..=2)?;

    tag_id_impl(&mut ctx, params[0]).await?;

    // Intentional no-op
    Ok(())
}
