use crate::{
    protocol::commands::{CommandContext, CommandDispatchError},
    transport::SessionBuilder,
};

pub async fn clearerror(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let _ = ctx.args.fixed_params::<0>()?;

    ctx.session.clear_error();
    Ok(())
}
