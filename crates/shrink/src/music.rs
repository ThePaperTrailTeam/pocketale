//! Music: finds the notes of each track that streams from a file.

use std::sync::{
    Mutex,
    atomic::{AtomicUsize, Ordering},
};

use pocketale_gmdata::audio::Sound;
use pocketale_pack::music::Track;

use crate::{
    sound,
    transcribe::{self, Settings, Transcriber},
};

/// What the music step made.
#[derive(Debug, Default)]
pub struct Music {
    pub tracks: Vec<Track>,
    /// Streamed sounds with no file in the music list.
    pub not_found: Vec<String>,
    /// Files that do not decode.
    pub failed: Vec<String>,
}

/// Finds the file of a streamed sound. The names match with no regard to
/// case, and the extension `.ogg` is optional in the sound.
fn find<'a>(files: &'a [(String, Vec<u8>)], name: &str) -> Option<&'a [u8]> {
    let name = name.to_lowercase();
    files
        .iter()
        .find(|(n, _)| {
            let n = n.to_lowercase();
            n == name || n == format!("{name}.ogg")
        })
        .map(|(_, b)| b.as_slice())
}

/// One track from the bytes of an Ogg Vorbis or WAV file.
pub fn track(tr: &Transcriber, sound_index: u32, bytes: &[u8]) -> Option<Track> {
    let pcm = sound::decode(bytes)?;
    let mono = pcm.mono();
    let length_ms = (mono.len() as u64 * 1000 / pcm.rate.max(1) as u64) as u32;
    let audio = sound::resample(&mono, pcm.rate, transcribe::RATE);
    let acts = tr.activations(&audio).ok()?;
    let notes = transcribe::to_track_notes(&transcribe::notes(&acts, Settings::default()));
    Some(Track {
        sound: sound_index,
        length_ms,
        notes,
    })
}

/// Finds the notes of each streamed sound, on all cores.
pub fn build(sounds: &[Sound], files: &[(String, Vec<u8>)]) -> Result<Music, String> {
    let tr = Transcriber::new().map_err(|e| format!("the music model does not load: {e}"))?;
    let mut music = Music::default();
    let mut jobs = Vec::new();
    for (i, s) in sounds.iter().enumerate() {
        if !s.streams() {
            continue;
        }
        match find(files, &s.file_name) {
            Some(bytes) => jobs.push((i as u32, s.file_name.clone(), bytes)),
            None => music.not_found.push(s.file_name.clone()),
        }
    }
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::new());
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let j = next.fetch_add(1, Ordering::Relaxed);
                    let Some((index, name, bytes)) = jobs.get(j) else {
                        return;
                    };
                    let t = track(&tr, *index, bytes);
                    if let Ok(mut d) = done.lock() {
                        d.push((name.clone(), *index, t));
                    }
                }
            });
        }
    });
    let mut done = done
        .into_inner()
        .map_err(|_| "a music worker failed".to_string())?;
    done.sort_by_key(|(_, i, _)| *i);
    for (name, _, t) in done {
        match t {
            Some(t) => music.tracks.push(t),
            None => music.failed.push(name),
        }
    }
    Ok(music)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_ignores_case_and_the_extension() {
        let files = vec![
            ("MUS_A.ogg".to_string(), vec![1]),
            ("b.ogg".to_string(), vec![2]),
        ];
        assert_eq!(find(&files, "mus_a.ogg"), Some(&[1u8][..]));
        assert_eq!(find(&files, "b"), Some(&[2u8][..]));
        assert_eq!(find(&files, "c.ogg"), None);
    }
}
