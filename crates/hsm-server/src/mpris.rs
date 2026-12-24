mod conversions;
mod mpris_impl;

use std::time::Duration;

use hsm_ipc::{ControlsEvent, Event, PlaybackEvent};
use log::error;
use mpris_impl::MprisImpl;
use mpris_server::{Property, Server, Signal, zbus};
use thiserror::Error;

use crate::{
    AppHandle,
    mpris::conversions::{as_dbus_time, as_loop_status, as_playback_status, generate_metadata},
};

#[derive(Debug, Error)]
pub enum MprisServerError {
    #[error("Mpris server error: {0}")]
    DBus(#[from] zbus::Error),
}

#[cfg(debug_assertions)]
pub const BUS_NAME_SUFFIX: &str = "dev.djlaser.HomeSlashMusic-debug";

#[cfg(not(debug_assertions))]
pub const BUS_NAME_SUFFIX: &str = "dev.djlaser.HomeSlashMusic";

async fn on_event(
    handle: &AppHandle,
    event: Event,
    server: &Server<MprisImpl>,
) -> Result<(), MprisServerError> {
    match event {
        Event::Playback(PlaybackEvent::PlaybackState(playback_state)) => {
            server
                .properties_changed([Property::PlaybackStatus(as_playback_status(playback_state))])
                .await?;
        }
        Event::Playback(PlaybackEvent::Seek(position)) => {
            server
                .emit(Signal::Seeked {
                    position: as_dbus_time(position),
                })
                .await?;
        }
        Event::Playback(PlaybackEvent::CurrentTrack(current_track)) => {
            if let Some((current_track_id, position)) = current_track
                && let Some(queue_snapshot) = handle.player.get_track_by_id(current_track_id)
            {
                let track = handle.database.get_queue_track(queue_snapshot);

                server
                    .properties_changed([Property::Metadata(generate_metadata(track))])
                    .await?;

                if position != Duration::ZERO {
                    server
                        .emit(Signal::Seeked {
                            position: as_dbus_time(position),
                        })
                        .await?;
                }
            } else {
                server
                    .properties_changed([Property::Metadata(
                        mpris_server::Metadata::builder()
                            .trackid(mpris_server::TrackId::NO_TRACK)
                            .build(),
                    )])
                    .await?;
            }
        }

        Event::Controls(ControlsEvent::LoopMode(loop_mode)) => {
            server
                .properties_changed([Property::LoopStatus(as_loop_status(loop_mode))])
                .await?;
        }
        Event::Controls(ControlsEvent::Shuffle(shuffle)) => {
            server
                .properties_changed([Property::Shuffle(shuffle)])
                .await?;
        }
        Event::Controls(ControlsEvent::Volume(volume)) => {
            server
                .properties_changed([Property::Volume(volume.into())])
                .await?;
        }

        _ => (),
    }

    Ok(())
}

pub async fn run_mpris_server(handle: AppHandle) -> Result<(), MprisServerError> {
    let mut event_rx = handle.subscribe();

    let server =
        Server::new_with_track_list(BUS_NAME_SUFFIX, MprisImpl::new(handle.clone())).await?;

    loop {
        let event = match event_rx.recv().await {
            Ok(event) => event,
            Err(async_broadcast::RecvError::Closed) => break,
            Err(async_broadcast::RecvError::Overflowed(_)) => continue,
        };

        if let Err(error) = on_event(&handle, event, &server).await {
            error!("Error while handling mpris server event: {error}");
        }
    }

    Ok(())
}
