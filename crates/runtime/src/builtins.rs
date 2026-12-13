//! The built-in functions of GameMaker 1.4 that the runtime provides.
//!
//! `call` returns `None` for a function that the runtime does not have.
//! The game then records it in its list of missing functions.

use pocketale_vm::{Ctx, Value, interp::NOONE, run};

use crate::{
    draw::DrawCmd,
    game::{Game, ev},
};

type R = Result<Value, String>;

fn num(args: &[Value], i: usize) -> Result<f64, String> {
    match args.get(i) {
        Some(v) => v
            .as_real()
            .ok_or_else(|| format!("argument {i} is not a number: {v:?}")),
        None => Err(format!("argument {i} is missing")),
    }
}

fn int(args: &[Value], i: usize) -> Result<i64, String> {
    Ok(num(args, i)? as i64)
}

fn text(args: &[Value], i: usize) -> String {
    args.get(i).map(|v| v.to_string()).unwrap_or_default()
}

fn real(r: f64) -> R {
    Ok(Value::Real(r))
}

fn zero() -> R {
    Ok(Value::Real(0.0))
}

/// Characters by index, as GameMaker counts them (from 1).
fn chars(s: &str) -> Vec<char> {
    s.chars().collect()
}

pub use crate::collide::bbox;

/// Draws an instance with its own sprite, the default Draw event.
pub fn draw_self(g: &mut Game, id: i32) {
    let Some(i) = g.inst(id) else { return };
    if i.sprite_index < 0.0 {
        return;
    }
    let cmd = DrawCmd::Sprite {
        sprite: i.sprite_index as i32,
        frame: i.image_index.floor() as i32,
        x: i.x,
        y: i.y,
        xscale: i.image_xscale,
        yscale: i.image_yscale,
        angle: i.image_angle,
        colour: i.image_blend as u32,
        alpha: i.image_alpha,
    };
    g.draw.push(cmd);
}

/// The first instance of `obj` that passes a collision test.
fn first_hit(
    g: &Game,
    obj: i32,
    notme: Option<i32>,
    hit: impl Fn(&Game, i32) -> bool,
) -> Option<i32> {
    use pocketale_vm::Host;
    g.instances_of(obj)
        .into_iter()
        .filter(|id| Some(*id) != notme)
        .find(|id| hit(g, *id))
}

fn ds_find(g: &Game, map: i32, key: &Value) -> Option<usize> {
    g.state.maps.get(&map)?.iter().position(|(k, _)| k == key)
}

