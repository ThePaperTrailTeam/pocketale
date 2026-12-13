//! The sounds that play.
//!
//! The runtime keeps the state of each voice, so `audio_is_playing` gives
//! the same answer with and without a mixer. The mixer reads the commands
//! of each frame and plays the samples.

use std::collections::{BTreeMap, HashMap};

/// The first voice ID. A smaller index is a sound asset.
pub const FIRST_VOICE: i32 = 100_000;

/// A change that the mixer applies.
#[derive(Debug, Clone, PartialEq)]
pub enum AudioCmd {
    Play {
        voice: i32,
        sound: i32,
        looping: bool,
        gain: f64,
        pitch: f64,
    },
    Stop {
        voice: i32,
    },
    /// Go to `gain` in `ms` milliseconds.
    Gain {
        voice: i32,
        gain: f64,
        ms: f64,
    },
    Pitch {
        voice: i32,
        pitch: f64,
    },
    Pause {
        voice: i32,
        paused: bool,
    },
    Seek {
        voice: i32,
        seconds: f64,
    },
}

/// One sound that plays.
#[derive(Debug, Clone, PartialEq)]
pub struct Voice {
    pub sound: i32,
    pub gain: f64,
    pub target: f64,
    /// The change of the gain in one second.
    pub rate: f64,
    pub pitch: f64,
    /// The position in seconds.
    pub pos: f64,
    pub looping: bool,
    pub paused: bool,
}

#[derive(Debug, Clone)]
pub struct Audio {
    pub voices: BTreeMap<i32, Voice>,
    /// The commands of the current frame.
    pub cmds: Vec<AudioCmd>,
    next: i32,
    /// The gain and the pitch that the game set on a sound asset.
    asset_gain: HashMap<i32, f64>,
    asset_pitch: HashMap<i32, f64>,
}

impl Default for Audio {
    fn default() -> Self {
        Audio {
            voices: BTreeMap::new(),
            cmds: Vec::new(),
            next: FIRST_VOICE,
            asset_gain: HashMap::new(),
            asset_pitch: HashMap::new(),
        }
    }
}

impl Audio {
    /// Starts a sound. Returns the voice ID.
    pub fn play(&mut self, sound: i32, looping: bool) -> i32 {
        let voice = self.next;
        self.next += 1;
        let gain = self.asset_gain.get(&sound).copied().unwrap_or(1.0);
        let pitch = self.asset_pitch.get(&sound).copied().unwrap_or(1.0);
        self.voices.insert(
            voice,
            Voice {
                sound,
                gain,
                target: gain,
                rate: 0.0,
                pitch,
                pos: 0.0,
                looping,
                paused: false,
            },
        );
        self.cmds.push(AudioCmd::Play {
            voice,
            sound,
            looping,
            gain,
            pitch,
        });
        voice
    }

    /// The voices that `index` names: one voice, or all voices of an asset.
    fn targets(&self, index: i32) -> Vec<i32> {
        if index >= FIRST_VOICE {
            self.voices
                .contains_key(&index)
                .then_some(index)
                .into_iter()
                .collect()
        } else {
            self.voices
                .iter()
                .filter(|(_, v)| v.sound == index)
                .map(|(&id, _)| id)
                .collect()
        }
    }

    pub fn stop(&mut self, index: i32) {
        for voice in self.targets(index) {
            self.voices.remove(&voice);
            self.cmds.push(AudioCmd::Stop { voice });
        }
    }

    pub fn stop_all(&mut self) {
        for voice in std::mem::take(&mut self.voices).into_keys() {
            self.cmds.push(AudioCmd::Stop { voice });
        }
    }

    pub fn is_playing(&self, index: i32) -> bool {
        !self.targets(index).is_empty()
    }

    pub fn set_gain(&mut self, index: i32, gain: f64, ms: f64) {
        let gain = gain.max(0.0);
        if index < FIRST_VOICE {
            self.asset_gain.insert(index, gain);
        }
        for voice in self.targets(index) {
            if let Some(v) = self.voices.get_mut(&voice) {
                v.target = gain;
                if ms <= 0.0 {
                    v.gain = gain;
                    v.rate = 0.0;
                } else {
                    v.rate = (gain - v.gain).abs() * 1000.0 / ms;
                }
            }
            self.cmds.push(AudioCmd::Gain { voice, gain, ms });
        }
    }

    pub fn gain(&self, index: i32) -> f64 {
        match self.targets(index).first() {
            Some(v) if index >= FIRST_VOICE => self.voices[v].gain,
            _ => self.asset_gain.get(&index).copied().unwrap_or(1.0),
        }
    }

    pub fn set_pitch(&mut self, index: i32, pitch: f64) {
        if index < FIRST_VOICE {
            self.asset_pitch.insert(index, pitch);
        }
        for voice in self.targets(index) {
            if let Some(v) = self.voices.get_mut(&voice) {
                v.pitch = pitch;
            }
            self.cmds.push(AudioCmd::Pitch { voice, pitch });
        }
    }

