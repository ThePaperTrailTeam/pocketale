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
    let room_speed = g.data.rooms.get(g.room).map_or(30, |r| r.speed) as f64;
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

fn get_game(g: &Game, name: &str, index: Option<i64>) -> Option<Value> {
    let room = g.data.rooms.get(g.room);
    let view = |k: usize| {
        let v = index.unwrap_or(0).clamp(0, 7) as usize;
        Value::Real(g.state.view[v][k])
    };
    Some(match name {
        "room" => Value::Real(g.room as f64),
        "room_width" => Value::Real(room.map_or(0, |r| r.width) as f64),
        "room_height" => Value::Real(room.map_or(0, |r| r.height) as f64),
        "room_speed" => Value::Real(room.map_or(30, |r| r.speed) as f64),
        "room_persistent" => Value::bool(room.is_some_and(|r| r.persistent)),
        "room_first" => Value::Real(0.0),
        "room_last" => Value::Real(g.data.rooms.len().saturating_sub(1) as f64),
        "fps" | "fps_real" => Value::Real(30.0),
        "current_time" => Value::Real((g.frame as f64) * 1000.0 / 30.0),
        "instance_count" => Value::Real(g.instances.iter().filter(|i| i.alive).count() as f64),
        "view_xview" => view(0),
        "view_yview" => view(1),
        "view_wview" => view(2),
        "view_hview" => view(3),
        "view_enabled" => Value::bool(g.state.view_enabled),
        "view_current" => Value::Real(0.0),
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
    match name {
        "room" => {
            let r = real(&v)? as usize;
            g.pending_room = Some(r);
            return Ok(());
        }
        "view_xview" | "view_yview" | "view_wview" | "view_hview" => {
            let k = ["view_xview", "view_yview", "view_wview", "view_hview"]
                .iter()
                .position(|n| *n == name)
                .unwrap_or(0);
            let vi = index.unwrap_or(0).clamp(0, 7) as usize;
            g.state.view[vi][k] = real(&v)?;
            return Ok(());
        }
        "view_enabled" => {
            g.state.view_enabled = v.truthy();
            return Ok(());
        }
        "keyboard_key" | "keyboard_lastkey" | "room_speed" | "room_persistent" | "view_visible"
        | "view_object" | "view_hborder" | "view_vborder" | "view_xport" | "view_yport"
        | "view_wport" | "view_hport" | "background_color" | "background_colour"
        | "background_visible" | "background_index" | "background_x" | "background_y"
        | "background_hspeed" | "background_vspeed" | "show_score" | "show_lives"
        | "show_health" | "score" | "lives" | "health" => return Ok(()),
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
