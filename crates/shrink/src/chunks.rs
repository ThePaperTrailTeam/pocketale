//! First versions of the code, text, room, object and metadata sections.
//!
//! Each of these sections holds whole chunks of the game data file, with the
//! original offset of each chunk, because pointers inside a chunk are
//! offsets in the original file. Later parts of the work replace these with
//! compact tables.
//!
//! Layout: `u32` chunk count, then for each chunk: the 4-byte name, `u32`
//! original offset of the chunk data, `u32` length, and the bytes.

use pocketale_gmdata::Form;

/// The chunks that go into each section. A chunk that is in no list and is
/// not replaced by another section goes into the metadata section.
pub const TEXT: &[&[u8; 4]] = &[b"STRG"];
pub const CODE: &[&[u8; 4]] = &[b"CODE", b"VARI", b"FUNC", b"SCPT", b"GLOB"];
pub const ROOMS: &[&[u8; 4]] = &[b"ROOM"];
pub const OBJECTS: &[&[u8; 4]] = &[b"OBJT"];
/// Chunks that other sections replace: the graphics section holds the
/// texture pages and page items. The sound sections hold the audio.
pub const REPLACED: &[&[u8; 4]] = &[b"TXTR", b"TPAG", b"AUDO"];

/// Encodes the chunks with the given names.
pub fn encode(form: &Form<'_>, names: &[&[u8; 4]]) -> Vec<u8> {
    encode_where(form, |n| names.contains(&n))
}

/// Encodes every chunk that no other section holds.
pub fn encode_meta(form: &Form<'_>) -> Vec<u8> {
    let taken: Vec<&[u8; 4]> = [TEXT, CODE, ROOMS, OBJECTS, REPLACED]
        .iter()
        .flat_map(|l| l.iter().copied())
        .collect();
    encode_where(form, |n| !taken.contains(&n))
}

fn encode_where(form: &Form<'_>, keep: impl Fn(&[u8; 4]) -> bool) -> Vec<u8> {
    let chunks: Vec<_> = form.chunks.iter().filter(|c| keep(&c.name)).collect();
    let mut out = Vec::new();
    out.extend_from_slice(&(chunks.len() as u32).to_le_bytes());
    for c in chunks {
        out.extend_from_slice(&c.name);
        out.extend_from_slice(&(c.offset as u32).to_le_bytes());
        out.extend_from_slice(&(c.len as u32).to_le_bytes());
        out.extend_from_slice(form.bytes(c));
    }
    out
}

/// One chunk of a section: the name, the original offset, and the bytes.
pub type ChunkCopy = ([u8; 4], u32, Vec<u8>);

/// Reads a section that `encode` wrote.
pub fn decode(d: &[u8]) -> Option<Vec<ChunkCopy>> {
    let count = u32::from_le_bytes(d.get(0..4)?.try_into().ok()?) as usize;
    let mut at = 4;
    let mut out = Vec::new();
    for _ in 0..count {
        let name: [u8; 4] = d.get(at..at + 4)?.try_into().ok()?;
        let offset = u32::from_le_bytes(d.get(at + 4..at + 8)?.try_into().ok()?);
        let len = u32::from_le_bytes(d.get(at + 8..at + 12)?.try_into().ok()?) as usize;
        let bytes = d.get(at + 12..at + 12 + len)?.to_vec();
        at += 12 + len;
        out.push((name, offset, bytes));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pocketale_gmdata::writer::FormWriter;

    #[test]
    fn chunks_come_back_with_their_offsets() {
        let mut w = FormWriter::new();
        for (name, body) in [
            (b"STRG", &b"abc"[..]),
            (b"CODE", b"xy"),
            (b"TXTR", b"pp"),
            (b"OPTN", b"o"),
        ] {
            w.begin_chunk(name);
            w.bytes(body);
            w.end_chunk();
        }
        let data = w.finish();
        let form = Form::parse(&data).unwrap();
        let text = decode(&encode(&form, TEXT)).unwrap();
        assert_eq!(text, [(*b"STRG", 16, b"abc".to_vec())]);
        let meta = decode(&encode_meta(&form)).unwrap();
        let names: Vec<[u8; 4]> = meta.iter().map(|m| m.0).collect();
        // TXTR is replaced by the graphics, and STRG and CODE have sections.
        assert_eq!(names, [*b"OPTN"]);
        assert_eq!(decode(&encode(&form, TEXT)[..5]), None);
    }
}
