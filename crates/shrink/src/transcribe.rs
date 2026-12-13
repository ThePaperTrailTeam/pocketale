//! Finds the notes of a music track with the basic-pitch model.
//!
//! The steps follow basic-pitch 0.4.0 (Apache License 2.0, by Spotify): the
//! audio at 22,050 Hz goes through the model in windows that overlap, and
//! the note step turns the frame and onset activations into notes. This
//! module is a new implementation of those steps in Rust. It does not make
//! pitch bends, because the synth of the engine does not play them.

use std::collections::BinaryHeap;

use pocketale_pack::music::{FRAME_SECONDS, Note};
use tract_onnx::prelude::*;

/// The model of basic-pitch 0.4.0. See `models/basic-pitch/README.md`.
const MODEL: &[u8] = include_bytes!("../models/basic-pitch/nmp.onnx");

/// The sample rate of the model input.
pub const RATE: u32 = 22_050;
const HOP: usize = 256;
/// The samples in one model window: two seconds less one hop.
const WINDOW: usize = 2 * RATE as usize - HOP;
/// The frames in one model window.
const WINDOW_FRAMES: usize = 172;
const OVERLAP_FRAMES: usize = 30;
const OVERLAP: usize = OVERLAP_FRAMES * HOP;
const KEYS: usize = 88;
/// The MIDI pitch of the first key.
const MIDI_OFFSET: u8 = 21;

/// The settings of the note step. The defaults are the defaults of
/// basic-pitch.
#[derive(Debug, Clone, Copy)]
pub struct Settings {
    pub onset_threshold: f32,
    pub frame_threshold: f32,
    /// A note must be longer than this many frames.
    pub min_note_frames: usize,
    /// The frames below the frame threshold that end a note.
    pub energy_tolerance: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            onset_threshold: 0.5,
            frame_threshold: 0.3,
            min_note_frames: 11,
            energy_tolerance: 11,
        }
    }
}

/// The activations of the model: one row of 88 keys for each frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Activations {
    pub frames: Vec<[f32; KEYS]>,
    pub onsets: Vec<[f32; KEYS]>,
}

type Plan = std::sync::Arc<TypedRunnableModel>;

pub struct Transcriber {
    plan: Plan,
    /// The positions of the frame and the onset outputs.
    frames: usize,
    onsets: usize,
}

impl Transcriber {
    pub fn new() -> TractResult<Transcriber> {
        let model = tract_onnx::onnx()
            .model_for_read(&mut std::io::Cursor::new(MODEL))?
            .with_input_fact(0, f32::fact([1, WINDOW, 1]).into())?;
        // basic-pitch reads the frames from output 1 and the onsets from
        // output 2 of the saved model.
        let position = |suffix: &str| -> TractResult<usize> {
            model
                .output_outlets()?
                .iter()
                .position(|o| model.node(o.node).name.ends_with(suffix))
                .ok_or_else(|| TractError::msg(format!("the model has no output {suffix}")))
        };
        let frames = position(":1")?;
        let onsets = position(":2")?;
        let plan = model.into_optimized()?.into_runnable()?;
        Ok(Transcriber {
            plan,
            frames,
            onsets,
        })
    }

    /// Runs the model on mono audio at [`RATE`] Hz.
    pub fn activations(&self, audio: &[f32]) -> TractResult<Activations> {
        let mut padded = vec![0f32; OVERLAP / 2];
        padded.extend_from_slice(audio);
        let hop = WINDOW - OVERLAP;
        let keep = audio.len() * WINDOW_FRAMES / 2 / RATE as usize;
        let mut acts = Activations::default();
        let mut start = 0;
        while start < padded.len() {
            let mut w = padded[start..(start + WINDOW).min(padded.len())].to_vec();
            w.resize(WINDOW, 0.0);
            let input: Tensor = tract_ndarray::Array3::from_shape_vec((1, WINDOW, 1), w)?.into();
            let out = self.plan.run(tvec!(input.into()))?;
            let view = |i: usize| -> TractResult<Vec<f32>> {
                let t = out
                    .get(i)
                    .ok_or_else(|| TractError::msg("an output is missing"))?;
                Ok(t.to_plain_array_view::<f32>()?.iter().copied().collect())
            };
            let frames = view(self.frames)?;
            let onsets = view(self.onsets)?;
            for f in OVERLAP_FRAMES / 2..WINDOW_FRAMES - OVERLAP_FRAMES / 2 {
                let row = |s: &[f32]| -> [f32; KEYS] {
                    let mut r = [0f32; KEYS];
                    r.copy_from_slice(&s[f * KEYS..(f + 1) * KEYS]);
                    r
                };
                acts.frames.push(row(&frames));
                acts.onsets.push(row(&onsets));
            }
            start += hop;
        }
        acts.frames.truncate(keep);
        acts.onsets.truncate(keep);
        Ok(acts)
    }
}

