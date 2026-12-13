//! game.utp: the compact game file of pocketale.
//!
//! Layout (all numbers little endian):
//!
//! | Offset | Size | Value                                   |
//! |--------|------|-----------------------------------------|
//! | 0      | 4    | magic `PTUP`                            |
//! | 4      | 2    | format version                          |
//! | 6      | 2    | number of sections                      |
//! | 8      | 32   | SHA-256 of the input game data file     |
//! | 40     | 20*n | section table                           |
//!
//! A table entry: 4-byte kind, `u32` codec (0 raw, 1 zstd), `u32` offset,
//! `u32` packed length, `u32` unpacked length.

pub mod graphics;
pub mod music;
pub mod sound;

use std::{fmt, io::Read};

pub const MAGIC: [u8; 4] = *b"PTUP";
pub const VERSION: u16 = 1;
const HEADER: usize = 40;
const ENTRY: usize = 20;

const CODEC_RAW: u32 = 0;
const CODEC_ZSTD: u32 = 1;

/// The kind of a section, as four ASCII bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Kind(pub [u8; 4]);

impl Kind {
    pub const GRAPHICS: Kind = Kind(*b"GFX ");
    pub const TEXT: Kind = Kind(*b"TEXT");
    pub const CODE: Kind = Kind(*b"CODE");
    pub const ROOMS: Kind = Kind(*b"ROOM");
    pub const OBJECTS: Kind = Kind(*b"OBJT");
    pub const SOUND: Kind = Kind(*b"SFX ");
    pub const MUSIC: Kind = Kind(*b"MUS ");
    pub const META: Kind = Kind(*b"META");

    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0).unwrap_or("????")
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str().trim_end())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    BadMagic,
    BadVersion(u16),
    Truncated {
        what: &'static str,
    },
    BadCodec(u32),
    Decompress(String),
    SizeMismatch {
        kind: Kind,
        expected: u32,
        got: usize,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::BadMagic => write!(f, "the file is not a game.utp file"),
            Error::BadVersion(v) => write!(f, "the format version {v} is not supported"),
            Error::Truncated { what } => write!(f, "the file stops in the {what}"),
            Error::BadCodec(c) => write!(f, "the codec {c} is not known"),
            Error::Decompress(e) => write!(f, "a section does not decompress: {e}"),
            Error::SizeMismatch {
                kind,
                expected,
                got,
            } => {
                write!(f, "the section {kind} has {got} bytes, not {expected}")
            }
        }
    }
}

impl std::error::Error for Error {}

/// One entry of the section table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub kind: Kind,
    codec: u32,
    offset: u32,
    pub packed: u32,
    pub unpacked: u32,
}

/// A parsed game.utp file.
#[derive(Debug, Clone)]
pub struct Pack<'a> {
    data: &'a [u8],
    pub input_hash: [u8; 32],
    pub entries: Vec<Entry>,
}

fn u16_at(d: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(d.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?))
}

impl<'a> Pack<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, Error> {
        if data.len() < HEADER {
            return Err(Error::Truncated { what: "header" });
        }
        if data[0..4] != MAGIC {
            return Err(Error::BadMagic);
        }
        let version = u16_at(data, 4).ok_or(Error::Truncated { what: "header" })?;
        if version != VERSION {
            return Err(Error::BadVersion(version));
        }
        let count = u16_at(data, 6).ok_or(Error::Truncated { what: "header" })? as usize;
        let mut input_hash = [0u8; 32];
        input_hash.copy_from_slice(&data[8..40]);
        let mut entries = Vec::with_capacity(count);
        for i in 0..count {
            let at = HEADER + i * ENTRY;
            let t = Error::Truncated {
                what: "section table",
            };
            let kind = Kind(
                data.get(at..at + 4)
                    .ok_or(t.clone())?
                    .try_into()
                    .map_err(|_| t.clone())?,
            );
            let codec = u32_at(data, at + 4).ok_or(t.clone())?;
            let offset = u32_at(data, at + 8).ok_or(t.clone())?;
            let packed = u32_at(data, at + 12).ok_or(t.clone())?;
            let unpacked = u32_at(data, at + 16).ok_or(t)?;
            if (offset as usize).saturating_add(packed as usize) > data.len() {
                return Err(Error::Truncated {
                    what: "section data",
                });
            }
            entries.push(Entry {
                kind,
                codec,
                offset,
                packed,
                unpacked,
            });
        }
        Ok(Pack {
            data,
            input_hash,
            entries,
        })
    }

    /// Returns the unpacked bytes of the first section of this kind.
    pub fn section(&self, kind: Kind) -> Result<Option<Vec<u8>>, Error> {
        let Some(e) = self.entries.iter().find(|e| e.kind == kind) else {
            return Ok(None);
        };
        let raw = &self.data[e.offset as usize..(e.offset + e.packed) as usize];
        let out = match e.codec {
            CODEC_RAW => raw.to_vec(),
            CODEC_ZSTD => {
                let mut src = raw;
                let mut dec = ruzstd::decoding::StreamingDecoder::new(&mut src)
                    .map_err(|err| Error::Decompress(err.to_string()))?;
                let mut out = Vec::with_capacity(e.unpacked as usize);
                dec.read_to_end(&mut out)
                    .map_err(|err| Error::Decompress(err.to_string()))?;
                out
            }
            c => return Err(Error::BadCodec(c)),
        };
        if out.len() != e.unpacked as usize {
            return Err(Error::SizeMismatch {
                kind,
                expected: e.unpacked,
                got: out.len(),
            });
        }
        Ok(Some(out))
    }
}

