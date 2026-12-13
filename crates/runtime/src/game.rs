//! The running game: instances, rooms, events, and the frame loop.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    rc::Rc,
};

use pocketale_vm::{Ctx, Host, Program, Value, interp::ALL, run};

use crate::{data::GameData, draw::DrawCmd, instance::Instance};

/// Event types of GameMaker 1.4.
pub mod ev {
    pub const CREATE: usize = 0;
    pub const DESTROY: usize = 1;
    pub const ALARM: usize = 2;
    pub const STEP: usize = 3;
    pub const COLLISION: usize = 4;
    pub const KEYBOARD: usize = 5;
    pub const OTHER: usize = 7;
    pub const DRAW: usize = 8;
    pub const KEYPRESS: usize = 9;
    pub const KEYRELEASE: usize = 10;

    pub const STEP_NORMAL: u32 = 0;
    pub const STEP_BEGIN: u32 = 1;
    pub const STEP_END: u32 = 2;
    pub const OTHER_OUTSIDE_ROOM: u32 = 0;
    pub const OTHER_GAME_START: u32 = 2;
    pub const OTHER_ROOM_START: u32 = 4;
    pub const OTHER_ROOM_END: u32 = 5;
    pub const OTHER_ANIMATION_END: u32 = 7;
    pub const OTHER_END_OF_PATH: u32 = 8;
    pub const OTHER_USER0: u32 = 10;
    pub const DRAW_NORMAL: u32 = 0;
    pub const DRAW_GUI: u32 = 64;
}

/// The first ID for an instance that the game makes at run time.
const FIRST_RUNTIME_ID: i32 = 10_000_000;

/// The state of the keyboard. Key codes are the virtual key codes of
/// GameMaker.
#[derive(Debug, Clone, Default)]
pub struct Keys {
    pub down: BTreeSet<u32>,
    pub pressed: BTreeSet<u32>,
    pub released: BTreeSet<u32>,
}

pub struct Game {
    pub data: GameData,
    pub instances: Vec<Instance>,
    pub globals: HashMap<u32, Value>,
    pub room: usize,
    pub pending_room: Option<usize>,
    pub next_id: i32,
    pub frame: u64,
    pub keys: Keys,
    /// Built-in functions that the game called and the runtime does not
    /// have, with the number of calls.
    pub missing: BTreeMap<String, u64>,
    /// Errors of the game code, in order. The runtime keeps the first ones.
    pub errors: Vec<String>,
    /// The draw commands of the current frame.
    pub draw: Vec<DrawCmd>,
    /// The draw commands of the frame before, for `draw_getpixel`.
    pub last_draw: Vec<DrawCmd>,
    /// Reads a pixel of the frame before: (game, x, y) to a colour. The
    /// host gives it; with no host the pixel is black.
    pub screen: Option<Screen>,
    pub state: crate::state::State,
    /// The rooms that kept their instances when the game left them.
    pub saved_rooms: HashMap<usize, (Vec<Instance>, crate::roomstate::RoomState)>,
    pub ended: bool,
    /// The game asked to start again at the end of the frame.
    pub restart: bool,
    /// The running events: (object that owns the code, event type,
    /// subtype). `event_inherited` reads the top.
    pub event_stack: Vec<(i32, usize, u32)>,
}

const MAX_ERRORS: usize = 200;

/// A reader of the pixels of the frame before, as 0xBBGGRR.
pub type Screen = Box<dyn FnMut(&Game, i32, i32) -> u32>;

impl Game {
    pub fn new(data: GameData) -> Game {
        Game {
            data,
            instances: Vec::new(),
            globals: HashMap::new(),
            room: 0,
            pending_room: None,
            next_id: FIRST_RUNTIME_ID,
            frame: 0,
            keys: Keys::default(),
            missing: BTreeMap::new(),
            errors: Vec::new(),
            draw: Vec::new(),
            last_draw: Vec::new(),
            screen: None,
            state: crate::state::State::new(),
            saved_rooms: HashMap::new(),
            ended: false,
            restart: false,
            event_stack: Vec::new(),
        }
    }

    pub fn script_code(&self, index: usize) -> Option<usize> {
        self.data.script_code(index)
    }

    pub fn log_error(&mut self, e: String) {
        if self.errors.len() < MAX_ERRORS {
            self.errors.push(e);
        }
    }

    pub fn inst(&self, id: i32) -> Option<&Instance> {
        self.instances.iter().find(|i| i.id == id && i.alive)
    }