/// Adds onsets where the frame activation jumps up.
fn inferred_onsets(acts: &Activations) -> Vec<[f32; KEYS]> {
    let n = acts.frames.len();
    let mut diff = vec![[0f32; KEYS]; n];
    let at = |t: isize, k: usize| {
        if t < 0 {
            0.0
        } else {
            acts.frames[t as usize][k]
        }
    };
    let mut max_diff = 0f32;
    for (t, row) in diff.iter_mut().enumerate().skip(2) {
        for (k, d) in row.iter_mut().enumerate() {
            let f = acts.frames[t][k];
            let m = (f - at(t as isize - 1, k)).min(f - at(t as isize - 2, k));
            *d = m.max(0.0);
            max_diff = max_diff.max(*d);
        }
    }
    let max_onset = acts
        .onsets
        .iter()
        .flat_map(|r| r.iter())
        .fold(0f32, |a, &b| a.max(b));
    let scale = if max_diff > 0.0 {
        max_onset / max_diff
    } else {
        0.0
    };
    acts.onsets
        .iter()
        .zip(&diff)
        .map(|(o, d)| {
            let mut r = [0f32; KEYS];
            for k in 0..KEYS {
                r[k] = o[k].max(d[k] * scale);
            }
            r
        })
        .collect()
}

/// Turns the activations into notes: (start frame, end frame, key,
/// amplitude). The order is the order of basic-pitch.
pub fn notes(acts: &Activations, s: Settings) -> Vec<(usize, usize, usize, f32)> {
    let n = acts.frames.len();
    if n < 3 {
        return Vec::new();
    }
    let onsets = inferred_onsets(acts);
    let mut energy = acts.frames.clone();
    let mut out = Vec::new();
    let clear = |e: &mut Vec<[f32; KEYS]>, t: usize, k: usize| {
        e[t][k] = 0.0;
        if k + 1 < KEYS {
            e[t][k + 1] = 0.0;
        }
        if k > 0 {
            e[t][k - 1] = 0.0;
        }
    };
    let mean = |a: usize, b: usize, k: usize| {
        acts.frames[a..b].iter().map(|r| r[k]).sum::<f32>() / (b - a).max(1) as f32
    };

    // The peaks of the onsets in time, latest first, then the higher key
    // first.
    let mut peaks = Vec::new();
    for t in 1..n - 1 {
        for k in 0..KEYS {
            let v = onsets[t][k];
            if v > onsets[t - 1][k] && v > onsets[t + 1][k] && v >= s.onset_threshold {
                peaks.push((t, k));
            }
        }
    }
    for &(start, k) in peaks.iter().rev() {
        if start >= n - 1 {
            continue;
        }
        let mut i = start + 1;
        let mut below = 0;
        while i < n - 1 && below < s.energy_tolerance {
            if energy[i][k] < s.frame_threshold {
                below += 1;
            } else {
                below = 0;
            }
            i += 1;
        }
        i -= below;
        if i - start <= s.min_note_frames {
            continue;
        }
        for t in start..i {
            clear(&mut energy, t, k);
        }
        out.push((start, i, k, mean(start, i, k)));
    }

    // The melodia step: follow the strongest energy that is left, forward
    // and back. A heap gives the largest value; a value that is zero now
    // is old and is dropped.
    let mut heap: BinaryHeap<(u32, std::cmp::Reverse<usize>)> = BinaryHeap::new();
    for (t, row) in energy.iter().enumerate() {
        for (k, &v) in row.iter().enumerate() {
            if v > s.frame_threshold {
                heap.push((v.to_bits(), std::cmp::Reverse(t * KEYS + k)));
            }
        }
    }
    while let Some((bits, std::cmp::Reverse(idx))) = heap.pop() {
        let (mid, k) = (idx / KEYS, idx % KEYS);
        if energy[mid][k].to_bits() != bits {
            continue;
        }
        energy[mid][k] = 0.0;
        let mut i = mid + 1;
        let mut below = 0;
        while i < n - 1 && below < s.energy_tolerance {
            if energy[i][k] < s.frame_threshold {
                below += 1;
            } else {
                below = 0;
            }
            clear(&mut energy, i, k);
            i += 1;
        }
        let end = i - 1 - below;
        let mut i = mid as isize - 1;
        let mut below = 0;
        while i > 0 && below < s.energy_tolerance {
            let t = i as usize;
            if energy[t][k] < s.frame_threshold {
                below += 1;
            } else {
                below = 0;
            }
            clear(&mut energy, t, k);
            i -= 1;
        }
        let start = (i + 1 + below as isize).max(0) as usize;
        if end <= start || end - start <= s.min_note_frames {
            continue;
        }
        out.push((start, end, k, mean(start, end, k)));
    }
    out
}

