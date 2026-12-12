//! Sorts the bytes of a data.win file into categories.

use pocketale_gmdata::Form;

/// A category of the size report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    Textures,
    SoundEffects,
    Music,
    Code,
    Rooms,
    Text,
    Fonts,
    Objects,
    SpriteData,
    Other,
}

impl Category {
    pub const ALL: [Category; 10] = [
        Category::Textures,
        Category::SoundEffects,
        Category::Music,
        Category::Code,
        Category::Rooms,
        Category::Text,
        Category::Fonts,
        Category::Objects,
        Category::SpriteData,
        Category::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::Textures => "textures",
            Category::SoundEffects => "sound effects",
            Category::Music => "music",
            Category::Code => "code",
            Category::Rooms => "rooms",
            Category::Text => "text",
            Category::Fonts => "fonts",
            Category::Objects => "objects",
            Category::SpriteData => "sprite and page data",
            Category::Other => "other",
        }
    }

    /// The category of the data of a chunk. The 8-byte chunk headers are
    /// always "other".
    pub fn of_chunk(name: &[u8; 4]) -> Category {
        match name {
            b"TXTR" => Category::Textures,
            b"AUDO" => Category::SoundEffects,
            b"CODE" | b"VARI" | b"FUNC" | b"SCPT" => Category::Code,
            b"ROOM" => Category::Rooms,
            b"STRG" => Category::Text,
            b"FONT" => Category::Fonts,
            b"OBJT" => Category::Objects,
            b"SPRT" | b"BGND" | b"TPAG" => Category::SpriteData,
            _ => Category::Other,
        }
    }
}

/// Returns the bytes of each category in the file. The FORM header and the
/// chunk headers go into "other". The sum equals the file size.
pub fn sizes(form: &Form<'_>) -> Vec<(Category, u64)> {
    let mut totals: Vec<(Category, u64)> = Category::ALL.iter().map(|&c| (c, 0)).collect();
    let mut add = |c: Category, n: u64| {
        if let Some(t) = totals.iter_mut().find(|(k, _)| *k == c) {
            t.1 += n;
        }
    };
    let mut counted = 0u64;
    for chunk in &form.chunks {
        add(Category::of_chunk(&chunk.name), chunk.len as u64);
        counted += chunk.len as u64;
    }
    add(Category::Other, form.data.len() as u64 - counted);
    totals
}
