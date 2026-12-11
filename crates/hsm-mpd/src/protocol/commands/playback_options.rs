use std::{io::Write as _, str::FromStr as _};

use hsm_ipc::{LoopMode, SingleMode, requests};

use crate::{
    protocol::{
        args::{
            OneshotMode, ReplayGainMode, parse_bool, parse_float, parse_signed_int_bounded,
            parse_unsigned_int, parse_unsigned_int_max,
        },
        commands::{CommandContext, CommandDispatchError},
    },
    transport::SessionBuilder,
};

pub async fn consume(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [mode] = ctx.args.fixed_params()?;
    OneshotMode::parse_for("consume", mode)?;

    // Intentional no-op
    Ok(())
}

pub async fn crossfade(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [seconds] = ctx.args.fixed_params()?;
    parse_unsigned_int(seconds)?;

    // Intentional no-op
    Ok(())
}

pub async fn mixrampdb(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [threshold_db] = ctx.args.fixed_params()?;
    parse_float(threshold_db)?;

    // Intentional no-op
    Ok(())
}

pub async fn mixrampdelay(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [seconds] = ctx.args.fixed_params()?;
    parse_float(seconds)?;

    // Intentional no-op
    Ok(())
}

pub async fn random(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [mode] = ctx.args.fixed_params()?;
    let shuffle = parse_bool(mode)?;

    ctx.session.send(requests::SetShuffle(shuffle)).await?;
    Ok(())
}

pub async fn repeat(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [mode] = ctx.args.fixed_params()?;
    let repeat = parse_bool(mode)?;

    let loop_mode = if repeat {
        LoopMode::Queue
    } else {
        LoopMode::Off
    };

    ctx.session.send(requests::SetLoopMode(loop_mode)).await?;
    Ok(())
}

pub async fn single(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [mode] = ctx.args.fixed_params()?;
    let single_mode = match OneshotMode::parse_for("single", mode)? {
        OneshotMode::Off => SingleMode::Off,
        OneshotMode::On => SingleMode::On,
        OneshotMode::Oneshot => SingleMode::Once,
    };

    ctx.session
        .send(requests::SetSingleMode(single_mode))
        .await?;
    Ok(())
}

pub async fn setvol(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [volume] = ctx.args.fixed_params()?;
    let volume = parse_unsigned_int_max(volume, 100)?;

    #[expect(clippy::cast_precision_loss, reason = "0..=100 fits cleanly in f32")]
    ctx.session
        .send(requests::SetVolume(volume as f32 / 100.0))
        .await?;
    Ok(())
}

pub async fn getvol(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [] = ctx.args.fixed_params()?;

    let volume = ctx.session.send(requests::GetVolume).await?;

    #[expect(
        clippy::cast_possible_truncation,
        reason = "Clamping volume to 0..=100"
    )]
    #[expect(clippy::cast_sign_loss, reason = "Volume is clamped to non-negative")]
    let volume_percent = ((volume * 100.0).round() as u32).clamp(0, 100);

    writeln!(ctx.writer, "volume: {volume_percent}")?;
    Ok(())
}

pub async fn replay_gain_mode(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [mode] = ctx.args.fixed_params()?;
    let _ = ReplayGainMode::from_str(mode)?;

    // Intentional no-op
    Ok(())
}

pub async fn replay_gain_status(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [] = ctx.args.fixed_params()?;

    let mode = ReplayGainMode::Auto;
    writeln!(ctx.writer, "replay_gain_mode: {mode}")?;

    Ok(())
}

pub async fn volume(
    mut ctx: CommandContext<'_, impl SessionBuilder>,
) -> Result<(), CommandDispatchError> {
    let [delta] = ctx.args.fixed_params()?;
    let delta = parse_signed_int_bounded(delta, -1000, 100)?;

    let current = ctx.session.send(requests::GetVolume).await?;

    #[expect(clippy::cast_possible_truncation, reason = "Volume clamped to 0..=100")]
    let current_percent = (current * 100.0).round() as i32;
    let new_percent = (current_percent + delta).clamp(0, 100);

    #[expect(clippy::cast_precision_loss, reason = "0..=100 fits cleanly in f32")]
    ctx.session
        .send(requests::SetVolume(new_percent as f32 / 100.0))
        .await?;
    Ok(())
}
