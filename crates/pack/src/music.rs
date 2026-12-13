//! The MUS section: the music as notes.
//!
//! One frame of the note times is [`FRAME_SECONDS`] seconds. The engine
//! plays the notes with one simple synth.
//!
//! Layout (all numbers little endian, `v` is an unsigned LEB128 number):
//! `u32` count of tracks, then for each track: `u32` sound index, `u32`
//! length in milliseconds, `u32` note count, then the columns of the notes
//! in this order: `v` start (the frames after the start of the note before
//! it), `v` length in frames, `u8` MIDI pitch, `u8` velocity (0 to 127).
//! Columns of one kind sit together, because zstd packs them better.

/// The length of one frame of the note times: 256 samples at 22,050 Hz.
pub const FRAME_SECONDS: f64 = 256.0 / 22_050.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Note {
    /// The start in frames from the start of the track.
    pub start: u32,
    pub len: u32,
    pub pitch: u8,
    pub velocity: u8,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Track {
    /// The index of the sound (SOND) that this track replaces.
    pub sound: u32,
    pub length_ms: u32,
    /// The notes, in the order of their start.
    pub notes: Vec<Note>,
}

impl Track {
    pub fn seconds(&self) -> f64 {
        self.length_ms as f64 / 1000.0
    }
}

fn put_v(out: &mut Vec<u8>, mut v: u32) {
    loop {
        let b = (v & 0x7F) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

fn get_v(d: &[u8], at: &mut usize) -> Option<u32> {
    let mut v = 0u32;
    for shift in (0..35).step_by(7) {
        let b = *d.get(*at)?;
        *at += 1;
        v |= ((b & 0x7F) as u32).checked_shl(shift)?;
        if b & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

/// Writes the section. The notes of each track must be in start order.
pub fn encode_section(tracks: &[Track]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(tracks.len() as u32).to_le_bytes());
    for t in tracks {
        out.extend_from_slice(&t.sound.to_le_bytes());
        out.extend_from_slice(&t.length_ms.to_le_bytes());
        out.extend_from_slice(&(t.notes.len() as u32).to_le_bytes());
        let mut prev = 0;
        for n in &t.notes {
            put_v(&mut out, n.start.saturating_sub(prev));
            prev = n.start;
        }
        for n in &t.notes {
            put_v(&mut out, n.len);
        }
        out.extend(t.notes.iter().map(|n| n.pitch));
        out.extend(t.notes.iter().map(|n| n.velocity));
    }
    out
}

/// Reads the section. Returns `None` if the bytes are damaged.
pub fn decode_section(d: &[u8]) -> Option<Vec<Track>> {
    let u32_at = |at: usize| Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?));
    let count = u32_at(0)? as usize;
    let mut at = 4;
    let mut out = Vec::with_capacity(count.min(d.len()));
    for _ in 0..count {
        let sound = u32_at(at)?;
        let length_ms = u32_at(at + 4)?;
        let n = u32_at(at + 8)? as usize;
        at += 12;
        let mut notes = Vec::with_capacity(n.min(d.len()));
        let mut start = 0u32;
        for _ in 0..n {
            start = start.checked_add(get_v(d, &mut at)?)?;
            notes.push(Note {
                start,
                len: 0,
                pitch: 0,
                velocity: 0,
            });
        }
        for note in notes.iter_mut() {
            note.len = get_v(d, &mut at)?;
        }
        let pitches = d.get(at..at + n)?;
        let velocities = d.get(at + n..at + 2 * n)?;
        for (i, note) in notes.iter_mut().enumerate() {
            note.pitch = pitches[i];
            note.velocity = velocities[i];
        }
        at += 2 * n;
        out.push(Track {
            sound,
            length_ms,
            notes,
        });
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(start: u32, len: u32, pitch: u8) -> Note {
        Note {
            start,
            len,
            pitch,
            velocity: 100,
        }
    }

    #[test]
    fn section_round_trip() {
        let tracks = vec![
            Track {
                sound: 7,
                length_ms: 91_000,
                notes: vec![note(0, 12, 60), note(0, 300, 64), note(70_000, 1, 127)],
            },
            Track::default(),
        ];
        let bytes = encode_section(&tracks);
        assert_eq!(decode_section(&bytes), Some(tracks));
    }

    #[test]
    fn damaged_section_is_refused() {
        let tracks = vec![Track {
            sound: 1,
            length_ms: 1,
            notes: vec![note(5, 200, 60)],
        }];
        let bytes = encode_section(&tracks);
        assert_eq!(decode_section(&bytes[..bytes.len() - 1]), None);
        // A number that does not end.
        let mut bad = bytes[..16].to_vec();
        bad.extend_from_slice(&[0xFF; 8]);
        assert_eq!(decode_section(&bad), None);
    }

    #[test]
    fn numbers_take_one_byte_up_to_127() {
        let mut v = Vec::new();
        put_v(&mut v, 127);
        assert_eq!(v, [127]);
        put_v(&mut v, 128);
        assert_eq!(v, [127, 0x80, 1]);
    }
}
