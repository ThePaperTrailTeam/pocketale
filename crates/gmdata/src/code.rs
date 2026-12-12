//! CODE: the bytecode of each script and event.
//!
//! Layout: a pointer list. Each entry: name pointer, `u32` length of the
//! bytecode. For bytecode version 14 or lower, the bytecode follows at once.
//! For version 15 or higher: `u16` locals count, `u16` arguments count (the
//! top bit is a flag), `i32` address of the bytecode relative to the
//! position of this field, and a `u32` offset into that bytecode. Some
//! entries share the bytecode of a parent entry.

use crate::{Error, Form, reader::Reader};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeEntry {
    pub name: String,
    /// The length of the bytecode in bytes.
    pub len: usize,
    /// The absolute offset of the bytecode.
    pub bytecode: usize,
    pub locals: u16,
    pub arguments: u16,
}

pub fn read(form: &Form<'_>, bytecode_version: u8) -> Result<Vec<CodeEntry>, Error> {
    let Some(chunk) = form.chunk(b"CODE") else {
        return Ok(Vec::new());
    };
    let r = Reader::new(form.data);
    r.ptr_list(chunk.offset, "CODE list")?
        .into_iter()
        .map(|at| {
            let name = r.string_ptr(at, "CODE name")?.to_owned();
            let len = r.u32(at + 4, "CODE length")? as usize;
            let (bytecode, locals, arguments) = if bytecode_version <= 14 {
                (at + 8, 0, 0)
            } else {
                let locals = r.u16(at + 8, "CODE locals")?;
                let arguments = r.u16(at + 10, "CODE arguments")? & 0x7fff;
                let rel = r.i32(at + 12, "CODE address")? as i64;
                let target = (at as i64 + 12 + rel) as usize;
                (target, locals, arguments)
            };
            if bytecode.saturating_add(len) > form.data.len() {
                return Err(Error::BadPointer {
                    at: at + 12,
                    target: bytecode,
                });
            }
            Ok(CodeEntry {
                name,
                len,
                bytecode,
                locals,
                arguments,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writer::FormWriter;

    #[test]
    fn reads_entries_with_relative_bytecode_address() {
        let mut w = FormWriter::new();
        w.begin_chunk(b"STRG");
        w.u32(0);
        let name = w.string("gml_Script_hello");
        w.end_chunk();
        w.begin_chunk(b"CODE");
        let slots = w.ptr_list(1);
        let blob = w.pos();
        w.bytes(&[0xAA; 8]);
        let at = w.pos();
        w.patch(slots[0], at);
        w.u32(name);
        w.u32(8);
        w.u16(2);
        w.u16(0x8001);
        let field = w.pos();
        w.i32(blob as i32 - field as i32);
        w.u32(0);
        w.end_chunk();
        let data = w.finish();
        let form = Form::parse(&data).unwrap();
        let code = read(&form, 16).unwrap();
        assert_eq!(
            code,
            [CodeEntry {
                name: "gml_Script_hello".into(),
                len: 8,
                bytecode: blob as usize,
                locals: 2,
                arguments: 1
            }]
        );
    }

    #[test]
    fn bytecode_outside_file_is_an_error() {
        let mut w = FormWriter::new();
        w.begin_chunk(b"CODE");
        let slots = w.ptr_list(1);
        let at = w.pos();
        w.patch(slots[0], at);
        w.u32(0);
        w.u32(8);
        w.u32(0);
        w.i32(1_000_000);
        w.u32(0);
        w.end_chunk();
        let data = w.finish();
        let form = Form::parse(&data).unwrap();
        assert!(matches!(read(&form, 16), Err(Error::BadPointer { .. })));
    }
}
