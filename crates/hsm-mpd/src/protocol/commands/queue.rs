use crate::{
    protocol::commands::{CommandContext, CommandDispatchError},
    transport::SessionBuilder,
};

pub async fn add(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
}