    /// An instance that can be destroyed but is not removed yet. GameMaker
    /// removes destroyed instances at the end of the frame. Until then, code
    /// can still read and write their variables.
    pub fn inst_any(&self, id: i32) -> Option<&Instance> {
        self.instances.iter().find(|i| i.id == id)
    }

    pub fn inst_any_mut(&mut self, id: i32) -> Option<&mut Instance> {
        self.instances.iter_mut().find(|i| i.id == id)
    }

    pub fn inst_mut(&mut self, id: i32) -> Option<&mut Instance> {
        self.instances.iter_mut().find(|i| i.id == id && i.alive)
    }

    /// Runs the code indexes of an event for one instance.
    pub fn run_codes(&mut self, codes: &[i32], ctx: Ctx) {
        for &c in codes {
            if c < 0 {
                continue;
            }
            if let Err(e) = run(self, c as usize, ctx, Vec::new()) {
                self.log_error(e.to_string());
            }
        }
    }

    /// Performs event (`kind`, `sub`) for instance `id`. Returns false if
    /// the object has no such event.
    pub fn perform(&mut self, id: i32, kind: usize, sub: u32, other: i32) -> bool {
        let Some(object) = self.inst(id).map(|i| i.object) else {
            return false;
        };
        self.perform_as(id, object, kind, sub, other)
    }

    /// Performs the event of `object` (or its nearest parent that has it)
    /// for instance `id`.
    pub fn perform_as(&mut self, id: i32, object: i32, kind: usize, sub: u32, other: i32) -> bool {
        let Some((owner, codes)) = self.data.event(object, kind, sub) else {
            return false;
        };
        let codes = codes.to_vec();
        self.event_stack.push((owner, kind, sub));
        self.run_codes(
            &codes,
            Ctx {
                self_id: id,
                other_id: other,
            },
        );
        self.event_stack.pop();
        true
    }

    /// Performs an event for every live instance, in creation order.
    pub fn perform_all(&mut self, kind: usize, sub: u32) {
        let ids: Vec<i32> = self
            .instances
            .iter()
            .filter(|i| i.alive && i.active)
            .map(|i| i.id)
            .collect();
        for id in ids {
            if self.inst(id).is_some() {
                self.perform(id, kind, sub, id);
            }
        }
    }

    /// Makes a new instance and runs its Create event.
    pub fn create(&mut self, x: f64, y: f64, object: i32) -> i32 {
        let id = self.next_id;
        self.next_id += 1;
        self.add_instance(id, object, x, y);
        self.perform(id, ev::CREATE, 0, id);
        id
    }

    fn add_instance(&mut self, id: i32, object: i32, x: f64, y: f64) {
        let mut inst = Instance::new(id, object, x, y);
        if let Some(o) = self.data.objects.get(object as usize) {
            inst.sprite_index = o.sprite as f64;
            inst.depth = o.depth as f64;
            inst.visible = o.visible;
            inst.solid = o.solid;
            inst.persistent = o.persistent;
            inst.mask_index = o.mask as f64;
        }
        self.instances.push(inst);
    }

    pub fn destroy(&mut self, id: i32) {
        if self.inst(id).is_none() {
            return;
        }
        self.perform(id, ev::DESTROY, 0, id);
        if let Some(i) = self.inst_mut(id) {
            i.alive = false;
        }
    }

    /// Starts the game in the first room.
    pub fn start(&mut self) {
        self.enter_room(0, true);
    }

