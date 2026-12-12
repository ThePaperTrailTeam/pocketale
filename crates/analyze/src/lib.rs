//! Measures the size of each category of a game, and finds duplicates and
//! assets that nothing refers to.

pub mod category;
pub mod dupes;
pub mod refs;
mod report;

use pocketale_gmdata::{Error, Form, Game, ogg};

pub use category::Category;
pub use refs::NoReference;
pub use report::{Asset, MusicSummary, Report};

/// The limits from the size budget that the report uses.
#[derive(Debug, Clone, Copy)]
pub struct Budget {
    /// The bytes for all music.
    pub music: u64,
    /// The lowest Opus bitrate that the shrinker accepts, in bits each second.
    pub min_bitrate: u32,
}

/// The number of assets in the "largest" list.
pub const LARGEST: usize = 30;

/// Analyzes a game. `music` holds the name and bytes of each file in the
/// music folder.
pub fn analyze(
    data_win: &[u8],
    music: &[(String, Vec<u8>)],
    budget: Budget,
) -> Result<Report, Error> {
    let form = Form::parse(data_win)?;
    let game = Game::read(&form)?;

    let mut categories = category::sizes(&form);
    let music_bytes: u64 = music.iter().map(|(_, b)| b.len() as u64).sum();
    if let Some(m) = categories.iter_mut().find(|(c, _)| *c == Category::Music) {
        m.1 = music_bytes;
    }

    let audio_name = |i: usize| {
        game.sounds
            .iter()
            .find(|s| s.audio == i as i32)
            .map_or_else(|| format!("audio {i}"), |s| s.name.clone())
    };

    let mut largest: Vec<Asset> = Vec::new();
    for (i, t) in game.textures.iter().enumerate() {
        largest.push(Asset::new("texture", format!("page {i}"), t.png_len));
    }
    for (i, a) in game.audio.iter().enumerate() {
        largest.push(Asset::new("sound effect", audio_name(i), a.len));
    }
    for (name, bytes) in music {
        largest.push(Asset::new("music", name.clone(), bytes.len()));
    }
    for c in &game.code {
        largest.push(Asset::new("code", c.name.clone(), c.len));
    }
    for r in &game.rooms {
        largest.push(Asset::new("room", r.name.clone(), r.len));
    }
    largest.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
    largest.truncate(LARGEST);

    let dup_audio = dupes::groups(game.audio.iter().enumerate().map(|(i, a)| {
        (
            dupes::hash(&data_win[a.offset..a.offset + a.len]),
            audio_name(i),
        )
    }));
    let dup_music = dupes::groups(music.iter().map(|(n, b)| (dupes::hash(b), n.clone())));
    let dup_page_items = dupes::page_item_groups(&game, data_win);

    let mut seconds = 0.0;
    let mut tracks = 0;
    let mut other_audio = Vec::new();
    for (name, bytes) in music {
        match ogg::ogg_info(bytes) {
            Some(info) => {
                seconds += info.seconds();
                tracks += 1;
            }
            None => other_audio.push((name.clone(), bytes.len() as u64)),
        }
    }
    let bitrate = if seconds > 0.0 {
        (budget.music as f64 * 8.0 / seconds) as u32
    } else {
        0
    };

    Ok(Report {
        input_size: data_win.len() as u64 + music_bytes,
        game_name: game.gen8.as_ref().map(|g| g.name.clone()),
        bytecode_version: game.gen8.as_ref().map(|g| g.bytecode_version),
        categories,
        largest,
        dup_audio,
        dup_music,
        dup_page_items,
        no_reference: refs::find(&game),
        music: MusicSummary {
            tracks,
            seconds,
            other_audio,
            fitting_bitrate: bitrate,
            min_bitrate: budget.min_bitrate,
        },
    })
}

#[cfg(test)]
mod tests;
