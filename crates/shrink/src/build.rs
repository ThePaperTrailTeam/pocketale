//! Builds game.utp and the byte report.

use std::fmt;

use pocketale_analyze::dupes;
use pocketale_gmdata::{Form, Game};
use pocketale_pack::{Kind, Pack, PackWriter};

use crate::{chunks, graphics, sound};

#[derive(Debug)]
pub enum Error {
    Data(pocketale_gmdata::Error),
    Graphics(graphics::Error),
    Io(std::io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Data(e) => write!(f, "game data: {e}"),
            Error::Graphics(e) => write!(f, "graphics: {e}"),
            Error::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {}

/// One line of the byte report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub kind: Kind,
    pub packed: u64,
    pub unpacked: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub lines: Vec<Line>,
    /// The size of game.utp.
    pub total: u64,
    /// Input that this version does not put into game.utp yet:
    /// (what, bytes in the input).
    pub missing: Vec<(&'static str, u64)>,
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "game.utp sections")?;
        writeln!(
            f,
            "  {:<10}{:>14}{:>14}",
            "section", "packed B", "unpacked B"
        )?;
        for l in &self.lines {
            writeln!(
                f,
                "  {:<10}{:>14}{:>14}",
                l.kind.to_string(),
                l.packed,
                l.unpacked
            )?;
        }
        writeln!(f, "  {:<10}{:>14}", "total", self.total)?;
        if !self.missing.is_empty() {
            writeln!(f)?;
            writeln!(f, "not in game.utp yet")?;
            for (what, n) in &self.missing {
                writeln!(f, "  {what:<22}{n:>14} B in the input")?;
            }
        }
        Ok(())
    }
}

/// Builds game.utp from the game data file and the music files.
pub fn build(data: &[u8], music: &[(String, Vec<u8>)]) -> Result<(Vec<u8>, Report), Error> {
    let form = Form::parse(data).map_err(Error::Data)?;
    let game = Game::read(&form).map_err(Error::Data)?;
    let gfx = graphics::build(&game, data).map_err(Error::Graphics)?;

    let mut w = PackWriter::new(dupes::hash(data));
    w.add(Kind::GRAPHICS, &gfx.encode()).map_err(Error::Io)?;
    w.add(Kind::TEXT, &chunks::encode(&form, chunks::TEXT))
        .map_err(Error::Io)?;
    w.add(Kind::CODE, &chunks::encode(&form, chunks::CODE))
        .map_err(Error::Io)?;
    w.add(Kind::ROOMS, &chunks::encode(&form, chunks::ROOMS))
        .map_err(Error::Io)?;
    w.add(Kind::OBJECTS, &chunks::encode(&form, chunks::OBJECTS))
        .map_err(Error::Io)?;
    w.add(Kind::META, &chunks::encode_meta(&form))
        .map_err(Error::Io)?;
    let mut sounds = Vec::with_capacity(game.audio.len());
    let mut failed = 0u64;
    for a in &game.audio {
        let bytes = &data[a.offset..a.offset + a.len];
        sounds.push(sound::convert(bytes).unwrap_or_else(|| {
            failed += a.len as u64;
            pocketale_pack::sound::Encoded::default()
        }));
    }
    w.add(Kind::SOUND, &pocketale_pack::sound::encode_section(&sounds))
        .map_err(Error::Io)?;
    let file = w.finish();

    // Read the file back, so the report shows what the engine will read.
    let pack = Pack::parse(&file).map_err(|e| Error::Io(std::io::Error::other(e.to_string())))?;
    let lines = pack
        .entries
        .iter()
        .map(|e| Line {
            kind: e.kind,
            packed: e.packed as u64,
            unpacked: e.unpacked as u64,
        })
        .collect();
    let mus: u64 = music.iter().map(|(_, b)| b.len() as u64).sum();
    let report = Report {
        lines,
        total: file.len() as u64,
        missing: [("sound effects that do not decode", failed), ("music", mus)]
            .into_iter()
            .filter(|(_, n)| *n > 0)
            .collect(),
    };
    Ok((file, report))
}
