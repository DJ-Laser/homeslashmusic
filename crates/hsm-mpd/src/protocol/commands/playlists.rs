use std::str::FromStr as _;

use crate::{
    protocol::{
        ack::CommandError,
        args::{SongRange, parse_filter_args, parse_filter_window, parse_unsigned_int},
        commands::{CommandContext, CommandDispatchError},
        filters::FilterOp,
    },
    transport::SessionBuilder,
};

pub async fn listplaylist(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let params = ctx.args.params(1..=2)?;
    if let Some(range) = params.get(1) {
        let _ = SongRange::from_str(range)?;
    }

    Err(CommandError::no_such_playlist().into())
}

pub async fn listplaylistinfo(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let params = ctx.args.params(1..=2)?;
    if let Some(range) = params.get(1) {
        let _ = SongRange::from_str(range)?;
    }

    Err(CommandError::no_such_playlist().into())
}

pub async fn searchplaylist(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let mut params = ctx.args.params(2..)?;
    let _name = params.remove(0);
    let _window = parse_filter_window(&mut params)?;
    let _filter = parse_filter_args(&mut params, FilterOp::Contains)?;

    Err(CommandError::no_such_playlist().into())
}

pub async fn listplaylists(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [] = ctx.args.fixed_params()?;

    Err(CommandError::stored_playlists_disabled().into())
}

pub async fn load(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let params = ctx.args.params(1..=3)?;
    if let Some(range) = params.get(1) {
        let _ = SongRange::from_str(range)?;
    }
    if let Some(pos) = params.get(2) {
        let _ = parse_unsigned_int(pos.trim_start_matches(['+', '-']))?;
    }

    Err(CommandError::no_such_playlist().into())
}

pub async fn playlistadd(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let params = ctx.args.params(2..=3)?;
    if let Some(pos) = params.get(2) {
        let _ = parse_unsigned_int(pos)?;
    }

    Err(CommandError::stored_playlists_disabled().into())
}

pub async fn playlistclear(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [_name] = ctx.args.fixed_params()?;

    Err(CommandError::stored_playlists_disabled().into())
}

pub async fn playlistdelete(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [_name, range] = ctx.args.fixed_params()?;
    let _ = SongRange::from_str(range)?;

    Err(CommandError::stored_playlists_disabled().into())
}

pub async fn playlistlength(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [_name] = ctx.args.fixed_params()?;

    Err(CommandError::no_such_playlist().into())
}

pub async fn playlistmove(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [_name, from, to] = ctx.args.fixed_params()?;
    let _ = SongRange::from_str(from)?;
    let _ = parse_unsigned_int(to)?;

    Err(CommandError::stored_playlists_disabled().into())
}

pub async fn rename(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [_name, _new_name] = ctx.args.fixed_params()?;

    Err(CommandError::stored_playlists_disabled().into())
}

pub async fn rm(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [_name] = ctx.args.fixed_params()?;

    Err(CommandError::stored_playlists_disabled().into())
}

pub async fn save(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let params = ctx.args.params(1..=2)?;
    if let Some(mode) = params.get(1)
        && !matches!(&**mode, "create" | "append" | "replace")
    {
        return Err(CommandError::arg(
            "Unrecognized save mode, expected one of 'create', 'append', 'replace'",
        )
        .into());
    }

    Err(CommandError::stored_playlists_disabled().into())
}
