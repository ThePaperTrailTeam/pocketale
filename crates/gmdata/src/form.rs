use crate::Error;

/// One chunk of the FORM.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chunk {
    /// The 4-byte name, for example `STRG`.
    pub name: [u8; 4],
    /// The offset of the first byte after the 8-byte chunk header.
    pub offset: usize,
    /// The length of the data, without the header.
    pub len: usize,
}

impl Chunk {
    /// The name as text. A name that is not ASCII shows as `????`.
    pub fn name_str(&self) -> &str {
        std::str::from_utf8(&self.name).unwrap_or("????")
    }

    /// The offset one byte after the last byte of the chunk.
    pub fn end(&self) -> usize {
        self.offset + self.len
    }
}

/// A data.win file, split into its chunks.
#[derive(Debug, Clone)]
pub struct Form<'a> {
    pub data: &'a [u8],
    pub chunks: Vec<Chunk>,
}

impl<'a> Form<'a> {
    /// Splits `data` into its chunks. The reader keeps a chunk that it does
    /// not know, so the sum of the chunks always agrees with the file.
    pub fn parse(data: &'a [u8]) -> Result<Self, Error> {
        if data.len() < 8 {
            return Err(Error::Truncated {
                at: data.len(),
                what: "FORM header",
            });
        }
        if &data[0..4] != b"FORM" {
            return Err(Error::BadMagic);
        }
        let form_len = read_u32(data, 4) as usize;
        let end = 8usize.saturating_add(form_len);
        if end > data.len() {
            return Err(Error::Truncated {
                at: data.len(),
                what: "FORM",
            });
        }
        let mut chunks = Vec::new();
        let mut pos = 8;
        while pos < end {
            if pos + 8 > end {
                return Err(Error::Truncated {
                    at: end,
                    what: "chunk header",
                });
            }
            let mut name = [0u8; 4];
            name.copy_from_slice(&data[pos..pos + 4]);
            let len = read_u32(data, pos + 4) as usize;
            let offset = pos + 8;
            if offset.saturating_add(len) > end {
                return Err(Error::Truncated {
                    at: end,
                    what: "chunk data",
                });
            }
            chunks.push(Chunk { name, offset, len });
            pos = offset + len;
        }
        Ok(Form { data, chunks })
    }

    /// The first chunk with the name `name`.
    pub fn chunk(&self, name: &[u8; 4]) -> Option<&Chunk> {
        self.chunks.iter().find(|c| &c.name == name)
    }

    /// The data of a chunk, without its header.
    pub fn bytes(&self, chunk: &Chunk) -> &'a [u8] {
        &self.data[chunk.offset..chunk.end()]
    }
}

/// Reads a little-endian `u32`. The caller makes sure that the bytes exist.
fn read_u32(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writer::FormWriter;

    fn three_chunks() -> Vec<u8> {
        let mut w = FormWriter::new();
        w.begin_chunk(b"GEN8");
        w.u32(7);
        w.end_chunk();
        w.begin_chunk(b"STRG");
        w.u32(0);
        w.end_chunk();
        w.begin_chunk(b"AUDO");
        w.bytes(&[1, 2, 3, 4, 5, 6, 7, 8]);
        w.end_chunk();
        w.finish()
    }

    #[test]
    fn parses_chunks_in_order() {
        let data = three_chunks();
        let form = Form::parse(&data).unwrap();
        let names: Vec<&str> = form.chunks.iter().map(Chunk::name_str).collect();
        assert_eq!(names, ["GEN8", "STRG", "AUDO"]);
        assert_eq!(
            form.chunks[0],
            Chunk {
                name: *b"GEN8",
                offset: 16,
                len: 4
            }
        );
        assert_eq!(form.chunks[2].len, 8);
        assert_eq!(form.chunks[2].end(), data.len());
    }

    #[test]
    fn truncated_file_is_an_error() {
        let mut data = three_chunks();
        let full = data.len();
        data.truncate(full - 3);
        // The FORM length still says the full size, so the reader sees that
        // data is missing.
        assert!(matches!(Form::parse(&data), Err(Error::Truncated { .. })));
    }

    #[test]
    fn chunk_longer_than_form_is_an_error() {
        let mut data = three_chunks();
        // Make the last chunk say that it holds one more byte than it does.
        let len_at = data.len() - 8 - 4;
        data[len_at] = 9;
        assert_eq!(
            Form::parse(&data).unwrap_err(),
            Error::Truncated {
                at: data.len(),
                what: "chunk data"
            }
        );
    }

    #[test]
    fn bad_magic_is_an_error() {
        let mut data = three_chunks();
        data[0] = b'X';
        assert_eq!(Form::parse(&data).unwrap_err(), Error::BadMagic);
    }

    #[test]
    fn unknown_chunk_is_kept() {
        let mut w = FormWriter::new();
        w.begin_chunk(b"ZZZZ");
        w.u32(1);
        w.end_chunk();
        let data = w.finish();
        let form = Form::parse(&data).unwrap();
        assert!(form.chunk(b"ZZZZ").is_some());
        assert_eq!(form.bytes(form.chunk(b"ZZZZ").unwrap()), &[1, 0, 0, 0]);
    }
}
