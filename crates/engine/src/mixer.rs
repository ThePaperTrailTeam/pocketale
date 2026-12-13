//! Mixes the voices of the runtime into the output samples.
//!
//! The runtime decides what plays. The mixer applies its commands and plays
//! the samples of each sound, with gain, fades, pitch and loops.

use std::{collections::HashMap, sync::Arc};

use pocketale_runtime::audio::AudioCmd;

/// The samples of one sound: mono, from -1 to 1, at `rate` Hz.
#[derive(Debug, Clone)]
pub struct Clip {
    pub rate: u32,
    pub samples: Arc<[f32]>,
}

#[derive(Debug, Clone)]
struct Voice {
    clip: Clip,
    volume: f32,
    /// The position in samples of the clip.
    pos: f64,
    gain: f32,
    target: f32,
    /// The change of the gain for one output sample.
    step: f32,
    pitch: f64,
    looping: bool,
    paused: bool,
}

#[derive(Debug)]
pub struct Mixer {
    out_rate: u32,
    voices: HashMap<i32, Voice>,
}

impl Mixer {
    pub fn new(out_rate: u32) -> Mixer {
        Mixer {
            out_rate,
            voices: HashMap::new(),
        }
    }

    pub fn voices(&self) -> usize {
        self.voices.len()
    }

    /// Applies one command. `clip` gives the samples and the volume of a
    /// sound for a `Play` command. A sound with no samples plays nothing.
    pub fn apply(&mut self, cmd: &AudioCmd, clip: impl FnOnce(i32) -> Option<(Clip, f32)>) {
        match *cmd {
            AudioCmd::Play {
                voice,
                sound,
                looping,
                gain,
                pitch,
            } => {
                if let Some((clip, volume)) = clip(sound) {
                    self.voices.insert(
                        voice,
                        Voice {
                            clip,
                            volume,
                            pos: 0.0,
                            gain: gain as f32,
                            target: gain as f32,
                            step: 0.0,
                            pitch,
                            looping,
                            paused: false,
                        },
                    );
                }
            }
            AudioCmd::Stop { voice } => {
                self.voices.remove(&voice);
            }
            AudioCmd::Gain { voice, gain, ms } => {
                let rate = self.out_rate as f32;
                if let Some(v) = self.voices.get_mut(&voice) {
                    v.target = gain as f32;
                    if ms <= 0.0 {
                        v.gain = v.target;
                        v.step = 0.0;
                    } else {
                        v.step = (v.target - v.gain).abs() / (ms as f32 / 1000.0 * rate);
                    }
                }
            }
            AudioCmd::Pitch { voice, pitch } => {
                if let Some(v) = self.voices.get_mut(&voice) {
                    v.pitch = pitch;
                }
            }
            AudioCmd::Pause { voice, paused } => {
                if let Some(v) = self.voices.get_mut(&voice) {
                    v.paused = paused;
                }
            }
            AudioCmd::Seek { voice, seconds } => {
                if let Some(v) = self.voices.get_mut(&voice) {
                    v.pos = seconds * v.clip.rate as f64;
                }
            }
        }
    }

