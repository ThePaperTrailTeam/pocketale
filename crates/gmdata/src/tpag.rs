//! TPAG: the texture page items.
//!
//! A page item is a rectangle on a texture page. Sprites, backgrounds and
//! fonts point at page items by their offset.
//!
//! Layout: a pointer list. Each entry is ten `u16` values (source x, y,
//! width, height; target x, y, width, height; bounding width, height) and an
//! `i16` texture page index.

use crate::{Error, Form, reader::Reader};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageItem {
    /// The offset of the entry. Other chunks use this value to refer to it.
    pub offset: usize,
    pub src_x: u16,
    pub src_y: u16,
    pub src_w: u16,
    pub src_h: u16,
    pub target_x: u16,
    pub target_y: u16,
    pub target_w: u16,
    pub target_h: u16,
    pub bound_w: u16,
    pub bound_h: u16,
    /// The index of the texture page. A negative value means no page.
    pub texture: i16,
}

pub fn read(form: &Form<'_>) -> Result<Vec<PageItem>, Error> {
    let Some(chunk) = form.chunk(b"TPAG") else {
        return Ok(Vec::new());
    };
    let r = Reader::new(form.data);
    r.ptr_list(chunk.offset, "TPAG list")?
        .into_iter()
        .map(|at| {
            let v = |i: usize| r.u16(at + i * 2, "TPAG entry");
            Ok(PageItem {
                offset: at,
                src_x: v(0)?,
                src_y: v(1)?,
                src_w: v(2)?,
                src_h: v(3)?,
                target_x: v(4)?,
                target_y: v(5)?,
                target_w: v(6)?,
                target_h: v(7)?,
                bound_w: v(8)?,
                bound_h: v(9)?,
                texture: r.i16(at + 20, "TPAG entry")?,
            })
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::writer::FormWriter;

    /// Writes a TPAG chunk with one item for each `(x, y, w, h, page)`.
    /// Returns the offsets of the items.
    pub(crate) fn write_tpag(w: &mut FormWriter, items: &[(u16, u16, u16, u16, i16)]) -> Vec<u32> {
        w.begin_chunk(b"TPAG");
        let slots = w.ptr_list(items.len());
        let mut offsets = Vec::new();
        for (slot, &(x, y, iw, ih, page)) in slots.iter().zip(items) {
            let at = w.pos();
            w.patch(*slot, at);
            offsets.push(at);
            for v in [x, y, iw, ih, 0, 0, iw, ih, iw, ih] {
                w.u16(v);
            }
            w.u16(page as u16);
            // Entries are aligned to 4 bytes in the files that we know.
            w.u16(0);
        }
        w.end_chunk();
        offsets
    }

    #[test]
    fn reads_each_item() {
        let mut w = FormWriter::new();
        let offs = write_tpag(&mut w, &[(1, 2, 3, 4, 0), (10, 20, 30, 40, -1)]);
        let data = w.finish();
        let form = Form::parse(&data).unwrap();
        let items = read(&form).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].offset, offs[0] as usize);
        assert_eq!(
            (
                items[0].src_x,
                items[0].src_y,
                items[0].src_w,
                items[0].src_h
            ),
            (1, 2, 3, 4)
        );
        assert_eq!(items[1].texture, -1);
        assert_eq!(items[1].bound_h, 40);
    }
}