/// Builds a game.utp file.
#[cfg(feature = "write")]
pub struct PackWriter {
    input_hash: [u8; 32],
    sections: Vec<(Kind, u32, Vec<u8>, u32)>,
}

#[cfg(feature = "write")]
impl PackWriter {
    /// The zstd level. The shrinker runs one time, so it uses the highest
    /// level.
    pub const LEVEL: i32 = 22;

    pub fn new(input_hash: [u8; 32]) -> Self {
        PackWriter {
            input_hash,
            sections: Vec::new(),
        }
    }

    /// Adds a section. The writer compresses it with zstd, and keeps the raw
    /// bytes if zstd does not make them smaller.
    pub fn add(&mut self, kind: Kind, bytes: &[u8]) -> std::io::Result<()> {
        let packed = zstd::bulk::compress(bytes, Self::LEVEL)?;
        if packed.len() < bytes.len() {
            self.sections
                .push((kind, CODEC_ZSTD, packed, bytes.len() as u32));
        } else {
            self.sections
                .push((kind, CODEC_RAW, bytes.to_vec(), bytes.len() as u32));
        }
        Ok(())
    }

    pub fn finish(self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&VERSION.to_le_bytes());
        out.extend_from_slice(&(self.sections.len() as u16).to_le_bytes());
        out.extend_from_slice(&self.input_hash);
        let mut offset = (HEADER + ENTRY * self.sections.len()) as u32;
        for (kind, codec, packed, unpacked) in &self.sections {
            out.extend_from_slice(&kind.0);
            out.extend_from_slice(&codec.to_le_bytes());
            out.extend_from_slice(&offset.to_le_bytes());
            out.extend_from_slice(&(packed.len() as u32).to_le_bytes());
            out.extend_from_slice(&unpacked.to_le_bytes());
            offset += packed.len() as u32;
        }
        for (_, _, packed, _) in &self.sections {
            out.extend_from_slice(packed);
        }
        out
    }
}

// The tests need the writer. `cargo test --workspace` turns the feature on,
// because the shrinker depends on it.
#[cfg(test)]
#[cfg(feature = "write")]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        let mut w = PackWriter::new([7; 32]);
        w.add(Kind::TEXT, &b"hello ".repeat(200)).unwrap();
        w.add(Kind::CODE, &[1, 2, 3]).unwrap();
        w.add(Kind::ROOMS, &[]).unwrap();
        w.finish()
    }

    #[test]
    fn round_trip_of_three_sections() {
        let data = sample();
        let pack = Pack::parse(&data).unwrap();
        assert_eq!(pack.input_hash, [7; 32]);
        assert_eq!(
            pack.section(Kind::TEXT).unwrap().unwrap(),
            b"hello ".repeat(200)
        );
        assert_eq!(pack.section(Kind::CODE).unwrap().unwrap(), [1, 2, 3]);
        assert_eq!(
            pack.section(Kind::ROOMS).unwrap().unwrap(),
            Vec::<u8>::new()
        );
        assert_eq!(pack.section(Kind::MUSIC).unwrap(), None);
    }

    #[test]
    fn small_section_is_stored_raw() {
        let data = sample();
        let pack = Pack::parse(&data).unwrap();
        let code = pack.entries.iter().find(|e| e.kind == Kind::CODE).unwrap();
        assert_eq!(code.codec, CODEC_RAW);
        let text = pack.entries.iter().find(|e| e.kind == Kind::TEXT).unwrap();
        assert_eq!(text.codec, CODEC_ZSTD);
        assert!(text.packed < text.unpacked);
    }

    #[test]
    fn damage_gives_errors_and_not_panics() {
        let data = sample();
        assert_eq!(
            Pack::parse(&data[..10]).unwrap_err(),
            Error::Truncated { what: "header" }
        );
        assert_eq!(
            Pack::parse(&data[..50]).unwrap_err(),
            Error::Truncated {
                what: "section table"
            }
        );
        let mut bad = data.clone();
        bad[0] = b'X';
        assert_eq!(Pack::parse(&bad).unwrap_err(), Error::BadMagic);
        let cut = &data[..data.len() - 1];
        assert_eq!(
            Pack::parse(cut).unwrap_err(),
            Error::Truncated {
                what: "section data"
            }
        );
        // Damage inside the zstd data of the text section.
        let mut bad = data.clone();
        let pack = Pack::parse(&data).unwrap();
        let text = pack.entries.iter().find(|e| e.kind == Kind::TEXT).unwrap();
        for i in 0..text.packed as usize / 2 {
            bad[text.offset as usize + i] ^= 0xff;
        }
        let pack = Pack::parse(&bad).unwrap();
        assert!(pack.section(Kind::TEXT).is_err());
    }
}