/// Calls built-in function `name`. Returns `None` if the runtime does not
/// have it.
pub fn call(g: &mut Game, ctx: Ctx, name: &str, a: &[Value]) -> Option<R> {
    Some(match name {
        // Numbers.
        "abs" => num(a, 0).and_then(|x| real(x.abs())),
        "floor" => num(a, 0).and_then(|x| real(x.floor())),
        "ceil" => num(a, 0).and_then(|x| real(x.ceil())),
        // GameMaker rounds a half to the even number.
        "round" => num(a, 0).and_then(|x| real(x.round_ties_even())),
        "sqrt" => num(a, 0).and_then(|x| real(x.sqrt())),
        "sqr" => num(a, 0).and_then(|x| real(x * x)),
        "power" => num(a, 0).and_then(|x| real(x.powf(num(a, 1)?))),
        "sin" => num(a, 0).and_then(|x| real(x.sin())),
        "cos" => num(a, 0).and_then(|x| real(x.cos())),
        "degtorad" => num(a, 0).and_then(|x| real(x.to_radians())),
        "darctan2" => num(a, 0).and_then(|y| real(y.atan2(num(a, 1)?).to_degrees())),
        "min" => a
            .iter()
            .map(|v| v.as_real().unwrap_or(0.0))
            .reduce(f64::min)
            .map_or(zero(), real),
        "max" => a
            .iter()
            .map(|v| v.as_real().unwrap_or(0.0))
            .reduce(f64::max)
            .map_or(zero(), real),
        "random" => num(a, 0).and_then(|x| real(g.state.rng.float() * x)),
        "irandom" => {
            num(a, 0).and_then(|x| real((g.state.rng.float() * (x.floor() + 1.0)).floor()))
        }
        "randomize" => {
            g.state.rng.seed(0x0005_DEEC_E66D);
            zero()
        }
        "choose" => {
            if a.is_empty() {
                zero()
            } else {
                let i = (g.state.rng.float() * a.len() as f64) as usize;
                Ok(a[i.min(a.len() - 1)].clone())
            }
        }
        "lengthdir_x" => num(a, 0).and_then(|l| real(l * num(a, 1)?.to_radians().cos())),
        "lengthdir_y" => num(a, 0).and_then(|l| real(-l * num(a, 1)?.to_radians().sin())),
        "point_distance" => (|| real((num(a, 2)? - num(a, 0)?).hypot(num(a, 3)? - num(a, 1)?)))(),
        "point_direction" => (|| {
            let (dx, dy) = (num(a, 2)? - num(a, 0)?, num(a, 3)? - num(a, 1)?);
            real((-dy).atan2(dx).to_degrees().rem_euclid(360.0))
        })(),
        "make_color_rgb" | "make_colour_rgb" => {
            (|| real(num(a, 0)? + num(a, 1)? * 256.0 + num(a, 2)? * 65536.0))()
        }
        "make_color_hsv" | "make_colour_hsv" => (|| {
            // Hue, saturation and value from 0 to 255.
            let (h, sat, v) = (
                num(a, 0)? / 255.0 * 360.0,
                num(a, 1)? / 255.0,
                num(a, 2)? / 255.0,
            );
            let c = v * sat;
            let hp = (h % 360.0) / 60.0;
            let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
            let (r, gg, b) = match hp as u32 {
                0 => (c, x, 0.0),
                1 => (x, c, 0.0),
                2 => (0.0, c, x),
                3 => (0.0, x, c),
                4 => (x, 0.0, c),
                _ => (c, 0.0, x),
            };
            let m = v - c;
            let ch = |t: f64| ((t + m) * 255.0).round().clamp(0.0, 255.0);
            real(ch(r) + ch(gg) * 256.0 + ch(b) * 65536.0)
        })(),
        "merge_color" | "merge_colour" => (|| {
            let (c1, c2, t) = (int(a, 0)? as u32, int(a, 1)? as u32, num(a, 2)?);
            let ch = |c: u32, s: u32| ((c >> s) & 0xFF) as f64;
            let mix = |s: u32| ((ch(c1, s) + (ch(c2, s) - ch(c1, s)) * t).round() as u32) << s;
            real((mix(0) | mix(8) | mix(16)) as f64)
        })(),
        "is_undefined" => Ok(Value::bool(matches!(a.first(), Some(Value::Undefined)))),
        "real" => match a.first() {
            Some(Value::Str(s)) => real(s.trim().parse::<f64>().unwrap_or(0.0)),
            _ => num(a, 0).and_then(real),
        },
        "string" => Ok(Value::str(&text(a, 0))),

        // Strings.
        "string_length" => real(chars(&text(a, 0)).len() as f64),
        "string_byte_length" => real(text(a, 0).len() as f64),
        "string_char_at" => (|| {
            let c = chars(&text(a, 0));
            let i = int(a, 1)?;
            Ok(Value::str(
                &c.get((i.max(1) - 1) as usize)
                    .map(|c| c.to_string())
                    .unwrap_or_default(),
            ))
        })(),
        "string_copy" => (|| {
            let c = chars(&text(a, 0));
            let start = (int(a, 1)?.max(1) - 1) as usize;
            let n = int(a, 2)?.max(0) as usize;
            Ok(Value::str(
                &c.iter().skip(start).take(n).collect::<String>(),
            ))
        })(),
        "string_delete" => (|| {
            let c = chars(&text(a, 0));
            let start = (int(a, 1)?.max(1) - 1) as usize;
            let n = int(a, 2)?.max(0) as usize;
            let s: String = c
                .iter()
                .enumerate()
                .filter(|(i, _)| *i < start || *i >= start + n)
                .map(|(_, c)| c)
                .collect();
            Ok(Value::str(&s))
        })(),
        "string_pos" => {
            let (sub, s) = (text(a, 0), text(a, 1));
            real(s.find(&sub).map_or(0, |b| s[..b].chars().count() + 1) as f64)
        }
        "string_upper" => Ok(Value::str(&text(a, 0).to_uppercase())),
        "string_lower" => Ok(Value::str(&text(a, 0).to_lowercase())),
        "string_repeat" => int(a, 1).map(|n| Value::str(&text(a, 0).repeat(n.max(0) as usize))),
        "string_replace_all" => Ok(Value::str(&text(a, 0).replace(&text(a, 1), &text(a, 2)))),
        "ord" => real(text(a, 0).chars().next().map_or(0, |c| c as u32) as f64),
        "chr" => int(a, 0).map(|c| {
            Value::str(
                &char::from_u32(c as u32)
                    .map(|c| c.to_string())
                    .unwrap_or_default(),
            )
        }),

        // Instances.
        "instance_create" => {
            (|| real(g.create(num(a, 0)?, num(a, 1)?, int(a, 2)? as i32) as f64))()
        }
        "action_create_object" => {
            (|| real(g.create(num(a, 1)?, num(a, 2)?, int(a, 0)? as i32) as f64))()
        }
        "instance_destroy" | "action_kill_object" => {
            g.destroy(ctx.self_id);
            zero()
        }
        "instance_exists" => int(a, 0).map(|t| {
            use pocketale_vm::Host;
            Value::bool(!g.instances_of(t as i32).is_empty())
        }),
        "instance_number" => int(a, 0).map(|t| {
            use pocketale_vm::Host;
            Value::Real(g.instances_of(t as i32).len() as f64)
        }),
        "instance_find" => (|| {
            use pocketale_vm::Host;
            let list = g.instances_of(int(a, 0)? as i32);
            real(
                list.get(int(a, 1)?.max(0) as usize)
                    .copied()
                    .unwrap_or(NOONE) as f64,
            )
        })(),
        "instance_change" => int(a, 0).map(|obj| {
            let run_events = a.get(1).is_some_and(|v| v.truthy());
            if run_events {
                g.perform(ctx.self_id, ev::DESTROY, 0, ctx.self_id);
            }
            if let Some(i) = g.inst_mut(ctx.self_id) {
                i.object = obj as i32;
            }
            if run_events {
                g.perform(ctx.self_id, ev::CREATE, 0, ctx.self_id);
            }
            Value::Real(0.0)
        }),
        "instance_activate_all" => {
            for i in &mut g.instances {
                i.active = true;
            }
            zero()
        }
        "instance_deactivate_all" => {
            let keep = a.first().is_some_and(|v| v.truthy());
            for i in g
                .instances
                .iter_mut()
                .filter(|i| !(keep && i.id == ctx.self_id))
            {
                i.active = false;
            }
            zero()
        }
        "instance_activate_object" => int(a, 0).map(|obj| {
            let data = &g.data;
            for i in g.instances.iter_mut() {
                if i.id == obj as i32 || data.is_a(i.object, obj as i32) {
                    i.active = true;
                }
            }
            Value::Real(0.0)
        }),
        "event_inherited" => {
            if let Some(&(owner, kind, sub)) = g.event_stack.last() {
                let parent = g.data.objects.get(owner as usize).map_or(-1, |o| o.parent);
                if parent >= 0 {
                    g.perform_as(ctx.self_id, parent, kind, sub, ctx.other_id);
                }
            }
            zero()
        }
        "event_user" => int(a, 0).map(|n| {
            g.perform(
                ctx.self_id,
                ev::OTHER,
                ev::OTHER_USER0 + n as u32,
                ctx.other_id,
            );
            Value::Real(0.0)
        }),
        "event_perform" => (|| {
            g.perform(
                ctx.self_id,
                int(a, 0)? as usize,
                int(a, 1)? as u32,
                ctx.other_id,
            );
            zero()
        })(),
        "script_execute" => (|| {
            let script = int(a, 0)? as usize;
            let name = g.data.program.codes.get(script).map(|c| c.name.clone());
            // The argument is a script index. Scripts are listed by name in
            // the program, so the runtime finds the code by name.
            let code = g
                .script_code(script)
                .or_else(|| name.and_then(|n| g.data.program.by_name.get(&n).copied()));
            match code {
                Some(c) => run(g, c, ctx, a[1..].to_vec()).map_err(|e| e.to_string()),
                None => Err(format!("script {script} does not exist")),
            }
        })(),

        // Rooms and the game.
        "room_goto" => int(a, 0).map(|r| {
            g.pending_room = Some(r as usize);
            Value::Real(0.0)
        }),
        "room_goto_next" => {
            g.pending_room = Some(g.room + 1);
            zero()
        }
        "room_goto_previous" | "action_previous_room" => {
            g.pending_room = Some(g.room.saturating_sub(1));
            zero()
        }
        "room_restart" => {
            g.pending_room = Some(g.room);
            zero()
        }
        "room_next" => int(a, 0).map(|r| Value::Real(r as f64 + 1.0)),
        "room_previous" => int(a, 0).map(|r| Value::Real(r as f64 - 1.0)),
        "room_get_name" => {
            int(a, 0).map(|r| Value::str(g.data.rooms.get(r as usize).map_or("", |r| &r.name)))
        }
        "game_end" => {
            g.ended = true;
            zero()
        }

        // Keyboard.
        "keyboard_key_press" => int(a, 0).map(|k| {
            g.keys.down.insert(k as u32);
            g.keys.pressed.insert(k as u32);
            Value::Real(0.0)
        }),
        "keyboard_key_release" => int(a, 0).map(|k| {
            g.keys.down.remove(&(k as u32));
            g.keys.released.insert(k as u32);
            Value::Real(0.0)
        }),
        "keyboard_check" | "keyboard_check_direct" => {
            int(a, 0).map(|k| Value::bool(key_test(&g.keys.down, k)))
        }
        "keyboard_check_pressed" => int(a, 0).map(|k| Value::bool(key_test(&g.keys.pressed, k))),
        "keyboard_check_released" => int(a, 0).map(|k| Value::bool(key_test(&g.keys.released, k))),
        "keyboard_clear" => int(a, 0).map(|k| {
            g.keys.down.remove(&(k as u32));
            g.keys.pressed.remove(&(k as u32));
            Value::Real(0.0)
        }),

        // Alarms and motion actions.
        "action_set_alarm" => (|| {
            let (steps, n) = (num(a, 0)?, int(a, 1)? as usize);
            if let Some(i) = g.inst_mut(ctx.self_id)
                && let Some(slot) = i.alarm.get_mut(n)
            {
                *slot = steps;
            }
            zero()
        })(),
        "action_set_hspeed" => num(a, 0).map(|s| {
            if let Some(i) = g.inst_mut(ctx.self_id) {
                i.hspeed = s;
            }
            Value::Real(0.0)
        }),
        "action_set_motion" => (|| {
            let (d, s) = (num(a, 0)?, num(a, 1)?);
            if let Some(i) = g.inst_mut(ctx.self_id) {
                i.set_motion(s, d);
            }
            zero()
        })(),
        "action_move" => (|| {
            // The first argument is nine characters, one for each arrow of
            // the action: down-left, down, down-right, left, stop, right,
            // up-left, up, up-right. The action picks one marked arrow.
            const DIRS: [Option<f64>; 9] = [
                Some(225.0),
                Some(270.0),
                Some(315.0),
                Some(180.0),
                None,
                Some(0.0),
                Some(135.0),
                Some(90.0),
                Some(45.0),
            ];
            let marks = text(a, 0);
            let speed = num(a, 1)?;
            let picks: Vec<usize> = marks
                .chars()
                .take(9)
                .enumerate()
                .filter(|(_, c)| *c == '1')
                .map(|(i, _)| i)
                .collect();
            if picks.is_empty() {
                return zero();
            }
            let k = picks[(g.state.rng.float() * picks.len() as f64) as usize % picks.len()];
            if let Some(i) = g.inst_mut(ctx.self_id) {
                match DIRS[k] {
                    Some(d) => i.set_motion(speed, d),
                    None => i.set_motion(0.0, i.direction()),
                }
            }
            zero()
        })(),
        "tile_layer_hide" | "tile_layer_show" => int(a, 0).map(|d| {
            g.state.room.tile_layer(d as i32).visible = name == "tile_layer_show";
            Value::Real(0.0)
        }),
        "tile_layer_shift" => (|| {
            let (dx, dy) = (num(a, 1)?, num(a, 2)?);
            let l = g.state.room.tile_layer(int(a, 0)? as i32);
            l.shift[0] += dx;
            l.shift[1] += dy;
            zero()
        })(),
        "path_start" => (|| {
            let (path, speed, end, absolute) = (
                int(a, 0)? as i32,
                num(a, 1)?,
                num(a, 2)?,
                a.get(3).is_some_and(|v| v.truthy()),
            );
            let start = usize::try_from(path)
                .ok()
                .and_then(|p| g.data.paths.get(p))
                .map(|s| s.at(0.0));
            if let (Some(p0), Some(i)) = (start, g.inst_mut(ctx.self_id)) {
                i.path_index = path as f64;
                i.path_speed = speed;
                i.path_endaction = end;
                i.path_position = 0.0;
                i.path_positionprevious = 0.0;
                i.path_scale = 1.0;
                if absolute {
                    i.path_origin = [0.0, 0.0];
                    i.x = p0[0];
                    i.y = p0[1];
                } else {
                    i.path_origin = [i.x - p0[0], i.y - p0[1]];
                }
            }
            zero()
        })(),
        "path_end" => {
            if let Some(i) = g.inst_mut(ctx.self_id) {
                i.path_index = -1.0;
            }
            zero()
        }
        "date_current_datetime" => {
            // Days since 30 December 1899, as GameMaker counts them.
            let secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0.0, |d| d.as_secs_f64());
            real(25_569.0 + secs / 86_400.0)
        }
        "room_set_persistent" => (|| {
            let (r, p) = (int(a, 0)?, a.get(1).is_some_and(|v| v.truthy()));
            if let Some(room) = usize::try_from(r)
                .ok()
                .and_then(|r| g.data.rooms.get_mut(r))
            {
                room.persistent = p;
            }
            zero()
        })(),
        // This build has no Steam files and keeps its sprites.
        "steam_file_exists" => Ok(Value::bool(false)),
        "steam_file_write_file"
        | "steam_file_delete"
        | "sprite_delete"
        | "sprite_replace"
        | "sprite_collision_mask" => zero(),
        "draw_getpixel" => (|| {
            let (x, y) = (num(a, 0)? as i32, num(a, 1)? as i32);
            let Some(mut screen) = g.screen.take() else {
                return zero();
            };
            let c = screen(g, x, y);
            g.screen = Some(screen);
            real(c as f64)
        })(),
        "game_restart" => {
            g.restart = true;
            zero()
        }
        "move_snap" => (|| {
            let (h, v) = (num(a, 0)?, num(a, 1)?);
            if let Some(i) = g.inst_mut(ctx.self_id) {
                if h > 0.0 {
                    i.x = (i.x / h).round() * h;
                }
                if v > 0.0 {
                    i.y = (i.y / v).round() * v;
                }
            }
            zero()
        })(),
        "action_set_relative" => {
            g.state.relative = a.first().is_some_and(|v| v.truthy());
            zero()
        }
        "action_set_friction" => num(a, 0).map(|f| {
            if let Some(i) = g.inst_mut(ctx.self_id) {
                i.friction = f;
            }
            Value::Real(0.0)
        }),
        "action_set_gravity" => (|| {
            let (d, s) = (num(a, 0)?, num(a, 1)?);
            if let Some(i) = g.inst_mut(ctx.self_id) {
                i.gravity_direction = d;
                i.gravity = s;
            }
            zero()
        })(),
        "action_move_to" => (|| {
            let (x, y) = (num(a, 0)?, num(a, 1)?);
            let relative = g.state.relative;
            if let Some(i) = g.inst_mut(ctx.self_id) {
                if relative {
                    i.x += x;
                    i.y += y;
                } else {
                    i.x = x;
                    i.y = y;
                }
            }
            zero()
        })(),
        "move_towards_point" | "action_move_point" => (|| {
            let (x, y, s) = (num(a, 0)?, num(a, 1)?, num(a, 2)?);
            if let Some(i) = g.inst_mut(ctx.self_id) {
                let d = (-(y - i.y)).atan2(x - i.x).to_degrees();
                i.set_motion(s, d);
            }
            zero()
        })(),
        "distance_to_point" => (|| {
            let (x, y) = (num(a, 0)?, num(a, 1)?);
            let b = bbox(g, ctx.self_id);
            let dx = (b[0] - x).max(x - b[2]).max(0.0);
            let dy = (b[1] - y).max(y - b[3]).max(0.0);
            real(dx.hypot(dy))
        })(),
        "distance_to_object" => int(a, 0).map(|obj| {
            use pocketale_vm::Host;
            let me = bbox(g, ctx.self_id);
            let d = g
                .instances_of(obj as i32)
                .into_iter()
                .filter(|id| *id != ctx.self_id)
                .map(|id| {
                    let b = bbox(g, id);
                    let dx = (b[0] - me[2]).max(me[0] - b[2]).max(0.0);
                    let dy = (b[1] - me[3]).max(me[1] - b[3]).max(0.0);
                    dx.hypot(dy)
                })
                .fold(1_000_000.0, f64::min);
            Value::Real(d)
        }),

        // Collisions, by bounding box.
        "collision_rectangle" => (|| {
            let r = [
                num(a, 0)?.min(num(a, 2)?),
                num(a, 1)?.min(num(a, 3)?),
                num(a, 0)?.max(num(a, 2)?),
                num(a, 1)?.max(num(a, 3)?),
            ];
            let precise = a.get(5).is_some_and(|v| v.truthy());
            let notme = a.get(6).is_some_and(|v| v.truthy()).then_some(ctx.self_id);
            let hit = first_hit(g, int(a, 4)? as i32, notme, |g, id| {
                crate::collide::rect(g, id, r, precise)
            });
            real(hit.unwrap_or(NOONE) as f64)
        })(),
        "collision_point" | "instance_position" => (|| {
            let (x, y) = (num(a, 0)?, num(a, 1)?);
            // instance_position has no precise and notme arguments; it
            // uses the mask.
            let (precise, notme) = if name == "collision_point" {
                (
                    a.get(3).is_some_and(|v| v.truthy()),
                    a.get(4).is_some_and(|v| v.truthy()).then_some(ctx.self_id),
                )
            } else {
                (true, None)
            };
            let hit = first_hit(g, int(a, 2)? as i32, notme, |g, id| {
                crate::collide::point(g, id, x, y, precise)
            });
            real(hit.unwrap_or(NOONE) as f64)
        })(),
        "collision_line" => (|| {
            let p = [num(a, 0)?, num(a, 1)?, num(a, 2)?, num(a, 3)?];
            let precise = a.get(5).is_some_and(|v| v.truthy());
            let notme = a.get(6).is_some_and(|v| v.truthy()).then_some(ctx.self_id);
            let hit = first_hit(g, int(a, 4)? as i32, notme, |g, id| {
                crate::collide::line(g, id, p, precise)
            });
            real(hit.unwrap_or(NOONE) as f64)
        })(),
        "collision_circle" => (|| {
            let (x, y, rad) = (num(a, 0)?, num(a, 1)?, num(a, 2)?);
            let notme = a.get(5).is_some_and(|v| v.truthy()).then_some(ctx.self_id);
            let hit = first_hit(g, int(a, 3)? as i32, notme, |g, id| {
                // The nearest point of the box to the centre.
                let b = crate::collide::bbox(g, id);
                let nx = x.clamp(b[0], b[2] + 1.0);
                let ny = y.clamp(b[1], b[3] + 1.0);
                (nx - x).hypot(ny - y) <= rad
            });
            real(hit.unwrap_or(NOONE) as f64)
        })(),

        // Assets.
        "background_get_width" => {
            int(a, 0).map(|b| Value::Real(g.data.background_size(b as i32)[0]))
        }
        "background_get_height" => {
            int(a, 0).map(|b| Value::Real(g.data.background_size(b as i32)[1]))
        }
        "sprite_get_width" => int(a, 0)
            .map(|s| Value::Real(g.data.sprites.get(s as usize).map_or(0, |s| s.width) as f64)),
        "sprite_get_height" => int(a, 0)
            .map(|s| Value::Real(g.data.sprites.get(s as usize).map_or(0, |s| s.height) as f64)),
        "sprite_get_number" => int(a, 0).map(|s| {
            Value::Real(g.data.sprites.get(s as usize).map_or(0, |s| s.frames.len()) as f64)
        }),
        "sprite_exists" => {
            int(a, 0).map(|s| Value::bool(s >= 0 && (s as usize) < g.data.sprites.len()))
        }
        "sprite_get_name" => {
            int(a, 0).map(|s| Value::str(g.data.sprites.get(s as usize).map_or("", |s| &s.name)))
        }
        "sprite_prefetch"
        | "texture_set_interpolation"
        | "draw_set_circle_precision"
        | "draw_enable_alphablend"
        | "application_surface_enable"
        | "application_surface_draw_enable" => zero(),

        // Drawing.
        "draw_set_color" | "draw_set_colour" => int(a, 0).map(|c| {
            g.state.colour = c as u32;
            Value::Real(0.0)
        }),
        "draw_set_alpha" => num(a, 0).map(|x| {
            g.state.alpha = x;
            Value::Real(0.0)
        }),
        "draw_set_font" => int(a, 0).map(|f| {
            g.state.font = f as i32;
            Value::Real(0.0)
        }),
        "draw_set_halign" => int(a, 0).map(|h| {
            g.state.halign = h as u8;
            Value::Real(0.0)
        }),
        "draw_set_valign" => int(a, 0).map(|v| {
            g.state.valign = v as u8;
            Value::Real(0.0)
        }),
        "draw_self" => {
            draw_self(g, ctx.self_id);
            zero()
        }
        "draw_sprite" => (|| {
            let frame = frame_of(g, ctx, num(a, 1)?);
            g.draw.push(DrawCmd::Sprite {
                sprite: int(a, 0)? as i32,
                frame,
                x: num(a, 2)?,
                y: num(a, 3)?,
                xscale: 1.0,
                yscale: 1.0,
                angle: 0.0,
                colour: 0xFF_FFFF,
                alpha: 1.0,
            });
            zero()
        })(),
        "draw_sprite_ext" => (|| {
            let frame = frame_of(g, ctx, num(a, 1)?);
            g.draw.push(DrawCmd::Sprite {
                sprite: int(a, 0)? as i32,
                frame,
                x: num(a, 2)?,
                y: num(a, 3)?,
                xscale: num(a, 4)?,
                yscale: num(a, 5)?,
                angle: num(a, 6)?,
                colour: int(a, 7)? as u32,
                alpha: num(a, 8)?,
            });
            zero()
        })(),
        "draw_sprite_stretched" => (|| {
            let s = int(a, 0)?;
            let (w, h) = g.data.sprites.get(s as usize).map_or((1.0, 1.0), |s| {
                (s.width.max(1) as f64, s.height.max(1) as f64)
            });
            let frame = frame_of(g, ctx, num(a, 1)?);
            g.draw.push(DrawCmd::Sprite {
                sprite: s as i32,
                frame,
                x: num(a, 2)?,
                y: num(a, 3)?,
                xscale: num(a, 4)? / w,
                yscale: num(a, 5)? / h,
                angle: 0.0,
                colour: 0xFF_FFFF,
                alpha: 1.0,
            });
            zero()
        })(),
        "draw_sprite_part" | "draw_sprite_part_ext" => (|| {
            let ext = name == "draw_sprite_part_ext";
            let frame = frame_of(g, ctx, num(a, 1)?);
            g.draw.push(DrawCmd::SpritePart {
                sprite: int(a, 0)? as i32,
                frame,
                part: [num(a, 2)?, num(a, 3)?, num(a, 4)?, num(a, 5)?],
                x: num(a, 6)?,
                y: num(a, 7)?,
                xscale: if ext { num(a, 8)? } else { 1.0 },
                yscale: if ext { num(a, 9)? } else { 1.0 },
                colour: if ext { int(a, 10)? as u32 } else { 0xFF_FFFF },
                alpha: if ext { num(a, 11)? } else { 1.0 },
            });
            zero()
        })(),
        "draw_background_part" | "draw_background_part_ext" => (|| {
            let ext = name == "draw_background_part_ext";
            g.draw.push(DrawCmd::BackgroundPart {
                background: int(a, 0)? as i32,
                part: [num(a, 1)?, num(a, 2)?, num(a, 3)?, num(a, 4)?],
                x: num(a, 5)?,
                y: num(a, 6)?,
                xscale: if ext { num(a, 7)? } else { 1.0 },
                yscale: if ext { num(a, 8)? } else { 1.0 },
                colour: if ext { int(a, 9)? as u32 } else { 0xFF_FFFF },
                alpha: if ext { num(a, 10)? } else { 1.0 },
            });
            zero()
        })(),
        "draw_background_stretched" => (|| {
            let b = int(a, 0)? as i32;
            let [w, h] = g.data.background_size(b);
            g.draw.push(DrawCmd::Background {
                background: b,
                x: num(a, 1)?,
                y: num(a, 2)?,
                xscale: if w > 0.0 { num(a, 3)? / w } else { 1.0 },
                yscale: if h > 0.0 { num(a, 4)? / h } else { 1.0 },
                alpha: 1.0,
                colour: 0xFF_FFFF,
                tiled: [false, false],
            });
            zero()
        })(),
        "draw_background" => (|| {
            g.draw.push(DrawCmd::Background {
                background: int(a, 0)? as i32,
                x: num(a, 1)?,
                y: num(a, 2)?,
                xscale: 1.0,
                yscale: 1.0,
                alpha: 1.0,
                colour: 0xFF_FFFF,
                tiled: [false, false],
            });
            zero()
        })(),
        "draw_text" | "draw_text_ext" | "draw_text_transformed" | "draw_text_transformed_color" => {
            (|| {
                let (xs, ys, ang) = match name {
                    "draw_text_transformed" | "draw_text_transformed_color" => {
                        (num(a, 3)?, num(a, 4)?, num(a, 5)?)
                    }
                    _ => (1.0, 1.0, 0.0),
                };
                let (colour, alpha) = if name == "draw_text_transformed_color" {
                    (int(a, 6)? as u32, num(a, 10)?)
                } else {
                    (g.state.colour, g.state.alpha)
                };
                g.draw.push(DrawCmd::Text {
                    font: g.state.font,
                    x: num(a, 0)?,
                    y: num(a, 1)?,
                    text: text(a, 2),
                    xscale: xs,
                    yscale: ys,
                    angle: ang,
                    colour,
                    alpha,
                    halign: g.state.halign,
                    valign: g.state.valign,
                });
                zero()
            })()
        }
        // The gradient forms draw in their first colour.
        "draw_rectangle_color" | "draw_rectangle_colour" => (|| {
            g.draw.push(DrawCmd::Rect {
                x1: num(a, 0)?,
                y1: num(a, 1)?,
                x2: num(a, 2)?,
                y2: num(a, 3)?,
                colour: int(a, 4)? as u32,
                alpha: g.state.alpha,
                outline: a.get(8).is_some_and(|v| v.truthy()),
            });
            zero()
        })(),
        "draw_line_width_color" | "draw_line_width_colour" => (|| {
            g.draw.push(DrawCmd::Line {
                x1: num(a, 0)?,
                y1: num(a, 1)?,
                x2: num(a, 2)?,
                y2: num(a, 3)?,
                width: num(a, 4)?,
                colour: int(a, 5)? as u32,
                alpha: g.state.alpha,
            });
            zero()
        })(),
        "draw_triangle_color" | "draw_triangle_colour" => (|| {
            g.draw.push(DrawCmd::Triangle {
                points: [
                    num(a, 0)?,
                    num(a, 1)?,
                    num(a, 2)?,
                    num(a, 3)?,
                    num(a, 4)?,
                    num(a, 5)?,
                ],
                colour: int(a, 6)? as u32,
                alpha: g.state.alpha,
                outline: a.get(9).is_some_and(|v| v.truthy()),
            });
            zero()
        })(),
        "draw_ellipse_color" | "draw_ellipse_colour" | "draw_ellipse" => (|| {
            let (x1, y1, x2, y2) = (num(a, 0)?, num(a, 1)?, num(a, 2)?, num(a, 3)?);
            let (colour, outline) = if name == "draw_ellipse" {
                (g.state.colour, a.get(4).is_some_and(|v| v.truthy()))
            } else {
                (int(a, 4)? as u32, a.get(6).is_some_and(|v| v.truthy()))
            };
            g.draw.push(DrawCmd::Ellipse {
                x1,
                y1,
                x2,
                y2,
                colour,
                alpha: g.state.alpha,
                outline,
            });
            zero()
        })(),
        "draw_rectangle" => (|| {
            g.draw.push(DrawCmd::Rect {
                x1: num(a, 0)?,
                y1: num(a, 1)?,
                x2: num(a, 2)?,
                y2: num(a, 3)?,
                colour: g.state.colour,
                alpha: g.state.alpha,
                outline: a.get(4).is_some_and(|v| v.truthy()),
            });
            zero()
        })(),
        "draw_line" | "draw_line_width" => (|| {
            let width = if name == "draw_line_width" {
                num(a, 4)?
            } else {
                1.0
            };
            g.draw.push(DrawCmd::Line {
                x1: num(a, 0)?,
                y1: num(a, 1)?,
                x2: num(a, 2)?,
                y2: num(a, 3)?,
                width,
                colour: g.state.colour,
                alpha: g.state.alpha,
            });
            zero()
        })(),
        "draw_line_color" | "draw_line_colour" => (|| {
            g.draw.push(DrawCmd::Line {
                x1: num(a, 0)?,
                y1: num(a, 1)?,
                x2: num(a, 2)?,
                y2: num(a, 3)?,
                width: 1.0,
                colour: int(a, 4)? as u32,
                alpha: g.state.alpha,
            });
            zero()
        })(),
        "draw_point_color" | "draw_point_colour" | "draw_point" => (|| {
            let (x, y) = (num(a, 0)?, num(a, 1)?);
            let colour = if name == "draw_point" {
                g.state.colour
            } else {
                int(a, 2)? as u32
            };
            g.draw.push(DrawCmd::Rect {
                x1: x,
                y1: y,
                x2: x,
                y2: y,
                colour,
                alpha: g.state.alpha,
                outline: false,
            });
            zero()
        })(),
        "draw_roundrect" => (|| {
            g.draw.push(DrawCmd::Rect {
                x1: num(a, 0)?,
                y1: num(a, 1)?,
                x2: num(a, 2)?,
                y2: num(a, 3)?,
                colour: g.state.colour,
                alpha: g.state.alpha,
                outline: a.get(4).is_some_and(|v| v.truthy()),
            });
            zero()
        })(),
        "draw_triangle" => (|| {
            g.draw.push(DrawCmd::Triangle {
                points: [
                    num(a, 0)?,
                    num(a, 1)?,
                    num(a, 2)?,
                    num(a, 3)?,
                    num(a, 4)?,
                    num(a, 5)?,
                ],
                colour: g.state.colour,
                alpha: g.state.alpha,
                outline: a.get(6).is_some_and(|v| v.truthy()),
            });
            zero()
        })(),
        "draw_circle" => (|| {
            g.draw.push(DrawCmd::Circle {
                x: num(a, 0)?,
                y: num(a, 1)?,
                r: num(a, 2)?,
                colour: g.state.colour,
                alpha: g.state.alpha,
                outline: a.get(3).is_some_and(|v| v.truthy()),
            });
            zero()
        })(),
        "draw_clear_alpha" => (|| {
            g.draw.push(DrawCmd::Clear {
                colour: int(a, 0)? as u32,
                alpha: num(a, 1)?,
            });
            zero()
        })(),

        // ds_map.
        "ds_map_create" => {
            let id = g.state.next_map;
            g.state.next_map += 1;
            g.state.maps.insert(id, Vec::new());
            real(id as f64)
        }
        "ds_map_destroy" => int(a, 0).map(|m| {
            g.state.maps.remove(&(m as i32));
            Value::Real(0.0)
        }),
        "ds_map_add" | "ds_map_set" | "ds_map_set_post" => (|| {
            let m = int(a, 0)? as i32;
            let (k, v) = (
                a.get(1).cloned().unwrap_or_default(),
                a.get(2).cloned().unwrap_or_default(),
            );
            let replace = name != "ds_map_add";
            match ds_find(g, m, &k) {
                Some(p) if replace => {
                    if let Some(e) = g.state.maps.get_mut(&m).and_then(|l| l.get_mut(p)) {
                        e.1 = v;
                    }
                }
                Some(_) => {}
                None => g.state.maps.entry(m).or_default().push((k, v)),
            }
            zero()
        })(),
        "ds_map_find_value" => (|| {
            let m = int(a, 0)? as i32;
            let k = a.get(1).cloned().unwrap_or_default();
            Ok(ds_find(g, m, &k)
                .and_then(|p| g.state.maps.get(&m)?.get(p).map(|e| e.1.clone()))
                .unwrap_or(Value::Undefined))
        })(),
        "ds_map_delete" => (|| {
            let m = int(a, 0)? as i32;
            let k = a.get(1).cloned().unwrap_or_default();
            if let Some(p) = ds_find(g, m, &k)
                && let Some(l) = g.state.maps.get_mut(&m)
            {
                l.remove(p);
            }
            zero()
        })(),
        "ds_map_find_first" => int(a, 0).map(|m| {
            g.state
                .maps
                .get(&(m as i32))
                .and_then(|l| l.first())
                .map_or(Value::Undefined, |e| e.0.clone())
        }),
        "ds_map_find_next" => (|| {
            let m = int(a, 0)? as i32;
            let k = a.get(1).cloned().unwrap_or_default();
            Ok(ds_find(g, m, &k)
                .and_then(|p| g.state.maps.get(&m)?.get(p + 1).map(|e| e.0.clone()))
                .unwrap_or(Value::Undefined))
        })(),
        "array_length_1d" => Ok(match a.first() {
            Some(Value::Array(arr)) => Value::Real(arr.rows.first().map_or(0, |r| r.len()) as f64),
            _ => Value::Real(0.0),
        }),

        // Audio: the runtime records what plays. The mixer reads it.
        "audio_play_sound" => (|| {
            let looping = a.get(2).is_some_and(|v| v.truthy());
            real(g.state.audio.play(int(a, 0)? as i32, looping) as f64)
        })(),
        "audio_stop_sound" => int(a, 0).map(|s| {
            g.state.audio.stop(s as i32);
            Value::Real(0.0)
        }),
        "audio_stop_all" => {
            g.state.audio.stop_all();
            zero()
        }
        "audio_is_playing" => int(a, 0).map(|s| Value::bool(g.state.audio.is_playing(s as i32))),
        "audio_sound_gain" => (|| {
            let ms = a.get(2).map_or(Ok(0.0), |_| num(a, 2))?;
            g.state.audio.set_gain(int(a, 0)? as i32, num(a, 1)?, ms);
            zero()
        })(),
        "audio_sound_pitch" => (|| {
            g.state.audio.set_pitch(int(a, 0)? as i32, num(a, 1)?);
            zero()
        })(),
        "audio_pause_sound" | "audio_resume_sound" => (|| {
            let paused = name == "audio_pause_sound";
            g.state.audio.pause(Some(int(a, 0)? as i32), paused);
            zero()
        })(),
        "audio_pause_all" | "audio_resume_all" => {
            g.state.audio.pause(None, name == "audio_pause_all");
            zero()
        }
        "audio_channel_num" => zero(),
        "audio_sound_set_track_position" => (|| {
            g.state.audio.seek(int(a, 0)? as i32, num(a, 1)?);
            zero()
        })(),
        "audio_sound_get_gain" => int(a, 0).map(|s| Value::Real(g.state.audio.gain(s as i32))),
        "audio_sound_get_pitch" => int(a, 0).map(|s| Value::Real(g.state.audio.pitch(s as i32))),
        "audio_sound_get_track_position" => {
            int(a, 0).map(|s| Value::Real(g.state.audio.position(s as i32)))
        }

        // Platform functions with no effect in this build.
        "string_width" | "string_height" => {
            let s = text(a, 0);
            let font = usize::try_from(g.state.font)
                .ok()
                .and_then(|f| g.data.fonts.get(f));
            real(match (font, name) {
                (Some(f), "string_width") => crate::text::string_width(f, &s),
                (Some(f), _) => crate::text::string_height(f, &s),
                (None, _) => 0.0,
            })
        }
        // Surfaces. The application surface is the 640x480 window image.
        // This build draws no surfaces. A new surface or sprite is -1, so
        // the game code sees that it does not exist.
        "surface_create" | "sprite_create_from_surface" => real(-1.0),
        "surface_exists" | "surface_set_target" => Ok(Value::bool(false)),
        "surface_free"
        | "surface_reset_target"
        | "draw_surface"
        | "draw_surface_ext"
        | "draw_surface_part"
        | "draw_surface_stretched" => zero(),
        "surface_get_width" => real(640.0),
        "surface_get_height" => real(480.0),
        "variable_global_exists" => {
            let name = text(a, 0);
            let prog = g.data.program.clone();
            let set = prog.vars.iter().any(|v| {
                v.name.as_ref() == name.as_str()
                    && matches!(v.slot, pocketale_vm::Slot::Global(id) if g.globals.contains_key(&id))
            });
            Ok(Value::bool(set))
        }
        // The build reports an English system in the United States.
        "os_get_language" => Ok(Value::str("en")),
        "os_get_region" => Ok(Value::str("US")),
        "window_set_caption"
        | "window_set_fullscreen"
        | "window_set_position"
        | "window_center"
        | "os_is_paused"
        | "steam_initialised"
        | "psn_init_np_libs"
        | "psn_init_trophy"
        | "psn_setup_trophies"
        | "psn_unlock_trophy"
        | "psn_get_trophy_unlock_state"
        | "gamepad_get_device_count"
        | "gamepad_is_connected"
        | "gamepad_button_check"
        | "gamepad_axis_value"
        | "joystick_exists"
        | "joystick_xpos"
        | "joystick_ypos"
        | "joystick_direction"
        | "joystick_check_button"
        | "joystick_has_pov"
        | "joystick_pov"
        | "joystick_buttons"
        | "extension_stubfunc_real"
        | "window_get_fullscreen" => zero(),
        "window_get_width" => real(640.0),
        "window_get_height" => real(480.0),
        "window_get_x" | "window_get_y" => zero(),

        _ => return crate::files::call(g, ctx, name, a),
    })
}

/// A frame of -1 means the frame of the instance.
fn frame_of(g: &Game, ctx: Ctx, f: f64) -> i32 {
    if f < 0.0 {
        g.inst(ctx.self_id)
            .map_or(0, |i| i.image_index.floor() as i32)
    } else {
        f.floor() as i32
    }
}

fn key_test(set: &std::collections::BTreeSet<u32>, k: i64) -> bool {
    match k {
        // vk_anykey and vk_nokey.
        1 => !set.is_empty(),
        0 => set.is_empty(),
        _ => set.contains(&(k as u32)),
    }
}
