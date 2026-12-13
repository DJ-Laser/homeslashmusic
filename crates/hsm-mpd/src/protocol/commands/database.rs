use std::{io::Write as _, str::FromStr as _};

use hsm_ipc::{client::BatchRequestBuilder, requests};

use crate::{
    protocol::{
        TagType,
        ack::{
            CommandError, ErrorKind, no_such_directory, no_such_song, stored_playlists_disabled,
        },
        args::{
            parse_filter_args, parse_filter_group, parse_filter_position, parse_filter_sort,
            parse_filter_window, parse_unsigned_int,
        },
        commands::{CommandContext, CommandDispatchError},
        filters::FilterOp,
    },
    transport::SessionBuilder,
};

pub async fn albumart(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [_uri, offset] = ctx.args.fixed_params()?;
    let _ = parse_unsigned_int(offset)?;

    Err(no_such_song().into())
}

pub async fn readpicture(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [_uri, offset] = ctx.args.fixed_params()?;
    let _ = parse_unsigned_int(offset)?;

    Err(no_such_song().into())
}

pub async fn readcomments(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [_uri] = ctx.args.fixed_params()?;

    Err(no_such_song().into())
}

async fn count_impl(
    ctx: &mut CommandContext<'_, impl SessionBuilder>,
    default_op: FilterOp,
) -> Result<(), CommandDispatchError> {
    let mut params = ctx.args.params(1..)?;
    let group = if params.len() >= 3 {
        parse_filter_group(&mut params)?
    } else {
        None
    };
    let _filter = parse_filter_args(&mut params, default_op)?;

    if group.is_none() {
        writeln!(ctx.writer, "songs: 0")?;
        writeln!(ctx.writer, "playtime: 0")?;
    }

    Ok(())
}

pub async fn count(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    count_impl(&mut ctx, FilterOp::Eq).await
}

pub async fn searchcount(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    count_impl(&mut ctx, FilterOp::Contains).await
}

async fn search_impl(
    ctx: &mut CommandContext<'_, impl SessionBuilder>,
    default_op: FilterOp,
) -> Result<(), CommandDispatchError> {
    let mut params = ctx.args.params(1..)?;
    let _window = if params.len() >= 3 {
        parse_filter_window(&mut params)?
    } else {
        None
    };
    let _sort = if params.len() >= 3 {
        parse_filter_sort(&mut params)?
    } else {
        None
    };
    let _filter = parse_filter_args(&mut params, default_op)?;

    Ok(())
}

pub async fn find(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    search_impl(&mut ctx, FilterOp::Eq).await
}

pub async fn search(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    search_impl(&mut ctx, FilterOp::Contains).await
}

async fn search_add_impl(
    ctx: &mut CommandContext<'_, impl SessionBuilder>,
    default_op: FilterOp,
) -> Result<(), CommandDispatchError> {
    let mut params = ctx.args.params(1..)?;

    let mut batch = BatchRequestBuilder::new();
    let queue = batch.push(requests::GetQueuedTrackIds);
    let current_track = batch.push(requests::GetCurrentQueuedTrackId);

    let mut res = ctx.session.send(batch.parallel()).await?;
    let queue = res.take(queue)?;
    let current_track = res.take(current_track)?;

    let _position = if params.len() >= 3 {
        parse_filter_position(&mut params, &queue, current_track)?
    } else {
        None
    };
    let _window = if params.len() >= 3 {
        parse_filter_window(&mut params)?
    } else {
        None
    };
    let _sort = if params.len() >= 3 {
        parse_filter_sort(&mut params)?
    } else {
        None
    };
    let _filter = parse_filter_args(&mut params, default_op)?;

    Ok(())
}

pub async fn findadd(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    search_add_impl(&mut ctx, FilterOp::Eq).await
}

pub async fn searchadd(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    search_add_impl(&mut ctx, FilterOp::Contains).await
}

pub async fn searchaddpl(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let mut params = ctx.args.params(2..)?;
    let _name = params.remove(0);

    let _position = if params.len() >= 3 {
        parse_filter_position(&mut params, &[], None)?
    } else {
        None
    };
    let _window = if params.len() >= 3 {
        parse_filter_window(&mut params)?
    } else {
        None
    };
    let _sort = if params.len() >= 3 {
        parse_filter_sort(&mut params)?
    } else {
        None
    };
    let _filter = parse_filter_args(&mut params, FilterOp::Contains)?;

    Err(stored_playlists_disabled().into())
}

pub async fn list(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let mut params = ctx.args.params(1..)?;
    let list_type = params.remove(0);

    // Validate TYPE: any valid TagType, or deprecated "file"
    let is_valid_type =
        list_type.eq_ignore_ascii_case("file") || TagType::from_str(list_type).is_ok();
    if !is_valid_type {
        return Err(CommandError {
            kind: ErrorKind::Arg,
            message: format!("Unknown tag type: {list_type}"),
        }
        .into());
    }

    let _window = if params.len() >= 2 {
        parse_filter_window(&mut params)?
    } else {
        None
    };

    // MPD allows repeated `group {GROUPTYPE}` modifiers
    let mut groups = Vec::new();
    while params.len() >= 2 {
        let Some(group) = parse_filter_group(&mut params)? else {
            break;
        };
        groups.push(group);
    }

    // Filter is optional in `list`
    if !params.is_empty() {
        let _filter = parse_filter_args(&mut params, FilterOp::Eq)?;
    }

    Ok(())
}

pub async fn listall(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let params = ctx.args.params(0..=1)?;
    match params.first().map(|s| s.trim_matches('/')) {
        None | Some("") => Ok(()),
        Some(_) => Err(no_such_directory().into()),
    }
}

pub async fn listallinfo(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let params = ctx.args.params(0..=1)?;
    match params.first().map(|s| s.trim_matches('/')) {
        None | Some("") => Ok(()),
        Some(_) => Err(no_such_directory().into()),
    }
}

pub async fn listfiles(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let params = ctx.args.params(0..=1)?;
    match params.first().map(|s| s.trim_matches('/')) {
        None | Some("") => Ok(()),
        Some(_) => Err(no_such_directory().into()),
    }
}

pub async fn lsinfo(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let params = ctx.args.params(0..=1)?;
    match params.first().map(|s| s.trim_matches('/')) {
        None | Some("") => Ok(()),
        Some(_) => Err(no_such_directory().into()),
    }
}

async fn update_impl(
    ctx: &mut CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let _params = ctx.args.params(0..=1)?;

    writeln!(ctx.writer, "updating_db: 1")?;

    Ok(())
}

pub async fn update(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    update_impl(&mut ctx).await
}

pub async fn rescan(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    update_impl(&mut ctx).await
}
