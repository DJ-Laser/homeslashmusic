use std::io::Write as _;

use crate::{
    protocol::{
        ack::{CommandError, ErrorKind},
        commands::{CommandContext, CommandDispatchError},
    },
    transport::SessionBuilder,
};

pub async fn mount(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [_path, _uri] = ctx.args.fixed_params()?;

    Err(CommandError {
        kind: ErrorKind::Arg,
        message: "Unrecognized storage URI".into(),
    }
    .into())
}

pub async fn unmount(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [_path] = ctx.args.fixed_params()?;

    Err(CommandError {
        kind: ErrorKind::Arg,
        message: "Not a mount point".into(),
    }
    .into())
}

pub async fn listmounts(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [] = ctx.args.fixed_params()?;

    writeln!(ctx.writer, "mount: ")?;
    writeln!(ctx.writer, "storage: /")?;

    Ok(())
}

pub async fn listneighbors(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [] = ctx.args.fixed_params()?;

    Err(CommandError {
        kind: ErrorKind::Unknown,
        message: "No neighbor plugin configured".into(),
    }
    .into())
}
