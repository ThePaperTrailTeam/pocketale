//! SPRT, BGND and FONT: the assets that point at texture page items.
//!
//! SPRT layout (GameMaker 1.4): name pointer, `u32` width, `u32` height,
//! four `i32` margins, `u32` transparent, smooth, preload, bounding box mode,
//! separate masks, `i32` origin x, origin y, then a list of page item
//! pointers (`u32` count and the pointers), then the collision masks.
//! A count of -1 marks a special sprite of later GameMaker versions. The
//! reader keeps the name of such a sprite but reads no frames.
//!
//! BGND layout (GameMaker 1.4): name pointer, `u32` transparent, smooth,
//! preload, then the page item pointer.
//!
//! FONT layout: name pointer, display name pointer, `u32` size, `u32` bold,
//! `u32` italic, `u16` first character, `u8` charset, `u8` antialiasing,
//! `u32` last character, then the page item pointer.

use crate::{Error, Form, reader::Reader};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sprite {
    pub name: String,
    pub width: u32,
    pub height: u32,
    /// The bounding box margins: left, right, bottom, top.
    pub margins: [i32; 4],
    pub bbox_mode: u32,
    pub origin_x: i32,
    pub origin_y: i32,
    /// The offsets of the page items, one for each frame.
    pub frames: Vec<usize>,
    /// True for a special sprite of later GameMaker versions.
    pub special: bool,
    /// The kind of collision mask: 0 a rectangle, 1 precise, 2 a turned
    /// rectangle.
    pub sep_masks: u32,
    /// The collision masks: one bit for each pixel of the sprite, rows of
    /// whole bytes, the first pixel in the high bit.
    pub masks: Vec<Vec<u8>>,
}

impl Sprite {
    /// The mask value of a pixel of the sprite. A sprite with one mask uses
    /// it for all frames. A pixel outside the sprite is false.
    pub fn mask_bit(&self, frame: usize, x: i64, y: i64) -> bool {
        if self.masks.is_empty() || x < 0 || y < 0 {
            return false;
        }
        let (x, y) = (x as usize, y as usize);
        if x >= self.width as usize || y >= self.height as usize {
            return false;
        }
        let m = &self.masks[frame % self.masks.len()];
        let stride = (self.width as usize).div_ceil(8);
        m.get(y * stride + x / 8)
            .is_some_and(|b| b >> (7 - x % 8) & 1 == 1)
    }
}

/// A background or a font: an asset with one page item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SingleImage {
    pub name: String,
    /// The offset of the page item, if the asset has one.
    pub page_item: Option<usize>,
}

pub fn read_sprites(form: &Form<'_>) -> Result<Vec<Sprite>, Error> {
    let Some(chunk) = form.chunk(b"SPRT") else {
        return Ok(Vec::new());
    };
    let r = Reader::new(form.data);
    r.ptr_list(chunk.offset, "SPRT list")?
        .into_iter()
        .map(|at| {
            let name = r.string_ptr(at, "SPRT name")?.to_owned();
            let width = r.u32(at + 4, "SPRT width")?;
            let height = r.u32(at + 8, "SPRT height")?;
            let m = |k: usize| r.i32(at + 12 + k * 4, "SPRT margins");
            let margins = [m(0)?, m(1)?, m(2)?, m(3)?];
            let bbox_mode = r.u32(at + 40, "SPRT bounding box mode")?;
            let sep_masks = r.u32(at + 44, "SPRT mask kind")?;
            let origin_x = r.i32(at + 48, "SPRT origin")?;
            let origin_y = r.i32(at + 52, "SPRT origin")?;
            let special = r.i32(at + 56, "SPRT frame count")? == -1;
            let frames = if special {
                Vec::new()
            } else {
                r.ptr_list(at + 56, "SPRT frames")?
            };
            let mut masks = Vec::new();
            if !special {
                let mask_at = at + 60 + 4 * frames.len();
                let count = r.u32(mask_at, "SPRT mask count")? as usize;
                let len = (width as usize).div_ceil(8) * height as usize;
                let start = mask_at + 4;
                let end = start.saturating_add(count.saturating_mul(len));
                let bytes = form.data.get(start..end).ok_or(Error::Truncated {
                    at: start,
                    what: "SPRT masks",
                })?;
                masks = bytes.chunks(len.max(1)).map(<[u8]>::to_vec).collect();
                if len == 0 {
                    masks = vec![Vec::new(); count];
                }
            }
            Ok(Sprite {
                name,
                width,
                height,
                margins,
                bbox_mode,
                origin_x,
                origin_y,
                frames,
                special,
                sep_masks,
                masks,
            })
        })
        .collect()
}

