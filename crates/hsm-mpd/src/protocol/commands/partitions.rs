use std::io::Write as _;

use crate::{
    protocol::{
        ack::{CommandError, ErrorKind},
        commands::{CommandContext, CommandDispatchError, outputs::DEFAULT_OUTPUT_NAME},
    },
    transport::SessionBuilder,
};

pub const DEFAULT_PARTITION: &str = "default";

fn validate_partition_name(name: &str) -> Result<(), CommandError> {
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return Err(CommandError::arg("bad name"));
    }

    Ok(())
}

pub async fn partition(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [name] = ctx.args.fixed_params()?;

    if name == DEFAULT_PARTITION {
        Ok(())
    } else {
        Err(CommandError::new(ErrorKind::NoExist, "partition does not exist").into())
    }
}

pub async fn listpartitions(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [] = ctx.args.fixed_params()?;

    writeln!(ctx.writer, "partition: {DEFAULT_PARTITION}")?;

    Ok(())
}

pub async fn newpartition(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [name] = ctx.args.fixed_params()?;
    validate_partition_name(name)?;

    if name == DEFAULT_PARTITION {
        Err(CommandError::new(ErrorKind::Exist, "name already exists").into())
    } else {
        Err(CommandError::new(ErrorKind::Unknown, "Multiple partitions are not supported").into())
    }
}

pub async fn delpartition(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [name] = ctx.args.fixed_params()?;

    if name == DEFAULT_PARTITION {
        Err(CommandError::new(ErrorKind::Unknown, "cannot delete the default partition").into())
    } else {
        Err(CommandError::new(ErrorKind::NoExist, "no such partition").into())
    }
}

pub async fn moveoutput(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [output_name] = ctx.args.fixed_params()?;
    if output_name != DEFAULT_OUTPUT_NAME {
        return Err(CommandError::no_such_output(output_name).into());
    }

    // Intentional no-op.
    //
    Ok(())
}
