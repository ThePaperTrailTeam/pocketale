//! GEN8: general information about the game.
//!
//! Layout (GameMaker 1.4): u8 debugger flag, u8 bytecode version, u16
//! padding, file name pointer, config pointer, u32 last object, u32 last
//! tile, u32 game ID, 16 bytes GUID, name pointer, then more fields that the
//! analyzer does not need.

use crate::{Error, Form, reader::Reader};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gen8 {
    pub bytecode_version: u8,
    pub game_id: u32,
    pub name: String,
}

pub fn read(form: &Form<'_>) -> Result<Option<Gen8>, Error> {
    let Some(chunk) = form.chunk(b"GEN8") else {
        return Ok(None);
    };
    let r = Reader::new(form.data);
    let at = chunk.offset;
    Ok(Some(Gen8 {
        bytecode_version: r.u8(at + 1, "GEN8 bytecode version")?,
        game_id: r.u32(at + 20, "GEN8 game ID")?,
        name: r.string_ptr(at + 40, "GEN8 name")?.to_owned(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writer::FormWriter;

    /// Writes a GEN8 chunk and a STRG chunk with the name.
    pub(crate) fn write_gen8(w: &mut FormWriter, bytecode: u8, name: &str) {
        w.begin_chunk(b"GEN8");
        w.u8(0);
        w.u8(bytecode);
        w.u16(0);
        w.u32(0); // file name
        w.u32(0); // config
        w.u32(0); // last object
        w.u32(0); // last tile
        w.u32(1234); // game ID
        w.bytes(&[0; 16]);
        let name_slot = w.slot();
        w.end_chunk();
        w.begin_chunk(b"STRG");
        let slots = w.ptr_list(1);
        let entry = w.pos();
        let text = w.string(name);
        w.patch(slots[0], entry);
        w.patch(name_slot, text);
        w.end_chunk();
    }

    #[test]
    fn reads_bytecode_version_and_name() {
        let mut w = FormWriter::new();
        write_gen8(&mut w, 16, "SMALL_GAME");
        let data = w.finish();
        let form = Form::parse(&data).unwrap();
        let g = read(&form).unwrap().unwrap();
        assert_eq!(
            g,
            Gen8 {
                bytecode_version: 16,
                game_id: 1234,
                name: "SMALL_GAME".into()
            }
        );

        let strings = crate::strg::read(&form).unwrap();
        assert_eq!(strings.len(), 1);
        assert_eq!(strings[0].len, 10);
        assert_eq!(strings[0].size(), 15);
    }

    #[test]
    fn missing_gen8_gives_none() {
        let data = FormWriter::new().finish();
        let form = Form::parse(&data).unwrap();
        assert_eq!(read(&form).unwrap(), None);
    }
}
