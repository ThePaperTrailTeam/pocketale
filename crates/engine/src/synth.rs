//! The one simple synth that plays the music notes.
//!
//! Each note is a sine wave with two quiet harmonics. It starts in 10 ms,
//! fades while it is held, and stops fast after its end.

use pocketale_pack::music::{FRAME_SECONDS, Track};

/// The sample rate of the synth.
pub const RATE: u32 = 24_000;
/// The level of the harmonics 2 and 3 against the base tone.
const HARMONICS: [f32; 3] = [1.0, 0.4, 0.15];
const ATTACK: f32 = 0.01;
/// The fade while the note is held, and after its end, in 1/s.
const DECAY: f32 = 2.5;
const RELEASE: f32 = 30.0;
/// The sound after the end of a note, in seconds.
const TAIL: f32 = 0.15;
/// The shortest note, in seconds.
const MIN_NOTE: f32 = 0.05;
/// The loudest sample of a track after the synth.
const PEAK: f32 = 0.8;

/// Plays the notes of a track. The result has the length of the track.
pub fn render(track: &Track) -> Vec<f32> {
    let total = (track.seconds() * RATE as f64).round() as usize;
    let mut out = vec![0f32; total];
    let rate = RATE as f32;
    for n in &track.notes {
        let start = (n.start as f64 * FRAME_SECONDS * RATE as f64).round() as usize;
        if start >= total {
            continue;
        }
        let held = (n.len as f64 * FRAME_SECONDS) as f32;
        let samples = (((held.max(MIN_NOTE) + TAIL) * rate) as usize).min(total - start);
        let freq = 440.0 * 2f32.powf((n.pitch as f32 - 69.0) / 12.0);
        let level = n.velocity as f32 / 127.0 * 0.15;
        // Each harmonic turns by a fixed angle in one sample. A rotation of
        // (cos, sin) gives the sine with no call to sin for each sample.
        let mut osc: Vec<(f32, f32, f32, f32, f32)> = HARMONICS
            .iter()
            .enumerate()
            .filter_map(|(h, &amp)| {
                let w = 2.0 * std::f32::consts::PI * freq * (h + 1) as f32 / rate;
                // A harmonic above the Nyquist frequency is dropped.
                (w < std::f32::consts::PI).then_some((amp, w.cos(), w.sin(), 0.0, 1.0))
            })
            .collect();
        let decay = (-DECAY / rate).exp();
        let release = (-RELEASE / rate).exp();
        let held_samples = (held * rate) as usize;
        let mut env = 1.0f32;
        let mut after = 1.0f32;
        for (i, o) in out[start..start + samples].iter_mut().enumerate() {
            let mut v = 0.0;
            for (amp, c, s, sin, cos) in osc.iter_mut() {
                v += *amp * *sin;
                let ns = *sin * *c + *cos * *s;
                let nc = *cos * *c - *sin * *s;
                *sin = ns;
                *cos = nc;
            }
            let attack = (i as f32 / (ATTACK * rate)).min(1.0);
            *o += v * level * attack * env * after;
            env *= decay;
            if i >= held_samples {
                after *= release;
            }
        }
    }
    let peak = out.iter().fold(0f32, |m, &s| m.max(s.abs()));
    if peak > 0.0 {
        let k = PEAK / peak;
        for s in out.iter_mut() {
            *s *= k;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use pocketale_pack::music::Note;

    fn track(notes: Vec<Note>, ms: u32) -> Track {
        Track {
            sound: 0,
            length_ms: ms,
            notes,
        }
    }

    /// The strongest frequency of a part of the samples, by a scan of the
    /// pitches near `around`.
    fn strongest(x: &[f32], around: f32) -> f32 {
        let mut best = (0.0, 0f32);
        for step in -40..=40 {
            let f = around * 2f32.powf(step as f32 / 120.0);
            let w = 2.0 * std::f32::consts::PI * f / RATE as f32;
            let (mut re, mut im) = (0.0, 0.0);
            for (i, &v) in x.iter().enumerate() {
                re += v * (w * i as f32).cos();
                im += v * (w * i as f32).sin();
            }
            let p = re * re + im * im;
            if p > best.1 {
                best = (f, p);
            }
        }
        best.0
    }

    #[test]
    fn a_note_plays_its_pitch_at_its_time() {
        // Frame 86 is about 1 s. The note is A4 for about 0.5 s.
        let t = track(
            vec![Note {
                start: 86,
                len: 43,
                pitch: 69,
                velocity: 127,
            }],
            2000,
        );
        let s = render(&t);
        assert_eq!(s.len(), 48_000);
        let at = (86.0 * FRAME_SECONDS * RATE as f64) as usize;
        assert!(s[..at].iter().all(|&v| v == 0.0), "silence before the note");
        let f = strongest(&s[at + 480..at + 4800], 440.0);
        assert!((f - 440.0).abs() < 3.0, "frequency {f}");
        let peak = s.iter().fold(0f32, |m, &v| m.max(v.abs()));
        assert!((peak - PEAK).abs() < 1e-4);
        // The note has stopped 0.5 s after its end.
        assert!(s[at + 24_000..].iter().all(|&v| v.abs() < 1e-3));
    }

    #[test]
    fn notes_after_the_end_are_dropped_and_silence_stays_zero() {
        let t = track(
            vec![Note {
                start: 1000,
                len: 10,
                pitch: 60,
                velocity: 100,
            }],
            500,
        );
        let s = render(&t);
        assert_eq!(s.len(), 12_000);
        assert!(s.iter().all(|&v| v == 0.0));
    }
}