fn read_single(
    form: &Form<'_>,
    name: &[u8; 4],
    page_item_at: usize,
    what: &'static str,
) -> Result<Vec<SingleImage>, Error> {
    let Some(chunk) = form.chunk(name) else {
        return Ok(Vec::new());
    };
    let r = Reader::new(form.data);
    r.ptr_list(chunk.offset, what)?
        .into_iter()
        .map(|at| {
            Ok(SingleImage {
                name: r.string_ptr(at, what)?.to_owned(),
                page_item: r.ptr(at + page_item_at, what)?,
            })
        })
        .collect()
}

pub fn read_backgrounds(form: &Form<'_>) -> Result<Vec<SingleImage>, Error> {
    read_single(form, b"BGND", 16, "BGND entry")
}

pub fn read_fonts(form: &Form<'_>) -> Result<Vec<SingleImage>, Error> {
    read_single(form, b"FONT", 28, "FONT entry")
}

/// One glyph of a font: its character, its rectangle inside the font image,
/// and how far the pen moves after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Glyph {
    pub ch: u16,
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
    pub shift: i16,
    pub offset: i16,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Font {
    pub name: String,
    pub page_item: Option<usize>,
    pub scale: [f32; 2],
    pub glyphs: Vec<Glyph>,
}

/// FONT with its glyphs (GameMaker 1.4, bytecode 16). After the page item
/// pointer at offset 28: `f32` scale x, `f32` scale y, then a pointer list
/// of glyphs at offset 40. A glyph: `u16` character, `u16` x, y, width,
/// height, `i16` shift, `i16` offset, then a kerning list (`u16` count).
pub fn read_fonts_full(form: &Form<'_>) -> Result<Vec<Font>, Error> {
    let Some(chunk) = form.chunk(b"FONT") else {
        return Ok(Vec::new());
    };
    let r = Reader::new(form.data);
    let w = "FONT entry";
    r.ptr_list(chunk.offset, "FONT list")?
        .into_iter()
        .map(|at| {
            let glyphs = r
                .ptr_list(at + 40, "FONT glyphs")?
                .into_iter()
                .map(|g| {
                    Ok(Glyph {
                        ch: r.u16(g, "FONT glyph")?,
                        x: r.u16(g + 2, "FONT glyph")?,
                        y: r.u16(g + 4, "FONT glyph")?,
                        w: r.u16(g + 6, "FONT glyph")?,
                        h: r.u16(g + 8, "FONT glyph")?,
                        shift: r.i16(g + 10, "FONT glyph")?,
                        offset: r.i16(g + 12, "FONT glyph")?,
                    })
                })
                .collect::<Result<Vec<_>, Error>>()?;
            Ok(Font {
                name: r.string_ptr(at, w)?.to_owned(),
                page_item: r.ptr(at + 28, w)?,
                scale: [r.f32(at + 32, w)?, r.f32(at + 36, w)?],
                glyphs,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tpag::tests::write_tpag;
    use crate::writer::FormWriter;

    #[test]
    fn reads_sprite_frames_backgrounds_and_fonts() {
        let mut w = FormWriter::new();
        w.begin_chunk(b"STRG");
        w.u32(0);
        let spr = w.string("spr_dot");
        let bg = w.string("bg_plain");
        let fnt = w.string("fnt_small");
        w.end_chunk();
        let items = write_tpag(&mut w, &[(0, 0, 2, 2, 0), (2, 0, 2, 2, 0), (4, 0, 8, 8, 0)]);

        w.begin_chunk(b"SPRT");
        let slots = w.ptr_list(1);
        let at = w.pos();
        w.patch(slots[0], at);
        w.u32(spr);
        w.u32(2);
        w.u32(2);
        for m in [1, 2, 3, 4] {
            w.i32(m);
        }
        for _ in 0..4 {
            w.u32(0);
        }
        w.u32(1); // precise masks
        w.i32(7); // origin x
        w.i32(8); // origin y
        w.u32(2);
        w.u32(items[0]);
        w.u32(items[1]);
        // One mask of 2 by 2 pixels: the top left and the bottom right.
        w.u32(1);
        w.bytes(&[0b1000_0000, 0b0100_0000, 0, 0]);
        w.end_chunk();

        w.begin_chunk(b"BGND");
        let slots = w.ptr_list(1);
        let at = w.pos();
        w.patch(slots[0], at);
        w.u32(bg);
        w.u32(0);
        w.u32(0);
        w.u32(0);
        w.u32(items[2]);
        w.end_chunk();

        w.begin_chunk(b"FONT");
        let slots = w.ptr_list(1);
        let at = w.pos();
        w.patch(slots[0], at);
        w.u32(fnt);
        w.u32(fnt);
        for _ in 0..3 {
            w.u32(0);
        }
        w.u16(32);
        w.u8(0);
        w.u8(0);
        w.u32(127);
        w.u32(items[2]);
        w.end_chunk();

        let data = w.finish();
        let form = Form::parse(&data).unwrap();
        let sprites = read_sprites(&form).unwrap();
        assert_eq!(sprites.len(), 1);
        assert_eq!(sprites[0].name, "spr_dot");
        assert_eq!(sprites[0].frames, [items[0] as usize, items[1] as usize]);
        assert!(!sprites[0].special);
        assert_eq!(sprites[0].margins, [1, 2, 3, 4]);
        assert_eq!((sprites[0].origin_x, sprites[0].origin_y), (7, 8));
        let s = &sprites[0];
        assert_eq!((s.sep_masks, s.masks.len()), (1, 1));
        assert!(s.mask_bit(0, 0, 0) && s.mask_bit(1, 1, 1));
        assert!(!s.mask_bit(0, 1, 0) && !s.mask_bit(0, 0, 1));
        assert!(!s.mask_bit(0, 2, 0) && !s.mask_bit(0, -1, 0));

        let bgs = read_backgrounds(&form).unwrap();
        assert_eq!(
            bgs[0],
            SingleImage {
                name: "bg_plain".into(),
                page_item: Some(items[2] as usize)
            }
        );
        let fonts = read_fonts(&form).unwrap();
        assert_eq!(fonts[0].name, "fnt_small");
        assert_eq!(fonts[0].page_item, Some(items[2] as usize));
    }

    #[test]
    fn reads_the_glyphs_of_a_font() {
        let mut w = FormWriter::new();
        w.begin_chunk(b"STRG");
        w.u32(0);
        let name = w.string("fnt_test");
        w.end_chunk();
        let items = write_tpag(&mut w, &[(0, 0, 16, 8, 0)]);
        w.begin_chunk(b"FONT");
        let slots = w.ptr_list(1);
        let at = w.pos();
        w.patch(slots[0], at);
        w.u32(name);
        w.u32(name);
        for _ in 0..3 {
            w.u32(0);
        }
        w.u16(32);
        w.u8(0);
        w.u8(0);
        w.u32(127);
        w.u32(items[0]);
        w.f32(1.0);
        w.f32(1.0);
        let glyphs = w.ptr_list(2);
        for (slot, ch) in glyphs.iter().zip(*b"AB") {
            let g = w.pos();
            w.patch(*slot, g);
            w.u16(ch as u16);
            w.u16((ch - b'A') as u16 * 8);
            w.u16(0);
            w.u16(7);
            w.u16(8);
            w.i16(8);
            w.i16(0);
            w.u16(0); // no kerning
        }
        w.end_chunk();
        let data = w.finish();
        let form = Form::parse(&data).unwrap();
        let fonts = read_fonts_full(&form).unwrap();
        assert_eq!(fonts[0].name, "fnt_test");
        assert_eq!(fonts[0].page_item, Some(items[0] as usize));
        assert_eq!(fonts[0].glyphs.len(), 2);
        assert_eq!(
            fonts[0].glyphs[1],
            Glyph {
                ch: b'B' as u16,
                x: 8,
                y: 0,
                w: 7,
                h: 8,
                shift: 8,
                offset: 0
            }
        );
    }
}
