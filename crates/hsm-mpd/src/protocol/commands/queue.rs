use std::io::Write as _;

use hsm_ipc::{
    InsertItem, InsertItemFilterKey, InsertPosition, QueuedTrackId, Request, SearchPage,
    SearchQuery, SingleRequest, SongOrTrackFilterKey, client::BatchRequestBuilder, requests,
};

use crate::{
    protocol::{
        ack::{CommandError, ErrorKind},
        commands::{CommandContext, CommandDispatchError},
        parse_insert_position,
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
        .send(requests::LoadTracks(position, insert_item))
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
