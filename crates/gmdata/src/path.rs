//! PATH: the paths that instances follow.
//!
//! Layout: a pointer list. Each entry: name pointer, `u32` smooth, `u32`
//! closed, `u32` precision, `u32` point count, then the points: `f32` x,
//! `f32` y, `f32` speed (100 is full speed).

use crate::{Error, Form, reader::Reader};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PathPoint {
    pub x: f64,
    pub y: f64,
    pub speed: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Path {
    pub name: String,
    pub smooth: bool,
    pub closed: bool,
    pub precision: u32,
    pub points: Vec<PathPoint>,
}

pub fn read_paths(form: &Form<'_>) -> Result<Vec<Path>, Error> {
    let Some(chunk) = form.chunk(b"PATH") else {
        return Ok(Vec::new());
    };
    let r = Reader::new(form.data);
    r.ptr_list(chunk.offset, "PATH list")?
        .into_iter()
        .map(|at| {
            let count = r.u32(at + 16, "PATH point count")? as usize;
            let mut points = Vec::with_capacity(count.min(4096));
            for k in 0..count {
                let p = at + 20 + k * 12;
                points.push(PathPoint {
                    x: r.f32(p, "PATH point")? as f64,
                    y: r.f32(p + 4, "PATH point")? as f64,
                    speed: r.f32(p + 8, "PATH point")? as f64,
                });
            }
            Ok(Path {
                name: r.string_ptr(at, "PATH name")?.to_owned(),
                smooth: r.u32(at + 4, "PATH smooth")? != 0,
                closed: r.u32(at + 8, "PATH closed")? != 0,
                precision: r.u32(at + 12, "PATH precision")?,
                points,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::writer::FormWriter;

    #[test]
    fn reads_a_path_with_its_points() {
        let mut w = FormWriter::new();
        w.begin_chunk(b"STRG");
        w.u32(0);
        let name = w.string("path_a");
        w.end_chunk();
        w.begin_chunk(b"PATH");
        let slots = w.ptr_list(1);
        let at = w.pos();
        w.patch(slots[0], at);
        for v in [name, 1, 0, 4, 2] {
            w.u32(v);
        }
        for v in [10.0, 20.0, 100.0, 30.0, 20.0, 50.0] {
            w.f32(v);
        }
        w.end_chunk();
        let data = w.finish();
        let form = Form::parse(&data).unwrap();
        let p = &read_paths(&form).unwrap()[0];
        assert_eq!(p.name, "path_a");
        assert!(p.smooth && !p.closed);
        assert_eq!(p.precision, 4);
        assert_eq!(
            p.points[1],
            PathPoint {
                x: 30.0,
                y: 20.0,
                speed: 50.0
            }
        );
    }
}