    /// Fills `out` with interleaved samples of `channels` channels. Each
    /// channel gets the same mono mix.
    pub fn mix(&mut self, out: &mut [f32], channels: usize) {
        out.fill(0.0);
        let channels = channels.max(1);
        let frames = out.len() / channels;
        let out_rate = self.out_rate as f64;
        self.voices.retain(|_, v| {
            if v.paused {
                return true;
            }
            let len = v.clip.samples.len();
            if len == 0 {
                return false;
            }
            let inc = v.pitch.max(0.0) * v.clip.rate as f64 / out_rate;
            for f in 0..frames {
                if v.pos >= len as f64 {
                    if v.looping {
                        v.pos %= len as f64;
                    } else {
                        return false;
                    }
                }
                let i = v.pos as usize;
                let t = (v.pos - i as f64) as f32;
                let a = v.clip.samples[i];
                let b = match v.clip.samples.get(i + 1) {
                    Some(&b) => b,
                    None if v.looping => v.clip.samples[0],
                    None => 0.0,
                };
                let s = (a + (b - a) * t) * v.gain * v.volume;
                for c in 0..channels {
                    out[f * channels + c] += s;
                }
                v.pos += inc;
                if v.gain != v.target {
                    if (v.target - v.gain).abs() <= v.step || v.step == 0.0 {
                        v.gain = v.target;
                    } else {
                        v.gain += v.step.copysign(v.target - v.gain);
                    }
                }
            }
            true
        });
        // A soft limit keeps a loud mix from clipping hard.
        for s in out.iter_mut() {
            if s.abs() > 0.8 {
                *s = s.signum() * (0.8 + 0.2 * ((s.abs() - 0.8) / 0.2).tanh());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(samples: Vec<f32>) -> Clip {
        Clip {
            rate: 100,
            samples: samples.into(),
        }
    }

    fn play(m: &mut Mixer, voice: i32, samples: Vec<f32>, looping: bool) {
        m.apply(
            &AudioCmd::Play {
                voice,
                sound: 0,
                looping,
                gain: 1.0,
                pitch: 1.0,
            },
            |_| Some((clip(samples), 0.5)),
        );
    }

    #[test]
    fn a_voice_plays_its_samples_then_ends() {
        let mut m = Mixer::new(100);
        play(&mut m, 1, vec![0.2, 0.4], false);
        let mut out = [0.0; 6];
        m.mix(&mut out, 2);
        // Volume 0.5, two channels, linear steps between the samples.
        assert_eq!(out, [0.1, 0.1, 0.2, 0.2, 0.0, 0.0]);
        assert_eq!(m.voices(), 0);
    }

    #[test]
    fn a_loop_starts_again_and_pitch_skips_samples() {
        let mut m = Mixer::new(100);
        play(&mut m, 1, vec![0.2, 0.4, 0.6], true);
        m.apply(
            &AudioCmd::Pitch {
                voice: 1,
                pitch: 2.0,
            },
            |_| None,
        );
        let mut out = [0.0; 4];
        m.mix(&mut out, 1);
        assert_eq!(out, [0.1, 0.3, 0.2, 0.1]);
        assert_eq!(m.voices(), 1);
    }

    #[test]
    fn pause_stop_and_fade() {
        let mut m = Mixer::new(100);
        play(&mut m, 1, vec![1.0; 400], false);
        m.apply(
            &AudioCmd::Pause {
                voice: 1,
                paused: true,
            },
            |_| None,
        );
        let mut out = [0.0; 4];
        m.mix(&mut out, 1);
        assert_eq!(out, [0.0; 4]);
        m.apply(
            &AudioCmd::Pause {
                voice: 1,
                paused: false,
            },
            |_| None,
        );
        // A fade to 0 in 40 ms is 4 samples at 100 Hz.
        m.apply(
            &AudioCmd::Gain {
                voice: 1,
                gain: 0.0,
                ms: 40.0,
            },
            |_| None,
        );
        let mut out = [0.0; 6];
        m.mix(&mut out, 1);
        assert!((out[0] - 0.5).abs() < 1e-6);
        assert!(out[1] < out[0] && out[3] < out[2]);
        assert_eq!(out[5], 0.0);
        m.apply(&AudioCmd::Stop { voice: 1 }, |_| None);
        assert_eq!(m.voices(), 0);
    }

    #[test]
    fn a_sound_with_no_samples_does_not_play() {
        let mut m = Mixer::new(100);
        m.apply(
            &AudioCmd::Play {
                voice: 1,
                sound: 9,
                looping: false,
                gain: 1.0,
                pitch: 1.0,
            },
            |_| None,
        );
        assert_eq!(m.voices(), 0);
    }

    #[test]
    fn a_loud_mix_stays_inside_one() {
        let mut m = Mixer::new(100);
        for v in 0..8 {
            play(&mut m, v, vec![1.0; 10], false);
        }
        let mut out = [0.0; 4];
        m.mix(&mut out, 1);
        assert!(out.iter().all(|s| s.abs() <= 1.0 && *s > 0.9));
    }
}
