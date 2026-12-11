use std::io::Write as _;

use crate::{
    protocol::{
        ack::{CommandError, ErrorKind},
        args::parse_unsigned_int,
        commands::{CommandContext, CommandDispatchError},
    },
    transport::SessionBuilder,
};

pub const DEFAULT_OUTPUT_NAME: &str = "default detected output";

fn validate_output_id(id_str: &str) -> Result<(), CommandDispatchError> {
    let id = parse_unsigned_int(id_str)?;
    if id != 0 {
        return Err(CommandError {
            kind: ErrorKind::NoExist,
            message: "No such audio output".into(),
        }
        .into());
    }

    Ok(())
}

pub async fn disableoutput(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [id] = ctx.args.fixed_params()?;
    validate_output_id(id)?;

    // Intentional no-op
    Ok(())
}

pub async fn enableoutput(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [id] = ctx.args.fixed_params()?;
    validate_output_id(id)?;

    // Intentional no-op
    Ok(())
}

pub async fn toggleoutput(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [id] = ctx.args.fixed_params()?;
    validate_output_id(id)?;

    // Intentional no-op
    Ok(())
}

pub async fn outputs(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [] = ctx.args.fixed_params()?;

    writeln!(ctx.writer, "outputid: 0")?;
    writeln!(ctx.writer, "outputname: {DEFAULT_OUTPUT_NAME}")?;
    writeln!(ctx.writer, "plugin: hsm-server")?;
    writeln!(ctx.writer, "outputenabled: 1")?;

    Ok(())
}

pub async fn outputset(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [id, _name, _value] = ctx.args.fixed_params()?;
    validate_output_id(id)?;

    Err(CommandError {
        kind: ErrorKind::Arg,
        message: "Unsupported attribute".into(),
    }
    .into())
}
