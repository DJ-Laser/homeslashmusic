use std::io::Write as _;

use crate::{
    protocol::{
        ack::{CommandError, ErrorKind}, commands::{CommandContext, CommandDispatchError, outputs::DEFAULT_OUTPUT_NAME},
    }, transport::SessionBuilder,
};

pub const DEFAULT_PARTITION: &str = "default";

fn validate_partition_name(name: &str) -> Result<(), CommandError> {
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return Err(CommandError {
            kind: ErrorKind::Arg,
            message: "bad name".into(),
        });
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
        Err(CommandError {
            kind: ErrorKind::NoExist,
            message: "partition does not exist".into(),
        }
        .into())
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
        Err(CommandError {
            kind: ErrorKind::Exist,
            message: "name already exists".into(),
        }
        .into())
    } else {
        Err(CommandError {
            kind: ErrorKind::Unknown,
            message: "Multiple partitions are not supported".into(),
        }
        .into())
    }
}

pub async fn delpartition(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [name] = ctx.args.fixed_params()?;

    if name == DEFAULT_PARTITION {
        Err(CommandError {
            kind: ErrorKind::Unknown,
            message: "cannot delete the default partition".into(),
        }
        .into())
    } else {
        Err(CommandError {
            kind: ErrorKind::NoExist,
            message: "no such partition".into(),
        }
        .into())
    }
}

pub async fn moveoutput(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [output_name] = ctx.args.fixed_params()?;
    if output_name != DEFAULT_OUTPUT_NAME {
        return Err(CommandError {
            kind: ErrorKind::NoExist,
            message: "No such output".into(),
        }
        .into());
    }

    // Intentional no-op.
    //
    Ok(())
}
