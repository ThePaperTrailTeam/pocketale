//! `pocketale play`: runs game.utp with no window.

use std::{fs, path::Path};

use pocketale_engine::{
    load,
    quad::{Assets, Builder, HEIGHT, ViewMap, WIDTH},
    soft,
};
use pocketale_runtime::Game;

use crate::keys;

pub fn play(
    file: &Path,
    frames: u64,
    script: &str,
    shots: Option<&Path>,
    every: u64,
    goto: Option<usize>,
) -> Result<(), String> {
    let script = match script.strip_prefix('@') {
        Some(path) => fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))?,
        None => script.to_string(),
    };
    let events = keys::parse(&script)?;
    let bytes = fs::read(file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
    let loaded = load::load(&bytes).map_err(|e| format!("{}: {e}", file.display()))?;
    let tex = shots.map(|_| soft::Textures::new(&loaded.graphics));
    if let Some(dir) = shots {
        fs::create_dir_all(dir).map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
    }
    let mut game = Game::new(loaded.data.clone());
    game.screen = Some(soft::screen(loaded.graphics.clone(), &loaded.data));
    game.start();
    let mut room = game.room;
    println!("frame 0: room {room} {}", room_name(&game));
    let mut next = 0;
    for f in 0..frames {
        while let Some(e) = events.get(next).filter(|e| e.frame <= f) {
            if e.down {
                game.keys.down.insert(e.key);
                game.keys.pressed.insert(e.key);
            } else {
                game.keys.down.remove(&e.key);
                game.keys.released.insert(e.key);
            }
            next += 1;
        }
        if game.ended {
            println!("frame {f}: the game ended");
            break;
        }
        if f == 1
            && let Some(r) = goto
        {
            // POCKETALE_SET="name=value,..." sets global variables before
            // the jump, for a room that needs them.
            if let Ok(list) = std::env::var("POCKETALE_SET") {
                for pair in list.split(',') {
                    let Some((n, v)) = pair.split_once('=') else {
                        continue;
                    };
                    let id = game.data.program.vars.iter().find_map(|x| match x.slot {
                        pocketale_vm::Slot::Global(id) if &*x.name == n => Some(id),
                        _ => None,
                    });
                    let value = v
                        .parse::<f64>()
                        .map_or_else(|_| pocketale_vm::Value::str(v), pocketale_vm::Value::Real);
                    if let Some(id) = id {
                        game.globals.insert(id, value);
                    }
                }
            }
            game.pending_room = Some(r);
        }
        game.step();
        if game.room != room {
            room = game.room;
            println!("frame {}: room {room} {}", f + 1, room_name(&game));
        }
        let last = f + 1 == frames;
        if let (Some(dir), Some(tex)) = (shots, &tex)
            && (last || (every > 0 && (f + 1) % every == 0))
        {
            let path = dir.join(format!("frame-{:06}.png", f + 1));
            write_png(&path, &frame(&game, &loaded, tex))?;
        }
    }
    println!();
    println!("instances: {}", game.instances.len());
    if let Some(names) = std::env::var_os("POCKETALE_GLOBALS") {
        let names = names.to_string_lossy().to_string();
        for n in names.split(',') {
            let id = game.data.program.vars.iter().find_map(|v| match v.slot {
                pocketale_vm::program::Slot::Global(id) if &*v.name == n => Some(id),
                _ => None,
            });
            let v = id.and_then(|id| game.globals.get(&id));
            println!("global.{n} = {v:?}");
        }
    }
    if let Ok(who) = std::env::var("POCKETALE_TOUCH") {
        let name_of = |o: i32| {
            game.data
                .objects
                .get(o as usize)
                .map_or("?", |o| o.name.as_str())
        };
        for a in game
            .instances
            .iter()
            .filter(|i| i.alive && name_of(i.object) == who)
        {
            println!(
                "{who} at ({}, {}) bbox {:?}",
                a.x,
                a.y,
                pocketale_runtime::collide::bbox(&game, a.id)
            );
            for b in game.instances.iter().filter(|b| b.alive && b.id != a.id) {
                if pocketale_runtime::collide::instances(&game, a.id, b.id) {
                    println!(
                        "  touches {} at ({}, {}) solid {} bbox {:?} scale ({}, {}) angle {}",
                        name_of(b.object),
                        b.x,
                        b.y,
                        b.solid,
                        pocketale_runtime::collide::bbox(&game, b.id),
                        b.image_xscale,
                        b.image_yscale,
                        b.image_angle
                    );
                }
            }
        }
    }
    if std::env::var_os("POCKETALE_INSTANCES").is_some() {
        for i in game.instances.iter().filter(|i| i.alive) {
            let name = game
                .data
                .objects
                .get(i.object as usize)
                .map_or("?", |o| o.name.as_str());
            let alarms: Vec<String> = i
                .alarm
                .iter()
                .enumerate()
                .filter(|(_, a)| **a >= 0.0)
                .map(|(k, a)| format!("{k}:{a}"))
                .collect();
            println!(
                "  {name} at ({:.0}, {:.0}) depth {} visible {} sprite {} alarms [{}]",
                i.x,
                i.y,
                i.depth,
                i.visible,
                i.sprite_index,
                alarms.join(" ")
            );
            if std::env::var("POCKETALE_VARS").is_ok_and(|v| v == name) {
                let mut vars: Vec<String> = i
                    .vars
                    .iter()
                    .map(|(id, v)| {
                        let n = game
                            .data
                            .program
                            .vars
                            .iter()
                            .find(|x| matches!(x.slot, pocketale_vm::Slot::Instance(k) if k == *id))
                            .map_or("?".to_string(), |x| x.name.to_string());
                        format!("{n}={}", short(v))
                    })
                    .collect();
                vars.sort();
                println!("    {}", vars.join(" "));
            }
        }
    }
    println!("missing built-in functions: {}", game.missing.len());
    for (name, n) in &game.missing {
        println!("  {name} ({n} calls)");
    }
    println!("errors: {}", game.errors.len());
    for e in game.errors.iter().take(20) {
        println!("  {e}");
    }
    Ok(())
}

fn room_name(g: &Game) -> &str {
    g.data.rooms.get(g.room).map_or("", |r| r.name.as_str())
}

fn frame(game: &Game, loaded: &load::Loaded, tex: &soft::Textures) -> Vec<u8> {
    let d = &loaded.data;
    let assets = Assets::new(&loaded.graphics, &d.sprites, &d.backgrounds, &d.fonts);
    let view = ViewMap::of_room(&game.state.room);
    let mut b = Builder::default();
    for cmd in &game.draw {
        b.add(&assets, &view, cmd);
    }
    soft::render(&b.batches, tex)
}

fn write_png(path: &Path, rgb: &[u8]) -> Result<(), String> {
    let f = fs::File::create(path).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(f), WIDTH as u32, HEIGHT as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(|e| e.to_string())?;
    w.write_image_data(rgb).map_err(|e| e.to_string())
}

/// A value in a few characters, for the debug list.
fn short(v: &pocketale_vm::Value) -> String {
    let s = format!("{v:?}");
    if s.chars().count() > 60 {
        format!("{}...", s.chars().take(60).collect::<String>())
    } else {
        s
    }
}
