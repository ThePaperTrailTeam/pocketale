use std::fmt;

use crate::{Category, NoReference};

/// One asset in the "largest" list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub kind: &'static str,
    pub name: String,
    pub size: u64,
}

impl Asset {
    pub fn new(kind: &'static str, name: String, size: usize) -> Self {
        Asset {
            kind,
            name,
            size: size as u64,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MusicSummary {
    /// The number of Ogg Vorbis files.
    pub tracks: usize,
    /// The total length of the Ogg Vorbis files.
    pub seconds: f64,
    /// Files in the music folder that are not Ogg Vorbis, with their sizes.
    pub other_audio: Vec<(String, u64)>,
    /// The Opus bitrate at which all music fits the music budget.
    pub fitting_bitrate: u32,
    pub min_bitrate: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    /// The bytes of data.win plus the music folder.
    pub input_size: u64,
    pub game_name: Option<String>,
    pub bytecode_version: Option<u8>,
    pub categories: Vec<(Category, u64)>,
    pub largest: Vec<super::Asset>,
    pub dup_audio: Vec<Vec<String>>,
    pub dup_music: Vec<Vec<String>>,
    /// Groups of page items, by offset, with the same pixels.
    pub dup_page_items: Vec<Vec<usize>>,
    pub no_reference: NoReference,
    pub music: MusicSummary,
}

/// Writes a byte count as KiB or MiB with two decimals.
pub fn human(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    let b = bytes as f64;
    if b >= KIB * KIB {
        format!("{:.2} MiB", b / KIB / KIB)
    } else if b >= KIB {
        format!("{:.2} KiB", b / KIB)
    } else {
        format!("{bytes} B")
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(name) = &self.game_name {
            writeln!(f, "game: {name}")?;
        }
        if let Some(bc) = self.bytecode_version {
            writeln!(f, "bytecode version: {bc}")?;
        }
        writeln!(
            f,
            "input: {} ({} bytes)",
            human(self.input_size),
            self.input_size
        )?;
        writeln!(f)?;
        writeln!(f, "size of each category")?;
        let mut cats = self.categories.clone();
        cats.sort_by_key(|c| std::cmp::Reverse(c.1));
        for (c, n) in cats {
            let pct = if self.input_size == 0 {
                0.0
            } else {
                n as f64 * 100.0 / self.input_size as f64
            };
            writeln!(
                f,
                "  {:<22}{:>12}{:>14} B{:>7.1} %",
                c.label(),
                human(n),
                n,
                pct
            )?;
        }
        writeln!(f)?;
        writeln!(f, "largest assets")?;
        for a in &self.largest {
            writeln!(f, "  {:<14}{:>12}  {}", a.kind, human(a.size), a.name)?;
        }
        writeln!(f)?;
        writeln!(f, "duplicates")?;
        writeln!(f, "  sound effects: {} groups", self.dup_audio.len())?;
        for g in &self.dup_audio {
            writeln!(f, "    {}", g.join(", "))?;
        }
        writeln!(f, "  music: {} groups", self.dup_music.len())?;
        for g in &self.dup_music {
            writeln!(f, "    {}", g.join(", "))?;
        }
        let extra: usize = self.dup_page_items.iter().map(|g| g.len() - 1).sum();
        writeln!(
            f,
            "  page items: {} groups, {} items that are copies",
            self.dup_page_items.len(),
            extra
        )?;
        writeln!(f)?;
        writeln!(
            f,
            "no reference (a hint only: code can find an asset by a computed index)"
        )?;
        writeln!(
            f,
            "  audio entries that no sound uses: {}",
            self.no_reference.audio.len()
        )?;
        writeln!(
            f,
            "  page items that no asset uses: {}",
            self.no_reference.page_items.len()
        )?;
        writeln!(
            f,
            "  texture pages that no page item uses: {}",
            self.no_reference.textures.len()
        )?;
        writeln!(f)?;
        let m = &self.music;
        writeln!(f, "music")?;
        writeln!(f, "  Ogg Vorbis tracks: {}", m.tracks)?;
        writeln!(
            f,
            "  total length: {:.1} s ({:.1} min)",
            m.seconds,
            m.seconds / 60.0
        )?;
        for (name, size) in &m.other_audio {
            writeln!(f, "  other audio: {name} ({})", human(*size))?;
        }
        if m.tracks > 0 {
            writeln!(
                f,
                "  Opus bitrate that fits the budget: {:.1} kbps",
                m.fitting_bitrate as f64 / 1000.0
            )?;
            if m.fitting_bitrate < m.min_bitrate {
                writeln!(
                    f,
                    "  WARNING: this is below the lowest accepted bitrate of {:.1} kbps",
                    m.min_bitrate as f64 / 1000.0
                )?;
            }
        }
        Ok(())
    }
}
