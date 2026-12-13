//! SOND and AUDO: the sounds and the audio data in data.win.
//!
//! AUDO layout: a pointer list. Each entry is a `u32` length and the bytes
//! of a WAV or Ogg file.
//!
//! SOND layout (GameMaker 1.4, bytecode 14 or higher): a pointer list. Each
//! entry: name pointer, `u32` flags, type pointer, file name pointer, `u32`
//! effects, `f32` volume, `f32` pitch, `i32` audio group (when the flag
//! `REGULAR` is set) or a `u32` preload value, then the `i32` index of the
//! AUDO entry. An index of -1 means that the sound is a file outside
//! data.win, for example the music.

use crate::{Error, Form, reader::Reader};

/// The flag that marks a sound of the new audio system.
pub const FLAG_REGULAR: u32 = 0x64;
/// The flag that marks a sound with its data in AUDO.
pub const FLAG_EMBEDDED: u32 = 0x1;
/// The flag that marks a sound with compressed data in AUDO.
pub const FLAG_COMPRESSED: u32 = 0x2;

/// One AUDO entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioData {
    /// The offset of the audio bytes, after the length field.
    pub offset: usize,
    pub len: usize,
}

/// One SOND entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Sound {
    pub name: String,
    pub flags: u32,
    pub file_name: String,
    pub volume: f32,
    pub pitch: f32,
    /// The audio group, or -1 when the entry has no group field.
    pub group: i32,
    /// The index of the AUDO entry, or -1 for an external file.
    pub audio: i32,
}

impl Sound {
    /// The index of the AUDO entry of this sound. A sound with no AUDO data
    /// streams from the file `file_name` next to the data file, whatever
    /// its audio index is.
    pub fn audo(&self) -> Option<usize> {
        if self.flags & (FLAG_EMBEDDED | FLAG_COMPRESSED) == 0 {
            return None;
        }
        usize::try_from(self.audio).ok()
    }

    /// True if the sound streams from a file next to the data file.
    pub fn streams(&self) -> bool {
        self.flags & (FLAG_EMBEDDED | FLAG_COMPRESSED) == 0
    }
}

pub fn read_audio(form: &Form<'_>) -> Result<Vec<AudioData>, Error> {
    let Some(chunk) = form.chunk(b"AUDO") else {
        return Ok(Vec::new());
    };
    let r = Reader::new(form.data);
    r.ptr_list(chunk.offset, "AUDO list")?
        .into_iter()
        .map(|at| {
            let len = r.u32(at, "AUDO length")? as usize;
            let offset = at + 4;
            if offset.saturating_add(len) > form.data.len() {
                return Err(Error::Truncated {
                    at,
                    what: "AUDO data",
                });
            }
            Ok(AudioData { offset, len })
        })
        .collect()
}

pub fn read_sounds(form: &Form<'_>, bytecode_version: u8) -> Result<Vec<Sound>, Error> {
    let Some(chunk) = form.chunk(b"SOND") else {
        return Ok(Vec::new());
    };
    let r = Reader::new(form.data);
    r.ptr_list(chunk.offset, "SOND list")?
        .into_iter()
        .map(|at| {
            let flags = r.u32(at + 4, "SOND flags")?;
            let has_group = flags & FLAG_REGULAR == FLAG_REGULAR && bytecode_version >= 14;
            Ok(Sound {
                name: r.string_ptr(at, "SOND name")?.to_owned(),
                flags,
                file_name: r.string_ptr(at + 12, "SOND file name")?.to_owned(),
                volume: r.f32(at + 20, "SOND volume")?,
                pitch: r.f32(at + 24, "SOND pitch")?,
                group: if has_group {
                    r.i32(at + 28, "SOND group")?
                } else {
                    -1
                },
                audio: r.i32(at + 32, "SOND audio index")?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writer::FormWriter;

    #[test]
    fn reads_audio_and_sounds() {
        let mut w = FormWriter::new();
        w.begin_chunk(b"STRG");
        w.u32(0);
        let name_a = w.string("snd_a");
        let file_a = w.string("snd_a.wav");
        let name_b = w.string("mus_b");
        let file_b = w.string("mus_b.ogg");
        w.end_chunk();

        w.begin_chunk(b"SOND");
        let slots = w.ptr_list(2);
        for (slot, (name, file, audio)) in slots
            .iter()
            .zip([(name_a, file_a, 0i32), (name_b, file_b, -1)])
        {
            let at = w.pos();
            w.patch(*slot, at);
            w.u32(name);
            w.u32(FLAG_REGULAR | 1);
            w.u32(0);
            w.u32(file);
            w.u32(0);
            w.f32(0.5);
            w.f32(1.0);
            w.i32(0);
            w.i32(audio);
        }
        w.end_chunk();

        w.begin_chunk(b"AUDO");
        let slots = w.ptr_list(1);
        let at = w.pos();
        w.patch(slots[0], at);
        w.u32(5);
        w.bytes(b"RIFF!");
        w.end_chunk();

        let data = w.finish();
        let form = Form::parse(&data).unwrap();
        let audio = read_audio(&form).unwrap();
        assert_eq!(
            audio,
            [AudioData {
                offset: at as usize + 4,
                len: 5
            }]
        );

        let sounds = read_sounds(&form, 16).unwrap();
        assert_eq!(sounds.len(), 2);
        assert_eq!(sounds[0].name, "snd_a");
        assert_eq!(sounds[0].file_name, "snd_a.wav");
        assert_eq!(sounds[0].volume, 0.5);
        assert_eq!(sounds[0].group, 0);
        assert_eq!(sounds[0].audio, 0);
        assert_eq!(sounds[1].audio, -1);
        assert_eq!(sounds[0].audo(), Some(0));
        assert_eq!(sounds[1].audo(), None);
    }

    #[test]
    fn a_streamed_sound_has_no_audo_entry_whatever_its_index() {
        let mut s = Sound {
            name: "mus".into(),
            flags: FLAG_REGULAR,
            file_name: "mus.ogg".into(),
            volume: 1.0,
            pitch: 1.0,
            group: 0,
            audio: 3,
        };
        assert!(s.streams());
        assert_eq!(s.audo(), None);
        s.flags = FLAG_REGULAR | FLAG_COMPRESSED;
        assert!(!s.streams());
        assert_eq!(s.audo(), Some(3));
    }

    #[test]
    fn audio_longer_than_file_is_an_error() {
        let mut w = FormWriter::new();
        w.begin_chunk(b"AUDO");
        let slots = w.ptr_list(1);
        let at = w.pos();
        w.patch(slots[0], at);
        w.u32(1000);
        w.end_chunk();
        let data = w.finish();
        let form = Form::parse(&data).unwrap();
        assert!(read_audio(&form).is_err());
    }
}
