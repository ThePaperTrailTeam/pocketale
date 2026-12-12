//! Finds the assets that no other entry refers to.
//!
//! This is a hint only. GML code can find an asset by an index that it
//! computes, so an asset on this list can still be in use.

use std::collections::HashSet;

use pocketale_gmdata::Game;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NoReference {
    /// Indexes of AUDO entries that no sound uses.
    pub audio: Vec<usize>,
    /// Offsets of page items that no sprite, background or font uses.
    pub page_items: Vec<usize>,
    /// Indexes of texture pages that no page item uses.
    pub textures: Vec<usize>,
}

pub fn find(game: &Game) -> NoReference {
    let used_audio: HashSet<usize> = game
        .sounds
        .iter()
        .filter(|s| s.audio >= 0)
        .map(|s| s.audio as usize)
        .collect();
    let audio = (0..game.audio.len())
        .filter(|i| !used_audio.contains(i))
        .collect();

    let mut used_items: HashSet<usize> = game
        .sprites
        .iter()
        .flat_map(|s| s.frames.iter().copied())
        .collect();
    used_items.extend(
        game.backgrounds
            .iter()
            .chain(&game.fonts)
            .filter_map(|a| a.page_item),
    );
    let page_items = game
        .page_items
        .iter()
        .map(|p| p.offset)
        .filter(|o| !used_items.contains(o))
        .collect();

    let used_pages: HashSet<usize> = game
        .page_items
        .iter()
        .filter(|p| p.texture >= 0)
        .map(|p| p.texture as usize)
        .collect();
    let textures = (0..game.textures.len())
        .filter(|i| !used_pages.contains(i))
        .collect();

    NoReference {
        audio,
        page_items,
        textures,
    }
}