/// The time in seconds of a model frame. Each window of the model is a
/// little shorter than its frames, and basic-pitch moves the frames of
/// each window back by this offset.
fn frame_time(frame: usize) -> f64 {
    let window_offset =
        (HOP as f64 / RATE as f64) * (WINDOW_FRAMES as f64 - WINDOW as f64 / HOP as f64) + 0.0018;
    frame as f64 * FRAME_SECONDS - window_offset * (frame / WINDOW_FRAMES) as f64
}

/// Turns raw notes into the notes of a track, in start order.
pub fn to_track_notes(raw: &[(usize, usize, usize, f32)]) -> Vec<Note> {
    let mut out: Vec<Note> = raw
        .iter()
        .map(|&(a, b, k, amp)| {
            let start = (frame_time(a) / FRAME_SECONDS).round().max(0.0) as u32;
            let end = (frame_time(b) / FRAME_SECONDS).round().max(0.0) as u32;
            Note {
                start,
                len: end.saturating_sub(start).max(1),
                pitch: k as u8 + MIDI_OFFSET,
                velocity: (amp.clamp(0.0, 1.0) * 127.0).round() as u8,
            }
        })
        .collect();
    out.sort_by_key(|n| (n.start, n.pitch));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn acts(n: usize) -> Activations {
        Activations {
            frames: vec![[0.0; KEYS]; n],
            onsets: vec![[0.0; KEYS]; n],
        }
    }

    #[test]
    fn an_onset_and_held_frames_make_one_note() {
        let mut a = acts(60);
        a.onsets[5][39] = 0.9;
        for row in &mut a.frames[5..30] {
            row[39] = 0.8;
        }
        let n = notes(&a, Settings::default());
        assert_eq!(n.len(), 1);
        let (start, end, key, amp) = n[0];
        assert_eq!((start, end, key), (5, 30, 39));
        assert!((amp - 0.8).abs() < 1e-6);
    }

    #[test]
    fn a_short_note_is_dropped() {
        let mut a = acts(60);
        a.onsets[5][39] = 0.9;
        for row in &mut a.frames[5..15] {
            row[39] = 0.8;
        }
        assert!(notes(&a, Settings::default()).is_empty());
    }

    #[test]
    fn energy_with_no_onset_becomes_a_note_by_the_melodia_step() {
        let mut a = acts(80);
        // A slow rise gives no onset peak from the frame differences.
        for (t, row) in a.frames.iter_mut().enumerate().take(60).skip(20) {
            row[50] = 0.31 + 0.001 * t as f32;
        }
        let n = notes(&a, Settings::default());
        assert_eq!(n.len(), 1);
        assert_eq!((n[0].0, n[0].1, n[0].2), (20, 59, 50));
    }

    #[test]
    fn track_notes_are_sorted_with_midi_pitch() {
        let raw = [(200, 230, 48, 0.5), (10, 40, 39, 1.0)];
        let t = to_track_notes(&raw);
        assert_eq!(t[0].pitch, 60);
        assert_eq!((t[0].start, t[0].len, t[0].velocity), (10, 30, 127));
        // Frame 200 is in the second window, so it moves back a little.
        assert!(t[1].start < 200 && t[1].start >= 199);
        assert_eq!(t[1].velocity, 64);
    }

    #[test]
    fn the_model_finds_a_tone() {
        let tr = Transcriber::new().expect("model");
        let audio: Vec<f32> = (0..RATE as usize * 3)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                let env = if (0.5..2.5).contains(&t) { 0.5 } else { 0.0 };
                env * (2.0 * std::f32::consts::PI * 440.0 * t).sin()
            })
            .collect();
        let a = tr.activations(&audio).expect("run");
        assert_eq!(a.frames.len(), 3 * WINDOW_FRAMES / 2);
        let t = to_track_notes(&notes(&a, Settings::default()));
        let a4: Vec<_> = t.iter().filter(|n| n.pitch == 69).collect();
        assert_eq!(a4.len(), 1, "{t:?}");
        let start = a4[0].start as f64 * FRAME_SECONDS;
        let len = a4[0].len as f64 * FRAME_SECONDS;
        assert!((start - 0.5).abs() < 0.1, "start {start}");
        assert!((len - 2.0).abs() < 0.2, "length {len}");
    }
}
