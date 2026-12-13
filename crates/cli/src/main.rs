//! The pocketale command.

mod budget;
mod keys;
mod play;
mod verify;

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
        /// Continue with a data file that pocketale does not know, at your
        /// own risk.
        #[arg(long)]
        force: bool,
    },
    /// Runs the game with no window and prints what the runtime misses.
    Run {
        /// The game folder, with data.win (or game.ios, game.unx).
        folder: PathBuf,
        /// The number of frames to run.
        #[arg(long, default_value_t = 300)]
        frames: u64,
        /// Run with no window. This is the only mode so far.
        #[arg(long)]
        headless: bool,
    },
    /// Checks a build: the size limit, the sections, the music, and a short
    /// run with no errors. The exit code is not zero when a check fails.
    Verify {
        /// The folder with game.utp.
        out: PathBuf,
        /// The engine binary. The default is pocketale-engine next to this
        /// command.
        #[arg(long)]
        engine: Option<PathBuf>,
        /// The frames of the run.
        #[arg(long, default_value_t = 900)]
        frames: u64,
    },
    /// Plays game.utp with no window: presses keys from a script, prints
    /// the rooms, and writes frames as PNG files.
    Play {
        /// The game.utp file.
        file: PathBuf,
        /// The number of frames to run.
        #[arg(long, default_value_t = 300)]
        frames: u64,
        /// The key script, or @FILE to read it from a file. See the source
        /// of the keys module for the format.
        #[arg(long, default_value = "")]
        keys: String,
        /// The folder for the PNG frames.
        #[arg(long)]
        shots: Option<PathBuf>,
        /// Write a frame each EVERY frames. 0 writes only the last frame.
        #[arg(long, default_value_t = 0)]
        every: u64,
        /// Go to this room after the first frame, to check one room.
        #[arg(long)]
        room: Option<usize>,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Analyze { folder } => analyze(&folder),
        Command::Shrink { folder, out, force } => shrink(&folder, &out, force),
        Command::Run {
            folder,
            frames,
            headless,
        } => run_game(&folder, frames, headless),
        Command::Verify {
            out,
            engine,
            frames,
        } => (|| {
            let budget = Budget::parse(BUDGET_TOML)?;
            let engine = match engine {
                Some(e) => e,
                None => {
                    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                    let name = format!("pocketale-engine{}", std::env::consts::EXE_SUFFIX);
                    exe.with_file_name(name)
                }
            };
            verify::verify(&out, &engine, &budget, frames)
        })(),
        Command::Play {
            file,
            frames,
            keys,
            shots,
            every,
            room,
        } => play::play(&file, frames, &keys, shots.as_deref(), every, room),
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

fn shrink(folder: &Path, out: &Path, force: bool) -> Result<(), String> {
    let data_path = find_data(folder)?;
    let data =
        fs::read(&data_path).map_err(|e| format!("cannot read {}: {e}", data_path.display()))?;
    let hash = pocketale_analyze::dupes::hash(&data);
    match pocketale_shrink::known::known(&hash) {
        Some(v) => println!("input: {v}"),
        None if force => println!("input: a version that pocketale does not know (--force)"),
        None => {
            let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
            return Err(format!(
                "{} has the SHA-256 hash {hex}, and pocketale does not know this version. \
                 Use --force to continue at your own risk.",
                data_path.display()
            ));
        }
    }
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

fn run_game(folder: &Path, frames: u64, headless: bool) -> Result<(), String> {
    if !headless {
        return Err("only --headless is supported so far".into());
    }
    let data_path = find_data(folder)?;
    let data =
        fs::read(&data_path).map_err(|e| format!("cannot read {}: {e}", data_path.display()))?;
    let form = pocketale_gmdata::Form::parse(&data).map_err(|e| e.to_string())?;
    let game_data = pocketale_runtime::GameData::load(&form).map_err(|e| e.to_string())?;
    let mut game = pocketale_runtime::Game::new(game_data);
    game.start();
    let mut room = game.room;
    println!("frame 0: room {room}");
    for f in 0..frames {
        if game.ended {
            println!("frame {f}: the game ended");
            break;
        }
        game.step();
        if game.room != room {
            room = game.room;
            println!("frame {}: room {room}", f + 1);
        }
    }
    println!();
    println!("instances: {}", game.instances.len());
    println!("draw commands in the last frame: {}", game.draw.len());
    let mut missing: Vec<(&String, &u64)> = game.missing.iter().collect();
    missing.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    println!("missing built-in functions: {}", missing.len());
    for (name, n) in missing {
        println!("  {name} ({n} calls)");
    }
    println!("errors: {}", game.errors.len());
    for e in game.errors.iter().take(20) {
        println!("  {e}");
    }
    Ok(())
}
