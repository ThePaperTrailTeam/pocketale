//! OBJT and ROOM: the objects and the rooms (GameMaker 1.4 layout).
//!
//! Object entry: name pointer, `i32` sprite, `u32` visible, solid, `i32`
//! depth, `u32` persistent, `i32` parent (-100 for none), `i32` mask
//! sprite, ten physics values, `i32` count of physics vertices, two more
//! physics values, the vertices (8 bytes each), then the events: a pointer
//! list with one entry for each event type. Each entry is a pointer list of
//! events: `u32` subtype and a pointer list of actions. An action is 56
//! bytes. Its code index (`i32`) is at offset 32.
//!
//! Room entry: name, caption, `u32` width, height, speed, persistent,
//! background colour, draw background colour, `i32` creation code, `u32`
//! flags, then pointers to the lists of backgrounds, views, instances and
//! tiles. Each list is a pointer list.

use crate::{Error, Form, reader::Reader};

/// No parent object.
pub const NO_PARENT: i32 = -100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub subtype: u32,
    /// The code index of each code action.
    pub codes: Vec<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Object {
    pub name: String,
    pub sprite: i32,
    pub visible: bool,
    pub solid: bool,
    pub depth: i32,
    pub persistent: bool,
    pub parent: i32,
    pub mask: i32,
    /// The events for each event type, by the index of the type.
    pub events: Vec<Vec<Event>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomBackground {
    pub enabled: bool,
    pub foreground: bool,
    pub background: i32,
    pub x: i32,
    pub y: i32,
    pub tile_x: bool,
    pub tile_y: bool,
    pub speed_x: i32,
    pub speed_y: i32,
    pub stretch: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub enabled: bool,
    pub view: [i32; 4],
    pub port: [i32; 4],
    pub border: [u32; 2],
    pub speed: [i32; 2],
    pub object: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RoomInstance {
    pub x: i32,
    pub y: i32,
    pub object: i32,
    pub id: u32,
    pub creation_code: i32,
    pub scale: [f32; 2],
    pub color: u32,
    pub rotation: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tile {
    pub x: i32,
    pub y: i32,
    pub background: i32,
    pub src: [i32; 2],
    pub size: [u32; 2],
    pub depth: i32,
    pub id: u32,
    pub scale: [f32; 2],
    pub color: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RoomData {
    pub name: String,
    pub caption: String,
    pub width: u32,
    pub height: u32,
    pub speed: u32,
    pub persistent: bool,
    pub background_color: u32,
    pub draw_background_color: bool,
    pub creation_code: i32,
    pub flags: u32,
    pub backgrounds: Vec<RoomBackground>,
    pub views: Vec<View>,
    pub instances: Vec<RoomInstance>,
    pub tiles: Vec<Tile>,
}

fn flag(r: &Reader<'_>, at: usize, what: &'static str) -> Result<bool, Error> {
    Ok(r.u32(at, what)? != 0)
}

pub fn read_objects(form: &Form<'_>) -> Result<Vec<Object>, Error> {
    let Some(chunk) = form.chunk(b"OBJT") else {
        return Ok(Vec::new());
    };
    let r = Reader::new(form.data);
    let w = "OBJT entry";
    r.ptr_list(chunk.offset, "OBJT list")?
        .into_iter()
        .map(|at| {
            let vertices = r.i32(at + 64, w)?.max(0) as usize;
            let events_at = at + 80 + vertices * 8;
            let mut events = Vec::new();
            for type_list in r.ptr_list(events_at, "OBJT events")? {
                let mut of_type = Vec::new();
                for ev in r.ptr_list(type_list, "OBJT event")? {
                    let subtype = r.u32(ev, "OBJT event")?;
                    let mut codes = Vec::new();
                    for action in r.ptr_list(ev + 4, "OBJT actions")? {
                        codes.push(r.i32(action + 32, "OBJT action")?);
                    }
                    of_type.push(Event { subtype, codes });
                }
                events.push(of_type);
            }
            Ok(Object {
                name: r.string_ptr(at, w)?.to_owned(),
                sprite: r.i32(at + 4, w)?,
                visible: flag(&r, at + 8, w)?,
                solid: flag(&r, at + 12, w)?,
                depth: r.i32(at + 16, w)?,
                persistent: flag(&r, at + 20, w)?,
                parent: r.i32(at + 24, w)?,
                mask: r.i32(at + 28, w)?,
                events,
            })
        })
        .collect()
}

fn list<T>(
    r: &Reader<'_>,
    ptr: Option<usize>,
    what: &'static str,
    f: impl Fn(usize) -> Result<T, Error>,
) -> Result<Vec<T>, Error> {
    match ptr {
        None => Ok(Vec::new()),
        Some(p) => r.ptr_list(p, what)?.into_iter().map(f).collect(),
    }
}

pub fn read_rooms(form: &Form<'_>) -> Result<Vec<RoomData>, Error> {
    let Some(chunk) = form.chunk(b"ROOM") else {
        return Ok(Vec::new());
    };
    let r = Reader::new(form.data);
    let w = "ROOM entry";
    r.ptr_list(chunk.offset, "ROOM list")?
        .into_iter()
        .map(|at| {
            let backgrounds = list(&r, r.ptr(at + 40, w)?, "ROOM backgrounds", |b| {
                Ok(RoomBackground {
                    enabled: flag(&r, b, w)?,
                    foreground: flag(&r, b + 4, w)?,
                    background: r.i32(b + 8, w)?,
                    x: r.i32(b + 12, w)?,
                    y: r.i32(b + 16, w)?,
                    tile_x: r.i32(b + 20, w)? != 0,
                    tile_y: r.i32(b + 24, w)? != 0,
                    speed_x: r.i32(b + 28, w)?,
                    speed_y: r.i32(b + 32, w)?,
                    stretch: flag(&r, b + 36, w)?,
                })
            })?;
            let views = list(&r, r.ptr(at + 44, w)?, "ROOM views", |v| {
                let i = |k: usize| r.i32(v + 4 + k * 4, w);
                Ok(View {
                    enabled: flag(&r, v, w)?,
                    view: [i(0)?, i(1)?, i(2)?, i(3)?],
                    port: [i(4)?, i(5)?, i(6)?, i(7)?],
                    border: [r.u32(v + 36, w)?, r.u32(v + 40, w)?],
                    speed: [r.i32(v + 44, w)?, r.i32(v + 48, w)?],
                    object: r.i32(v + 52, w)?,
                })
            })?;
            let instances = list(&r, r.ptr(at + 48, w)?, "ROOM instances", |o| {
                Ok(RoomInstance {
                    x: r.i32(o, w)?,
                    y: r.i32(o + 4, w)?,
                    object: r.i32(o + 8, w)?,
                    id: r.u32(o + 12, w)?,
                    creation_code: r.i32(o + 16, w)?,
                    scale: [r.f32(o + 20, w)?, r.f32(o + 24, w)?],
                    color: r.u32(o + 28, w)?,
                    rotation: r.f32(o + 32, w)?,
                })
            })?;
            let tiles = list(&r, r.ptr(at + 52, w)?, "ROOM tiles", |t| {
                Ok(Tile {
                    x: r.i32(t, w)?,
                    y: r.i32(t + 4, w)?,
                    background: r.i32(t + 8, w)?,
                    src: [r.i32(t + 12, w)?, r.i32(t + 16, w)?],
                    size: [r.u32(t + 20, w)?, r.u32(t + 24, w)?],
                    depth: r.i32(t + 28, w)?,
                    id: r.u32(t + 32, w)?,
                    scale: [r.f32(t + 36, w)?, r.f32(t + 40, w)?],
                    color: r.u32(t + 44, w)?,
                })
            })?;
            Ok(RoomData {
                name: r.string_ptr(at, w)?.to_owned(),
                caption: r.string_ptr(at + 4, w)?.to_owned(),
                width: r.u32(at + 8, w)?,
                height: r.u32(at + 12, w)?,
                speed: r.u32(at + 16, w)?,
                persistent: flag(&r, at + 20, w)?,
                background_color: r.u32(at + 24, w)?,
                draw_background_color: flag(&r, at + 28, w)?,
                creation_code: r.i32(at + 32, w)?,
                flags: r.u32(at + 36, w)?,
                backgrounds,
                views,
                instances,
                tiles,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writer::FormWriter;

    #[test]
    fn reads_an_object_with_events_and_a_room_with_an_instance() {
        let mut w = FormWriter::new();
        w.begin_chunk(b"STRG");
        w.u32(0);
        let obj_name = w.string("obj_box");
        let room_name = w.string("room_one");
        w.end_chunk();

        w.begin_chunk(b"OBJT");
        let slots = w.ptr_list(1);
        let at = w.pos();
        w.patch(slots[0], at);
        w.u32(obj_name);
        w.i32(3); // sprite
        w.u32(1); // visible
        w.u32(0); // solid
        w.i32(-10); // depth
        w.u32(0); // persistent
        w.i32(NO_PARENT);
        w.i32(-1); // mask
        for _ in 0..8 {
            w.u32(0);
        }
        w.i32(0); // no vertices
        w.u32(0);
        w.u32(0);
        w.u32(0);
        // Events: two types. Type 0 (create) has one event with one action.
        let types = w.ptr_list(2);
        let t0 = w.pos();
        w.patch(types[0], t0);
        let evs = w.ptr_list(1);
        let ev = w.pos();
        w.patch(evs[0], ev);
        w.u32(0);
        let acts = w.ptr_list(1);
        let act = w.pos();
        w.patch(acts[0], act);
        for _ in 0..8 {
            w.u32(0);
        }
        w.i32(42); // code index
        for _ in 0..5 {
            w.u32(0);
        }
        let t1 = w.pos();
        w.patch(types[1], t1);
        w.u32(0);
        w.end_chunk();

        w.begin_chunk(b"ROOM");
        let slots = w.ptr_list(1);
        let at = w.pos();
        w.patch(slots[0], at);
        w.u32(room_name);
        w.u32(0);
        w.u32(640);
        w.u32(480);
        w.u32(30);
        w.u32(0);
        w.u32(0x112233);
        w.u32(1);
        w.i32(-1);
        w.u32(0);
        let bg = w.slot();
        let views = w.slot();
        let insts = w.slot();
        let tiles = w.slot();
        for _ in 0..8 {
            w.u32(0);
        }
        for slot in [bg, views, tiles] {
            let p = w.pos();
            w.patch(slot, p);
            w.u32(0);
        }
        let p = w.pos();
        w.patch(insts, p);
        let one = w.ptr_list(1);
        let i = w.pos();
        w.patch(one[0], i);
        w.i32(16);
        w.i32(32);
        w.i32(0);
        w.u32(100_001);
        w.i32(-1);
        w.f32(1.0);
        w.f32(2.0);
        w.u32(0xFFFFFFFF);
        w.f32(0.0);
        w.i32(-1);
        w.end_chunk();

        let data = w.finish();
        let form = Form::parse(&data).unwrap();
        let objs = read_objects(&form).unwrap();
        assert_eq!(objs[0].name, "obj_box");
        assert_eq!(objs[0].depth, -10);
        assert_eq!(objs[0].parent, NO_PARENT);
        assert_eq!(objs[0].events.len(), 2);
        assert_eq!(
            objs[0].events[0],
            [Event {
                subtype: 0,
                codes: vec![42]
            }]
        );
        assert!(objs[0].events[1].is_empty());

        let rooms = read_rooms(&form).unwrap();
        assert_eq!(rooms[0].name, "room_one");
        assert_eq!((rooms[0].width, rooms[0].speed), (640, 30));
        assert_eq!(rooms[0].instances.len(), 1);
        assert_eq!(rooms[0].instances[0].id, 100_001);
        assert_eq!(rooms[0].instances[0].scale, [1.0, 2.0]);
        assert!(rooms[0].tiles.is_empty());
    }
}
