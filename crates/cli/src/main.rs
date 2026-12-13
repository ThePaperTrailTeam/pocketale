//! The pocketale command.

mod budget;

use std::{
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

use clap::{Parser, Subcommand};

use budget::{BUDGET_TOML, Budget};

#[derive(Parser)]
#[command(
    name = "pocketale",
    version,
    about = "Makes a small build of a game that you own."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Prints the size of each category, the largest assets, duplicates,
    /// and assets that nothing refers to.
    Analyze {
        /// The game folder, with data.win (or game.ios, game.unx) and the music.
        folder: PathBuf,
    },
    /// Writes game.utp into the output folder and prints the bytes of each
    /// section.
    Shrink {
        /// The game folder, with data.win (or game.ios, game.unx) and the music.
        folder: PathBuf,
        /// The folder for game.utp. The command makes it if it does not exist.
        out: PathBuf,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Analyze { folder } => analyze(&folder),
        Command::Shrink { folder, out } => shrink(&folder, &out),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Reads every `.ogg` file in the folder, not in subfolders, sorted by name.
fn read_music(folder: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let entries =
        fs::read_dir(folder).map_err(|e| format!("cannot read {}: {e}", folder.display()))?;
    let mut music = Vec::new();
    for entry in entries {
        let path = entry.map_err(|e| e.to_string())?.path();
        let is_ogg = path
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("ogg"));
        if path.is_file() && is_ogg {
            let bytes =
                fs::read(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            music.push((name, bytes));
        }
    }
    music.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(music)
}

/// The names of the game data file: `data.win` on Windows, `game.ios` in the
/// macOS build, `game.unx` on Linux. All three hold the same FORM format.
const DATA_NAMES: [&str; 3] = ["data.win", "game.ios", "game.unx"];

/// Finds the game data file in the folder.
fn find_data(folder: &Path) -> Result<PathBuf, String> {
    DATA_NAMES
        .iter()
        .map(|n| folder.join(n))
        .find(|p| p.is_file())
        .ok_or_else(|| {
            format!(
                "{} holds no game data file ({})",
                folder.display(),
                DATA_NAMES.join(", ")
            )
        })
}

fn analyze(folder: &Path) -> Result<(), String> {
    let data_path = find_data(folder)?;
    let data =
        fs::read(&data_path).map_err(|e| format!("cannot read {}: {e}", data_path.display()))?;
    let music = read_music(folder)?;
    let budget = Budget::parse(BUDGET_TOML)?;
    let report = pocketale_analyze::analyze(
        &data,
        &music,
        pocketale_analyze::Budget {
            music: budget.categories.music,
            min_bitrate: budget.music.min_bitrate,
        },
    )
    .map_err(|e| format!("{}: {e}", data_path.display()))?;
    print!("{report}");
    Ok(())
}

fn shrink(folder: &Path, out: &Path) -> Result<(), String> {
    let data_path = find_data(folder)?;
    let data =
        fs::read(&data_path).map_err(|e| format!("cannot read {}: {e}", data_path.display()))?;
    let music = read_music(folder)?;
    let (file, report) = pocketale_shrink::build(&data, &music)
        .map_err(|e| format!("{}: {e}", data_path.display()))?;
    fs::create_dir_all(out).map_err(|e| format!("cannot make {}: {e}", out.display()))?;
    let target = out.join("game.utp");
    fs::write(&target, &file).map_err(|e| format!("cannot write {}: {e}", target.display()))?;
    print!("{report}");
    println!();
    println!("wrote {} ({} bytes)", target.display(), file.len());
    Ok(())
}
