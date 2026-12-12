//! TXTR: the texture pages.
//!
//! Layout (GameMaker 1.4): a pointer list. Each entry is a `u32` "scaled"
//! value and a pointer to the image data. The image data is a PNG file.
//! The format does not store the PNG length, so the reader walks the PNG
//! chunks up to and with IEND.

use crate::{Error, Form, reader::Reader};

/// One texture page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Texture {
    /// The offset of the PNG data.
    pub offset: usize,
    /// The length of the PNG data.
    pub png_len: usize,
}

const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

/// Returns the length of the PNG file that starts at `at`.
pub fn png_len(data: &[u8], at: usize) -> Result<usize, Error> {
    let what = "PNG data";
    if data.get(at..at + 8) != Some(&PNG_SIGNATURE[..]) {
        return Err(Error::Truncated { at, what });
    }
    let r = Reader::new(data);
    let mut pos = at + 8;
    loop {
        // A PNG chunk: u32 length (big endian), 4-byte type, data, u32 CRC.
        let len = r.u32(pos, what)?.swap_bytes() as usize;
        let kind = data
            .get(pos + 4..pos + 8)
            .ok_or(Error::Truncated { at: pos, what })?;
        let next = pos
            .checked_add(12 + len)
            .filter(|&n| n <= data.len())
            .ok_or(Error::Truncated { at: pos, what })?;
        if kind == b"IEND" {
            return Ok(next - at);
        }
        pos = next;
    }
}

pub fn read(form: &Form<'_>) -> Result<Vec<Texture>, Error> {
    let Some(chunk) = form.chunk(b"TXTR") else {
        return Ok(Vec::new());
    };
    let r = Reader::new(form.data);
    let mut out = Vec::new();
    for entry in r.ptr_list(chunk.offset, "TXTR list")? {
        // Some games keep a texture outside data.win. Its pointer is zero.
        let Some(offset) = r.ptr(entry + 4, "TXTR data pointer")? else {
            continue;
        };
        out.push(Texture {
            offset,
            png_len: png_len(form.data, offset)?,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writer::FormWriter;

    /// A PNG with a header chunk and an empty IEND. The chunk contents do not
    /// matter to the reader.
    pub(crate) fn fake_png(body: &[u8]) -> Vec<u8> {
        let mut v = PNG_SIGNATURE.to_vec();
        v.extend_from_slice(&(body.len() as u32).to_be_bytes());
        v.extend_from_slice(b"IHDR");
        v.extend_from_slice(body);
        v.extend_from_slice(&[0; 4]);
        v.extend_from_slice(&0u32.to_be_bytes());
        v.extend_from_slice(b"IEND");
        v.extend_from_slice(&[0; 4]);
        v
    }

    #[test]
    fn reads_png_length_of_each_page() {
        let mut w = FormWriter::new();
        w.begin_chunk(b"TXTR");
        let slots = w.ptr_list(2);
        let mut data_slots = Vec::new();
        for s in &slots {
            let at = w.pos();
            w.patch(*s, at);
            w.u32(0);
            data_slots.push(w.slot());
        }
        let a = fake_png(&[1; 13]);
        let b = fake_png(&[2; 30]);
        let a_at = w.pos();
        w.bytes(&a);
        let b_at = w.pos();
        w.bytes(&b);
        w.patch(data_slots[0], a_at);
        w.patch(data_slots[1], b_at);
        w.end_chunk();
        let data = w.finish();
        let form = Form::parse(&data).unwrap();
        let pages = read(&form).unwrap();
        assert_eq!(
            pages,
            [
                Texture {
                    offset: a_at as usize,
                    png_len: a.len()
                },
                Texture {
                    offset: b_at as usize,
                    png_len: b.len()
                },
            ]
        );
    }

    #[test]
    fn png_without_iend_is_an_error() {
        let mut png = fake_png(&[0; 4]);
        png.truncate(png.len() - 12);
        assert!(png_len(&png, 0).is_err());
    }
}