    /// Enters a room: places its instances, runs Create events and creation
    /// code, the room creation code, and the Room Start events.
    pub fn enter_room(&mut self, room: usize, game_start: bool) {
        self.room = room;
        let Some(data) = self.data.rooms.get(room).cloned() else {
            self.log_error(format!("room {room} does not exist"));
            return;
        };
        self.state.room = crate::roomstate::RoomState::of(&data);
        let restored = if data.persistent {
            self.saved_rooms.remove(&room)
        } else {
            None
        };
        let mut new_ids = Vec::new();
        match restored {
            Some((insts, state)) => {
                self.instances.extend(insts);
                self.state.room = state;
            }
            None => {
                for ri in &data.instances {
                    let id = ri.id as i32;
                    // A persistent instance that already exists keeps its state.
                    if self.inst(id).is_some() {
                        continue;
                    }
                    self.add_instance(id, ri.object, ri.x as f64, ri.y as f64);
                    if let Some(i) = self.inst_mut(id) {
                        i.image_xscale = ri.scale[0] as f64;
                        i.image_yscale = ri.scale[1] as f64;
                        i.image_angle = ri.rotation as f64;
                    }
                    self.next_id = self.next_id.max(id + 1);
                    new_ids.push((id, ri.creation_code));
                }
                for (id, creation) in &new_ids {
                    self.perform(*id, ev::CREATE, 0, *id);
                    if *creation >= 0 && self.inst(*id).is_some() {
                        self.run_codes(
                            &[*creation],
                            Ctx {
                                self_id: *id,
                                other_id: *id,
                            },
                        );
                    }
                }
            }
        }
        if data.creation_code >= 0 {
            let first = self.instances.iter().find(|i| i.alive).map_or(-4, |i| i.id);
            self.run_codes(
                &[data.creation_code],
                Ctx {
                    self_id: first,
                    other_id: first,
                },
            );
        }
        if game_start {
            self.perform_all(ev::OTHER, ev::OTHER_GAME_START);
        }
        self.perform_all(ev::OTHER, ev::OTHER_ROOM_START);
    }

    /// Starts the game again. The files that the game wrote stay, as they
    /// stay on the disk.
    fn restart_now(&mut self) {
        let files = std::mem::take(&mut self.state.files);
        let screen = self.screen.take();
        let frame = self.frame;
        *self = Game::new(self.data.clone());
        self.state.files = files;
        self.screen = screen;
        self.frame = frame;
        self.start();
    }

    /// Moves each view that follows an object, so the first instance of the
    /// object stays inside the borders of the view. The view stays inside
    /// the room.
    fn follow_views(&mut self) {
        let (rw, rh) = self
            .data
            .rooms
            .get(self.room)
            .map_or((0.0, 0.0), |r| (r.width as f64, r.height as f64));
        for k in 0..8 {
            let v = self.state.room.views[k];
            if !v.visible || v.object < 0 {
                continue;
            }
            // An index of 100000 or more is an instance ID.
            let target = if v.object >= 100_000 {
                self.inst(v.object).filter(|i| i.alive)
            } else {
                self.instances
                    .iter()
                    .find(|i| i.alive && self.data.is_a(i.object, v.object))
            };
            let Some(t) = target else {
                continue;
            };
            let [x0, y0, w, h] = v.view;
            let follow = |pos: f64, start: f64, size: f64, border: f64, speed: f64, room: f64| {
                let border = border.min(size / 2.0);
                let mut s = start;
                if pos - border < s {
                    s = pos - border;
                } else if pos + border > s + size {
                    s = pos + border - size;
                }
                if speed >= 0.0 {
                    s = s.clamp(start - speed, start + speed);
                }
                if s + size > room {
                    s = room - size;
                }
                s.max(0.0)
            };
            let x = follow(t.x, x0, w, v.hborder, v.hspeed, rw);
            let y = follow(t.y, y0, h, v.vborder, v.vspeed, rh);
            self.state.room.views[k].view[0] = x;
            self.state.room.views[k].view[1] = y;
        }
    }

    /// Leaves the current room for `next`.
    fn change_room(&mut self, next: usize) {
        self.perform_all(ev::OTHER, ev::OTHER_ROOM_END);
        let persistent_room = self.data.rooms.get(self.room).is_some_and(|r| r.persistent);
        let (keep, leave): (Vec<Instance>, Vec<Instance>) = std::mem::take(&mut self.instances)
            .into_iter()
            .filter(|i| i.alive)
            .partition(|i| i.persistent);
        if persistent_room {
            self.saved_rooms
                .insert(self.room, (leave, self.state.room.clone()));
        }
        self.instances = keep;
        self.enter_room(next, false);
    }

    /// Moves each instance by its speed, gravity and friction.
    fn move_instances(&mut self) {
        for i in self.instances.iter_mut().filter(|i| i.alive && i.active) {
            if i.friction != 0.0 {
                let s = i.speed();
                if s > 0.0 {
                    let ns = (s - i.friction).max(0.0);
                    i.hspeed *= ns / s;
                    i.vspeed *= ns / s;
                }
            }
            if i.gravity != 0.0 {
                let r = i.gravity_direction.to_radians();
                i.hspeed += i.gravity * r.cos();
                i.vspeed -= i.gravity * r.sin();
            }
            i.x += i.hspeed;
            i.y += i.vspeed;
        }
        self.follow_paths();
    }

