//! ROOM: the rooms.
//!
//! A room entry holds many lists (backgrounds, views, instances, tiles).
//! The analyzer needs only the name and the size of each room. The size is
//! the span from the entry to the next entry, or to the end of the chunk.

use crate::{Error, Form, reader::Reader};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Room {
    pub name: String,
    pub offset: usize,
    /// The bytes from this entry to the next entry or the end of the chunk.
    pub len: usize,
}

pub fn read(form: &Form<'_>) -> Result<Vec<Room>, Error> {
    let Some(chunk) = form.chunk(b"ROOM") else {
        return Ok(Vec::new());
    };
    let r = Reader::new(form.data);
    let entries = r.ptr_list(chunk.offset, "ROOM list")?;
    let mut sorted = entries.clone();
    sorted.sort_unstable();
    entries
        .iter()
        .map(|&at| {
            if at < chunk.offset || at >= chunk.end() {
                return Err(Error::BadPointer {
                    at: chunk.offset,
                    target: at,
                });
            }
            let next = sorted
                .iter()
                .copied()
                .find(|&p| p > at)
                .unwrap_or(chunk.end());
            Ok(Room {
                name: r.string_ptr(at, "ROOM name")?.to_owned(),
                offset: at,
                len: next - at,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writer::FormWriter;

    #[test]
    fn room_size_is_span_to_next_entry() {
        let mut w = FormWriter::new();
        w.begin_chunk(b"STRG");
        w.u32(0);
        let a = w.string("room_a");
        let b = w.string("room_b");
        w.end_chunk();
        w.begin_chunk(b"ROOM");
        let slots = w.ptr_list(2);
        let at_a = w.pos();
        w.patch(slots[0], at_a);
        w.u32(a);
        w.bytes(&[0; 36]);
        let at_b = w.pos();
        w.patch(slots[1], at_b);
        w.u32(b);
        w.bytes(&[0; 12]);
        w.end_chunk();
        let data = w.finish();
        let form = Form::parse(&data).unwrap();
        let rooms = read(&form).unwrap();
        assert_eq!(
            rooms[0],
            Room {
                name: "room_a".into(),
                offset: at_a as usize,
                len: 40
            }
        );
        assert_eq!(
            rooms[1],
            Room {
                name: "room_b".into(),
                offset: at_b as usize,
                len: 16
            }
        );
    }
}
