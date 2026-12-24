use crate::cli::{Command, QueueCommand, SearchQuery};
use crate::ipc::IpcClient;
use hsm_ipc::{InsertPosition, LoopMode, QueuedTrack, SeekOffset, requests};

fn try_load_tracks(
    client: &mut IpcClient,
    position: InsertPosition,
    search_query: &SearchQuery,
) -> Result<(), crate::AppError> {
    let search_results = client.send(requests::SearchInsertItems(search_query.into()))?;

    let Some(insert_item) = search_results.items.into_iter().next() else {
        eprintln!("No results found for \"{}\"", search_query.string());
        return Ok(());
    };

    client.send(requests::LoadItem(insert_item.into(), position))?;

    Ok(())
}

fn handle_queue_command(
    client: &mut IpcClient,
    command: QueueCommand,
) -> Result<(), crate::AppError> {
    match command {
        QueueCommand::Clear => client.send(requests::ClearQueue)?,
        QueueCommand::Replace { query } => {
            client.send(requests::ClearQueue)?;
            try_load_tracks(client, InsertPosition::Start, &query)?;
        }
        QueueCommand::Add { query } => try_load_tracks(client, InsertPosition::End, &query)?,
        QueueCommand::Next { query } => {
            try_load_tracks(client, InsertPosition::AfterCurrent, &query)?;
        }
    }

    Ok(())
}

fn print_queue(client: &mut IpcClient) -> Result<(), crate::AppError> {
    let tracks = client.send(requests::GetQueuedTracks)?;
    let current_track_id = client.send(requests::GetCurrentQueuedTrackId)?;

    for QueuedTrack {
        queue_id,
        track,
        cached_source,
        ..
    } in tracks
    {
        let title = track.map_or(cached_source.to_string(), |track| track.song.title);

        if let Some(current_id) = current_track_id
            && current_id == queue_id
        {
            println!("> {title}");
        } else {
            println!("| {title}");
        }
    }

    Ok(())
}

pub fn handle_command(client: &mut IpcClient, command: Command) -> Result<(), crate::AppError> {
    match command {
        Command::Play { query } => {
            if let Some(query) = query {
                client.send(requests::ClearQueue)?;
                try_load_tracks(client, InsertPosition::Start, &query)?;
            }

            client.send(requests::Play)?;
        }
        Command::Pause => client.send(requests::Pause)?,
        Command::PlayPause => client.send(requests::TogglePlayback)?,
        Command::Stop => client.send(requests::StopPlayback)?,

        Command::Next => client.send(requests::GoToNextTrack)?,
        Command::Previous => client.send(requests::GoToPreviousTrack)?,

        Command::Loop { loop_mode } => {
            if let Some(loop_mode) = loop_mode {
                client.send(requests::SetLoopMode(loop_mode.into()))?;
            } else {
                let loop_mode = client.send(requests::GetLoopMode)?;
                match loop_mode {
                    LoopMode::Off => println!("Loop: none"),
                    LoopMode::Track => println!("Loop: track"),
                    LoopMode::Queue => println!("Loop: playlist"),
                }
            }
        }
        Command::Shuffle { shuffle } => {
            if let Some(shuffle) = shuffle {
                client.send(requests::SetShuffle(shuffle.into()))?;
            } else {
                let shuffle = client.send(requests::GetShuffle)?;
                if shuffle {
                    println!("Shuffle: on");
                } else {
                    println!("Shuffle: off");
                }
            }
        }
        Command::Volume { volume } => {
            if let Some(volume) = volume {
                client.send(requests::SetVolume(volume))?;
            } else {
                let volume = client.send(requests::GetVolume)?;
                println!("Volume: {volume}");
            }
        }

        Command::Seek { seek_position } => match SeekOffset::try_from(seek_position) {
            Ok(seek_offset) => client.send(requests::SeekCurrent(seek_offset))?,
            Err(position) => {
                if let Some(track_id) = client.send(requests::GetCurrentQueuedTrackId)? {
                    client.send(requests::SeekTo(track_id, position))?;
                }
            }
        },

        Command::Queue { command, query } => {
            if let Some(command) = command {
                handle_queue_command(client, command)?;
            } else if let Some(query) = query {
                handle_queue_command(client, QueueCommand::Add { query })?;
            } else {
                print_queue(client)?;
            }
        }

        Command::Update => {
            client.send(requests::UpdateDatabase)?;
        }
    }

    Ok(())
}