    /// Moves each instance on a path by its path speed. At the end, the
    /// end action decides, and the End of Path event runs.
    fn follow_paths(&mut self) {
        let mut ended = Vec::new();
        for i in self.instances.iter_mut().filter(|i| i.alive && i.active) {
            if i.path_index < 0.0 {
                continue;
            }
            let Some(shape) = self.data.paths.get(i.path_index as usize) else {
                continue;
            };
            let len = shape.length() * i.path_scale.abs();
            if len <= 0.0 {
                continue;
            }
            let factor = shape.at(i.path_position)[2] / 100.0;
            i.path_positionprevious = i.path_position;
            let mut pos = i.path_position + i.path_speed * factor / len;
            let (start, end) = (shape.at(0.0), shape.at(1.0));
            if !(0.0..=1.0).contains(&pos) {
                ended.push(i.id);
                match i.path_endaction as i32 {
                    1 => pos = pos.rem_euclid(1.0),
                    2 => {
                        let sign = if pos > 1.0 { 1.0 } else { -1.0 };
                        i.path_origin[0] += sign * (end[0] - start[0]) * i.path_scale;
                        i.path_origin[1] += sign * (end[1] - start[1]) * i.path_scale;
                        pos = pos.rem_euclid(1.0);
                    }
                    3 => {
                        pos = if pos > 1.0 { 2.0 - pos } else { -pos };
                        i.path_speed = -i.path_speed;
                    }
                    _ => {
                        pos = pos.clamp(0.0, 1.0);
                        i.path_index = -1.0;
                    }
                }
            }
            i.path_position = pos;
            let p = shape.at(pos);
            i.x = i.path_origin[0] + p[0] * i.path_scale;
            i.y = i.path_origin[1] + p[1] * i.path_scale;
        }
        for id in ended {
            self.perform(id, ev::OTHER, ev::OTHER_END_OF_PATH, id);
        }
    }

    fn animate(&mut self) {
        let mut ended = Vec::new();
        for i in self.instances.iter_mut().filter(|i| i.alive && i.active) {
            let frames = self
                .data
                .sprites
                .get(i.sprite_index as usize)
                .filter(|_| i.sprite_index >= 0.0)
                .map_or(0, |s| s.frames.len());
            if frames == 0 {
                continue;
            }
            i.image_index += i.image_speed;
            if i.image_index >= frames as f64 {
                i.image_index -= frames as f64;
                ended.push(i.id);
            } else if i.image_index < 0.0 {
                i.image_index += frames as f64;
                ended.push(i.id);
            }
        }
        for id in ended {
            self.perform(id, ev::OTHER, ev::OTHER_ANIMATION_END, id);
        }
    }

    fn alarms(&mut self) {
        let ids: Vec<i32> = self
            .instances
            .iter()
            .filter(|i| i.alive && i.active)
            .map(|i| i.id)
            .collect();
        for id in ids {
            for a in 0..crate::instance::ALARMS {
                let fire = match self.inst_mut(id) {
                    Some(i) if i.alarm[a] > 0.0 => {
                        i.alarm[a] -= 1.0;
                        i.alarm[a] <= 0.0
                    }
                    _ => false,
                };
                if fire {
                    if let Some(i) = self.inst_mut(id) {
                        i.alarm[a] = -1.0;
                    }
                    self.perform(id, ev::ALARM, a as u32, id);
                }
            }
        }
    }

    fn keyboard_events(&mut self) {
        let down: Vec<u32> = self.keys.down.iter().copied().collect();
        let pressed: Vec<u32> = self.keys.pressed.iter().copied().collect();
        let released: Vec<u32> = self.keys.released.iter().copied().collect();
        for k in down {
            self.perform_all(ev::KEYBOARD, k);
        }
        for k in pressed {
            self.perform_all(ev::KEYPRESS, k);
        }
        for k in released {
            self.perform_all(ev::KEYRELEASE, k);
        }
    }

