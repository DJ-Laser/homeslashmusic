use std::{
    io::{self, Write as _},
    ops::ControlFlow,
    str::FromStr as _,
};

use hsm_ipc::{client::BatchRequestBuilder, requests};

use crate::{
    protocol::{
        TagType, VirtualFsAudioFile,
        ack::{CommandError, ErrorKind},
        args::{
            parse_filter_args, parse_filter_group, parse_filter_position, parse_filter_sort,
            parse_filter_window, parse_unsigned_int,
        },
        commands::{CommandContext, CommandDispatchError},
        filters::FilterOp,
        virtual_fs::VirtualFsRef,
    },
    transport::SessionBuilder,
};

pub async fn albumart(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [_uri, _offset] = ctx.args.fixed_params()?;

    Err(CommandError::new(ErrorKind::NoExist, "No file exists").into())
}

pub async fn readpicture(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [uri, offset] = ctx.args.fixed_params()?;
    let _file = ctx
        .session
        .get_fs()
        .lookup_file(uri, CommandError::no_such_song);
    let _offset = parse_unsigned_int(offset)?;

    Ok(())
}

pub async fn readcomments(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [_uri] = ctx.args.fixed_params()?;

    Err(CommandError::no_such_song().into())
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

    Err(CommandError::stored_playlists_disabled().into())
}

pub async fn list(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let mut params = ctx.args.params(1..)?;
    let list_type = params.remove(0);

    // Validate TYPE: any valid TagType, or deprecated "file"
    if !list_type.eq_ignore_ascii_case("file") {
        let _ = TagType::from_str(list_type)?;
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

fn list_impl(
    ctx: &mut CommandContext<'_, impl SessionBuilder>,
    direct_children_only: bool,
    prep_fn: Option<impl FnMut(VirtualFsRef<'_>)>,
    mut write_fn: impl FnMut(&mut Vec<u8>, &str, VirtualFsRef<'_>) -> io::Result<()>,
) -> Result<(), CommandDispatchError> {
    let params = ctx.args.params(0..=1)?;
    let uri = params.first().map_or("/", |uri| uri);

    let fs = ctx.session.get_fs();
    let node = fs.lookup_path(uri, CommandError::no_such_directory)?;

    if let Some(mut prep_fn) = prep_fn {
        if direct_children_only {
            let VirtualFsRef::Directory(_) = node else {
                return Err(CommandError::no_such_directory().into());
            };

            node.for_each_direct(prep_fn);
        } else {
            node.for_each_recursive(&mut prep_fn);
        }
    }

    let write_fn = |path: &str, node| {
        write_fn(ctx.writer, path, node)
            .map_or_else(ControlFlow::Break, |()| ControlFlow::Continue(()))
    };

    if direct_children_only {
        let VirtualFsRef::Directory(_) = node else {
            return Err(CommandError::no_such_directory().into());
        };

        node.for_direct_children_with_path(uri, write_fn)
            .continue_ok()?;
    } else {
        node.for_each_with_path(uri, write_fn).continue_ok()?;
    }

    Ok(())
}

async fn list_dir_impl(
    ctx: &mut CommandContext<'_, impl SessionBuilder>,
    direct_children_only: bool,
) -> Result<(), CommandDispatchError> {
    list_impl(
        ctx,
        direct_children_only,
        None::<fn(VirtualFsRef<'_>)>,
        |writer, path, node| match node {
            VirtualFsRef::AudioFile(_) => writeln!(writer, "file: {path}"),
            VirtualFsRef::Directory(_) => writeln!(writer, "directory: {path}"),
            VirtualFsRef::PlaylistFile(_) => Ok(()),
        },
    )?;

    Ok(())
}

async fn list_metadata_impl(
    ctx: &mut CommandContext<'_, impl SessionBuilder>,
    direct_children_only: bool,
) -> Result<(), CommandDispatchError> {
    let mut song_ids = Vec::new();
    let mut track_ids = Vec::new();

    list_impl(
        ctx,
        direct_children_only,
        Some(|node: VirtualFsRef<'_>| match node {
            VirtualFsRef::AudioFile(VirtualFsAudioFile::Song(id)) => {
                song_ids.push(id);
            }
            VirtualFsRef::AudioFile(VirtualFsAudioFile::Track(id)) => {
                track_ids.push(id);
            }

            _ => {}
        }),
        |writer, path, node| match node {
            VirtualFsRef::AudioFile(_) => writeln!(writer, "file: {path}"),
            VirtualFsRef::Directory(_) => writeln!(writer, "directory: {path}"),
            VirtualFsRef::PlaylistFile(_) => writeln!(writer, "playlist: {path}"),
        },
    )?;

    Ok(())
}

pub async fn lsinfo(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    list_metadata_impl(&mut ctx, false).await
}

pub async fn listall(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    list_dir_impl(&mut ctx, false).await
}

pub async fn listallinfo(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    list_metadata_impl(&mut ctx, true).await
}

pub async fn listfiles(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    list_dir_impl(&mut ctx, true).await
}

async fn update_impl(
    ctx: &mut CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let _params = ctx.args.params(0..=1)?;

    let job_id = ctx.session.send(requests::UpdateDatabase).await?;

    writeln!(ctx.writer, "updating_db: {job_id}")?;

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
