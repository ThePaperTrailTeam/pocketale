//! pocketale-engine: plays game.utp.
//!
//! Usage: `pocketale-engine [game.utp] [--frames N] [--saves DIR]`. With
//! no path, the engine looks for game.utp next to itself. With `--frames
//! N`, it closes after N game frames and prints a short report. The game
//! keeps its save files in DIR, or in the data folder of the user.

use std::{path::PathBuf, process::ExitCode};

use pocketale_engine::{load, render::Stage};

fn main() -> ExitCode {
    let mut path: Option<PathBuf> = None;
    let mut frames = None;
    let mut saves = pocketale_engine::saves::default_dir();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--frames" {
            frames = args.next().and_then(|n| n.parse::<u64>().ok());
        } else if a == "--saves" {
            saves = args.next().map(PathBuf::from);
        } else {
            path = Some(PathBuf::from(a));
        }
    }
    let path = path.unwrap_or_else(|| {
        std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|d| d.join("game.utp")))
            .unwrap_or_else(|| PathBuf::from("game.utp"))
    });
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("error: cannot read {}: {e}", path.display());
            return ExitCode::FAILURE;
        }
    };
    let loaded = match load::load(&bytes) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("error: {}: {e}", path.display());
            return ExitCode::FAILURE;
        }
    };
    let conf = miniquad::conf::Conf {
        window_title: "pocketale".to_string(),
        window_width: 640,
        window_height: 480,
        ..Default::default()
    };
    miniquad::start(conf, move || match Stage::new(loaded, frames, saves) {
        Ok(stage) => Box::new(ReportOnDrop(stage)),
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
    });
    ExitCode::SUCCESS
}

/// Prints the report when the window closes.
struct ReportOnDrop(Stage);

impl miniquad::EventHandler for ReportOnDrop {
    fn update(&mut self) {
        self.0.update();
    }
    fn draw(&mut self) {
        self.0.draw();
    }
    fn key_down_event(&mut self, k: miniquad::KeyCode, m: miniquad::KeyMods, r: bool) {
        self.0.key_down_event(k, m, r);
    }
    fn key_up_event(&mut self, k: miniquad::KeyCode, m: miniquad::KeyMods) {
        self.0.key_up_event(k, m);
    }
}

impl Drop for ReportOnDrop {
    fn drop(&mut self) {
        let r = &self.0.report;
        println!(
            "frames {}, draw commands {}, batches {}, text not drawn {}, sounds started {}, music tracks played {}, audio device {}",
            r.frames,
            r.draw_commands,
            r.batches,
            r.skipped,
            r.sounds,
            self.0.music_renders(),
            if r.audio_device { "open" } else { "none" }
        );
    }
}