    /// Runs one frame in the order of GameMaker 1.4.
    pub fn step(&mut self) {
        self.last_draw = std::mem::take(&mut self.draw);
        self.state.audio.cmds.clear();
        // The previous position is the position at the start of the frame,
        // so a collision with a solid instance can undo all the moves of
        // the frame.
        for i in self.instances.iter_mut().filter(|i| i.alive) {
            i.xprevious = i.x;
            i.yprevious = i.y;
        }
        self.perform_all(ev::STEP, ev::STEP_BEGIN);
        self.alarms();
        self.keyboard_events();
        self.perform_all(ev::STEP, ev::STEP_NORMAL);
        self.move_instances();
        self.scroll_backgrounds();
        self.outside_room_events();
        self.collision_events();
        self.perform_all(ev::STEP, ev::STEP_END);
        self.follow_views();
        self.draw_frame();
        self.animate();
        self.instances.retain(|i| i.alive);
        let speed = self
            .data
            .rooms
            .get(self.room)
            .map_or(30, |r| r.speed)
            .max(1);
        let lens = &self.data.sound_len;
        self.state.audio.advance(1.0 / speed as f64, |s| {
            lens.get(s as usize).copied().flatten()
        });
        self.keys.pressed.clear();
        self.keys.released.clear();
        self.frame += 1;
        if self.restart {
            self.restart_now();
            return;
        }
        if let Some(next) = self.pending_room.take() {
            self.change_room(next);
        }
    }

    /// The draw commands of the room itself: the colour, then the
    /// backgrounds that are behind (`foreground` false) or in front.
    fn room_backgrounds(&self, foreground: bool) -> Vec<DrawCmd> {
        let r = &self.state.room;
        let mut out = Vec::new();
        if !foreground && r.show_colour {
            out.push(DrawCmd::Clear {
                colour: r.colour,
                alpha: 1.0,
            });
        }
        for bg in r
            .backgrounds
            .iter()
            .filter(|b| b.visible && b.foreground == foreground && b.index >= 0)
        {
            out.push(DrawCmd::Background {
                background: bg.index,
                x: bg.x,
                y: bg.y,
                xscale: bg.xscale,
                yscale: bg.yscale,
                alpha: bg.alpha,
                colour: bg.blend,
                tiled: [bg.htiled, bg.vtiled],
            });
        }
        out
    }

    /// Runs the Outside Room event of each instance that has just gone
    /// fully outside the room.
    fn outside_room_events(&mut self) {
        let (w, h) = self
            .data
            .rooms
            .get(self.room)
            .map_or((0.0, 0.0), |r| (r.width as f64, r.height as f64));
        let ids: Vec<i32> = self
            .instances
            .iter()
            .filter(|i| i.alive && i.active)
            .map(|i| i.id)
            .collect();
        for id in ids {
            let b = crate::collide::bbox(self, id);
            let out = b[2] < 0.0 || b[0] > w || b[3] < 0.0 || b[1] > h;
            let Some(i) = self.inst_mut(id) else {
                continue;
            };
            let was = i.outside;
            i.outside = out;
            if out && !was {
                self.perform(id, ev::OTHER, ev::OTHER_OUTSIDE_ROOM, id);
            }
        }
    }

    /// Runs the collision events. When one of the two instances is solid,
    /// the instance goes back to its place at the start of the frame before
    /// its event, then moves by its speed again if that place is free.
    fn collision_events(&mut self) {
        use pocketale_vm::Host;
        let ids: Vec<i32> = self
            .instances
            .iter()
            .filter(|i| i.alive && i.active)
            .map(|i| i.id)
            .collect();
        for a in ids {
            let Some(object) = self.inst(a).filter(|i| i.alive).map(|i| i.object) else {
                continue;
            };
            for target in self.data.collision_targets(object) {
                for o in self.instances_of(target as i32) {
                    let alive = |g: &Game, id| g.inst(id).is_some_and(|i| i.alive);
                    if o == a || !alive(self, o) {
                        continue;
                    }
                    if !alive(self, a) {
                        break;
                    }
                    if !crate::collide::instances(self, a, o) {
                        continue;
                    }
                    let solid = self.inst(a).is_some_and(|i| i.solid)
                        || self.inst(o).is_some_and(|i| i.solid);
                    if solid && let Some(i) = self.inst_mut(a) {
                        i.x = i.xprevious;
                        i.y = i.yprevious;
                    }
                    self.perform(a, ev::COLLISION, target, o);
                    if solid {
                        let back = self.inst(a).map(|i| (i.x, i.y));
                        if let Some(i) = self.inst_mut(a) {
                            i.x += i.hspeed;
                            i.y += i.vspeed;
                        }
                        if alive(self, o)
                            && crate::collide::instances(self, a, o)
                            && let (Some((x, y)), Some(i)) = (back, self.inst_mut(a))
                        {
                            i.x = x;
                            i.y = y;
                        }
                    }
                }
            }
        }
    }

