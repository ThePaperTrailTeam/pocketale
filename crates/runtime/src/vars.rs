//! The built-in variables of instances and of the game.

use pocketale_vm::{Value, interp::GLOBAL};

use crate::game::Game;

fn real(v: &Value) -> Result<f64, String> {
    v.as_real()
        .ok_or_else(|| format!("a number was expected, not {v:?}"))
}

/// Reads a built-in variable. `inst` is an instance ID, or `GLOBAL` for a
/// variable of the game.
pub fn get(g: &mut Game, inst: i32, name: &str, index: Option<i64>) -> Result<Value, String> {
    if let Some(v) = get_game(g, name, index) {
        return Ok(v);
    }
    let room_speed = g.state.room.speed;
    let i = g
        .inst_any(inst)
        .ok_or_else(|| format!("{name}: the instance {inst} does not exist"))?;
    let sprite = g
        .data
        .sprites
        .get(i.sprite_index as usize)
        .filter(|_| i.sprite_index >= 0.0);
    let r = match name {
        "x" => i.x,
        "y" => i.y,
        "xprevious" => i.xprevious,
        "yprevious" => i.yprevious,
        "xstart" => i.xstart,
        "ystart" => i.ystart,
        "hspeed" => i.hspeed,
        "vspeed" => i.vspeed,
        "speed" => i.speed(),
        "direction" => i.direction(),
        "friction" => i.friction,
        "gravity" => i.gravity,
        "gravity_direction" => i.gravity_direction,
        "sprite_index" => i.sprite_index,
        "image_index" => i.image_index,
        "image_speed" => i.image_speed,
        "image_xscale" => i.image_xscale,
        "image_yscale" => i.image_yscale,
        "image_angle" => i.image_angle,
        "image_alpha" => i.image_alpha,
        "image_blend" => i.image_blend,
        "image_number" => sprite.map_or(0, |s| s.frames.len()) as f64,
        "sprite_width" => sprite.map_or(0.0, |s| s.width as f64 * i.image_xscale),
        "sprite_height" => sprite.map_or(0.0, |s| s.height as f64 * i.image_yscale),
        "sprite_xoffset" => sprite.map_or(0, |s| s.origin_x) as f64,
        "sprite_yoffset" => sprite.map_or(0, |s| s.origin_y) as f64,
        "mask_index" => i.mask_index,
        "depth" => i.depth,
        "visible" => i.visible as u8 as f64,
        "solid" => i.solid as u8 as f64,
        "persistent" => i.persistent as u8 as f64,
        "object_index" => i.object as f64,
        "id" => i.id as f64,
        "path_index" => i.path_index,
        "path_position" => i.path_position,
        "path_speed" => i.path_speed,
        "path_positionprevious" => i.path_positionprevious,
        "path_scale" => i.path_scale,
        "path_orientation" => i.path_orientation,
        "path_endaction" => i.path_endaction,
        "alarm" => {
            let a = index.unwrap_or(0) as usize;
            *i.alarm.get(a).ok_or("the alarm index is out of range")?
        }
        "bbox_left" | "bbox_right" | "bbox_top" | "bbox_bottom" => {
            let b = crate::builtins::bbox(g, inst);
            match name {
                "bbox_left" => b[0],
                "bbox_top" => b[1],
                "bbox_right" => b[2],
                _ => b[3],
            }
        }
        "room_speed" => room_speed,
        _ => return Err(format!("the built-in variable {name} is not known")),
    };
    Ok(Value::Real(r))
}

