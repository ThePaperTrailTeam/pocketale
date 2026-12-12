//! All the entries of a data.win file that the tools use.

use crate::{
    Error, Form,
    audio::{self, AudioData, Sound},
    code::{self, CodeEntry},
    gen8::{self, Gen8},
    graphics::{self, SingleImage, Sprite},
    room::{self, Room},
    strg::{self, StrEntry},
    tpag::{self, PageItem},
    txtr::{self, Texture},
};

/// The bytecode version to assume when the file has no GEN8 chunk.
const DEFAULT_BYTECODE: u8 = 16;

#[derive(Debug, Clone)]
pub struct Game {
    pub gen8: Option<Gen8>,
    pub strings: Vec<StrEntry>,
    pub textures: Vec<Texture>,
    pub page_items: Vec<PageItem>,
    pub sprites: Vec<Sprite>,
    pub backgrounds: Vec<SingleImage>,
    pub fonts: Vec<SingleImage>,
    pub sounds: Vec<Sound>,
    pub audio: Vec<AudioData>,
    pub code: Vec<CodeEntry>,
    pub rooms: Vec<Room>,
}

impl Game {
    /// Reads every chunk that the tools use. A chunk that is not in the
    /// file gives an empty list.
    pub fn read(form: &Form<'_>) -> Result<Game, Error> {
        let gen8 = gen8::read(form)?;
        let bc = gen8
            .as_ref()
            .map_or(DEFAULT_BYTECODE, |g| g.bytecode_version);
        Ok(Game {
            strings: strg::read(form)?,
            textures: txtr::read(form)?,
            page_items: tpag::read(form)?,
            sprites: graphics::read_sprites(form)?,
            backgrounds: graphics::read_backgrounds(form)?,
            fonts: graphics::read_fonts(form)?,
            sounds: audio::read_sounds(form, bc)?,
            audio: audio::read_audio(form)?,
            code: code::read(form, bc)?,
            rooms: room::read(form)?,
            gen8,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writer::FormWriter;

    #[test]
    fn empty_form_gives_empty_lists() {
        let data = FormWriter::new().finish();
        let form = Form::parse(&data).unwrap();
        let g = Game::read(&form).unwrap();
        assert!(g.gen8.is_none());
        assert!(g.sprites.is_empty() && g.code.is_empty() && g.rooms.is_empty());
    }
}
