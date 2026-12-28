use std::io::{self, Write as _};

use hsm_ipc::{QueuedTrack, TrackDetails, TrackGroupIdBundle};

pub fn write_queue_track_file(writer: &mut Vec<u8>, track: &TrackDetails) -> io::Result<()> {
    let safe_name = track.song.title.replace('/', "_");
    writeln!(writer, "file: {safe_name}-t{}", track.id)
}

pub fn write_queue_track(writer: &mut Vec<u8>, pos: usize, track: &QueuedTrack) -> io::Result<()> {
    let QueuedTrack {
        queue_id, track, ..
    } = track;

    let Some(track) = track else {
        return Ok(());
    };

    let song = &track.song;

    write_queue_track_file(writer, track)?;

    if song.artists.has_text() {
        writeln!(writer, "Artist: {}", song.artists.text())?;
    }

    if let Some(TrackGroupIdBundle { album, .. }) = &track.track_group {
        writeln!(writer, "Album: {}", album.name)?;
    }

    writeln!(writer, "Title: {}", song.title)?;

    if let Some(track_num) = track.track_number {
        writeln!(writer, "Track: {track_num}")?;
    }

    if let Some(track_num) = track.disc_number {
        writeln!(writer, "Disc: {track_num}")?;
    }

    for genre in &song.genres {
        writeln!(writer, "Genre: {genre}")?;
    }

    if let Some(date) = &song.first_release_date {
        writeln!(writer, "Date: {date}")?;
    }

    if let Some(mbid) = song.mbid {
        writeln!(writer, "MUSICBRAINZ_TRACKID: {mbid}")?;
    }

    writeln!(writer, "Time: {}", track.length.as_secs())?;
    writeln!(writer, "duration: {:.3}", track.length.as_secs_f64())?;

    writeln!(writer, "Pos: {pos}")?;
    writeln!(writer, "Id: {queue_id}")?;

    Ok(())
}