/// A field of a view or a background: its value as a number.
enum Field<'a> {
    Num(&'a mut f64),
    Int(&'a mut i32),
    Colour(&'a mut u32),
    Bool(&'a mut bool),
}

/// The field of the views or the backgrounds that a variable names.
fn room_field<'a>(
    r: &'a mut crate::roomstate::RoomState,
    name: &str,
    index: Option<i64>,
) -> Option<Field<'a>> {
    let k = index.unwrap_or(0).clamp(0, 7) as usize;
    if let Some(field) = name.strip_prefix("view_") {
        let v = &mut r.views[k];
        return Some(match field {
            "xview" => Field::Num(&mut v.view[0]),
            "yview" => Field::Num(&mut v.view[1]),
            "wview" => Field::Num(&mut v.view[2]),
            "hview" => Field::Num(&mut v.view[3]),
            "xport" => Field::Num(&mut v.port[0]),
            "yport" => Field::Num(&mut v.port[1]),
            "wport" => Field::Num(&mut v.port[2]),
            "hport" => Field::Num(&mut v.port[3]),
            "hborder" => Field::Num(&mut v.hborder),
            "vborder" => Field::Num(&mut v.vborder),
            "hspeed" => Field::Num(&mut v.hspeed),
            "vspeed" => Field::Num(&mut v.vspeed),
            "object" => Field::Int(&mut v.object),
            "visible" => Field::Bool(&mut v.visible),
            "enabled" => Field::Bool(&mut r.view_enabled),
            _ => return None,
        });
    }
    if let Some(field) = name.strip_prefix("background_") {
        let b = &mut r.backgrounds[k];
        return Some(match field {
            "visible" => Field::Bool(&mut b.visible),
            "foreground" => Field::Bool(&mut b.foreground),
            "index" => Field::Int(&mut b.index),
            "x" => Field::Num(&mut b.x),
            "y" => Field::Num(&mut b.y),
            "htiled" => Field::Bool(&mut b.htiled),
            "vtiled" => Field::Bool(&mut b.vtiled),
            "hspeed" => Field::Num(&mut b.hspeed),
            "vspeed" => Field::Num(&mut b.vspeed),
            "xscale" => Field::Num(&mut b.xscale),
            "yscale" => Field::Num(&mut b.yscale),
            "alpha" => Field::Num(&mut b.alpha),
            "blend" => Field::Colour(&mut b.blend),
            "color" | "colour" => Field::Colour(&mut r.colour),
            "showcolor" | "showcolour" => Field::Bool(&mut r.show_colour),
            _ => return None,
        });
    }
    match name {
        "room_speed" => Some(Field::Num(&mut r.speed)),
        _ => None,
    }
}

fn get_game(g: &mut Game, name: &str, index: Option<i64>) -> Option<Value> {
    if let Some(f) = room_field(&mut g.state.room, name, index) {
        return Some(match f {
            Field::Num(v) => Value::Real(*v),
            Field::Int(v) => Value::Real(*v as f64),
            Field::Colour(v) => Value::Real(*v as f64),
            Field::Bool(v) => Value::bool(*v),
        });
    }
    if let Some(dim) = match name {
        "background_width" => Some(0),
        "background_height" => Some(1),
        _ => None,
    } {
        let k = index.unwrap_or(0).clamp(0, 7) as usize;
        let bg = g.state.room.backgrounds[k].index;
        return Some(Value::Real(g.data.background_size(bg)[dim]));
    }
    let room = g.data.rooms.get(g.room);
    Some(match name {
        "room" => Value::Real(g.room as f64),
        "room_width" => Value::Real(room.map_or(0, |r| r.width) as f64),
        "room_height" => Value::Real(room.map_or(0, |r| r.height) as f64),
        "room_persistent" => Value::bool(room.is_some_and(|r| r.persistent)),
        "room_first" => Value::Real(0.0),
        "room_last" => Value::Real(g.data.rooms.len().saturating_sub(1) as f64),
        "fps" | "fps_real" => Value::Real(30.0),
        "current_time" => Value::Real((g.frame as f64) * 1000.0 / 30.0),
        "instance_count" => Value::Real(g.instances.iter().filter(|i| i.alive).count() as f64),
        "view_current" => Value::Real(0.0),
        // The game has no mouse.
        "mouse_x" | "mouse_y" | "mouse_button" | "mouse_lastbutton" => Value::Real(0.0),
        "keyboard_key" => Value::Real(g.keys.down.iter().next().copied().unwrap_or(0) as f64),
        "keyboard_lastkey" => Value::Real(0.0),
        "os_type" => Value::Real(0.0),
        "debug_mode" => Value::Real(0.0),
        "working_directory" | "program_directory" | "game_save_id" => Value::str(""),
        "application_surface" => Value::Real(-1.0),
        "browser_width" | "display_width" | "window_width" => Value::Real(640.0),
        "browser_height" | "display_height" | "window_height" => Value::Real(480.0),
        _ => return None,
    })
}

/// Writes a built-in variable.
pub fn set(
    g: &mut Game,
    inst: i32,
    name: &str,
    index: Option<i64>,
    v: Value,
) -> Result<(), String> {
    if let Some(f) = room_field(&mut g.state.room, name, index) {
        match f {
            Field::Num(x) => *x = real(&v)?,
            Field::Int(x) => *x = real(&v)? as i32,
            Field::Colour(x) => *x = real(&v)? as u32 & 0xFF_FFFF,
            Field::Bool(x) => *x = v.truthy(),
        }
        return Ok(());
    }
    match name {
        "room" => {
            let r = real(&v)? as usize;
            g.pending_room = Some(r);
            return Ok(());
        }
        "room_persistent" => {
            let p = v.truthy();
            if let Some(r) = g.data.rooms.get_mut(g.room) {
                r.persistent = p;
            }
            return Ok(());
        }
        "keyboard_key" | "keyboard_lastkey" | "show_score" | "show_lives" | "show_health"
        | "score" | "lives" | "health" => return Ok(()),
        _ => {}
    }
    if inst == GLOBAL {
        return Err(format!(
            "the built-in variable {name} is not a variable of the game"
        ));
    }
    let i = g
        .inst_any_mut(inst)
        .ok_or_else(|| format!("{name}: the instance {inst} does not exist"))?;
    let r = real(&v)?;
    match name {
        "x" => i.x = r,
        "y" => i.y = r,
        "xprevious" => i.xprevious = r,
        "yprevious" => i.yprevious = r,
        "xstart" => i.xstart = r,
        "ystart" => i.ystart = r,
        "hspeed" => i.hspeed = r,
        "vspeed" => i.vspeed = r,
        "speed" => {
            let d = i.direction();
            i.set_motion(r, d);
        }
        "direction" => {
            let s = i.speed();
            i.set_motion(s, r);
        }
        "friction" => i.friction = r,
        "gravity" => i.gravity = r,
        "gravity_direction" => i.gravity_direction = r,
        "sprite_index" => i.sprite_index = r,
        "image_index" => i.image_index = r,
        "image_speed" => i.image_speed = r,
        "image_xscale" => i.image_xscale = r,
        "image_yscale" => i.image_yscale = r,
        "image_angle" => i.image_angle = r,
        "image_alpha" => i.image_alpha = r,
        "image_blend" => i.image_blend = r,
        "mask_index" => i.mask_index = r,
        "depth" => i.depth = r,
        "visible" => i.visible = r > 0.5,
        "solid" => i.solid = r > 0.5,
        "persistent" => i.persistent = r > 0.5,
        "path_position" => i.path_position = r,
        "path_speed" => i.path_speed = r,
        "path_positionprevious" => i.path_positionprevious = r,
        "path_scale" => i.path_scale = r,
        "path_orientation" => i.path_orientation = r,
        "path_endaction" => i.path_endaction = r,
        "alarm" => {
            let a = index.unwrap_or(0) as usize;
            *i.alarm
                .get_mut(a)
                .ok_or("the alarm index is out of range")? = r;
        }
        _ => return Err(format!("the built-in variable {name} cannot be written")),
    }
    Ok(())
}
