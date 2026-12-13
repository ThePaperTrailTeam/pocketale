//! Loads game.utp: the game data for the runtime, and the graphics.
//!
//! The chunk sections hold whole chunks with their original offsets. The
//! loader puts each chunk back at its offset in one buffer, because the
//! pointers inside the chunks are offsets in the original file. The space
//! of the chunks that other sections replace (texture pages, audio) stays
//! zero.

use std::{collections::HashMap, fmt, sync::Arc};

use pocketale_gmdata::{Chunk, Form};
use pocketale_pack::{
    Kind, Pack,
    graphics::Graphics,
    music::{self, Track},
    sound,
};
use pocketale_runtime::GameData;

use crate::{mixer::Clip, sounds::Sounds};

#[derive(Debug)]
pub enum LoadError {
    Pack(pocketale_pack::Error),
    MissingSection(Kind),
    Damaged(Kind),
    Game(String),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Pack(e) => write!(f, "{e}"),
            LoadError::MissingSection(k) => write!(f, "game.utp has no section {k}"),
            LoadError::Damaged(k) => write!(f, "the section {k} of game.utp is damaged"),
            LoadError::Game(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for LoadError {}

/// The chunk sections, in the order the loader reads them.
const CHUNK_SECTIONS: [Kind; 5] = [
    Kind::META,
    Kind::TEXT,
    Kind::CODE,
    Kind::ROOMS,
    Kind::OBJECTS,
];

/// One chunk from a chunk section: name, original offset, bytes.
type ChunkCopy = ([u8; 4], usize, Vec<u8>);

fn read_chunks(d: &[u8]) -> Option<Vec<ChunkCopy>> {
    let count = u32::from_le_bytes(d.get(0..4)?.try_into().ok()?) as usize;
    let mut at = 4;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let name: [u8; 4] = d.get(at..at + 4)?.try_into().ok()?;
        let offset = u32::from_le_bytes(d.get(at + 4..at + 8)?.try_into().ok()?) as usize;
        let len = u32::from_le_bytes(d.get(at + 8..at + 12)?.try_into().ok()?) as usize;
        out.push((name, offset, d.get(at + 12..at + 12 + len)?.to_vec()));
        at += 12 + len;
    }
    Some(out)
}

/// Rebuilds the buffer of the original file from the chunk sections.
/// Returns the buffer and its chunk list.
pub fn rebuild(pack: &Pack<'_>) -> Result<(Vec<u8>, Vec<Chunk>), LoadError> {
    let mut chunks = Vec::new();
    for kind in CHUNK_SECTIONS {
        let bytes = pack
            .section(kind)
            .map_err(LoadError::Pack)?
            .ok_or(LoadError::MissingSection(kind))?;
        chunks.extend(read_chunks(&bytes).ok_or(LoadError::Damaged(kind))?);
    }
    let size = chunks
        .iter()
        .map(|(_, off, b)| off + b.len())
        .max()
        .unwrap_or(0);
    let mut buf = vec![0u8; size];
    let mut list = Vec::with_capacity(chunks.len());
    for (name, offset, bytes) in chunks {
        buf[offset..offset + bytes.len()].copy_from_slice(&bytes);
        list.push(Chunk {
            name,
            offset,
            len: bytes.len(),
        });
    }
    list.sort_by_key(|c| c.offset);
    Ok((buf, list))
}

/// Everything the engine needs to play.
pub struct Loaded {
    pub data: GameData,
    pub graphics: std::rc::Rc<Graphics>,
    pub sounds: Sounds,
}

/// The size of each background image, from the bounding box of its page
/// item.
pub fn background_sizes(graphics: &Graphics, data: &GameData) -> Vec<[f64; 2]> {
    let by_item: HashMap<u32, [f64; 2]> = graphics
        .items
        .iter()
        .map(|i| {
            let p = i.placement;
            (i.page_item, [p.bound_w as f64, p.bound_h as f64])
        })
        .collect();
    data.backgrounds
        .iter()
        .map(|b| {
            b.page_item
                .and_then(|p| by_item.get(&(p as u32)))
                .copied()
                .unwrap_or([0.0, 0.0])
        })
        .collect()
}

/// Reads the MUS section. Returns the notes and the volume of each track,
/// by sound index, and sets the length of each track in `data`.
pub fn tracks(
    pack: &Pack<'_>,
    data: &mut GameData,
) -> Result<HashMap<usize, (Track, f32)>, LoadError> {
    let Some(bytes) = pack.section(Kind::MUSIC).map_err(LoadError::Pack)? else {
        return Ok(HashMap::new());
    };
    let list = music::decode_section(&bytes).ok_or(LoadError::Damaged(Kind::MUSIC))?;
    let mut out = HashMap::new();
    for t in list {
        let s = t.sound as usize;
        let Some(snd) = data.sounds.get(s) else {
            return Err(LoadError::Damaged(Kind::MUSIC));
        };
        let volume = snd.volume;
        data.sound_len[s] = Some(t.seconds());
        out.insert(s, (t, volume));
    }
    Ok(out)
}

/// Decodes the SFX section. Returns the samples and the volume of each
/// sound, by sound index, and sets the length of each sound in `data`.
pub fn clips(pack: &Pack<'_>, data: &mut GameData) -> Result<Vec<Option<(Clip, f32)>>, LoadError> {
    let Some(bytes) = pack.section(Kind::SOUND).map_err(LoadError::Pack)? else {
        return Ok(vec![None; data.sounds.len()]);
    };
    let encoded = sound::decode_section(&bytes).ok_or(LoadError::Damaged(Kind::SOUND))?;
    let mut decoded: Vec<Option<Arc<[f32]>>> = vec![None; encoded.len()];
    let mut out = Vec::with_capacity(data.sounds.len());
    for (i, snd) in data.sounds.iter().enumerate() {
        let clip = snd.audo().and_then(|a| {
            if decoded.get(a)?.is_none() {
                decoded[a] = Some(encoded[a].decode()?.into());
            }
            decoded[a].clone()
        });
        if let Some(samples) = &clip {
            data.sound_len[i] = Some(samples.len() as f64 / sound::RATE as f64);
        }
        out.push(clip.map(|samples| {
            (
                Clip {
                    rate: sound::RATE,
                    samples,
                },
                snd.volume,
            )
        }));
    }
    Ok(out)
}

pub fn load(file: &[u8]) -> Result<Loaded, LoadError> {
    let pack = Pack::parse(file).map_err(LoadError::Pack)?;
    let (buf, chunks) = rebuild(&pack)?;
    let form = Form { data: &buf, chunks };
    let mut data = GameData::load(&form).map_err(|e| LoadError::Game(e.to_string()))?;
    let clips = clips(&pack, &mut data)?;
    let tracks = tracks(&pack, &mut data)?;
    let gfx_bytes = pack
        .section(Kind::GRAPHICS)
        .map_err(LoadError::Pack)?
        .ok_or(LoadError::MissingSection(Kind::GRAPHICS))?;
    let graphics = Graphics::decode(&gfx_bytes).ok_or(LoadError::Damaged(Kind::GRAPHICS))?;
    data.background_size = background_sizes(&graphics, &data);
    Ok(Loaded {
        data,
        graphics: std::rc::Rc::new(graphics),
        sounds: Sounds::new(clips, tracks),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pocketale_pack::PackWriter;

    /// A chunk section with chunks of (name, offset, bytes).
    fn section(chunks: &[(&[u8; 4], u32, &[u8])]) -> Vec<u8> {
        let mut out = (chunks.len() as u32).to_le_bytes().to_vec();
        for (name, offset, bytes) in chunks {
            out.extend_from_slice(*name);
            out.extend_from_slice(&offset.to_le_bytes());
            out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            out.extend_from_slice(bytes);
        }
        out
    }

    fn pack(with_rooms: bool) -> Vec<u8> {
        let mut w = PackWriter::new([0; 32]);
        w.add(Kind::META, &section(&[(b"OPTN", 30, &[7, 8])]))
            .unwrap();
        w.add(Kind::TEXT, &section(&[(b"STRG", 8, &[1, 2, 3])]))
            .unwrap();
        w.add(Kind::CODE, &section(&[])).unwrap();
        if with_rooms {
            w.add(Kind::ROOMS, &section(&[])).unwrap();
        }
        w.add(Kind::OBJECTS, &section(&[])).unwrap();
        w.finish()
    }

    #[test]
    fn chunks_go_back_to_their_offsets() {
        let file = pack(true);
        let p = Pack::parse(&file).unwrap();
        let (buf, chunks) = rebuild(&p).unwrap();
        assert_eq!(buf.len(), 32);
        assert_eq!(&buf[8..11], &[1, 2, 3]);
        assert_eq!(&buf[30..32], &[7, 8]);
        assert_eq!(buf[20], 0, "space between chunks stays zero");
        let names: Vec<&[u8; 4]> = chunks.iter().map(|c| &c.name).collect();
        assert_eq!(names, [b"STRG", b"OPTN"], "the list is in file order");
    }

    #[test]
    fn a_missing_section_is_an_error() {
        let file = pack(false);
        let p = Pack::parse(&file).unwrap();
        assert!(matches!(
            rebuild(&p),
            Err(LoadError::MissingSection(Kind::ROOMS))
        ));
    }

    fn sound(name: &str, audio: i32, volume: f32) -> pocketale_gmdata::audio::Sound {
        pocketale_gmdata::audio::Sound {
            name: name.into(),
            flags: pocketale_gmdata::audio::FLAG_REGULAR | pocketale_gmdata::audio::FLAG_EMBEDDED,
            file_name: String::new(),
            volume,
            pitch: 1.0,
            group: 0,
            audio,
        }
    }

    /// A sound that streams from a file. Its audio index is 0, as in the
    /// files of the game, and it must not take the samples of entry 0.
    fn music() -> pocketale_gmdata::audio::Sound {
        pocketale_gmdata::audio::Sound {
            flags: pocketale_gmdata::audio::FLAG_REGULAR,
            ..sound("music", 0, 1.0)
        }
    }

    #[test]
    fn clips_follow_the_audio_index_of_each_sound() {
        let tone: Vec<f32> = (0..2400).map(|i| (i as f32 * 0.1).sin() * 0.5).collect();
        let enc = pocketale_shrink::sound::encode(&tone, 24_000).unwrap();
        let mut w = PackWriter::new([0; 32]);
        w.add(Kind::SOUND, &sound::encode_section(&[enc])).unwrap();
        let file = w.finish();
        let p = Pack::parse(&file).unwrap();
        let mut data = GameData {
            sounds: vec![sound("a", 0, 0.5), music(), sound("b", 0, 1.0)],
            sound_len: vec![None; 3],
            ..Default::default()
        };
        let c = clips(&p, &mut data).unwrap();
        let (a, vol) = c[0].clone().unwrap();
        assert_eq!((a.samples.len(), vol), (2400, 0.5));
        assert!(c[1].is_none());
        // Two sounds that use one entry share its samples.
        assert!(Arc::ptr_eq(&a.samples, &c[2].as_ref().unwrap().0.samples));
        assert_eq!(data.sound_len, vec![Some(0.1), None, Some(0.1)]);
    }

    #[test]
    fn no_sound_section_gives_no_clips() {
        let file = PackWriter::new([0; 32]).finish();
        let p = Pack::parse(&file).unwrap();
        let mut data = GameData {
            sounds: vec![sound("a", 0, 1.0)],
            sound_len: vec![None],
            ..Default::default()
        };
        assert!(clips(&p, &mut data).unwrap()[0].is_none());
    }

    #[test]
    fn tracks_set_the_length_of_their_sound() {
        let t = Track {
            sound: 1,
            length_ms: 2500,
            notes: Vec::new(),
        };
        let mut w = PackWriter::new([0; 32]);
        w.add(
            Kind::MUSIC,
            &music::encode_section(std::slice::from_ref(&t)),
        )
        .unwrap();
        let file = w.finish();
        let p = Pack::parse(&file).unwrap();
        let mut data = GameData {
            sounds: vec![sound("a", 0, 1.0), music()],
            sound_len: vec![None; 2],
            ..Default::default()
        };
        let m = tracks(&p, &mut data).unwrap();
        assert_eq!(m[&1], (t, 1.0));
        assert_eq!(data.sound_len, vec![None, Some(2.5)]);
        // A track of a sound that does not exist is damage.
        data.sounds.pop();
        assert!(tracks(&p, &mut data).is_err());
    }
}
