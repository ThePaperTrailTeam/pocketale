//! `pocketale verify`: checks a build. The build passes when the engine and
//! game.utp together are not larger than the limit, each section loads,
//! the synth plays each music track, and a short run of the game has no
//! errors.

use std::{fs, path::Path};

use pocketale_engine::load;
use pocketale_pack::{Kind, Pack};
use pocketale_runtime::Game;

use crate::budget::Budget;

/// The category of the budget that a section of game.utp belongs to.
fn category(kind: Kind) -> &'static str {
    match kind {
        Kind::GRAPHICS => "graphics",
        Kind::SOUND => "sound_effects",
        Kind::MUSIC => "music",
        _ => "code_rooms_text",
    }
}

fn budget_of(b: &Budget, cat: &str) -> u64 {
    let c = &b.categories;
    match cat {
        "engine" => c.engine,
        "graphics" => c.graphics,
        "sound_effects" => c.sound_effects,
        "music" => c.music,
        _ => c.code_rooms_text,
    }
}

/// The sizes of a build: (category, bytes), in the order of the report.
pub fn sizes(engine: u64, utp: &[u8]) -> Result<Vec<(&'static str, u64)>, String> {
    let pack = Pack::parse(utp).map_err(|e| e.to_string())?;
    let mut out: Vec<(&'static str, u64)> = vec![("engine", engine)];
    for e in &pack.entries {
        let cat = category(e.kind);
        match out.iter_mut().find(|(c, _)| *c == cat) {
            Some((_, n)) => *n += e.packed as u64,
            None => out.push((cat, e.packed as u64)),
        }
    }
    // The header and the section table count with the code.
    let sections: u64 = pack.entries.iter().map(|e| e.packed as u64).sum();
    let header = utp.len() as u64 - sections;
    match out.iter_mut().find(|(c, _)| *c == "code_rooms_text") {
        Some((_, n)) => *n += header,
        None => out.push(("code_rooms_text", header)),
    }
    Ok(out)
}

pub fn verify(out: &Path, engine: &Path, budget: &Budget, frames: u64) -> Result<(), String> {
    let utp_path = out.join("game.utp");
    let utp =
        fs::read(&utp_path).map_err(|e| format!("cannot read {}: {e}", utp_path.display()))?;
    let engine_size = fs::metadata(engine)
        .map_err(|e| format!("cannot read {}: {e}", engine.display()))?
        .len();
    let mut failed = Vec::new();

    let sizes = sizes(engine_size, &utp)?;
    println!("{:<18}{:>12}{:>12}", "category", "bytes", "budget");
    for (cat, n) in &sizes {
        let b = budget_of(budget, cat);
        let mark = if *n > b { "  over" } else { "" };
        println!("{cat:<18}{n:>12}{b:>12}{mark}");
    }
    let total: u64 = sizes.iter().map(|(_, n)| n).sum();
    println!("{:<18}{:>12}{:>12}", "total", total, budget.limit);
    if total > budget.limit {
        failed.push(format!(
            "the build is {total} bytes, {} more than the limit",
            total - budget.limit
        ));
    }

    let mut loaded = load::load(&utp).map_err(|e| format!("game.utp does not load: {e}"))?;
    let tracks = loaded.sounds.tracks();
    let mut rendered = 0;
    for s in 0..loaded.data.sounds.len() {
        if !loaded.data.sounds[s].streams() {
            continue;
        }
        let renders = loaded.sounds.renders;
        if let Some((clip, _)) = loaded.sounds.get(s as i32)
            && loaded.sounds.renders > renders
            && !clip.samples.is_empty()
        {
            rendered += 1;
        }
    }
    println!();
    println!("music tracks played by the synth: {rendered} of {tracks}");
    if rendered != tracks {
        failed.push(format!(
            "the synth played {rendered} of {tracks} music tracks"
        ));
    }

    let mut game = Game::new(loaded.data.clone());
    game.start();
    for _ in 0..frames {
        if game.ended {
            break;
        }
        game.step();
    }
    println!(
        "run of {frames} frames: {} errors, {} missing built-in functions",
        game.errors.len(),
        game.missing.len()
    );
    if !game.errors.is_empty() {
        failed.push(format!("the run had {} errors", game.errors.len()));
    }
    if !game.missing.is_empty() {
        failed.push(format!(
            "the run called {} missing built-in functions",
            game.missing.len()
        ));
    }

    println!();
    if failed.is_empty() {
        println!("verify: pass");
        Ok(())
    } else {
        Err(failed.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pocketale_pack::PackWriter;

    #[test]
    fn sizes_add_up_to_the_engine_and_the_file() {
        let mut w = PackWriter::new([0; 32]);
        w.add(Kind::GRAPHICS, &[1; 10]).unwrap();
        w.add(Kind::TEXT, &[2; 10]).unwrap();
        w.add(Kind::SOUND, &[3; 10]).unwrap();
        let file = w.finish();
        let s = sizes(1000, &file).unwrap();
        let total: u64 = s.iter().map(|(_, n)| n).sum();
        assert_eq!(total, 1000 + file.len() as u64);
        assert_eq!(s[0], ("engine", 1000));
        assert!(s.iter().any(|(c, _)| *c == "sound_effects"));
        assert!(!s.iter().any(|(c, _)| *c == "music"));
    }
}
