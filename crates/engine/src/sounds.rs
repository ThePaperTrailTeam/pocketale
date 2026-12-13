//! The samples of each sound: decoded sound effects, and music that the
//! synth plays when the game starts a track.

use std::collections::HashMap;

use pocketale_pack::music::Track;

use crate::{mixer::Clip, synth};

/// How many played music tracks stay in memory.
const CACHE: usize = 4;

#[derive(Debug, Default)]
pub struct Sounds {
    /// The samples and the volume of each sound effect, by sound index.
    clips: Vec<Option<(Clip, f32)>>,
    /// The notes and the volume of each music track, by sound index.
    tracks: HashMap<usize, (Track, f32)>,
    /// The tracks that the synth played last, latest first.
    cache: Vec<(usize, Clip)>,
    /// How many times the synth played a track.
    pub renders: u64,
}

impl Sounds {
    pub fn new(clips: Vec<Option<(Clip, f32)>>, tracks: HashMap<usize, (Track, f32)>) -> Sounds {
        Sounds {
            clips,
            tracks,
            cache: Vec::new(),
            renders: 0,
        }
    }

    pub fn tracks(&self) -> usize {
        self.tracks.len()
    }

    /// The samples and the volume of a sound, or `None` for a sound with no
    /// samples.
    pub fn get(&mut self, sound: i32) -> Option<(Clip, f32)> {
        let s = usize::try_from(sound).ok()?;
        if let Some(Some(c)) = self.clips.get(s) {
            return Some(c.clone());
        }
        let (track, volume) = self.tracks.get(&s)?;
        let volume = *volume;
        if let Some(i) = self.cache.iter().position(|(t, _)| *t == s) {
            let hit = self.cache.remove(i);
            let clip = hit.1.clone();
            self.cache.insert(0, hit);
            return Some((clip, volume));
        }
        self.renders += 1;
        let clip = Clip {
            rate: synth::RATE,
            samples: synth::render(track).into(),
        };
        self.cache.insert(0, (s, clip.clone()));
        self.cache.truncate(CACHE);
        Some((clip, volume))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pocketale_pack::music::Note;

    fn track(ms: u32) -> Track {
        Track {
            sound: 0,
            length_ms: ms,
            notes: vec![Note {
                start: 0,
                len: 10,
                pitch: 60,
                velocity: 90,
            }],
        }
    }

    #[test]
    fn effects_come_first_and_music_is_played_one_time() {
        let clip = Clip {
            rate: 10,
            samples: vec![0.5; 3].into(),
        };
        let mut tracks = HashMap::new();
        tracks.insert(1, (track(100), 0.7));
        let mut s = Sounds::new(vec![Some((clip, 1.0)), None, None], tracks);
        assert_eq!(s.get(0).unwrap().0.samples.len(), 3);
        let (a, vol) = s.get(1).unwrap();
        assert_eq!((a.rate, a.samples.len(), vol), (synth::RATE, 2400, 0.7));
        let (b, _) = s.get(1).unwrap();
        assert!(
            std::sync::Arc::ptr_eq(&a.samples, &b.samples),
            "the second play uses the cache"
        );
        assert!(s.get(2).is_none() && s.get(-1).is_none());
    }

    #[test]
    fn the_cache_keeps_the_latest_tracks() {
        let tracks = (0..6).map(|i| (i, (track(10), 1.0))).collect();
        let mut s = Sounds::new(Vec::new(), tracks);
        for i in 0..6 {
            s.get(i);
        }
        assert_eq!(s.cache.len(), CACHE);
        assert_eq!(s.cache[0].0, 5);
    }
}
