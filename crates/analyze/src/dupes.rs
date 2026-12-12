//! Finds assets with the same content.

use std::collections::HashMap;

use pocketale_gmdata::Game;
use sha2::{Digest, Sha256};

pub type Hash = [u8; 32];

pub fn hash(bytes: &[u8]) -> Hash {
    Sha256::digest(bytes).into()
}

/// Groups the items by hash and returns each group with two or more items.
/// The groups and the items in each group keep the input order.
pub fn groups<T: Clone>(items: impl IntoIterator<Item = (Hash, T)>) -> Vec<Vec<T>> {
    let mut order: Vec<Hash> = Vec::new();
    let mut by_hash: HashMap<Hash, Vec<T>> = HashMap::new();
    for (h, item) in items {
        by_hash
            .entry(h)
            .or_insert_with(|| {
                order.push(h);
                Vec::new()
            })
            .push(item);
    }
    order
        .into_iter()
        .filter_map(|h| by_hash.remove(&h))
        .filter(|g| g.len() > 1)
        .collect()
}

/// A decoded texture page, as RGBA pixels.
pub struct Rgba {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Decodes a PNG to RGBA. Returns `None` if the PNG is damaged.
pub fn decode_png(bytes: &[u8]) -> Option<Rgba> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    let pixels = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => buf
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => buf
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => buf.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return None,
    };
    Some(Rgba {
        width: info.width,
        height: info.height,
        pixels,
    })
}

/// Hashes the pixels of a rectangle, with its size. Returns `None` if the
/// rectangle is not inside the image.
pub fn hash_region(img: &Rgba, x: u32, y: u32, w: u32, h: u32) -> Option<Hash> {
    if x.checked_add(w)? > img.width || y.checked_add(h)? > img.height {
        return None;
    }
    let mut hasher = Sha256::new();
    hasher.update(w.to_le_bytes());
    hasher.update(h.to_le_bytes());
    for row in y..y + h {
        let start = ((row * img.width + x) * 4) as usize;
        hasher.update(&img.pixels[start..start + (w * 4) as usize]);
    }
    Some(hasher.finalize().into())
}

/// Returns the groups of page items (by offset) with the same pixels.
pub fn page_item_groups(game: &Game, data: &[u8]) -> Vec<Vec<usize>> {
    let pages: Vec<Option<Rgba>> = game
        .textures
        .iter()
        .map(|t| decode_png(&data[t.offset..t.offset + t.png_len]))
        .collect();
    let hashed = game.page_items.iter().filter_map(|p| {
        let img = pages.get(usize::try_from(p.texture).ok()?)?.as_ref()?;
        let h = hash_region(
            img,
            p.src_x.into(),
            p.src_y.into(),
            p.src_w.into(),
            p.src_h.into(),
        )?;
        Some((h, p.offset))
    });
    groups(hashed)
}