    pub fn pitch(&self, index: i32) -> f64 {
        match self.targets(index).first() {
            Some(v) if index >= FIRST_VOICE => self.voices[v].pitch,
            _ => self.asset_pitch.get(&index).copied().unwrap_or(1.0),
        }
    }

    /// Pauses or resumes the voices of `index`, or all voices for `None`.
    pub fn pause(&mut self, index: Option<i32>, paused: bool) {
        let voices = match index {
            Some(i) => self.targets(i),
            None => self.voices.keys().copied().collect(),
        };
        for voice in voices {
            if let Some(v) = self.voices.get_mut(&voice) {
                v.paused = paused;
            }
            self.cmds.push(AudioCmd::Pause { voice, paused });
        }
    }

    pub fn position(&self, index: i32) -> f64 {
        self.targets(index)
            .first()
            .map_or(0.0, |v| self.voices[v].pos)
    }

    pub fn seek(&mut self, index: i32, seconds: f64) {
        let seconds = seconds.max(0.0);
        for voice in self.targets(index) {
            if let Some(v) = self.voices.get_mut(&voice) {
                v.pos = seconds;
            }
            self.cmds.push(AudioCmd::Seek { voice, seconds });
        }
    }

    /// Moves the voices forward by `dt` seconds. `len` gives the length of
    /// a sound in seconds, or `None` when the length is not known. A voice
    /// with no known length plays until the game stops it.
    pub fn advance(&mut self, dt: f64, len: impl Fn(i32) -> Option<f64>) {
        self.voices.retain(|_, v| {
            if v.gain != v.target {
                let step = v.rate * dt;
                if (v.target - v.gain).abs() <= step || v.rate == 0.0 {
                    v.gain = v.target;
                } else {
                    v.gain += step.copysign(v.target - v.gain);
                }
            }
            if v.paused {
                return true;
            }
            v.pos += dt * v.pitch.max(0.0);
            match len(v.sound) {
                Some(l) if l > 0.0 && v.pos >= l => {
                    if v.looping {
                        v.pos %= l;
                        true
                    } else {
                        false
                    }
                }
                Some(l) if l <= 0.0 => v.looping,
                _ => true,
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_ends_after_its_length() {
        let mut a = Audio::default();
        let v = a.play(3, false);
        assert!(v >= FIRST_VOICE);
        assert!(a.is_playing(3) && a.is_playing(v));
        a.advance(0.5, |_| Some(0.9));
        assert!(a.is_playing(v));
        a.advance(0.5, |_| Some(0.9));
        assert!(!a.is_playing(v) && !a.is_playing(3));
    }

    #[test]
    fn a_loop_wraps_and_an_unknown_length_plays_on() {
        let mut a = Audio::default();
        let looped = a.play(1, true);
        let unknown = a.play(2, false);
        for _ in 0..10 {
            a.advance(0.3, |s| (s == 1).then_some(1.0));
        }
        assert!(a.position(looped) < 1.0);
        assert!(a.is_playing(unknown));
    }

    #[test]
    fn pitch_changes_the_speed_and_pause_stops_it() {
        let mut a = Audio::default();
        let v = a.play(0, false);
        a.set_pitch(v, 2.0);
        a.advance(0.25, |_| None);
        assert!((a.position(v) - 0.5).abs() < 1e-9);
        a.pause(None, true);
        a.advance(1.0, |_| None);
        assert!((a.position(v) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn gain_fades_over_time() {
        let mut a = Audio::default();
        let v = a.play(0, true);
        a.set_gain(v, 0.0, 1000.0);
        a.advance(0.5, |_| None);
        assert!((a.gain(v) - 0.5).abs() < 1e-9);
        a.advance(0.75, |_| None);
        assert_eq!(a.gain(v), 0.0);
    }

    #[test]
    fn asset_gain_applies_to_new_voices() {
        let mut a = Audio::default();
        a.set_gain(5, 0.25, 0.0);
        let v = a.play(5, false);
        assert_eq!(a.gain(v), 0.25);
        assert_eq!(a.gain(5), 0.25);
        assert!(a.cmds.contains(&AudioCmd::Play {
            voice: v,
            sound: 5,
            looping: false,
            gain: 0.25,
            pitch: 1.0
        }));
    }

    #[test]
    fn stop_by_asset_stops_each_voice() {
        let mut a = Audio::default();
        let v1 = a.play(4, false);
        let v2 = a.play(4, false);
        let other = a.play(6, false);
        a.stop(4);
        assert!(!a.is_playing(v1) && !a.is_playing(v2));
        assert!(a.is_playing(other));
        a.stop_all();
        assert!(a.voices.is_empty());
    }
}
