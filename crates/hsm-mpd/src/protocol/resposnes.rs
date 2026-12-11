use std::io::{self, Write as _};

use hsm_ipc::QueuedTrack;

pub fn write_queue_track_file(writer: &mut Vec<u8>, track: &QueuedTrack) -> io::Result<()> {
    let safe_name = track.metadata.title.replace('/', "_");
    writeln!(writer, "file: {safe_name}-{}", track.metadata.track_id)
}

pub fn write_queue_track(writer: &mut Vec<u8>, pos: usize, track: &QueuedTrack) -> io::Result<()> {
    let QueuedTrack { id, metadata } = track;

    write_queue_track_file(writer, track)?;

    if let Some(artists) = &metadata.artists {
        writeln!(writer, "Artist: {}", artists.text())?;
    }

    if let Some(album) = &metadata.album {
        writeln!(writer, "Album: {album}")?;
    }

    writeln!(writer, "Title: {}", metadata.title)?;

    if let Some(track_num) = metadata.track_number {
        writeln!(writer, "Track: {track_num}")?;
    }

    for genre in &metadata.genres {
        writeln!(writer, "Genre: {genre}")?;
    }

    if let Some(date) = &metadata.date {
        writeln!(writer, "Date: {date}")?;
    }

    writeln!(writer, "Time: {}", metadata.length.as_secs())?;
    writeln!(writer, "duration: {:.3}", metadata.length.as_secs_f64())?;

    writeln!(writer, "Pos: {pos}")?;
    writeln!(writer, "Id: {id}")?;

    Ok(())
}
