//! STRG: the table of strings.
//!
//! Layout: a pointer list. Each pointer points at an entry: a `u32` length,
//! the UTF-8 text, and a zero byte.

use crate::{Error, Form, reader::Reader};

/// One string of the table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StrEntry {
    /// The offset of the length field.
    pub offset: usize,
    /// The length of the text in bytes.
    pub len: usize,
}

impl StrEntry {
    /// The bytes that the entry takes in the file: length, text, zero byte.
    pub fn size(&self) -> usize {
        4 + self.len + 1
    }
}

pub fn read(form: &Form<'_>) -> Result<Vec<StrEntry>, Error> {
    let Some(chunk) = form.chunk(b"STRG") else {
        return Ok(Vec::new());
    };
    let r = Reader::new(form.data);
    r.ptr_list(chunk.offset, "STRG list")?
        .into_iter()
        .map(|p| {
            let len = r.u32(p, "STRG entry")? as usize;
            // Check that the text is in the file and is UTF-8.
            r.string_at(p + 4)?;
            Ok(StrEntry { offset: p, len })
        })
        .collect()
}
