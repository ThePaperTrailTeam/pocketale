//! The static data of a game that the runtime uses.

use std::rc::Rc;

use pocketale_gmdata::{
    Form, Game,
    audio::Sound,
    graphics::{self, Font, SingleImage, Sprite},
    world::{self, Object, RoomData},
};
use pocketale_vm::{Program, load::LoadError};

#[derive(Debug, Clone, Default)]
pub struct GameData {
    pub program: Rc<Program>,
    pub objects: Vec<Object>,
    pub rooms: Vec<RoomData>,
    pub sprites: Vec<Sprite>,
    pub backgrounds: Vec<SingleImage>,
    pub fonts: Vec<Font>,
    pub sounds: Vec<Sound>,
    /// The length of each sound in seconds, when the loader knows it.
    pub sound_len: Vec<Option<f64>>,
    /// The code index of each script, by script index (SCPT).
    pub scripts: Vec<i32>,
    /// The width and height of each background image, when the loader
    /// knows them.
    pub background_size: Vec<[f64; 2]>,
    pub paths: Vec<crate::paths::Shape>,
}

impl GameData {
    pub fn load(form: &Form<'_>) -> Result<GameData, LoadError> {
        let game = Game::read(form)?;
        Ok(GameData {
            program: Rc::new(Program::load(form)?),
            objects: world::read_objects(form)?,
            rooms: world::read_rooms(form)?,
            sprites: game.sprites,
            backgrounds: game.backgrounds,
            fonts: graphics::read_fonts_full(form)?,
            sound_len: vec![None; game.sounds.len()],
            sounds: game.sounds,
            scripts: read_scripts(form)?,
            background_size: Vec::new(),
            paths: pocketale_gmdata::path::read_paths(form)?
                .iter()
                .map(crate::paths::Shape::of)
                .collect(),
        })
    }

    /// The width and height of a background image, or zero.
    pub fn background_size(&self, index: i32) -> [f64; 2] {
        usize::try_from(index)
            .ok()
            .and_then(|i| self.background_size.get(i))
            .copied()
            .unwrap_or([0.0, 0.0])
    }

    /// The code index of script `index`.
    pub fn script_code(&self, index: usize) -> Option<usize> {
        self.scripts
            .get(index)
            .and_then(|&c| usize::try_from(c).ok())
    }

    /// The objects that `object` has a collision event with, its own first,
    /// then those of its parents that it does not override.
    pub fn collision_targets(&self, object: i32) -> Vec<u32> {
        let mut out: Vec<u32> = Vec::new();
        let mut o = object;
        for _ in 0..64 {
            let Some(obj) = usize::try_from(o).ok().and_then(|i| self.objects.get(i)) else {
                break;
            };
            for e in obj.events.get(4).into_iter().flatten() {
                if !out.contains(&e.subtype) {
                    out.push(e.subtype);
                }
            }
            if obj.parent < 0 {
                break;
            }
            o = obj.parent;
        }
        out
    }

    /// True if `object` is `ancestor` or a child of it.
    pub fn is_a(&self, object: i32, ancestor: i32) -> bool {
        let mut o = object;
        for _ in 0..64 {
            if o == ancestor {
                return true;
            }
            match self.objects.get(o as usize) {
                Some(obj) if obj.parent >= 0 => o = obj.parent,
                _ => return false,
            }
        }
        false
    }

    /// The code of event (`kind`, `sub`) of `object`, from the object or
    /// the nearest parent that has it. Returns the object that owns the
    /// event and its code indexes.
    pub fn event(&self, object: i32, kind: usize, sub: u32) -> Option<(i32, &[i32])> {
        let mut o = object;
        for _ in 0..64 {
            let obj = self.objects.get(usize::try_from(o).ok()?)?;
            if let Some(ev) = obj
                .events
                .get(kind)
                .and_then(|l| l.iter().find(|e| e.subtype == sub))
            {
                return Some((o, &ev.codes));
            }
            if obj.parent < 0 {
                return None;
            }
            o = obj.parent;
        }
        None
    }
}

/// SCPT: a pointer list. Each entry is a name pointer and a `u32` code index.
fn read_scripts(form: &Form<'_>) -> Result<Vec<i32>, pocketale_gmdata::Error> {
    let Some(chunk) = form.chunk(b"SCPT") else {
        return Ok(Vec::new());
    };
    let r = pocketale_gmdata::reader::Reader::new(form.data);
    r.ptr_list(chunk.offset, "SCPT list")?
        .into_iter()
        .map(|at| r.i32(at + 4, "SCPT code"))
        .collect()
}