    /// Moves the backgrounds by their speed.
    fn scroll_backgrounds(&mut self) {
        for b in self.state.room.backgrounds.iter_mut() {
            b.x += b.hspeed;
            b.y += b.vspeed;
        }
    }

    fn draw_frame(&mut self) {
        enum Slot {
            Cmd(DrawCmd),
            Inst(i32),
        }
        let back = self.room_backgrounds(false);
        self.draw.extend(back);
        // (depth, order, what). Tiles come before instances of the same depth.
        let mut slots: Vec<(f64, usize, Slot)> = Vec::new();
        if let Some(room) = self.data.rooms.get(self.room) {
            for (n, tile) in room.tiles.iter().enumerate() {
                let (visible, shift) = self.state.room.tile_state(tile.depth);
                if !visible {
                    continue;
                }
                let cmd = DrawCmd::BackgroundPart {
                    background: tile.background,
                    part: [
                        tile.src[0] as f64,
                        tile.src[1] as f64,
                        tile.size[0] as f64,
                        tile.size[1] as f64,
                    ],
                    x: tile.x as f64 + shift[0],
                    y: tile.y as f64 + shift[1],
                    xscale: tile.scale[0] as f64,
                    yscale: tile.scale[1] as f64,
                    colour: tile.color & 0xFF_FFFF,
                    alpha: (tile.color >> 24) as f64 / 255.0,
                };
                slots.push((tile.depth as f64, n, Slot::Cmd(cmd)));
            }
        }
        let base = slots.len();
        for (n, i) in self
            .instances
            .iter()
            .enumerate()
            .filter(|(_, i)| i.alive && i.active && i.visible)
        {
            slots.push((i.depth, base + n, Slot::Inst(i.id)));
        }
        // A larger depth draws first. Equal depths keep their order.
        slots.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        for (_, _, slot) in slots {
            match slot {
                Slot::Cmd(c) => self.draw.push(c),
                Slot::Inst(id) => {
                    if !self.perform(id, ev::DRAW, ev::DRAW_NORMAL, id) {
                        crate::builtins::draw_self(self, id);
                    }
                }
            }
        }
        let front = self.room_backgrounds(true);
        self.draw.extend(front);
        let ids: Vec<i32> = self
            .instances
            .iter()
            .filter(|i| i.alive && i.active)
            .map(|i| i.id)
            .collect();
        for id in ids {
            self.perform(id, ev::DRAW, ev::DRAW_GUI, id);
        }
    }
}

impl Host for Game {
    fn program(&self) -> Rc<Program> {
        self.data.program.clone()
    }

    fn instances_of(&self, target: i32) -> Vec<i32> {
        let live = self.instances.iter().filter(|i| i.alive && i.active);
        if target == ALL {
            return live.map(|i| i.id).collect();
        }
        if target >= pocketale_vm::interp::FIRST_INSTANCE {
            return live.filter(|i| i.id == target).map(|i| i.id).collect();
        }
        live.filter(|i| self.data.is_a(i.object, target))
            .map(|i| i.id)
            .collect()
    }

    fn get_var(&self, inst: i32, id: u32) -> Option<Value> {
        self.instances
            .iter()
            .find(|i| i.id == inst)?
            .vars
            .get(&id)
            .cloned()
    }

    fn set_var(&mut self, inst: i32, id: u32, v: Value) {
        if let Some(i) = self.instances.iter_mut().find(|i| i.id == inst) {
            i.vars.insert(id, v);
        }
    }

    fn get_global(&self, id: u32) -> Option<Value> {
        self.globals.get(&id).cloned()
    }

    fn set_global(&mut self, id: u32, v: Value) {
        self.globals.insert(id, v);
    }

    fn get_builtin(&mut self, inst: i32, name: &str, index: Option<i64>) -> Result<Value, String> {
        crate::vars::get(self, inst, name, index)
    }

    fn set_builtin(
        &mut self,
        inst: i32,
        name: &str,
        index: Option<i64>,
        v: Value,
    ) -> Result<(), String> {
        crate::vars::set(self, inst, name, index, v)
    }

    fn call(&mut self, ctx: Ctx, name: &str, args: &[Value]) -> Result<Value, String> {
        match crate::builtins::call(self, ctx, name, args) {
            Some(r) => r,
            None => {
                *self.missing.entry(name.to_string()).or_insert(0) += 1;
                Ok(Value::Real(0.0))
            }
        }
    }
}
